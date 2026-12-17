//! Voice chat: joins a voice channel through songbird (which speaks Discord's
//! voice protocol, including DAVE end-to-end encryption), captures the mic with
//! cpal and plays everyone else through the speakers.
//!
//! Runs on the backend's tokio runtime. Audio devices live on their own thread
//! because cpal streams can't move between threads.

use crate::settings::VoiceSettings;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use songbird::driver::{Channels, DecodeConfig, DecodeMode, SampleRate};
use songbird::events::{CoreEvent, Event as SbEvent, EventContext, EventHandler};
use songbird::id::{ChannelId, GuildId, UserId};
use songbird::input::{Input, RawAdapter};
use songbird::tracks::TrackHandle;
use songbird::{Config, ConnectionInfo, Driver};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

/// Discord voice runs at 48 kHz stereo.
const RATE: u32 = 48_000;
/// Longest the mic / speaker queues may grow before old audio is dropped.
const MAX_QUEUE_MS: usize = 200;
/// How long the voice gate stays open after the last loud frame.
const GATE_HOLD: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, PartialEq)]
pub enum VoiceStatus {
    Connecting,
    Connected,
    Failed(String),
    Disconnected,
}

#[derive(Debug)]
pub enum VoiceEvent {
    Status(VoiceStatus),
    Speaking { user_id: String, speaking: bool },
    /// Something about audio devices worth telling the user.
    Notice(String),
    /// Our Go Live stream started (true) or ended (false).
    Streaming(bool),
    /// Our camera went on or off.
    Camera(bool),
    /// A new video frame is ready to show (see `crate::video`).
    Picture,
    /// The stream we were watching is over.
    WatchEnded,
}

pub enum VoiceCmd {
    Join { guild_id: Option<String>, channel_id: String, user_id: String },
    Leave,
    Mute(bool),
    Deaf(bool),
    Prefs(VoiceSettings),
    /// Our own VOICE_STATE_UPDATE (this session). `channel_id: None` = we left / were kicked.
    StateUpdate { session_id: String, channel_id: Option<String> },
    ServerUpdate { token: String, endpoint: Option<String> },
    /// STREAM_CREATE for our own Go Live stream.
    StreamCreate { rtc_server_id: String, rtc_channel_id: Option<String> },
    /// STREAM_SERVER_UPDATE for our own stream.
    StreamServer { token: String, endpoint: Option<String> },
    /// Stop sending our stream (we stopped it, or Discord deleted it).
    StreamEnd,
    /// STREAM_CREATE for a stream we asked to watch.
    WatchCreate { rtc_server_id: String, rtc_channel_id: Option<String> },
    WatchServer { token: String, endpoint: Option<String> },
    WatchEnd,
    /// Turn our camera on or off.
    Camera(bool),
    /// Play a soundboard sound (an MP3 or Ogg file) at this volume.
    PlaySound { bytes: Vec<u8>, volume: f32 },
}

/// Our outgoing Go Live stream: a second voice connection that carries video.
#[derive(Default)]
struct Stream {
    rtc_server_id: Option<String>,
    rtc_channel_id: Option<String>,
    token: Option<String>,
    endpoint: Option<String>,
    driver: Option<Driver>,
    capture: Option<crate::screen::StreamHandle>,
}

impl Stream {
    fn end(&mut self) {
        // Stop capture first so it can tell the server video is off.
        if let Some(c) = self.capture.take() {
            c.stop();
        }
        if let Some(mut d) = self.driver.take() {
            d.leave();
        }
        *self = Stream::default();
    }
}

pub type Emit = Arc<dyn Fn(VoiceEvent) + Send + Sync>;

/// Device names for the settings page.
pub fn devices() -> (Vec<String>, Vec<String>) {
    let host = cpal::default_host();
    let names = |it: Option<Vec<cpal::Device>>| -> Vec<String> {
        it.unwrap_or_default().iter().filter_map(|d| d.description().ok().map(|d| d.name().to_owned())).collect()
    };
    let ins = names(host.input_devices().ok().map(|i| i.collect()));
    let outs = names(host.output_devices().ok().map(|i| i.collect()));
    (ins, outs)
}

// ---------------------------------------------------------------------------
// Shared audio state
// ---------------------------------------------------------------------------

struct Shared {
    /// Speaker frames at the output device's rate (stereo).
    out: Mutex<VecDeque<[f32; 2]>>,
    /// Sound of a stream being watched, mixed in on top.
    out_stream: Mutex<VecDeque<[f32; 2]>>,
    /// Soundboard sounds, mixed in as well.
    out_fx: Mutex<VecDeque<[f32; 2]>>,
    out_rate: AtomicU32,
    /// Mic samples, 48 kHz interleaved stereo.
    mic: Mutex<VecDeque<f32>>,
    mic_cv: Condvar,
    /// Latest mic loudness in dBFS (f32 bits).
    mic_db: AtomicU32,
    muted: AtomicBool,
    deaf: AtomicBool,
    prefs: Mutex<VoiceSettings>,
    ssrc_users: Mutex<HashMap<u32, String>>,
    stop_audio: AtomicBool,
}

impl Shared {
    fn new(prefs: VoiceSettings) -> Self {
        Shared {
            out: Mutex::new(VecDeque::new()),
            out_stream: Mutex::new(VecDeque::new()),
            out_fx: Mutex::new(VecDeque::new()),
            out_rate: AtomicU32::new(RATE),
            mic: Mutex::new(VecDeque::new()),
            mic_cv: Condvar::new(),
            mic_db: AtomicU32::new((-100f32).to_bits()),
            muted: AtomicBool::new(prefs.self_mute),
            deaf: AtomicBool::new(prefs.self_deaf),
            prefs: Mutex::new(prefs),
            ssrc_users: Mutex::new(HashMap::new()),
            stop_audio: AtomicBool::new(false),
        }
    }

    fn mic_db(&self) -> f32 {
        f32::from_bits(self.mic_db.load(Ordering::Relaxed))
    }
}

/// Linear-interpolating stereo resampler that keeps its phase between chunks.
struct Resampler {
    step: f64,
    pos: f64,
    last: [f32; 2],
}

impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        Resampler { step: from as f64 / to as f64, pos: 0.0, last: [0.0; 2] }
    }

    fn run(&mut self, input: &[[f32; 2]], out: &mut impl FnMut([f32; 2])) {
        if input.is_empty() {
            return;
        }
        if (self.step - 1.0).abs() < 1e-9 {
            input.iter().for_each(|f| out(*f));
            self.last = *input.last().unwrap();
            return;
        }
        // Position 0 is the last frame of the previous chunk.
        let at = |i: usize| if i == 0 { self.last } else { input[i - 1] };
        let len = input.len() + 1;
        while self.pos + 1.0 < len as f64 {
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            let (a, b) = (at(i), at(i + 1));
            out([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            self.pos += self.step;
        }
        self.pos -= (len - 1) as f64;
        self.last = *input.last().unwrap();
    }
}

fn db_of(frames: impl Iterator<Item = f32>) -> f32 {
    let (mut sum, mut n) = (0f64, 0usize);
    for s in frames {
        sum += (s as f64) * (s as f64);
        n += 1;
    }
    if n == 0 || sum <= 0.0 {
        return -100.0;
    }
    (10.0 * (sum / n as f64).log10()) as f32
}

// ---------------------------------------------------------------------------
// Audio devices
// ---------------------------------------------------------------------------

fn pick(devs: Option<Vec<cpal::Device>>, want: &str, default: Option<cpal::Device>) -> Option<cpal::Device> {
    if !want.is_empty() {
        if let Some(d) = devs
            .unwrap_or_default()
            .into_iter()
            .find(|d| d.description().map(|x| x.name() == want).unwrap_or(false))
        {
            return Some(d);
        }
    }
    default
}

/// Background-noise removal for the mic (RNNoise), one 10 ms block at a time.
pub struct Denoiser {
    state: Box<nnnoiseless::DenoiseState<'static>>,
    pending: Vec<f32>,
    block: Vec<f32>,
}

impl Denoiser {
    pub fn new() -> Self {
        Denoiser { state: nnnoiseless::DenoiseState::new(), pending: Vec::with_capacity(nnnoiseless::DenoiseState::FRAME_SIZE), block: vec![0.0; nnnoiseless::DenoiseState::FRAME_SIZE] }
    }

    /// Take one 48 kHz sample (-1..1); `out` gets cleaned samples whenever a block is full.
    pub fn push(&mut self, sample: f32, out: &mut impl FnMut(f32)) {
        // The library works in 16-bit sample units.
        self.pending.push(sample * 32768.0);
        if self.pending.len() == nnnoiseless::DenoiseState::FRAME_SIZE {
            self.state.process_frame(&mut self.block, &self.pending);
            self.pending.clear();
            for s in &self.block {
                out((s / 32768.0).clamp(-1.0, 1.0));
            }
        }
    }
}

fn input_stream<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, sh: Arc<Shared>) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let ch = cfg.channels.max(1) as usize;
    let mut rs = Resampler::new(cfg.sample_rate, RATE);
    let mut frames: Vec<[f32; 2]> = Vec::new();
    let mut denoise: Option<Denoiser> = None;
    dev.build_input_stream::<T, _, _>(
        cfg,
        move |data: &[T], _| {
            let (gain, clean) = sh.prefs.lock().map(|p| (p.input_volume, p.noise_suppression)).unwrap_or((1.0, false));
            if !clean {
                denoise = None;
            } else if denoise.is_none() {
                denoise = Some(Denoiser::new());
            }
            frames.clear();
            for f in data.chunks(ch) {
                let l = f32::from_sample(f[0]) * gain;
                let r = if ch > 1 { f32::from_sample(f[1]) * gain } else { l };
                frames.push([l, r]);
            }
            let db = db_of(frames.iter().map(|f| (f[0] + f[1]) * 0.5));
            sh.mic_db.store(db.to_bits(), Ordering::Relaxed);
            let Ok(mut q) = sh.mic.lock() else { return };
            rs.run(&frames, &mut |f| match &mut denoise {
                Some(d) => d.push((f[0] + f[1]) * 0.5, &mut |s| {
                    q.push_back(s);
                    q.push_back(s);
                }),
                None => {
                    q.push_back(f[0].clamp(-1.0, 1.0));
                    q.push_back(f[1].clamp(-1.0, 1.0));
                }
            });
            let cap = RATE as usize * 2 * MAX_QUEUE_MS / 1000;
            while q.len() > cap {
                q.pop_front();
            }
            drop(q);
            sh.mic_cv.notify_all();
        },
        |e| eprintln!("mic error: {e}"),
        None,
    )
    .map_err(|e| e.to_string())
}

fn output_stream<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, sh: Arc<Shared>) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let ch = cfg.channels.max(1) as usize;
    sh.out_rate.store(cfg.sample_rate, Ordering::Relaxed);
    dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            let mut q = sh.out.lock().ok();
            let mut q2 = sh.out_stream.lock().ok();
            let mut q3 = sh.out_fx.lock().ok();
            for f in data.chunks_mut(ch) {
                let voices = mix_frames(q.as_mut().and_then(|q| q.pop_front()), q2.as_mut().and_then(|q| q.pop_front()));
                let [l, r] = mix_frames(Some(voices), q3.as_mut().and_then(|q| q.pop_front()));
                if ch == 1 {
                    f[0] = T::from_sample((l + r) * 0.5);
                } else {
                    f[0] = T::from_sample(l);
                    f[1] = T::from_sample(r);
                    for s in &mut f[2..] {
                        *s = T::from_sample(0.0f32);
                    }
                }
            }
        },
        |e| eprintln!("speaker error: {e}"),
        None,
    )
    .map_err(|e| e.to_string())
}

macro_rules! by_format {
    ($f:ident, $fmt:expr, $dev:expr, $cfg:expr, $sh:expr) => {
        match $fmt {
            cpal::SampleFormat::F32 => $f::<f32>($dev, $cfg, $sh),
            cpal::SampleFormat::I16 => $f::<i16>($dev, $cfg, $sh),
            cpal::SampleFormat::U16 => $f::<u16>($dev, $cfg, $sh),
            cpal::SampleFormat::I32 => $f::<i32>($dev, $cfg, $sh),
            cpal::SampleFormat::F64 => $f::<f64>($dev, $cfg, $sh),
            other => Err(format!("unsupported sample format {other:?}")),
        }
    };
}

/// Opens the mic and speakers on a dedicated thread until `stop_audio` is set.
fn start_audio(sh: Arc<Shared>, emit: Emit) -> std::thread::JoinHandle<()> {
    sh.stop_audio.store(false, Ordering::Relaxed);
    std::thread::Builder::new()
        .name("voice-audio".into())
        .spawn(move || {
            let host = cpal::default_host();
            let prefs = sh.prefs.lock().map(|p| p.clone()).unwrap_or_default();
            let mut streams = Vec::new();

            let mic = pick(host.input_devices().ok().map(|i| i.collect()), &prefs.input_device, host.default_input_device());
            match mic {
                Some(dev) => match dev.default_input_config() {
                    Ok(c) => match by_format!(input_stream, c.sample_format(), &dev, c.config(), sh.clone()) {
                        Ok(s) => streams.push(s),
                        Err(e) => emit(VoiceEvent::Notice(format!("Couldn't open your microphone: {e}"))),
                    },
                    Err(e) => emit(VoiceEvent::Notice(format!("Couldn't open your microphone: {e}"))),
                },
                None => emit(VoiceEvent::Notice("No microphone found — others won't hear you.".into())),
            }

            let spk = pick(host.output_devices().ok().map(|i| i.collect()), &prefs.output_device, host.default_output_device());
            match spk {
                Some(dev) => match dev.default_output_config() {
                    Ok(c) => match by_format!(output_stream, c.sample_format(), &dev, c.config(), sh.clone()) {
                        Ok(s) => streams.push(s),
                        Err(e) => emit(VoiceEvent::Notice(format!("Couldn't open your speakers: {e}"))),
                    },
                    Err(e) => emit(VoiceEvent::Notice(format!("Couldn't open your speakers: {e}"))),
                },
                None => emit(VoiceEvent::Notice("No speakers found.".into())),
            }

            for s in &streams {
                let _ = s.play();
            }
            while !sh.stop_audio.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(streams);
        })
        .expect("failed to spawn audio thread")
}

// ---------------------------------------------------------------------------
// Mic → songbird
// ---------------------------------------------------------------------------

/// Raw f32 PCM stream that songbird pulls from. Never ends: when the mic has
/// nothing queued it hands back a short run of silence.
struct MicSource(Arc<Shared>);

impl Read for MicSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let Ok(mut q) = self.0.mic.lock() else { return Ok(0) };
        if q.is_empty() {
            q = match self.0.mic_cv.wait_timeout(q, Duration::from_millis(20)) {
                Ok((g, _)) => g,
                Err(_) => return Ok(0),
            };
        }
        if q.is_empty() {
            // 2.5 ms of silence (or less if the buffer is tiny).
            let n = buf.len().min(960);
            buf[..n].fill(0);
            return Ok(n);
        }
        let n = (buf.len() / 4).min(q.len());
        for i in 0..n {
            let s = q.pop_front().unwrap_or(0.0);
            buf[i * 4..i * 4 + 4].copy_from_slice(&s.to_le_bytes());
        }
        if n == 0 {
            let n = buf.len();
            buf.fill(0);
            return Ok(n);
        }
        Ok(n * 4)
    }
}

impl Seek for MicSource {
    fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

impl songbird::input::core::io::MediaSource for MicSource {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

// ---------------------------------------------------------------------------
// songbird events → speakers & speaking indicators
// ---------------------------------------------------------------------------

struct RxState {
    resampler: Resampler,
    resampler_rate: u32,
    last_loud: HashMap<String, Instant>,
    speaking: HashSet<String>,
    mix: Vec<[f32; 2]>,
}

/// Decode a short sound file (MP3, Ogg Vorbis or WAV) to stereo frames and their sample rate.
pub fn decode_sound(bytes: &[u8]) -> Option<(u32, Vec<[f32; 2]>)> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::io::MediaSourceStream;
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes.to_vec())), Default::default());
    let probed = symphonia::default::get_probe().format(&Default::default(), source, &Default::default(), &Default::default()).ok()?;
    let mut format = probed.format;
    let track = format.default_track()?.clone();
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &Default::default()).ok()?;
    let (mut rate, mut out) = (0u32, Vec::new());
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track.id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else { continue };
        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        rate = spec.rate;
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        out.extend(buf.samples().chunks_exact(channels).map(|f| [f[0], if channels > 1 { f[1] } else { f[0] }]));
        // A soundboard sound is a few seconds; stop a file that isn't.
        if out.len() > rate as usize * 30 {
            break;
        }
    }
    (rate > 0 && !out.is_empty()).then_some((rate, out))
}

/// Two sources of sound on one speaker: add them, and keep the sum in range.
fn mix_frames(a: Option<[f32; 2]>, b: Option<[f32; 2]>) -> [f32; 2] {
    let (a, b) = (a.unwrap_or([0.0; 2]), b.unwrap_or([0.0; 2]));
    [(a[0] + b[0]).clamp(-1.0, 1.0), (a[1] + b[1]).clamp(-1.0, 1.0)]
}

/// Is this key held right now, anywhere on the computer?
#[cfg(windows)]
fn key_down(vk: u32) -> bool {
    // SAFETY: GetAsyncKeyState takes any key code and only reads keyboard state.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn key_down(_vk: u32) -> bool {
    false
}

#[derive(Clone)]
struct Receiver {
    /// Plays a watched stream's sound instead of the call's voices.
    stream: bool,
    sh: Arc<Shared>,
    emit: Emit,
    st: Arc<Mutex<RxState>>,
    /// Bumped on every new connection so stale handlers stay quiet.
    epoch: Arc<AtomicU32>,
    my_gen: u32,
}

#[async_trait::async_trait]
impl EventHandler for Receiver {
    async fn act(&self, ctx: &EventContext<'_>) -> Option<SbEvent> {
        if self.epoch.load(Ordering::Relaxed) != self.my_gen {
            return None;
        }
        if self.stream {
            if let EventContext::VoiceTick(t) = ctx {
                self.tick(t);
            }
            return None;
        }
        match ctx {
            EventContext::SpeakingStateUpdate(s) => {
                if let (Some(u), Ok(mut m)) = (s.user_id, self.sh.ssrc_users.lock()) {
                    m.insert(s.ssrc, u.0.to_string());
                }
            }
            EventContext::VoiceTick(t) => self.tick(t),
            EventContext::DriverConnect(_) | EventContext::DriverReconnect(_) => {
                (self.emit)(VoiceEvent::Status(VoiceStatus::Connected));
            }
            EventContext::DriverDisconnect(d) => {
                if let Some(r) = &d.reason {
                    (self.emit)(VoiceEvent::Status(VoiceStatus::Failed(format!("Voice connection lost ({r:?})."))));
                }
            }
            _ => {}
        }
        None
    }
}

impl Receiver {
    fn tick(&self, t: &songbird::events::context_data::VoiceTick) {
        let deaf = self.sh.deaf.load(Ordering::Relaxed);
        let prefs = self.sh.prefs.lock().map(|p| (p.output_volume, p.user_volumes.clone())).unwrap_or_default();
        let users = self.sh.ssrc_users.lock().map(|m| m.clone()).unwrap_or_default();
        let Ok(mut st) = self.st.lock() else { return };
        let st = &mut *st;
        let now = Instant::now();
        st.mix.clear();
        st.mix.resize(960, [0.0; 2]);
        for (ssrc, data) in &t.speaking {
            let Some(pcm) = &data.decoded_voice else { continue };
            let user = if self.stream { None } else { users.get(ssrc) };
            let vol = prefs.0 * user.and_then(|u| prefs.1.get(u)).copied().unwrap_or(1.0);
            let db = db_of(pcm.iter().map(|s| *s as f32 / 32768.0));
            if db > -55.0 {
                if let Some(u) = user {
                    st.last_loud.insert(u.clone(), now);
                }
            }
            if deaf {
                continue;
            }
            for (i, f) in pcm.chunks_exact(2).enumerate().take(st.mix.len()) {
                st.mix[i][0] += f[0] as f32 / 32768.0 * vol;
                st.mix[i][1] += f[1] as f32 / 32768.0 * vol;
            }
        }

        // Speaking indicators.
        let now_speaking: HashSet<String> = st
            .last_loud
            .iter()
            .filter(|(_, t)| now.duration_since(**t) < Duration::from_millis(250))
            .map(|(u, _)| u.clone())
            .collect();
        for u in now_speaking.difference(&st.speaking) {
            (self.emit)(VoiceEvent::Speaking { user_id: u.clone(), speaking: true });
        }
        for u in st.speaking.difference(&now_speaking) {
            (self.emit)(VoiceEvent::Speaking { user_id: u.clone(), speaking: false });
        }
        st.speaking = now_speaking;

        if deaf {
            return;
        }
        let rate = self.sh.out_rate.load(Ordering::Relaxed);
        if rate != st.resampler_rate {
            st.resampler = Resampler::new(RATE, rate);
            st.resampler_rate = rate;
        }
        let Ok(mut q) = (if self.stream { &self.sh.out_stream } else { &self.sh.out }).lock() else { return };
        let mix = std::mem::take(&mut st.mix);
        st.resampler.run(&mix, &mut |f| q.push_back([f[0].clamp(-1.0, 1.0), f[1].clamp(-1.0, 1.0)]));
        st.mix = mix;
        let cap = rate as usize * MAX_QUEUE_MS / 1000;
        while q.len() > cap {
            q.pop_front();
        }
    }
}

// ---------------------------------------------------------------------------
// The voice task
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Target {
    guild_id: Option<String>,
    channel_id: String,
    user_id: String,
    session_id: Option<String>,
    token: Option<String>,
    endpoint: Option<String>,
    /// (session, token, endpoint) last connected with.
    connected_with: Option<(String, String, String)>,
}

struct Call {
    cam_slot: Arc<Mutex<Option<songbird::driver::video::VideoSender>>>,
    camera: Option<crate::screen::StreamHandle>,
    driver: Driver,
    mic_track: Option<TrackHandle>,
    audio: Option<std::thread::JoinHandle<()>>,
}

fn nz(id: &str) -> Option<NonZeroU64> {
    id.parse::<u64>().ok().and_then(NonZeroU64::new)
}

pub async fn run(mut rx: UnboundedReceiver<VoiceCmd>, prefs: VoiceSettings, emit: Emit) {
    let sh = Arc::new(Shared::new(prefs));
    let epoch = Arc::new(AtomicU32::new(0));
    let mut target: Option<Target> = None;
    let mut call: Option<Call> = None;
    let mut stream = Stream::default();
    let mut watch = Stream::default();
    let mut gate_open = false;
    let mut last_loud = Instant::now() - GATE_HOLD;
    let mut me_speaking = false;
    let mut ticker = tokio::time::interval(Duration::from_millis(20));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let hang_up = |call: &mut Option<Call>, sh: &Arc<Shared>, epoch: &Arc<AtomicU32>| {
        epoch.fetch_add(1, Ordering::Relaxed);
        if let Some(mut c) = call.take() {
            if let Some(cam) = c.camera.take() {
                cam.stop();
            }
            c.driver.leave();
            sh.stop_audio.store(true, Ordering::Relaxed);
            if let Some(a) = c.audio.take() {
                let _ = a.join();
            }
        }
        if let Ok(mut q) = sh.out.lock() {
            q.clear();
        }
        if let Ok(mut q) = sh.mic.lock() {
            q.clear();
        }
        if let Ok(mut m) = sh.ssrc_users.lock() {
            m.clear();
        }
    };

    loop {
        let cmd = tokio::select! {
            c = rx.recv() => match c { Some(c) => Some(c), None => break },
            _ = ticker.tick() => None,
        };

        if let Some(cmd) = cmd {
            match cmd {
                VoiceCmd::Join { guild_id, channel_id, user_id } => {
                    hang_up(&mut call, &sh, &epoch);
                    target = Some(Target { guild_id, channel_id, user_id, ..Default::default() });
                    emit(VoiceEvent::Status(VoiceStatus::Connecting));
                }
                VoiceCmd::StreamCreate { rtc_server_id, rtc_channel_id } => {
                    stream.rtc_server_id = Some(rtc_server_id);
                    stream.rtc_channel_id = rtc_channel_id;
                }
                VoiceCmd::StreamServer { token, endpoint } => {
                    stream.token = Some(token);
                    stream.endpoint = endpoint;
                }
                VoiceCmd::StreamEnd => {
                    let was = stream.driver.is_some();
                    stream.end();
                    if was {
                        emit(VoiceEvent::Streaming(false));
                    }
                }
                VoiceCmd::WatchCreate { rtc_server_id, rtc_channel_id } => {
                    watch.end();
                    watch.rtc_server_id = Some(rtc_server_id);
                    watch.rtc_channel_id = rtc_channel_id;
                }
                VoiceCmd::WatchServer { token, endpoint } => {
                    watch.token = Some(token);
                    watch.endpoint = endpoint;
                }
                VoiceCmd::WatchEnd => {
                    watch.end();
                    emit(VoiceEvent::WatchEnded);
                }
                VoiceCmd::Camera(on) => {
                    if let Some(c) = &mut call {
                        if let Some(cam) = c.camera.take() {
                            cam.stop();
                        }
                        let allowed = sh.prefs.lock().map(|p| p.video).unwrap_or(true);
                        if on && !allowed {
                            emit(VoiceEvent::Notice("Video is turned off in Voice & Video settings.".into()));
                            emit(VoiceEvent::Camera(false));
                        } else if on {
                            let name = sh.prefs.lock().map(|p| p.camera.clone()).unwrap_or_default();
                            c.camera = Some(crate::screen::start_with(
                                c.cam_slot.clone(),
                                emit.clone(),
                                crate::camera::source(name),
                                crate::camera::QUALITY,
                                false,
                            ));
                            emit(VoiceEvent::Camera(true));
                        } else {
                            emit(VoiceEvent::Camera(false));
                        }
                    }
                }
                VoiceCmd::Leave => {
                    watch.end();
                    if stream.driver.is_some() {
                        stream.end();
                        emit(VoiceEvent::Streaming(false));
                    }
                    hang_up(&mut call, &sh, &epoch);
                    if target.take().is_some() {
                        emit(VoiceEvent::Status(VoiceStatus::Disconnected));
                    }
                }
                VoiceCmd::PlaySound { bytes, volume } => {
                    // Only while in a call and not deafened.
                    if call.is_some() && !sh.deaf.load(Ordering::Relaxed) {
                        if let Some((rate, frames)) = decode_sound(&bytes) {
                            let vol = volume * sh.prefs.lock().map(|p| p.output_volume).unwrap_or(1.0);
                            let out_rate = sh.out_rate.load(Ordering::Relaxed);
                            if let Ok(mut q) = sh.out_fx.lock() {
                                Resampler::new(rate, out_rate).run(&frames, &mut |f| q.push_back([f[0] * vol, f[1] * vol]));
                                // Never queue more than 15 seconds of sounds.
                                let cap = out_rate as usize * 15;
                                while q.len() > cap {
                                    q.pop_front();
                                }
                            }
                        }
                    }
                }
                VoiceCmd::Mute(m) => {
                    sh.muted.store(m, Ordering::Relaxed);
                    if let Some(c) = &mut call {
                        c.driver.mute(m || sh.deaf.load(Ordering::Relaxed));
                    }
                }
                VoiceCmd::Deaf(d) => {
                    sh.deaf.store(d, Ordering::Relaxed);
                    if d {
                        if let Ok(mut q) = sh.out.lock() {
                            q.clear();
                        }
                    }
                    if let Some(c) = &mut call {
                        c.driver.mute(d || sh.muted.load(Ordering::Relaxed));
                    }
                }
                VoiceCmd::Prefs(p) => {
                    let devices_changed = sh
                        .prefs
                        .lock()
                        .map(|o| o.input_device != p.input_device || o.output_device != p.output_device)
                        .unwrap_or(false);
                    if let Ok(mut o) = sh.prefs.lock() {
                        *o = p;
                    }
                    if devices_changed {
                        if let Some(c) = &mut call {
                            sh.stop_audio.store(true, Ordering::Relaxed);
                            if let Some(a) = c.audio.take() {
                                let _ = a.join();
                            }
                            c.audio = Some(start_audio(sh.clone(), emit.clone()));
                        }
                    }
                }
                VoiceCmd::StateUpdate { session_id, channel_id } => {
                    match channel_id {
                        None => {
                            watch.end();
                            if stream.driver.is_some() {
                                stream.end();
                                emit(VoiceEvent::Streaming(false));
                            }
                            hang_up(&mut call, &sh, &epoch);
                            if target.take().is_some() {
                                emit(VoiceEvent::Status(VoiceStatus::Disconnected));
                            }
                        }
                        Some(ch) => {
                            if let Some(t) = &mut target {
                                t.session_id = Some(session_id);
                                t.channel_id = ch;
                            }
                        }
                    }
                }
                VoiceCmd::ServerUpdate { token, endpoint } => {
                    if let Some(t) = &mut target {
                        t.token = Some(token);
                        t.endpoint = endpoint;
                        if t.endpoint.is_none() {
                            emit(VoiceEvent::Status(VoiceStatus::Connecting));
                        }
                    }
                }
            }

            // Start the Go Live connection once Discord has told us where to send it.
            if stream.driver.is_none() {
                if let (Some(t), Some(server), Some(tok), Some(ep)) =
                    (&target, &stream.rtc_server_id, &stream.token, &stream.endpoint)
                {
                    let ids = (
                        nz(server),
                        nz(stream.rtc_channel_id.as_deref().unwrap_or(&t.channel_id)),
                        nz(&t.user_id),
                        t.session_id.clone(),
                    );
                    if let (Some(srv), Some(ch), Some(u), Some(session)) = ids {
                        let info = ConnectionInfo {
                            channel_id: ChannelId(ch),
                            endpoint: ep.clone(),
                            guild_id: GuildId(srv),
                            session_id: session,
                            token: tok.clone(),
                            user_id: UserId(u),
                        };
                        let slot = Arc::new(Mutex::new(None));
                        let video = songbird::driver::video::VideoConfig {
                            // Streams use the RTC server id minus one as the DAVE group.
                            dave_group_id: Some(srv.get() - 1),
                            slot: slot.clone(),
                            frames: None,
                            kind: "screen",
                        };
                        let mut driver = Driver::new(Config::default().video(video));
                        let fut = driver.connect(info);
                        let emit2 = emit.clone();
                        tokio::spawn(async move {
                            match fut.await {
                                Ok(()) => emit2(VoiceEvent::Streaming(true)),
                                Err(e) => {
                                    emit2(VoiceEvent::Notice(format!("Couldn't start your stream: {e}")));
                                    emit2(VoiceEvent::Streaming(false));
                                }
                            }
                        });
                        stream.capture = Some(crate::screen::start(slot, emit.clone()));
                        stream.driver = Some(driver);
                    }
                }
            }

            // The same kind of connection for a stream we want to watch, receiving only.
            if watch.driver.is_none() {
                if let (Some(t), Some(server), Some(tok), Some(ep)) =
                    (&target, &watch.rtc_server_id, &watch.token, &watch.endpoint)
                {
                    let ids = (
                        nz(server),
                        nz(watch.rtc_channel_id.as_deref().unwrap_or(&t.channel_id)),
                        nz(&t.user_id),
                        t.session_id.clone(),
                    );
                    if let (Some(srv), Some(ch), Some(u), Some(session)) = ids {
                        let info = ConnectionInfo {
                            channel_id: ChannelId(ch),
                            endpoint: ep.clone(),
                            guild_id: GuildId(srv),
                            session_id: session,
                            token: tok.clone(),
                            user_id: UserId(u),
                        };
                        let slot: Arc<Mutex<Option<songbird::driver::video::VideoSender>>> = Arc::new(Mutex::new(None));
                        let (ftx, frx) = std::sync::mpsc::channel();
                        let video = songbird::driver::video::VideoConfig {
                            dave_group_id: Some(srv.get() - 1),
                            slot: slot.clone(),
                            frames: Some(ftx),
                            kind: "screen",
                        };
                        let config = Config::default().decode_mode(DecodeMode::Decode(DecodeConfig::new(Channels::Stereo, SampleRate::Hz48000))).video(video);
                        let mut driver = Driver::new(config);
                        let sound = Receiver {
                            stream: true,
                            sh: sh.clone(),
                            emit: emit.clone(),
                            st: Arc::new(Mutex::new(RxState { resampler: Resampler::new(RATE, RATE), resampler_rate: RATE, last_loud: HashMap::new(), speaking: HashSet::new(), mix: Vec::new() })),
                            epoch: Arc::new(AtomicU32::new(0)),
                            my_gen: 0,
                        };
                        driver.add_global_event(SbEvent::Core(CoreEvent::VoiceTick), sound);
                        let fut = driver.connect(info);
                        let emit2 = emit.clone();
                        tokio::spawn(async move {
                            match fut.await {
                                Ok(()) => {
                                    // Say we send no video ourselves and want everything on offer.
                                    if let Some(tx) = slot.lock().ok().and_then(|mut s| s.take()) {
                                        tx.announce(false, 0, 0, 0, 0);
                                        tx.send_json(r#"{"op":15,"d":{"any":100}}"#.to_owned());
                                    }
                                }
                                Err(e) => {
                                    emit2(VoiceEvent::Notice(format!("Couldn't open the stream: {e}")));
                                    emit2(VoiceEvent::WatchEnded);
                                }
                            }
                        });
                        let emit3 = emit.clone();
                        let _ = std::thread::Builder::new()
                            .name("ferrocord-watch".into())
                            .spawn(move || crate::video::decode_loop(frx, "stream", emit3));
                        watch.driver = Some(driver);
                    }
                }
            }

            // Connect once we have everything (or the server moved us).
            if let Some(t) = &mut target {
                if let (Some(s), Some(tok), Some(ep)) = (&t.session_id, &t.token, &t.endpoint) {
                    let key = (s.clone(), tok.clone(), ep.clone());
                    if t.connected_with.as_ref() != Some(&key) {
                        t.connected_with = Some(key);
                        let ids = (
                            nz(&t.channel_id),
                            nz(t.guild_id.as_deref().unwrap_or(&t.channel_id)),
                            nz(&t.user_id),
                        );
                        if let (Some(ch), Some(g), Some(u)) = ids {
                            let info = ConnectionInfo {
                                channel_id: ChannelId(ch),
                                endpoint: ep.clone(),
                                guild_id: GuildId(g),
                                session_id: s.clone(),
                                token: tok.clone(),
                                user_id: UserId(u),
                            };
                            if call.is_none() {
                                let my_gen = epoch.fetch_add(1, Ordering::Relaxed) + 1;
                                let mut config = Config::default()
                                    .decode_mode(DecodeMode::Decode(DecodeConfig::new(Channels::Stereo, SampleRate::Hz48000)));
                                let cam_slot = Arc::new(Mutex::new(None));
                                if sh.prefs.lock().map(|p| p.video).unwrap_or(true) {
                                    let (ftx, frx) = std::sync::mpsc::channel();
                                    config = config.video(songbird::driver::video::VideoConfig {
                                        dave_group_id: None,
                                        slot: cam_slot.clone(),
                                        frames: Some(ftx),
                                        kind: "video",
                                    });
                                    let emit3 = emit.clone();
                                    let _ = std::thread::Builder::new()
                                        .name("ferrocord-cameras".into())
                                        .spawn(move || crate::video::decode_loop(frx, "camera", emit3));
                                }
                                let mut driver = Driver::new(config);
                                let rx_h = Receiver {
                                    stream: false,
                                    sh: sh.clone(),
                                    emit: emit.clone(),
                                    st: Arc::new(Mutex::new(RxState {
                                        resampler: Resampler::new(RATE, RATE),
                                        resampler_rate: RATE,
                                        last_loud: HashMap::new(),
                                        speaking: HashSet::new(),
                                        mix: Vec::new(),
                                    })),
                                    epoch: epoch.clone(),
                                    my_gen,
                                };
                                for ev in [
                                    CoreEvent::SpeakingStateUpdate,
                                    CoreEvent::VoiceTick,
                                    CoreEvent::DriverConnect,
                                    CoreEvent::DriverReconnect,
                                    CoreEvent::DriverDisconnect,
                                ] {
                                    driver.add_global_event(SbEvent::Core(ev), rx_h.clone());
                                }
                                let audio = start_audio(sh.clone(), emit.clone());
                                let input: Input = RawAdapter::new(MicSource(sh.clone()), RATE, 2).into();
                                let track = driver.play_input(input);
                                let _ = track.pause();
                                gate_open = false;
                                driver.mute(sh.muted.load(Ordering::Relaxed) || sh.deaf.load(Ordering::Relaxed));
                                call = Some(Call { cam_slot, camera: None, driver, mic_track: Some(track), audio: Some(audio) });
                            }
                            if let Some(c) = &mut call {
                                let fut = c.driver.connect(info);
                                let emit = emit.clone();
                                let cams = c.cam_slot.clone();
                                tokio::spawn(async move {
                                    match fut.await {
                                        Ok(()) => {
                                            // Ask for everyone's camera video.
                                            if let Ok(slot) = cams.lock() {
                                                if let Some(tx) = slot.as_ref() {
                                                    tx.send_json(r#"{"op":15,"d":{"any":100}}"#.to_owned());
                                                }
                                            }
                                            emit(VoiceEvent::Status(VoiceStatus::Connected))
                                        }
                                        Err(e) => emit(VoiceEvent::Status(VoiceStatus::Failed(format!(
                                            "Couldn't connect to voice: {e}"
                                        )))),
                                    }
                                });
                            }
                        }
                    }
                }
            }
            continue;
        }

        // 20 ms tick: voice-activity gate for the mic.
        let Some(c) = &call else {
            if me_speaking {
                me_speaking = false;
            }
            continue;
        };
        let (threshold, ptt) = sh.prefs.lock().map(|p| (p.sensitivity_db, p.ptt.then_some(p.ptt_key))).unwrap_or((-50.0, None));
        let silenced = sh.muted.load(Ordering::Relaxed) || sh.deaf.load(Ordering::Relaxed);
        let now = Instant::now();
        let talking = match ptt {
            Some(key) => key_down(key),
            None => sh.mic_db() > threshold,
        };
        if !silenced && talking {
            last_loud = now;
        }
        let want_open = !silenced && now.duration_since(last_loud) < GATE_HOLD;
        if want_open != gate_open {
            gate_open = want_open;
            if want_open {
                // Keep a little pre-roll so the first syllable isn't cut, but no backlog.
                if let Ok(mut q) = sh.mic.lock() {
                    let keep = RATE as usize * 2 * 60 / 1000;
                    while q.len() > keep {
                        q.pop_front();
                    }
                }
            }
            if let Some(t) = &c.mic_track {
                let _ = if want_open { t.play() } else { t.pause() };
            }
        }
        if want_open != me_speaking {
            me_speaking = want_open;
            if let Some(t) = &target {
                emit(VoiceEvent::Speaking { user_id: t.user_id.clone(), speaking: want_open });
            }
        }
    }
    stream.end();
    watch.end();
    hang_up(&mut call, &sh, &epoch);
}

#[cfg(test)]
mod tests {
    use super::Resampler;

    fn resample(from: u32, to: u32, chunks: usize, chunk: usize) -> Vec<f32> {
        let mut r = Resampler::new(from, to);
        let mut out = Vec::new();
        let mut n = 0usize;
        for _ in 0..chunks {
            let input: Vec<[f32; 2]> = (0..chunk)
                .map(|_| {
                    n += 1;
                    [n as f32, -(n as f32)]
                })
                .collect();
            r.run(&input, &mut |f| out.push(f[0]));
        }
        out
    }

    #[test]
    fn same_rate_passes_through() {
        let out = resample(48_000, 48_000, 3, 480);
        assert_eq!(out.len(), 1440);
        assert_eq!(out[0], 1.0);
        assert_eq!(out[1439], 1440.0);
    }

    #[test]
    fn downsampling_keeps_length_ratio_and_phase_across_chunks() {
        // 48 kHz -> 44.1 kHz over 1 s in 20 ms chunks.
        let out = resample(48_000, 44_100, 50, 960);
        assert!((out.len() as i64 - 44_100).abs() <= 2, "got {}", out.len());
        // A ramp stays a ramp: no jumps at chunk boundaries.
        let step = 48_000.0 / 44_100.0;
        // (f32 near 48000 only resolves ~0.004; a boundary bug would be off by ~1.)
        let worst = out.windows(2).map(|w| ((w[1] - w[0]) - step as f32).abs()).fold(0f32, f32::max);
        assert!(worst < 0.02, "worst step error {worst}");
    }

    #[test]
    fn upsampling_keeps_length_ratio() {
        let out = resample(48_000, 96_000, 10, 480);
        assert!((out.len() as i64 - 9_600).abs() <= 2, "got {}", out.len());
    }
}

#[cfg(test)]
mod mix_tests {
    use super::mix_frames;

    #[test]
    fn a_sound_file_is_decoded_to_stereo_frames() {
        // A 16-bit mono WAV, 8 kHz, 100 samples.
        let n = 100u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + n * 2).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            wav.extend_from_slice(&(if i % 2 == 0 { 16384i16 } else { -16384 }).to_le_bytes());
        }
        let (rate, frames) = super::decode_sound(&wav).unwrap();
        assert_eq!((rate, frames.len()), (8000, 100));
        assert!((frames[0][0] - 0.5).abs() < 0.01 && frames[0][0] == frames[0][1]);
        assert!(super::decode_sound(b"not a sound").is_none());
    }

    #[test]
    fn noise_suppression_quietens_hiss_and_keeps_its_timing() {
        let mut d = super::Denoiser::new();
        // Steady pseudo-random hiss, about -26 dBFS.
        let mut seed = 12345u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / 8388608.0 - 1.0) * 0.05
        };
        let (mut n_in, mut n_out, mut e_in, mut e_out) = (0usize, 0usize, 0.0f64, 0.0f64);
        for i in 0..48000 {
            let s = noise();
            // Judge the second half, once it has settled.
            if i >= 24000 {
                e_in += (s * s) as f64;
            }
            n_in += 1;
            d.push(s, &mut |o| {
                if n_out >= 24000 {
                    e_out += (o * o) as f64;
                }
                n_out += 1;
            });
        }
        assert_eq!(n_in, n_out);
        assert!(e_out < e_in * 0.5, "hiss energy {e_in} only fell to {e_out}");
    }

    #[test]
    fn two_sounds_add_and_stay_in_range() {
        assert_eq!(mix_frames(None, None), [0.0, 0.0]);
        assert_eq!(mix_frames(Some([0.25, -0.25]), Some([0.5, 0.0])), [0.75, -0.25]);
        assert_eq!(mix_frames(Some([0.9, -0.9]), Some([0.9, -0.9])), [1.0, -1.0]);
    }
}
