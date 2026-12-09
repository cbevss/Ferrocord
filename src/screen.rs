//! Screen capture + H264 encoding for Go Live.
//!
//! Grabs the primary monitor with GDI (scaled down by the GPU-backed
//! compositor's copy in one `StretchBlt`), converts to I420 and encodes with
//! OpenH264 (constrained baseline, no B-frames). Frames go out through the
//! songbird `VideoSender` of the stream connection.
//!
//! Quality is capped at what Discord allows without Nitro: 720p, 30 fps.

use crate::voice::{Emit, VoiceEvent};
use openh264::OpenH264API;
use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, Level, Profile, RateControlMode,
    UsageType,
};
use openh264::formats::{BgraSliceU8, YUVBuffer};
use songbird::driver::video::VideoSender;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const MAX_W: u32 = 1280;
pub const MAX_H: u32 = 720;
pub const FPS: u32 = 30;
pub const BITRATE: u32 = 2_500_000;
/// A keyframe every 2 s so viewers who join mid-stream get a picture quickly.
const KEYFRAME_EVERY: u32 = FPS * 2;

/// Output size: the screen scaled to fit 1280x720, keeping its shape, even dimensions.
pub fn fit(sw: u32, sh: u32) -> (u32, u32) {
    if sw == 0 || sh == 0 {
        return (MAX_W, MAX_H);
    }
    let scale = (MAX_W as f64 / sw as f64).min(MAX_H as f64 / sh as f64).min(1.0);
    let w = ((sw as f64 * scale) as u32).max(2) & !1;
    let h = ((sh as f64 * scale) as u32).max(2) & !1;
    (w, h)
}

pub struct StreamHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StreamHandle {
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Start capturing and sending. Waits for the stream connection to hand over
/// its `VideoSender` through `slot` (and picks up a new one after a reconnect).
pub fn start(slot: Arc<Mutex<Option<VideoSender>>>, emit: Emit) -> StreamHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let thread = std::thread::Builder::new()
        .name("ferrocord-golive".into())
        .spawn(move || {
            if let Err(e) = run(slot, &stop2) {
                emit(VoiceEvent::Notice(format!("Screen share stopped: {e}")));
                emit(VoiceEvent::Streaming(false));
            }
        })
        .ok();
    StreamHandle { stop, thread }
}

fn run(slot: Arc<Mutex<Option<VideoSender>>>, stop: &AtomicBool) -> Result<(), String> {
    let mut cap = Capturer::new()?;
    let (w, h) = (cap.w, cap.h);
    let config = EncoderConfig::new()
        .bitrate(BitRate::from_bps(BITRATE))
        .max_frame_rate(FrameRate::from_hz(FPS as f32))
        .usage_type(UsageType::ScreenContentRealTime)
        .rate_control_mode(RateControlMode::Bitrate)
        .profile(Profile::Baseline)
        .level(Level::Level_3_1)
        .complexity(Complexity::Low)
        .intra_frame_period(IntraFramePeriod::from_num_frames(KEYFRAME_EVERY));
    let mut encoder =
        Encoder::with_api_config(OpenH264API::from_source(), config).map_err(|e| format!("H264 encoder: {e}"))?;
    let mut yuv = YUVBuffer::new(w as usize, h as usize);
    let mut sender: Option<VideoSender> = None;
    let waiting_since = Instant::now();
    let start = Instant::now();
    let frame = Duration::from_secs_f64(1.0 / FPS as f64);
    let mut next = Instant::now();
    let mut send_errors = 0u32;
    let mut annexb = Vec::with_capacity(256 * 1024);

    while !stop.load(Ordering::Relaxed) {
        if let Some(new) = slot.lock().ok().and_then(|mut s| s.take()) {
            new.announce(true, w, h, FPS, BITRATE);
            encoder.force_intra_frame();
            sender = Some(new);
        }
        let Some(tx) = sender.as_mut() else {
            if waiting_since.elapsed() > Duration::from_secs(25) {
                return Err("the stream server never answered".into());
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };

        let bgra = cap.grab();
        yuv.read_bgra8(BgraSliceU8::new(bgra, (w as usize, h as usize)));
        match encoder.encode(&yuv) {
            Ok(bits) => {
                annexb.clear();
                bits.write_vec(&mut annexb);
            }
            Err(e) => return Err(format!("H264 encoder: {e}")),
        }
        if !annexb.is_empty() {
            let ts = (start.elapsed().as_secs_f64() * 90_000.0) as u64 as u32;
            if tx.send_frame(&annexb, ts).is_err() {
                send_errors += 1;
                if send_errors > FPS * 5 {
                    return Err("the network keeps refusing video packets".into());
                }
            } else {
                send_errors = 0;
            }
        }

        next += frame;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > frame * 4 {
            // Fell behind (slow machine): don't try to catch up with a burst.
            next = now;
        }
    }
    if let Some(tx) = &sender {
        tx.announce(false, w, h, FPS, BITRATE);
    }
    Ok(())
}

#[cfg(windows)]
mod gdi {
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetSystemMetrics, SM_CXSCREEN,
        SM_CYSCREEN,
    };

    pub struct Capturer {
        pub w: u32,
        pub h: u32,
        sw: i32,
        sh: i32,
        screen: HDC,
        mem: HDC,
        bmp: HBITMAP,
        old: HGDIOBJ,
        bits: *mut u8,
    }

    // The GDI handles are only used from the capture thread that owns this.
    unsafe impl Send for Capturer {}

    impl Capturer {
        pub fn new() -> Result<Self, String> {
            unsafe {
                let sw = GetSystemMetrics(SM_CXSCREEN);
                let sh = GetSystemMetrics(SM_CYSCREEN);
                let (w, h) = super::fit(sw.max(0) as u32, sh.max(0) as u32);
                let screen = GetDC(null_mut());
                if screen.is_null() {
                    return Err("couldn't open the screen".into());
                }
                let mem = CreateCompatibleDC(screen);
                let mut bmi: BITMAPINFO = std::mem::zeroed();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = w as i32;
                bmi.bmiHeader.biHeight = -(h as i32); // top-down rows
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB;
                let mut bits: *mut core::ffi::c_void = null_mut();
                let bmp = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bmp.is_null() || bits.is_null() {
                    DeleteDC(mem);
                    ReleaseDC(null_mut(), screen);
                    return Err("couldn't allocate a capture buffer".into());
                }
                let old = SelectObject(mem, bmp);
                SetStretchBltMode(mem, HALFTONE);
                SetBrushOrgEx(mem, 0, 0, null_mut());
                Ok(Self { w, h, sw, sh, screen, mem, bmp, old, bits: bits as *mut u8 })
            }
        }

        /// Capture the screen (scaled) and return BGRA pixels.
        pub fn grab(&mut self) -> &[u8] {
            unsafe {
                StretchBlt(
                    self.mem,
                    0,
                    0,
                    self.w as i32,
                    self.h as i32,
                    self.screen,
                    0,
                    0,
                    self.sw,
                    self.sh,
                    SRCCOPY,
                );
                // Draw the mouse pointer: viewers expect to see it.
                let mut ci: CURSORINFO = std::mem::zeroed();
                ci.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
                if GetCursorInfo(&mut ci) != 0 && ci.flags & CURSOR_SHOWING != 0 && self.sw > 0 && self.sh > 0 {
                    let x = ci.ptScreenPos.x * self.w as i32 / self.sw;
                    let y = ci.ptScreenPos.y * self.h as i32 / self.sh;
                    let size = (32 * self.w as i32 / self.sw).max(16);
                    DrawIconEx(self.mem, x, y, ci.hCursor, size, size, 0, null_mut(), DI_NORMAL);
                }
                GdiFlush();
                std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize)
            }
        }
    }

    impl Drop for Capturer {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.mem, self.old);
                DeleteObject(self.bmp);
                DeleteDC(self.mem);
                ReleaseDC(null_mut(), self.screen);
            }
        }
    }
}

#[cfg(windows)]
use gdi::Capturer;

#[cfg(not(windows))]
struct Capturer {
    w: u32,
    h: u32,
}

#[cfg(not(windows))]
impl Capturer {
    fn new() -> Result<Self, String> {
        Err("screen sharing is only available on Windows for now".into())
    }
    fn grab(&mut self) -> &[u8] {
        &[]
    }
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn splits_annexb_into_nal_units() {
        use songbird::driver::video::split_annexb;
        let data = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 4, 5, 6];
        let nals: Vec<&[u8]> = split_annexb(&data).collect();
        assert_eq!(nals, vec![&[0x67, 1, 2][..], &[0x68, 3][..], &[0x65, 4, 5, 6][..]]);
    }

    #[test]
    fn fits_common_screens_into_720p() {
        assert_eq!(fit(1920, 1080), (1280, 720));
        assert_eq!(fit(2560, 1440), (1280, 720));
        assert_eq!(fit(1280, 720), (1280, 720));
        // Ultrawide keeps its shape.
        assert_eq!(fit(3440, 1440), (1280, 534));
        // Smaller than 720p is never scaled up.
        assert_eq!(fit(1024, 768), (960, 720));
    }
}
