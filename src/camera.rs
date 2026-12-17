//! Camera capture for video in voice channels and calls. Pictures come from
//! the system camera API (through nokhwa) and are handed to the same H264
//! encoder the screen share uses.

use crate::screen::{MakeSource, Source};
use crate::video::Quality;

/// What a camera sends without Nitro: 720p at 30 frames a second.
pub const QUALITY: Quality = Quality { w: 1280, h: 720, fps: 30, bitrate: 1_500_000 };

/// Key of our own preview picture in `crate::video`.
pub const PREVIEW: &str = "camera:self";

fn clamp8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// One YUV pixel (BT.601, video range) to BGRA.
fn yuv(y: u8, u: u8, v: u8, out: &mut [u8]) {
    let c = (y as i32 - 16) * 298;
    let d = u as i32 - 128;
    let e = v as i32 - 128;
    out[0] = clamp8((c + 516 * d + 128) >> 8);
    out[1] = clamp8((c - 100 * d - 208 * e + 128) >> 8);
    out[2] = clamp8((c + 409 * e + 128) >> 8);
    out[3] = 255;
}

/// The raw layouts cameras hand out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    Nv12,
    Yuyv,
    Rgb,
    Bgr,
    Gray,
}

/// Convert a `sw`x`sh` camera frame into the top-left `w`x`h` BGRA pixels of `out`.
/// Returns false if the frame is too short for its size.
pub fn to_bgra(layout: Layout, src: &[u8], sw: usize, sh: usize, w: usize, h: usize, out: &mut [u8]) -> bool {
    let need = match layout {
        Layout::Nv12 => sw * sh * 3 / 2,
        Layout::Yuyv => sw * sh * 2,
        Layout::Rgb | Layout::Bgr => sw * sh * 3,
        Layout::Gray => sw * sh,
    };
    if src.len() < need || w > sw || h > sh || out.len() < w * h * 4 {
        return false;
    }
    for y in 0..h {
        let row = &mut out[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            let px = &mut row[x * 4..x * 4 + 4];
            match layout {
                Layout::Nv12 => {
                    let uv = sw * sh + (y / 2) * sw + (x & !1);
                    yuv(src[y * sw + x], src[uv], src[uv + 1], px);
                }
                Layout::Yuyv => {
                    let pair = (y * sw + (x & !1)) * 2;
                    yuv(src[(y * sw + x) * 2], src[pair + 1], src[pair + 3], px);
                }
                Layout::Rgb => {
                    let i = (y * sw + x) * 3;
                    px.copy_from_slice(&[src[i + 2], src[i + 1], src[i], 255]);
                }
                Layout::Bgr => {
                    let i = (y * sw + x) * 3;
                    px.copy_from_slice(&[src[i], src[i + 1], src[i + 2], 255]);
                }
                Layout::Gray => {
                    let g = src[y * sw + x];
                    px.copy_from_slice(&[g, g, g, 255]);
                }
            }
        }
    }
    true
}

#[cfg(windows)]
mod real {
    use super::*;
    use nokhwa::Camera;
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType};

    pub fn names() -> Vec<String> {
        nokhwa::query(ApiBackend::Auto).map(|l| l.iter().map(|c| c.human_name()).collect()).unwrap_or_default()
    }

    struct Cam {
        cam: Camera,
        format: FrameFormat,
        sw: usize,
        sh: usize,
        w: usize,
        h: usize,
        bgra: Vec<u8>,
    }

    /// How good a camera mode is for us: up to 720p 30, raw before JPEG.
    fn score(f: &CameraFormat, q: Quality) -> i64 {
        let (w, h, fps) = (f.resolution().width() as i64, f.resolution().height() as i64, f.frame_rate() as i64);
        if w > q.w as i64 || h > q.h as i64 {
            return -1;
        }
        let raw = !matches!(f.format(), FrameFormat::MJPEG) as i64;
        w * h * 10 + fps.min(q.fps as i64) * 1000 + raw
    }

    pub fn open(name: &str, q: Quality) -> Result<Box<dyn Source>, String> {
        let list = nokhwa::query(ApiBackend::Auto).map_err(|e| format!("couldn't list cameras: {e}"))?;
        let info = list.iter().find(|c| c.human_name() == name).or(list.first()).ok_or("no camera found")?;
        let index: CameraIndex = info.index().clone();
        let mut cam = Camera::new(index, RequestedFormat::new::<RgbFormat>(RequestedFormatType::None))
            .map_err(|e| format!("couldn't open the camera: {e}"))?;
        if let Ok(modes) = cam.compatible_camera_formats() {
            if let Some(best) = modes.iter().filter(|m| score(m, q) >= 0).max_by_key(|m| score(m, q)) {
                let _ = cam.set_camera_format(*best);
            }
        }
        cam.open_stream().map_err(|e| format!("couldn't start the camera: {e}"))?;
        let f = cam.camera_format();
        let (sw, sh) = (f.resolution().width() as usize, f.resolution().height() as usize);
        let (w, h) = (sw.min(q.w as usize) & !1, sh.min(q.h as usize) & !1);
        if w < 2 || h < 2 {
            return Err("the camera reported no picture size".into());
        }
        Ok(Box::new(Cam { cam, format: f.format(), sw, sh, w, h, bgra: vec![0; w * h * 4] }))
    }

    impl Source for Cam {
        fn size(&self) -> (u32, u32) {
            (self.w as u32, self.h as u32)
        }

        fn grab(&mut self) -> Result<&[u8], String> {
            let frame = self.cam.frame().map_err(|e| format!("the camera stopped sending pictures: {e}"))?;
            let res = frame.resolution();
            let (sw, sh) = (res.width() as usize, res.height() as usize);
            let (w, h) = (self.w, self.h);
            let ok = match frame.source_frame_format() {
                FrameFormat::MJPEG => match image::load_from_memory_with_format(frame.buffer(), image::ImageFormat::Jpeg) {
                    Ok(img) => {
                        let rgb = img.to_rgb8();
                        to_bgra(Layout::Rgb, rgb.as_raw(), rgb.width() as usize, rgb.height() as usize, w, h, &mut self.bgra)
                    }
                    Err(_) => false,
                },
                FrameFormat::NV12 => to_bgra(Layout::Nv12, frame.buffer(), sw, sh, w, h, &mut self.bgra),
                FrameFormat::YUYV => to_bgra(Layout::Yuyv, frame.buffer(), sw, sh, w, h, &mut self.bgra),
                FrameFormat::RAWRGB => to_bgra(Layout::Rgb, frame.buffer(), sw, sh, w, h, &mut self.bgra),
                FrameFormat::RAWBGR => to_bgra(Layout::Bgr, frame.buffer(), sw, sh, w, h, &mut self.bgra),
                FrameFormat::GRAY => to_bgra(Layout::Gray, frame.buffer(), sw, sh, w, h, &mut self.bgra),
            };
            let _ = (self.format, self.sw, self.sh);
            if ok {
                // Our own preview, as RGBA.
                let mut rgba = self.bgra.clone();
                for px in rgba.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                crate::video::put(PREVIEW, w, h, rgba);
            }
            // A frame we couldn't read repeats the last good one.
            Ok(&self.bgra)
        }
    }

    impl Drop for Cam {
        fn drop(&mut self) {
            let _ = self.cam.stop_stream();
            crate::video::clear(PREVIEW);
        }
    }
}

/// Names of the cameras plugged in.
pub fn names() -> Vec<String> {
    #[cfg(windows)]
    {
        real::names()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// The camera called `name`, or the first one.
pub fn source(name: String) -> MakeSource {
    Box::new(move |q| {
        #[cfg(windows)]
        {
            real::open(&name, q)
        }
        #[cfg(not(windows))]
        {
            let _ = (&name, q);
            Err::<Box<dyn Source>, String>("cameras are only supported on Windows for now".into())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nv12_white_and_black() {
        // 2x2: luma 235 (white) with neutral chroma.
        let src = [235, 235, 235, 235, 128, 128];
        let mut out = [0u8; 16];
        assert!(to_bgra(Layout::Nv12, &src, 2, 2, 2, 2, &mut out));
        assert_eq!(&out[..4], &[255, 255, 255, 255]);
        let src = [16, 16, 16, 16, 128, 128];
        assert!(to_bgra(Layout::Nv12, &src, 2, 2, 2, 2, &mut out));
        assert_eq!(&out[..4], &[0, 0, 0, 255]);
    }

    #[test]
    fn rgb_is_swapped_and_cropped() {
        let src = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let mut out = [0u8; 4];
        assert!(to_bgra(Layout::Rgb, &src, 2, 2, 1, 1, &mut out));
        assert_eq!(out, [3, 2, 1, 255]);
        assert!(!to_bgra(Layout::Rgb, &src[..5], 2, 2, 1, 1, &mut out));
    }

    #[test]
    fn yuyv_reads_shared_chroma() {
        let src = [235, 128, 16, 128];
        let mut out = [0u8; 8];
        assert!(to_bgra(Layout::Yuyv, &src, 2, 1, 2, 1, &mut out));
        assert_eq!(&out[..4], &[255, 255, 255, 255]);
        assert_eq!(&out[4..], &[0, 0, 0, 255]);
    }
}
