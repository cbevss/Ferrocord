//! Incoming video: decodes other people's H264 (streams and cameras) and keeps
//! the newest picture of each where the UI can pick it up.

use crate::voice::{Emit, VoiceEvent};
use openh264::decoder::Decoder;
use openh264::formats::YUVSource;
use songbird::driver::video::VideoFrame;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;

/// The newest decoded frame of one video.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    /// Goes up with every new frame, so the UI knows when to upload again.
    pub serial: u64,
}

static PICTURES: Mutex<Option<HashMap<String, Picture>>> = Mutex::new(None);

pub fn stream_key(user_id: &str) -> String {
    format!("stream:{user_id}")
}

pub fn camera_key(user_id: &str) -> String {
    format!("camera:{user_id}")
}

pub fn put(key: &str, w: usize, h: usize, rgba: Vec<u8>) {
    if let Ok(mut g) = PICTURES.lock() {
        let map = g.get_or_insert_with(HashMap::new);
        let serial = map.get(key).map_or(1, |p| p.serial + 1);
        map.insert(key.to_owned(), Picture { w, h, rgba, serial });
    }
}

/// Forget every picture whose key starts with `prefix`.
pub fn clear(prefix: &str) {
    if let Ok(mut g) = PICTURES.lock() {
        if let Some(map) = g.as_mut() {
            map.retain(|k, _| !k.starts_with(prefix));
        }
    }
}

pub fn serial(key: &str) -> Option<u64> {
    PICTURES.lock().ok()?.as_ref()?.get(key).map(|p| p.serial)
}

pub fn with<T>(key: &str, f: impl FnOnce(&Picture) -> T) -> Option<T> {
    let g = PICTURES.lock().ok()?;
    g.as_ref()?.get(key).map(f)
}

/// Decode frames until the connection that feeds `rx` goes away.
/// `prefix` is "stream" or "camera".
pub fn decode_loop(rx: Receiver<VideoFrame>, prefix: &'static str, emit: Emit) {
    let mut decoders: HashMap<u32, Decoder> = HashMap::new();
    while let Ok(frame) = rx.recv() {
        let dec = match decoders.entry(frame.ssrc) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => match Decoder::new() {
                Ok(d) => e.insert(d),
                Err(_) => continue,
            },
        };
        // Errors are normal until the first keyframe arrives.
        let Ok(Some(yuv)) = dec.decode(&frame.data) else { continue };
        let (w, h) = yuv.dimensions();
        if w == 0 || h == 0 {
            continue;
        }
        let mut rgba = vec![0u8; w * h * 4];
        yuv.write_rgba8(&mut rgba);
        put(&format!("{prefix}:{}", frame.user_id), w, h, rgba);
        emit(VoiceEvent::Picture);
    }
    clear(prefix);
    emit(VoiceEvent::Picture);
}

/// Stream sizes Discord offers, and who may use them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    pub bitrate: u32,
}

static PREMIUM: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Remember the signed-in account's subscription (`premium_type`).
pub fn set_premium(kind: u8) {
    PREMIUM.store(kind, std::sync::atomic::Ordering::Relaxed);
}

pub fn my_quality() -> Quality {
    allowed_quality(PREMIUM.load(std::sync::atomic::Ordering::Relaxed))
}

/// The best stream quality an account is allowed: 720p 30 without Nitro (and
/// with Nitro Basic), 1080p 60 with Nitro or Nitro Classic.
/// `premium_type`: 0 none, 1 Nitro Classic, 2 Nitro, 3 Nitro Basic.
pub fn allowed_quality(premium_type: u8) -> Quality {
    match premium_type {
        1 | 2 => Quality { w: 1920, h: 1080, fps: 60, bitrate: 6_000_000 },
        _ => Quality { w: 1280, h: 720, fps: 30, bitrate: 2_500_000 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_count_up_and_clear_by_kind() {
        put("stream:test-1", 1, 1, vec![0; 4]);
        put("stream:test-1", 1, 1, vec![0; 4]);
        put("camera:test-1", 1, 1, vec![0; 4]);
        assert_eq!(serial("stream:test-1"), Some(2));
        clear("stream:test-");
        assert_eq!(serial("stream:test-1"), None);
        assert_eq!(serial("camera:test-1"), Some(1));
        clear("camera:test-");
    }

    #[test]
    fn quality_follows_the_subscription() {
        assert_eq!(allowed_quality(0).h, 720);
        assert_eq!(allowed_quality(3).fps, 30);
        assert_eq!(allowed_quality(2).h, 1080);
    }
}

/// The voice library's own tests can't be built on their own, so its video
/// reassembly is checked from here.
#[cfg(test)]
mod depacketizer_tests {
    use songbird::driver::video::Depacketizer;

    #[test]
    fn single_nals_and_fragments_make_one_frame() {
        let mut d = Depacketizer::default();
        assert_eq!(d.push(1, 90, false, &[0x67, 1, 2]), None);
        assert_eq!(d.push(2, 90, false, &[0x7C, 0x85, 9, 9]), None);
        let frame = d.push(3, 90, true, &[0x7C, 0x45, 8]).unwrap();
        assert_eq!(frame, [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x65, 9, 9, 8]);
    }

    #[test]
    fn stap_a_is_unpacked() {
        let mut d = Depacketizer::default();
        let frame = d.push(7, 1, true, &[24, 0, 2, 0x67, 1, 0, 1, 0x68]).unwrap();
        assert_eq!(frame, [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68]);
    }

    #[test]
    fn a_lost_packet_drops_only_that_frame() {
        let mut d = Depacketizer::default();
        assert_eq!(d.push(1, 10, false, &[0x7C, 0x85, 1]), None);
        assert_eq!(d.push(3, 10, true, &[0x7C, 0x45, 3]), None);
        assert_eq!(d.push(4, 20, true, &[0x41, 5]), Some(vec![0, 0, 0, 1, 0x41, 5]));
    }
}
