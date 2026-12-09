//! (Ferrocord addition) Sending H264 video over a voice connection, for Go Live
//! screen sharing. Reuses the connection's UDP socket, transport cipher and
//! DAVE session; frames are DAVE-encrypted whole, then split into RTP packets
//! (RFC 6184, single NAL unit or FU-A).
#![allow(missing_docs)]

use super::crypto::Cipher;
use super::tasks::message::WsMessage;
use aes_gcm::AeadInPlace;
use davey::{Codec, DaveSession, MediaType};
use flume::Sender;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// RTP payload types offered for video in Select Protocol.
pub const H264_PT: u8 = 101;
pub const H264_RTX_PT: u8 = 102;
pub const OPUS_PT: u8 = 120;

/// Largest RTP payload we put in one packet.
const MAX_PAYLOAD: usize = 1100;

/// Settings for a connection that sends video (a Go Live stream).
#[derive(Clone)]
pub struct VideoConfig {
    /// DAVE group ID override (streams use `rtc_server_id - 1`).
    pub dave_group_id: Option<u64>,
    /// Filled in with a sender once the connection is up.
    pub slot: Arc<Mutex<Option<VideoSender>>>,
}

impl std::fmt::Debug for VideoConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoConfig").field("dave_group_id", &self.dave_group_id).finish()
    }
}

pub struct VideoSender {
    pub(crate) udp: UdpSocket,
    pub(crate) cipher: Cipher,
    pub(crate) nonce: u32,
    pub(crate) dave_session: Arc<RwLock<Option<DaveSession>>>,
    pub(crate) dave_version: Arc<AtomicU16>,
    pub(crate) ws: Sender<WsMessage>,
    pub audio_ssrc: u32,
    pub video_ssrc: u32,
    pub rtx_ssrc: u32,
    pub(crate) seq: u16,
    pub(crate) packet: Vec<u8>,
}

impl VideoSender {
    /// Send a raw JSON payload over the voice websocket.
    pub fn send_json(&self, json: String) {
        let _ = self.ws.send(WsMessage::Raw(json));
    }

    /// Tell the voice server we're (not) sending video (op 12), and mark the
    /// connection as streaming (op 5, soundshare).
    pub fn announce(&self, active: bool, width: u32, height: u32, fps: u32, max_bitrate: u32) {
        let speaking = format!(r#"{{"op":5,"d":{{"speaking":{},"delay":0,"ssrc":{}}}}}"#, if active { 2 } else { 0 }, self.audio_ssrc);
        let video = if active {
            format!(
                r#"{{"op":12,"d":{{"audio_ssrc":{a},"video_ssrc":{v},"rtx_ssrc":{r},"streams":[{{"type":"video","rid":"100","ssrc":{v},"active":true,"quality":100,"rtx_ssrc":{r},"max_bitrate":{b},"max_framerate":{fps},"max_resolution":{{"type":"fixed","width":{width},"height":{height}}}}}]}}}}"#,
                a = self.audio_ssrc,
                v = self.video_ssrc,
                r = self.rtx_ssrc,
                b = max_bitrate,
            )
        } else {
            format!(r#"{{"op":12,"d":{{"audio_ssrc":{},"video_ssrc":0,"rtx_ssrc":0,"streams":[]}}}}"#, self.audio_ssrc)
        };
        if active {
            self.send_json(speaking);
            self.send_json(video);
        } else {
            self.send_json(video);
            self.send_json(speaking);
        }
    }

    /// Send one encoded H264 access unit (Annex-B, with start codes).
    /// `timestamp` is on the 90 kHz video clock.
    pub fn send_frame(&mut self, annexb: &[u8], timestamp: u32) -> std::io::Result<()> {
        let frame = self.dave_encrypt(annexb);
        let nals: Vec<&[u8]> = split_annexb(&frame).collect();
        let count = nals.len();
        for (i, nal) in nals.into_iter().enumerate() {
            let last_nal = i + 1 == count;
            if nal.is_empty() {
                continue;
            }
            if nal.len() <= MAX_PAYLOAD {
                self.send_packet(&[], nal, last_nal, timestamp)?;
            } else {
                // FU-A
                let indicator = (nal[0] & 0xE0) | 28;
                let kind = nal[0] & 0x1F;
                let body = &nal[1..];
                let chunks: Vec<&[u8]> = body.chunks(MAX_PAYLOAD - 2).collect();
                let n = chunks.len();
                for (j, chunk) in chunks.into_iter().enumerate() {
                    let mut header = kind;
                    if j == 0 {
                        header |= 0x80;
                    }
                    if j + 1 == n {
                        header |= 0x40;
                    }
                    self.send_packet(&[indicator, header], chunk, last_nal && j + 1 == n, timestamp)?;
                }
            }
        }
        Ok(())
    }

    fn dave_encrypt(&self, frame: &[u8]) -> Vec<u8> {
        if self.dave_version.load(Ordering::Relaxed) != 0 {
            if let Ok(mut guard) = self.dave_session.write() {
                if let Some(session) = guard.as_mut() {
                    if session.is_ready() {
                        if let Ok(enc) = session.encrypt(MediaType::VIDEO, Codec::H264, frame) {
                            return enc.into_owned();
                        }
                    }
                }
            }
        }
        frame.to_vec()
    }

    fn send_packet(&mut self, prefix: &[u8], payload: &[u8], marker: bool, timestamp: u32) -> std::io::Result<()> {
        let p = &mut self.packet;
        p.clear();
        // RTP header with the extension bit set.
        p.push(0x90);
        p.push(if marker { 0x80 } else { 0 } | H264_PT);
        p.extend_from_slice(&self.seq.to_be_bytes());
        p.extend_from_slice(&timestamp.to_be_bytes());
        p.extend_from_slice(&self.video_ssrc.to_be_bytes());
        // One-byte header extension: playout-delay (id 5) = 0, 0.
        p.extend_from_slice(&[0xBE, 0xDE, 0x00, 0x01]);
        let header_len = p.len();
        p.extend_from_slice(&[0x52, 0x00, 0x00, 0x00]);
        p.extend_from_slice(prefix);
        p.extend_from_slice(payload);
        self.seq = self.seq.wrapping_add(1);

        // Transport encryption ("rtpsize" AEAD modes): the fixed header and the
        // extension preamble are authenticated; extension body + payload are
        // encrypted; then tag, then the 4-byte nonce counter.
        let nonce = self.nonce;
        self.nonce = self.nonce.wrapping_add(1);
        let (aad, body) = p.split_at_mut(header_len);
        let tag = match &self.cipher {
            Cipher::Aes256Gcm(c) => {
                let mut n = aes_gcm::Nonce::default();
                n[..4].copy_from_slice(&nonce.to_be_bytes());
                c.encrypt_in_place_detached(&n, aad, body).map(|t| t.to_vec())
            },
            Cipher::XChaCha20Poly1305(c) => {
                let mut n = chacha20poly1305::XNonce::default();
                n[..4].copy_from_slice(&nonce.to_be_bytes());
                c.encrypt_in_place_detached(&n, aad, body).map(|t| t.to_vec())
            },
        }
        .map_err(|_| std::io::Error::other("encrypt failed"))?;
        p.extend_from_slice(&tag);
        p.extend_from_slice(&nonce.to_be_bytes());
        match self.udp.send(p) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// Split an Annex-B byte stream into NAL units (without start codes).
pub fn split_annexb(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else if i + 4 <= data.len() && data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 0 && data[i + 3] == 1 {
            starts.push((i, i + 4));
            i += 4;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::with_capacity(starts.len());
    for (k, &(_, body)) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map(|s| s.0).unwrap_or(data.len());
        out.push(&data[body..end]);
    }
    if starts.is_empty() && !data.is_empty() {
        out.push(data);
    }
    out.into_iter()
}
