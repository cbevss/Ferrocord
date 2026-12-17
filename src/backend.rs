//! Network side: signing in, the live gateway connection (websocket) and REST calls.
//! Runs on its own thread with a small tokio runtime; talks to the UI through channels.

use crate::model::*;
use anyhow::{Context as _, Result, anyhow, bail};
use eframe::egui;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::Message as WsMessage;

const API: &str = "https://discord.com/api/v10";
const GATEWAY: &str = "wss://gateway.discord.gg";
const USER_AGENT: &str = concat!("ferrocord/", env!("CARGO_PKG_VERSION"));

// ---------------------------------------------------------------------------
// Messages between the UI and the backend
// ---------------------------------------------------------------------------

pub struct ReadyData {
    pub me: User,
    pub guilds: Vec<Guild>,
    pub dms: Vec<Channel>,
    pub read_states: HashMap<String, ReadState>,
    pub relationships: Vec<Relationship>,
    pub presences: HashMap<String, Presence>,
    pub folders: Vec<GuildFolder>,
    pub mutes: MuteSettings,
}

pub enum Event {
    Status(String),
    /// The session can't continue (for example, the token was rejected).
    Fatal(String),
    Error(String),
    Info(String),
    Ready(Box<ReadyData>),
    GuildCreate(Guild),
    GuildRemove { id: String, kicked: bool },
    /// A DM call started, changed (who is still being rung) or ended.
    Call { channel_id: String, ringing: Vec<String>, ended: bool },
    ChannelUpsert(Channel),
    ChannelDelete(Channel),
    History { channel_id: String, messages: Vec<Message>, mode: HistoryMode },
    MessageCreate(Message),
    MessageUpdate(Value),
    MessageDelete { channel_id: String, id: String },
    ReactionAdd { channel_id: String, message_id: String, emoji: ReactionEmoji, user_id: String },
    ReactionRemove { channel_id: String, message_id: String, emoji: ReactionEmoji, user_id: String },
    Typing { channel_id: String, user_id: String, name: Option<String> },
    PresenceUpdate { user_id: String, presence: Presence },
    RelationshipAdd(Relationship),
    RelationshipRemove { user_id: String, kind: u8 },
    MemberList { guild_id: String, online: u64, total: u64, ops: Vec<ListOp> },
    Profile(Profile),
    UserFetched(User),
    SingleMessage { key: String, message: Option<Message> },
    Raw { message_id: String, json: String },
    Translated { message_id: String, text: String, from: String },
    /// A message you are sending, translated (or why it couldn't be).
    TranslatedDraft { channel_id: String, original: String, result: Result<String, String> },
    Reactors { message_id: String, emoji: String, users: Vec<User> },
    Sessions(Vec<(String, String, String)>),
    FriendInvites(Vec<(String, String, u64)>),
    FileText { url: String, text: String },
    Dearrow { video_id: String, title: String },
    ThreadUpsert { thread: Channel, created: bool },
    ThreadDelete { id: String },
    /// Every active thread in `channel_ids` (the whole server when `None`).
    ThreadSync { guild_id: String, channel_ids: Option<Vec<String>>, threads: Vec<Channel> },
    /// You joined or left a thread, or changed its notifications.
    ThreadMember { thread_id: String, joined: bool, flags: Option<u64> },
    ThreadMemberCount { thread_id: String, count: u64 },
    PinsChanged { channel_id: String },
    /// A channel was marked read (or unread) here or on another device.
    Acked { channel_id: String, message_id: String, mentions: u32 },
    GuildExpressions { guild_id: String, emojis: Option<Vec<Emoji>>, stickers: Option<Vec<Sticker>> },
    RoleUpsert { guild_id: String, role: Role },
    RoleDelete { guild_id: String, role_id: String },
    ChannelNotify { guild_id: String, data: Value },
    /// The answer to a `Command::Rest`.
    Rest { done: Done, result: Result<Value, String> },
    GuildMemberUpdate { guild_id: String, user_id: String, roles: Vec<String>, nick: Option<String> },
    DmOpened(String),
    /// Slash commands available in a server (key = guild ID), a DM (key = channel ID), or "user" (your own apps).
    CommandIndex { key: String, index: crate::commands::CommandIndex },
    InteractionDone { nonce: String },
    InteractionFailed { nonce: String, reason: String },
    /// A bot asked to show a form.
    InteractionModal(Value),
    Autocomplete { nonce: String, choices: Vec<(String, Value)> },
    /// Someone joined, left or changed state in a voice channel.
    VoiceState(VoiceState),
    /// Our own voice connection.
    Voice(crate::voice::VoiceEvent),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistoryMode {
    Latest,
    Older,
    Newer,
    FromStart,
}

/// What a `Command::Rest` was for, so the answer ends up in the right place.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    /// Only report problems.
    Nothing,
    /// Keep the answer under this name for a settings page.
    Store(&'static str),
    /// Say this when it worked.
    Say(&'static str),
    /// The answer is your own account, changed.
    Me(&'static str),
    /// The server's events changed: say so and list them again.
    EventMade(String, &'static str),
    /// A member left the member list (kicked or banned).
    MemberGone(String, &'static str),
    /// The answer is a member, changed.
    Member(&'static str),
    /// Messages around one, to jump to it.
    Around { channel_id: String, message_id: String },
    /// A page of threads or forum posts for a channel.
    Threads { channel_id: String, key: String, offset: usize },
    ThreadCreated { open: bool, first: Option<String> },
    Pins { channel_id: String },
    Search { seq: u64 },
    Mentions { more: bool },
    Gifs { query: String },
    GifCategories,
    StickerPacks,
    InviteMade { channel_id: String },
    InviteInfo { code: String },
    /// Created or joined a server; go there.
    GuildReady,
    ChannelMade { guild_id: String },
    Bans { guild_id: String },
    GuildInvites { guild_id: String },
    Events { guild_id: String },
    /// The opening messages of some forum posts.
    Openers { ids: Vec<String> },
    /// Opened a DM; now send this in it.
    DmThenSay(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

#[derive(Clone)]
pub struct Upload {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone)]
pub enum Command {
    /// `after: Some("0")` loads from the very first message.
    LoadMessages { channel_id: String, before: Option<String>, after: Option<String> },
    /// Any other request; the answer comes back as `Event::Rest`.
    Rest { method: Method, path: String, body: Option<Value>, done: Done },
    /// A forum post with files attached.
    PostWithFiles { path: String, body: Value, files: Vec<Upload>, done: Done },
    /// A form with text fields and one file, the way sticker upload wants it.
    Form { path: String, fields: Vec<(&'static str, String)>, file: Upload, mime: &'static str, done: Done },
    Send { channel_id: String, content: String, reply: Option<(String, bool)>, silent: bool, files: Vec<Upload> },
    SendStickers { channel_id: String, ids: Vec<String> },
    Edit { channel_id: String, message_id: String, content: String },
    Delete { channel_id: String, message_id: String },
    React { channel_id: String, message_id: String, emoji: String, add: bool },
    Typing { channel_id: String },
    Ack { channel_id: String, message_id: String },
    AckBulk(Vec<(String, String)>),
    Presence { status: String, afk: bool, activity: Option<(u8, String, String, String)> },
    SubscribeMembers { guild_id: String, channel_id: String },
    FetchProfile { user_id: String, guild_id: Option<String> },
    FetchUser { user_id: String },
    FetchMessage { key: String, channel_id: String, message_id: String },
    FetchRaw { channel_id: String, message_id: String },
    FetchReactors { channel_id: String, message_id: String, emoji: String },
    Relationship { user_id: String, accept: bool },
    FetchSessions,
    LogoutSession(String),
    FetchFriendInvites,
    CreateFriendInvite,
    Translate { message_id: String, text: String, source: String, target: String },
    TranslateDraft { channel_id: String, text: String, source: String, target: String },
    Download { url: String, filename: String },
    FetchText { url: String },
    GuildSettings { guild_id: String, muted: bool, suppress_everyone: bool },
    Unsuppress { channel_id: String, message_id: String, flags: u64 },
    Dearrow { video_id: String },
    /// Open (or create) a DM with someone; answers with ChannelUpsert + DmOpened.
    OpenDm { user_id: String },
    /// Close a DM (it reopens when a new message arrives).
    CloseDm { channel_id: String },
    /// `path` is the API path of the index (guild, channel or user).
    FetchCommandIndex { key: String, path: String },
    /// Run a slash command, press a button, submit a form… (`body` without session_id; files for attachment options).
    Interact { body: Value, files: Vec<Upload> },
    /// Join a voice channel (`guild_id: None` for a DM call).
    JoinVoice { guild_id: Option<String>, channel_id: String, mute: bool, deaf: bool, prefs: crate::settings::VoiceSettings },
    LeaveVoice { guild_id: Option<String> },
    /// Mute / deafen yourself while connected.
    VoiceSelf { guild_id: Option<String>, channel_id: String, mute: bool, deaf: bool },
    VoicePrefs(crate::settings::VoiceSettings),
    /// Go Live: share the screen into the voice channel we're in.
    StartStream { guild_id: Option<String>, channel_id: String },
    StopStream,
    /// Watch someone's Go Live stream (`key` is its stream key), or stop.
    WatchStream { key: String },
    StopWatching,
    /// Turn our camera on or off in the voice channel we're in.
    Camera { guild_id: Option<String>, channel_id: String, mute: bool, deaf: bool, on: bool },
}

/// The gateway session ID; interactions have to name it.
static SESSION_ID: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Our user ID (voice needs it).
static ME_ID: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// The voice task's inbox.
static VOICE_TX: std::sync::Mutex<Option<UnboundedSender<crate::voice::VoiceCmd>>> = std::sync::Mutex::new(None);

/// The key of our own Go Live stream while it's up.
static STREAM_KEY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The key of the stream we're watching.
static WATCH_KEY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Whether our camera is on, so mute changes don't switch it off.
static CAMERA_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn camera_on() -> bool {
    CAMERA_ON.load(std::sync::atomic::Ordering::Relaxed)
}

fn is_watched(d: &Value) -> bool {
    let key = d["stream_key"].as_str();
    key.is_some() && WATCH_KEY.lock().map(|k| k.as_deref() == key).unwrap_or(false)
}

fn stop_watching() -> Option<String> {
    WATCH_KEY.lock().ok().and_then(|mut k| k.take())
}

fn is_my_stream(d: &Value) -> bool {
    let key = d["stream_key"].as_str();
    key.is_some() && STREAM_KEY.lock().map(|k| k.as_deref() == key).unwrap_or(false)
}

/// An ID that Discord may send as a string or a number.
fn id_of(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string()))
}

fn voice_send(c: crate::voice::VoiceCmd) {
    if let Some(tx) = VOICE_TX.lock().ok().and_then(|g| g.clone()) {
        let _ = tx.send(c);
    }
}

#[derive(Clone)]
struct Notifier {
    tx: std::sync::mpsc::Sender<Event>,
    ctx: egui::Context,
}

impl Notifier {
    fn send(&self, e: Event) {
        let _ = self.tx.send(e);
        self.ctx.request_repaint();
    }
}

pub struct Handle {
    pub events: std::sync::mpsc::Receiver<Event>,
    pub commands: UnboundedSender<Command>,
    /// Dropping the handle drops this sender, which stops the network thread.
    _shutdown: tokio::sync::oneshot::Sender<()>,
}

/// Start the backend thread for a signed-in session.
pub fn start(token: String, ctx: egui::Context) -> Handle {
    let (etx, erx) = std::sync::mpsc::channel();
    let (cmd_tx, crx) = tokio::sync::mpsc::unbounded_channel();
    let n = Notifier { tx: etx, ctx };
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    std::thread::Builder::new()
        .name("network".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("failed to start tokio runtime");
            rt.block_on(async move {
                let (gw_tx, gw_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
                let http = Arc::new(Http::new(token.clone()));
                let (vtx, vrx) = tokio::sync::mpsc::unbounded_channel();
                if let Ok(mut g) = VOICE_TX.lock() {
                    *g = Some(vtx);
                }
                let vn = n.clone();
                let emit: crate::voice::Emit = Arc::new(move |e| vn.send(Event::Voice(e)));
                tokio::spawn(crate::voice::run(vrx, crate::settings::VoiceSettings::default(), emit));
                tokio::spawn(command_loop(http, crx, gw_tx, n.clone()));
                tokio::select! {
                    _ = gateway_loop(token, n, gw_rx) => {}
                    _ = stop_rx => {} // signed out or app closing
                }
            });
        })
        .expect("failed to spawn network thread");
    Handle { events: erx, commands: cmd_tx, _shutdown: stop_tx }
}

/// Offline handle for demo mode: events are fed by the caller, commands are dropped.
pub fn offline() -> (Handle, std::sync::mpsc::Sender<Event>) {
    let (etx, erx) = std::sync::mpsc::channel();
    let (cmd_tx, crx) = tokio::sync::mpsc::unbounded_channel();
    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel::<()>();
    // Keep the receiver alive so sends don't error; nothing reads it.
    std::mem::forget(crx);
    (Handle { events: erx, commands: cmd_tx, _shutdown: stop_tx }, etx)
}

// ---------------------------------------------------------------------------
// Sign-in (email + password, optional 2FA code)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MfaChallenge {
    pub ticket: String,
    pub login_instance_id: Option<String>,
    /// Authenticator app code allowed.
    pub totp: bool,
    pub backup: bool,
    /// WebAuthn request options (JSON string) when a passkey / security key is set up.
    pub webauthn: Option<String>,
}

pub enum LoginResult {
    Token(String),
    /// 2FA is on; call `submit_mfa` (code) or `submit_mfa_webauthn` (passkey).
    NeedsMfa(MfaChallenge),
}

/// The translated text and the language it was in, from Google Translate's answer.
pub fn parse_translation(v: &Value) -> Option<(String, String)> {
    let text: String = v[0].as_array()?.iter().filter_map(|p| p[0].as_str()).collect();
    (!text.is_empty()).then(|| (text, v[2].as_str().unwrap_or("?").to_owned()))
}

async fn google_translate(text: &str, source: &str, target: &str) -> Result<(String, String)> {
    let source = if source.is_empty() { "auto" } else { source };
    let v: Value = http_client()
        .get("https://translate.googleapis.com/translate_a/single")
        .query(&[("client", "gtx"), ("sl", source), ("tl", target), ("dt", "t"), ("q", text)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    parse_translation(&v).context("Google Translate sent back nothing")
}

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()
        .expect("http client")
}

/// Turn a Discord error body into a readable sentence.
fn describe_error(v: &Value, status: u16) -> String {
    if v.get("captcha_key").is_some() || v.get("captcha_sitekey").is_some() {
        return "Discord wants a captcha for this, which this app can't show. \
                Use \"Sign in with token\" instead."
            .into();
    }
    if let Some(errors) = v["errors"].as_object() {
        for field in errors.values() {
            if let Some(m) = field["_errors"][0]["message"].as_str() {
                return m.to_owned();
            }
        }
    }
    v["message"]
        .as_str()
        .map(|m| format!("{m} ({status})"))
        .unwrap_or_else(|| format!("Request failed (HTTP {status})"))
}

async fn post_json(client: &reqwest::Client, path: &str, body: Value) -> Result<Value> {
    let resp = client.post(format!("{API}{path}")).json(&body).send().await?;
    let status = resp.status().as_u16();
    let v: Value = resp.json().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        bail!(describe_error(&v, status));
    }
    Ok(v)
}

pub async fn login(email: String, password: String) -> Result<LoginResult> {
    let client = http_client();
    let v = post_json(&client, "/auth/login", json!({ "login": email, "password": password, "undelete": false })).await?;
    if let Some(t) = v["token"].as_str() {
        return Ok(LoginResult::Token(t.to_owned()));
    }
    if v["mfa"].as_bool() == Some(true) {
        let ticket = v["ticket"].as_str().ok_or_else(|| anyhow!("2FA ticket missing"))?;
        return Ok(LoginResult::NeedsMfa(MfaChallenge {
            ticket: ticket.to_owned(),
            login_instance_id: v["login_instance_id"].as_str().map(str::to_owned),
            totp: v["totp"].as_bool().unwrap_or(false),
            backup: v["backup"].as_bool().unwrap_or(false),
            webauthn: v["webauthn"].as_str().filter(|s| !s.is_empty()).map(str::to_owned),
        }));
    }
    Err(anyhow!(describe_error(&v, 200)))
}

pub async fn submit_mfa(mfa: MfaChallenge, code: String) -> Result<String> {
    let client = http_client();
    let code = code.replace([' ', '-'], "");
    let path = if code.len() == 8 { "/auth/mfa/backup" } else { "/auth/mfa/totp" };
    let v = post_json(&client, path, json!({ "code": code, "ticket": mfa.ticket, "login_instance_id": mfa.login_instance_id })).await?;
    v["token"].as_str().map(str::to_owned).ok_or_else(|| anyhow!(describe_error(&v, 200)))
}

/// 2FA with a passkey or security key: Windows shows its prompt, Discord checks the signature.
pub async fn submit_mfa_webauthn(mfa: MfaChallenge, hwnd: isize) -> Result<String> {
    let options = mfa.webauthn.clone().ok_or_else(|| anyhow!("This account has no security key set up."))?;
    let credential = tokio::task::spawn_blocking(move || crate::passkey::sign(&options, hwnd)).await??;
    let v = post_json(
        &http_client(),
        "/auth/mfa/webauthn",
        json!({ "code": credential, "ticket": mfa.ticket, "login_instance_id": mfa.login_instance_id }),
    )
    .await?;
    v["token"].as_str().map(str::to_owned).ok_or_else(|| anyhow!(describe_error(&v, 200)))
}

/// One-step sign-in with a passkey (no email or password).
pub async fn passkey_login(hwnd: isize) -> Result<String> {
    let client = http_client();
    let start = post_json(&client, "/auth/passwordless/start", json!({})).await?;
    let ticket = start["ticket"].as_str().ok_or_else(|| anyhow!("Discord didn't start passkey sign-in."))?.to_owned();
    let options = start["challenge"].as_str().ok_or_else(|| anyhow!("Discord didn't send a passkey challenge."))?.to_owned();
    let credential = tokio::task::spawn_blocking(move || crate::passkey::sign(&options, hwnd)).await??;
    let v = post_json(&client, "/auth/conditional/finish", json!({ "ticket": ticket, "credential": credential })).await?;
    v["token"].as_str().map(str::to_owned).ok_or_else(|| anyhow!(describe_error(&v, 200)))
}

/// Sign out on Discord's side too, so the saved token stops working.
pub async fn logout(token: String) -> Result<()> {
    http_client()
        .post(format!("{API}/auth/logout"))
        .header("Authorization", token)
        .json(&json!({ "provider": null, "voip_provider": null }))
        .send()
        .await?;
    Ok(())
}

/// Run a future on a short-lived runtime and deliver the result to the UI.
pub fn run_blocking<T: Send + 'static>(
    ctx: egui::Context,
    fut: impl std::future::Future<Output = T> + Send + 'static,
) -> std::sync::mpsc::Receiver<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _ = tx.send(rt.block_on(fut));
        ctx.request_repaint();
    });
    rx
}

// ---------------------------------------------------------------------------
// Remembering the session in the OS credential store
// ---------------------------------------------------------------------------

fn credential() -> Option<keyring::Entry> {
    keyring::Entry::new("ferrocord", "session-token").ok()
}

pub fn saved_token() -> Option<String> {
    credential()?.get_password().ok().filter(|t| !t.is_empty())
}

pub fn save_token(token: &str) {
    if let Some(c) = credential() {
        let _ = c.set_password(token);
    }
}

pub fn forget_token() {
    if let Some(c) = credential() {
        let _ = c.delete_credential();
    }
}

// ---------------------------------------------------------------------------
// REST
// ---------------------------------------------------------------------------

struct Http {
    client: reqwest::Client,
    token: String,
}

impl Http {
    fn new(token: String) -> Self {
        Http { client: http_client(), token }
    }

    async fn request(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        for _ in 0..4 {
            let mut rb = self.client.request(method.clone(), format!("{API}{path}")).header("Authorization", &self.token);
            if let Some(b) = &body {
                rb = rb.json(b);
            }
            let resp = rb.send().await?;
            match handle_response(resp).await? {
                Some(v) => return Ok(v),
                None => continue, // rate limited, already waited
            }
        }
        bail!("Rate limited, try again in a moment")
    }

    async fn send_with_files(&self, channel_id: &str, payload: Value, files: Vec<Upload>) -> Result<Value> {
        self.post_multipart(&format!("/channels/{channel_id}/messages"), payload, files).await
    }

    async fn post_form(&self, path: &str, fields: &[(&'static str, String)], file: &Upload, mime: &str) -> Result<Value> {
        for _ in 0..3 {
            let mut form = reqwest::multipart::Form::new();
            for (k, v) in fields {
                form = form.text(*k, v.clone());
            }
            form = form.part("file", reqwest::multipart::Part::bytes(file.bytes.clone()).file_name(file.name.clone()).mime_str(mime)?);
            let resp = self.client.post(format!("{API}{path}")).header("Authorization", &self.token).timeout(Duration::from_secs(300)).multipart(form).send().await?;
            if let Some(v) = handle_response(resp).await? {
                return Ok(v);
            }
        }
        bail!("Rate limited, try again in a moment")
    }

    async fn post_multipart(&self, path: &str, payload: Value, files: Vec<Upload>) -> Result<Value> {
        for _ in 0..3 {
            let mut form = reqwest::multipart::Form::new().text("payload_json", payload.to_string());
            for (i, f) in files.iter().enumerate() {
                let part = reqwest::multipart::Part::bytes(f.bytes.clone()).file_name(f.name.clone());
                form = form.part(format!("files[{i}]"), part);
            }
            let resp = self
                .client
                .post(format!("{API}{path}"))
                .header("Authorization", &self.token)
                .timeout(Duration::from_secs(300))
                .multipart(form)
                .send()
                .await?;
            if let Some(v) = handle_response(resp).await? {
                return Ok(v);
            }
        }
        bail!("Rate limited, try again in a moment")
    }
}

/// Ok(None) means "rate limited, retry".
async fn handle_response(resp: reqwest::Response) -> Result<Option<Value>> {
    let status = resp.status().as_u16();
    if status == 429 {
        let v: Value = resp.json().await.unwrap_or_default();
        let wait = v["retry_after"].as_f64().unwrap_or(1.0).clamp(0.1, 30.0);
        tokio::time::sleep(Duration::from_secs_f64(wait)).await;
        return Ok(None);
    }
    if status == 204 {
        return Ok(Some(Value::Null));
    }
    let text = resp.text().await?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        bail!(describe_error(&v, status));
    }
    Ok(Some(v))
}

/// A snowflake-shaped nonce so the server can de-duplicate sends.
pub fn nonce() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    (ms.saturating_sub(1_420_070_400_000) << 22).to_string()
}

pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn command_loop(http: Arc<Http>, mut rx: UnboundedReceiver<Command>, gw: UnboundedSender<Value>, n: Notifier) {
    while let Some(cmd) = rx.recv().await {
        match cmd {
            // Sends run in order so messages don't arrive shuffled.
            Command::Send { channel_id, content, reply, silent, files } => {
                let mut payload = json!({ "content": content, "nonce": nonce(), "tts": false });
                if let Some((id, ping)) = reply {
                    payload["message_reference"] =
                        json!({ "message_id": id, "channel_id": channel_id, "fail_if_not_exists": false });
                    if !ping {
                        payload["allowed_mentions"] =
                            json!({ "parse": ["users", "roles", "everyone"], "replied_user": false });
                    }
                }
                if silent {
                    payload["flags"] = json!(FLAG_SILENT);
                }
                let r = if files.is_empty() {
                    http.request(reqwest::Method::POST, &format!("/channels/{channel_id}/messages"), Some(payload)).await
                } else {
                    http.send_with_files(&channel_id, payload, files).await
                };
                if let Err(e) = r {
                    n.send(Event::Error(format!("Couldn't send message: {e}")));
                }
            }
            Command::Presence { status, afk, activity } => {
                let activities = match activity {
                    Some((kind, name, details, state)) if !name.is_empty() => {
                        let mut a = json!({ "type": kind, "name": name });
                        if !details.is_empty() {
                            a["details"] = json!(details);
                        }
                        if !state.is_empty() {
                            a["state"] = json!(state);
                        }
                        vec![a]
                    }
                    _ => vec![],
                };
                let _ = gw.send(json!({ "op": 3, "d": { "status": status, "since": 0, "activities": activities, "afk": afk } }));
            }
            Command::JoinVoice { guild_id, channel_id, mute, deaf, prefs } => {
                use crate::voice::VoiceCmd;
                voice_send(VoiceCmd::Prefs(prefs));
                voice_send(VoiceCmd::Mute(mute));
                voice_send(VoiceCmd::Deaf(deaf));
                let user_id = ME_ID.lock().map(|g| g.clone()).unwrap_or_default();
                voice_send(VoiceCmd::Join { guild_id: guild_id.clone(), channel_id: channel_id.clone(), user_id });
                let _ = gw.send(json!({ "op": 4, "d": {
                    "guild_id": guild_id, "channel_id": channel_id,
                    "self_mute": mute, "self_deaf": deaf, "self_video": false } }));
            }
            Command::LeaveVoice { guild_id } => {
                let key = STREAM_KEY.lock().ok().and_then(|mut k| k.take());
                if let Some(key) = key {
                    let _ = gw.send(json!({ "op": 19, "d": { "stream_key": key } }));
                }
                if let Some(key) = stop_watching() {
                    let _ = gw.send(json!({ "op": 19, "d": { "stream_key": key } }));
                }
                CAMERA_ON.store(false, std::sync::atomic::Ordering::Relaxed);
                voice_send(crate::voice::VoiceCmd::Leave);
                let _ = gw.send(json!({ "op": 4, "d": {
                    "guild_id": guild_id, "channel_id": null,
                    "self_mute": false, "self_deaf": false, "self_video": false } }));
            }
            Command::VoiceSelf { guild_id, channel_id, mute, deaf } => {
                voice_send(crate::voice::VoiceCmd::Mute(mute));
                voice_send(crate::voice::VoiceCmd::Deaf(deaf));
                let _ = gw.send(json!({ "op": 4, "d": {
                    "guild_id": guild_id, "channel_id": channel_id,
                    "self_mute": mute, "self_deaf": deaf, "self_video": camera_on() } }));
            }
            Command::Camera { guild_id, channel_id, mute, deaf, on } => {
                CAMERA_ON.store(on, std::sync::atomic::Ordering::Relaxed);
                voice_send(crate::voice::VoiceCmd::Camera(on));
                let _ = gw.send(json!({ "op": 4, "d": {
                    "guild_id": guild_id, "channel_id": channel_id,
                    "self_mute": mute, "self_deaf": deaf, "self_video": on } }));
            }
            Command::WatchStream { key } => {
                if let Some(old) = stop_watching() {
                    let _ = gw.send(json!({ "op": 19, "d": { "stream_key": old } }));
                }
                if let Ok(mut k) = WATCH_KEY.lock() {
                    *k = Some(key.clone());
                }
                let _ = gw.send(json!({ "op": 20, "d": { "stream_key": key } }));
            }
            Command::StopWatching => {
                if let Some(key) = stop_watching() {
                    let _ = gw.send(json!({ "op": 19, "d": { "stream_key": key } }));
                }
                voice_send(crate::voice::VoiceCmd::WatchEnd);
            }
            Command::VoicePrefs(p) => voice_send(crate::voice::VoiceCmd::Prefs(p)),
            Command::StartStream { guild_id, channel_id } => {
                let me = ME_ID.lock().map(|g| g.clone()).unwrap_or_default();
                let (kind, key) = match &guild_id {
                    Some(g) => ("guild", format!("guild:{g}:{channel_id}:{me}")),
                    None => ("call", format!("call:{channel_id}:{me}")),
                };
                if let Ok(mut k) = STREAM_KEY.lock() {
                    *k = Some(key.clone());
                }
                let _ = gw.send(json!({ "op": 18, "d": {
                    "type": kind, "guild_id": guild_id, "channel_id": channel_id, "preferred_region": null } }));
                let _ = gw.send(json!({ "op": 22, "d": { "stream_key": key, "paused": false } }));
            }
            Command::StopStream => {
                let key = STREAM_KEY.lock().ok().and_then(|mut k| k.take());
                if let Some(key) = key {
                    let _ = gw.send(json!({ "op": 19, "d": { "stream_key": key } }));
                }
                voice_send(crate::voice::VoiceCmd::StreamEnd);
            }
            Command::SubscribeMembers { guild_id, channel_id } => {
                let mut channels = serde_json::Map::new();
                channels.insert(channel_id, json!([[0, 99]]));
                let mut subs = serde_json::Map::new();
                subs.insert(guild_id, json!({ "typing": true, "activities": true, "threads": true, "channels": channels }));
                let _ = gw.send(json!({ "op": 37, "d": { "subscriptions": subs } }));
            }
            other => {
                let http = http.clone();
                let n = n.clone();
                tokio::spawn(async move {
                    if let Err(e) = run_command(other, &http, &n).await {
                        n.send(Event::Error(e.to_string()));
                    }
                });
            }
        }
    }
}

async fn run_command(cmd: Command, http: &Http, n: &Notifier) -> Result<()> {
    use reqwest::Method as M;
    match cmd {
        // Handled in command_loop (they go over the gateway).
        Command::JoinVoice { .. }
        | Command::LeaveVoice { .. }
        | Command::VoiceSelf { .. }
        | Command::VoicePrefs(_)
        | Command::StartStream { .. }
        | Command::WatchStream { .. }
        | Command::StopWatching
        | Command::Camera { .. }
        | Command::StopStream => {}
        Command::LoadMessages { channel_id, before, after } => {
            let mut path = format!("/channels/{channel_id}/messages?limit=50");
            if let Some(a) = &after {
                path.push_str(&format!("&after={a}"));
            } else if let Some(b) = &before {
                path.push_str(&format!("&before={b}"));
            }
            let v = http.request(M::GET, &path, None).await.with_context(|| "Couldn't load messages")?;
            let mut messages: Vec<Message> =
                v.as_array().map(|a| a.iter().filter_map(Message::from_json).collect()).unwrap_or_default();
            messages.sort_by_key(|m| snowflake(&m.id));
            let mode = match (&after, &before) {
                (Some(a), _) if a == "0" => HistoryMode::FromStart,
                (Some(_), _) => HistoryMode::Newer,
                (None, Some(_)) => HistoryMode::Older,
                (None, None) => HistoryMode::Latest,
            };
            n.send(Event::History { channel_id, messages, mode });
        }
        Command::Rest { method, path, body, done } => {
            let m = match method {
                Method::Get => M::GET,
                Method::Post => M::POST,
                Method::Put => M::PUT,
                Method::Patch => M::PATCH,
                Method::Delete => M::DELETE,
            };
            let mut result = http.request(m.clone(), &path, body.clone()).await;
            // Search answers "still indexing, try again" the first time.
            for _ in 0..5 {
                match &result {
                    Ok(v) if v["code"].as_u64() == Some(110000) => {
                        let wait = v["retry_after"].as_f64().unwrap_or(1.0).clamp(0.5, 10.0);
                        tokio::time::sleep(Duration::from_secs_f64(wait)).await;
                        result = http.request(m.clone(), &path, body.clone()).await;
                    }
                    _ => break,
                }
            }
            n.send(Event::Rest { done, result: result.map_err(|e| e.to_string()) });
        }
        Command::Form { path, fields, file, mime, done } => {
            let result = http.post_form(&path, &fields, &file, mime).await;
            n.send(Event::Rest { done, result: result.map_err(|e| e.to_string()) });
        }
        Command::PostWithFiles { path, body, files, done } => {
            let result = if files.is_empty() {
                http.request(M::POST, &path, Some(body)).await
            } else {
                http.post_multipart(&path, body, files).await
            };
            n.send(Event::Rest { done, result: result.map_err(|e| e.to_string()) });
        }
        Command::SendStickers { channel_id, ids } => {
            let body = json!({ "content": "", "nonce": nonce(), "tts": false, "sticker_ids": ids });
            http.request(M::POST, &format!("/channels/{channel_id}/messages"), Some(body)).await.with_context(|| "Couldn't send sticker")?;
        }
        Command::Edit { channel_id, message_id, content } => {
            http.request(M::PATCH, &format!("/channels/{channel_id}/messages/{message_id}"), Some(json!({ "content": content })))
                .await
                .with_context(|| "Couldn't edit message")?;
        }
        Command::Delete { channel_id, message_id } => {
            http.request(M::DELETE, &format!("/channels/{channel_id}/messages/{message_id}"), None)
                .await
                .with_context(|| "Couldn't delete message")?;
        }
        Command::React { channel_id, message_id, emoji, add } => {
            let path = format!("/channels/{channel_id}/messages/{message_id}/reactions/{}/@me", encode(&emoji));
            http.request(if add { M::PUT } else { M::DELETE }, &path, None).await.with_context(|| "Couldn't react")?;
        }
        Command::Typing { channel_id } => {
            http.request(M::POST, &format!("/channels/{channel_id}/typing"), None).await?;
        }
        Command::Ack { channel_id, message_id } => {
            http.request(M::POST, &format!("/channels/{channel_id}/messages/{message_id}/ack"), Some(json!({ "token": null })))
                .await?;
        }
        Command::AckBulk(list) => {
            for chunk in list.chunks(100) {
                let states: Vec<Value> = chunk
                    .iter()
                    .map(|(c, m)| json!({ "channel_id": c, "message_id": m, "read_state_type": 0 }))
                    .collect();
                http.request(M::POST, "/read-states/ack-bulk", Some(json!({ "read_states": states }))).await?;
            }
            n.send(Event::Info("Marked everything as read.".into()));
        }
        Command::FetchProfile { user_id, guild_id } => {
            let mut path = format!("/users/{user_id}/profile?with_mutual_guilds=true");
            if let Some(g) = guild_id {
                path.push_str(&format!("&guild_id={g}"));
            }
            match http.request(M::GET, &path, None).await {
                Ok(v) => {
                    if let Some(p) = Profile::from_json(&v) {
                        n.send(Event::Profile(p));
                    }
                }
                // Bots and some users have no profile; fall back to the plain user.
                Err(_) => {
                    let v = http.request(M::GET, &format!("/users/{user_id}"), None).await?;
                    if let Some(u) = User::from_json(&v) {
                        n.send(Event::Profile(Profile { user: u, ..Default::default() }));
                    }
                }
            }
        }
        Command::FetchUser { user_id } => {
            let v = http.request(M::GET, &format!("/users/{user_id}"), None).await?;
            if let Some(u) = User::from_json(&v) {
                n.send(Event::UserFetched(u));
            }
        }
        Command::FetchMessage { key, channel_id, message_id } => {
            let v = http.request(M::GET, &format!("/channels/{channel_id}/messages?around={message_id}&limit=1"), None).await;
            let message = v.ok().and_then(|v| {
                v.as_array().and_then(|a| a.iter().filter_map(Message::from_json).find(|m| m.id == message_id))
            });
            n.send(Event::SingleMessage { key, message });
        }
        Command::FetchRaw { channel_id, message_id } => {
            let v = http.request(M::GET, &format!("/channels/{channel_id}/messages?around={message_id}&limit=1"), None).await?;
            let raw = v
                .as_array()
                .and_then(|a| a.iter().find(|m| m["id"].as_str() == Some(&message_id)).cloned())
                .ok_or_else(|| anyhow!("Message not found"))?;
            n.send(Event::Raw { message_id, json: serde_json::to_string_pretty(&raw)? });
        }
        Command::FetchReactors { channel_id, message_id, emoji } => {
            let path = format!("/channels/{channel_id}/messages/{message_id}/reactions/{}?limit=20", encode(&emoji));
            let v = http.request(M::GET, &path, None).await?;
            let users = v.as_array().map(|a| a.iter().filter_map(User::from_json).collect()).unwrap_or_default();
            n.send(Event::Reactors { message_id, emoji, users });
        }
        Command::Relationship { user_id, accept } => {
            let path = format!("/users/@me/relationships/{user_id}");
            if accept {
                http.request(M::PUT, &path, Some(json!({}))).await?;
            } else {
                http.request(M::DELETE, &path, None).await?;
            }
        }
        Command::FetchSessions => {
            let v = http.request(M::GET, "/auth/sessions", None).await?;
            let list = v["user_sessions"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|s| {
                            let ci = &s["client_info"];
                            let what = format!(
                                "{} · {}",
                                str_of(ci, "os").unwrap_or_else(|| "Unknown OS".into()),
                                str_of(ci, "platform").unwrap_or_else(|| "Unknown app".into())
                            );
                            let where_when = format!(
                                "{} · last used {}",
                                str_of(ci, "location").unwrap_or_else(|| "Unknown location".into()),
                                str_of(s, "approx_last_used_time").map(|t| t.chars().take(10).collect::<String>()).unwrap_or_default()
                            );
                            (str_of(s, "id_hash").unwrap_or_default(), what, where_when)
                        })
                        .collect()
                })
                .unwrap_or_default();
            n.send(Event::Sessions(list));
        }
        Command::LogoutSession(hash) => {
            http.request(M::POST, "/auth/sessions/logout", Some(json!({ "session_id_hashes": [hash] }))).await?;
            n.send(Event::Info("Signed that device out.".into()));
        }
        Command::FetchFriendInvites => {
            let v = http.request(M::GET, "/users/@me/invites", None).await?;
            n.send(Event::FriendInvites(parse_invites(&v)));
        }
        Command::CreateFriendInvite => {
            http.request(M::POST, "/users/@me/invites", Some(json!({}))).await?;
            let v = http.request(M::GET, "/users/@me/invites", None).await?;
            n.send(Event::FriendInvites(parse_invites(&v)));
        }
        Command::Translate { message_id, text, source, target } => {
            let (translated, from) = google_translate(&text, &source, &target).await?;
            n.send(Event::Translated { message_id, text: translated, from });
        }
        Command::TranslateDraft { channel_id, text, source, target } => {
            // Always answer, so the message box is never left waiting.
            let result = google_translate(&text, &source, &target).await.map(|t| t.0).map_err(|e| e.to_string());
            n.send(Event::TranslatedDraft { channel_id, original: text, result });
        }
        Command::Download { url, filename } => {
            let bytes = http_client().get(&url).send().await?.bytes().await?;
            let dir = std::env::var_os("USERPROFILE")
                .map(|h| std::path::PathBuf::from(h).join("Downloads"))
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let safe: String = filename.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
            let mut path = dir.join(&safe);
            let mut i = 1;
            while path.exists() {
                let p = std::path::Path::new(&safe);
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
                let ext = p.extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
                path = dir.join(format!("{stem} ({i}){ext}"));
                i += 1;
            }
            tokio::fs::write(&path, &bytes).await?;
            n.send(Event::Info(format!("Saved to {}", path.display())));
        }
        Command::FetchText { url } => {
            let text = http_client().get(&url).send().await?.text().await?;
            n.send(Event::FileText { url, text });
        }
        Command::GuildSettings { guild_id, muted, suppress_everyone } => {
            http.request(
                M::PATCH,
                &format!("/users/@me/guilds/{guild_id}/settings"),
                Some(json!({ "muted": muted, "suppress_everyone": suppress_everyone })),
            )
            .await?;
        }
        Command::Unsuppress { channel_id, message_id, flags } => {
            http.request(
                M::PATCH,
                &format!("/channels/{channel_id}/messages/{message_id}"),
                Some(json!({ "flags": flags & !FLAG_SUPPRESS_EMBEDS })),
            )
            .await?;
        }
        Command::Dearrow { video_id } => {
            let v: Value = http_client()
                .get("https://sponsor.ajay.app/api/branding")
                .query(&[("videoID", video_id.as_str())])
                .send()
                .await?
                .json()
                .await
                .unwrap_or_default();
            let title = v["titles"].as_array().and_then(|t| {
                t.iter()
                    .find(|x| x["original"].as_bool() != Some(true))
                    .and_then(|x| x["title"].as_str())
                    .map(|s| s.replace('>', ""))
            });
            if let Some(title) = title {
                n.send(Event::Dearrow { video_id, title });
            }
        }
        Command::OpenDm { user_id } => {
            let v = http.request(M::POST, "/users/@me/channels", Some(json!({ "recipients": [user_id] }))).await?;
            if let Some(c) = Channel::from_json(&v, None, &HashMap::new()) {
                let id = c.id.clone();
                n.send(Event::ChannelUpsert(c));
                n.send(Event::DmOpened(id));
            }
        }
        Command::CloseDm { channel_id } => {
            http.request(M::DELETE, &format!("/channels/{channel_id}"), None).await?;
        }
        Command::FetchCommandIndex { key, path } => {
            let v = http.request(M::GET, &path, None).await.with_context(|| "Couldn't load commands")?;
            n.send(Event::CommandIndex { key, index: crate::commands::CommandIndex::from_json(&v) });
        }
        Command::Interact { mut body, files } => {
            let nonce = body["nonce"].as_str().unwrap_or_default().to_owned();
            let sid = SESSION_ID.lock().ok().and_then(|s| s.clone());
            body["session_id"] = json!(sid.unwrap_or_default());
            let r = if files.is_empty() {
                http.request(M::POST, "/interactions", Some(body)).await
            } else {
                http.post_multipart("/interactions", body, files).await
            };
            if let Err(e) = r {
                n.send(Event::InteractionFailed { nonce, reason: e.to_string() });
            }
        }
        Command::Send { .. } | Command::Presence { .. } | Command::SubscribeMembers { .. } => {
            unreachable!("handled in command_loop")
        }
    }
    Ok(())
}

fn parse_invites(v: &Value) -> Vec<(String, String, u64)> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|i| {
                    (
                        str_of(i, "code").unwrap_or_default(),
                        str_of(i, "expires_at").map(|t| t.chars().take(10).collect::<String>()).unwrap_or_else(|| "never".into()),
                        i["uses"].as_u64().unwrap_or(0),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Gateway (live events)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Session {
    me: String,
    session_id: Option<String>,
    resume_url: Option<String>,
    seq: Option<u64>,
}

/// Errors after which reconnecting is pointless.
#[derive(Debug)]
struct FatalError(String);
impl std::fmt::Display for FatalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for FatalError {}

async fn gateway_loop(token: String, n: Notifier, mut outgoing: UnboundedReceiver<Value>) {
    let mut session = Session::default();
    let mut backoff = 1u64;
    loop {
        n.send(Event::Status("Connecting…".into()));
        match run_gateway(&token, &n, &mut session, &mut outgoing).await {
            Ok(()) => backoff = 1,
            Err(e) => {
                if let Some(f) = e.downcast_ref::<FatalError>() {
                    n.send(Event::Fatal(f.0.clone()));
                    return;
                }
                n.send(Event::Status(format!("Reconnecting ({e})")));
            }
        }
        tokio::time::sleep(Duration::from_secs(backoff)).await;
        backoff = (backoff * 2).min(30);
    }
}

fn ws_text(v: Value) -> WsMessage {
    WsMessage::Text(v.to_string().into())
}

async fn run_gateway(token: &str, n: &Notifier, s: &mut Session, outgoing: &mut UnboundedReceiver<Value>) -> Result<()> {
    let base = match (&s.session_id, &s.resume_url) {
        (Some(_), Some(url)) => url.clone(),
        _ => GATEWAY.to_owned(),
    };
    let url = format!("{}/?v=10&encoding=json", base.trim_end_matches('/'));
    let (ws, _) = tokio_tungstenite::connect_async(url.as_str()).await?;
    let (mut sink, mut stream) = ws.split();

    let hello: Value = loop {
        match stream.next().await {
            Some(Ok(WsMessage::Text(t))) => break serde_json::from_str(t.as_str())?,
            Some(Ok(_)) => continue,
            Some(Err(e)) => return Err(e.into()),
            None => bail!("connection closed before hello"),
        }
    };
    let interval = hello["d"]["heartbeat_interval"]
        .as_u64()
        .ok_or_else(|| anyhow!("gateway sent no heartbeat interval"))?;

    if let (Some(sid), Some(seq)) = (&s.session_id, s.seq) {
        sink.send(ws_text(json!({ "op": 6, "d": { "token": token, "session_id": sid, "seq": seq } }))).await?;
    } else {
        sink.send(ws_text(json!({
            "op": 2,
            "d": {
                "token": token,
                "properties": { "os": std::env::consts::OS, "browser": "ferrocord", "device": "ferrocord" },
                "compress": false,
                "presence": { "status": "online", "since": 0, "activities": [], "afk": false },
            }
        })))
        .await?;
    }

    let jitter = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64 % interval)
        .unwrap_or(0);
    let mut beat = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_millis(jitter),
        Duration::from_millis(interval),
    );
    let mut acked = true;

    loop {
        tokio::select! {
            _ = beat.tick() => {
                if !acked {
                    bail!("connection stopped responding");
                }
                acked = false;
                sink.send(ws_text(json!({ "op": 1, "d": s.seq }))).await?;
            }
            Some(payload) = outgoing.recv() => {
                sink.send(ws_text(payload)).await?;
            }
            msg = stream.next() => {
                let msg = match msg {
                    None => bail!("connection closed"),
                    Some(m) => m?,
                };
                match msg {
                    WsMessage::Text(t) => {
                        let v: Value = serde_json::from_str(t.as_str())?;
                        match v["op"].as_u64() {
                            Some(0) => {
                                if let Some(seq) = v["s"].as_u64() {
                                    s.seq = Some(seq);
                                }
                                let kind = v["t"].as_str().unwrap_or_default();
                                dispatch(kind, &v["d"], n, s);
                            }
                            Some(1) => sink.send(ws_text(json!({ "op": 1, "d": s.seq }))).await?,
                            Some(7) => return Ok(()),
                            Some(9) => {
                                if v["d"].as_bool() != Some(true) {
                                    s.session_id = None;
                                    s.seq = None;
                                }
                                tokio::time::sleep(Duration::from_secs(2)).await;
                                return Ok(());
                            }
                            Some(11) => acked = true,
                            _ => {}
                        }
                    }
                    WsMessage::Close(frame) => {
                        let code = frame.as_ref().map(|f| u16::from(f.code)).unwrap_or(0);
                        let reason = frame.map(|f| f.reason.to_string()).unwrap_or_default();
                        match code {
                            4004 => return Err(FatalError(
                                "Your session expired or the token is invalid. Please sign in again.".into(),
                            ).into()),
                            4010..=4014 => return Err(FatalError(format!("Gateway refused the connection: {reason}")).into()),
                            4007 | 4009 => { s.session_id = None; s.seq = None; }
                            _ => {}
                        }
                        bail!("closed with code {code}");
                    }
                    _ => {}
                }
            }
        }
    }
}

fn parse_ready(d: &Value, me: &User) -> ReadyData {
    let users: HashMap<String, User> = d["users"]
        .as_array()
        .map(|a| a.iter().filter_map(User::from_json).map(|u| (u.id.clone(), u)).collect())
        .unwrap_or_default();
    let merged = d["merged_members"].as_array();
    let guilds = d["guilds"]
        .as_array()
        .map(|a| {
            a.iter()
                .enumerate()
                .filter(|(_, g)| g["unavailable"].as_bool() != Some(true))
                .filter_map(|(i, g)| {
                    let my_member = merged.and_then(|m| m.get(i)).and_then(|list| list.as_array()).and_then(|list| {
                        list.iter()
                            .find(|m| m["user_id"].as_str() == Some(&me.id) || m["user"]["id"].as_str() == Some(&me.id))
                    });
                    Guild::from_json(g, &me.id, my_member)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut dms: Vec<Channel> = d["private_channels"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| Channel::from_json(c, None, &users)).collect())
        .unwrap_or_default();
    dms.sort_by_key(|c| std::cmp::Reverse(c.last_message()));

    let entries = d["read_state"]["entries"].as_array().or_else(|| d["read_state"].as_array());
    let read_states = entries
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    Some((
                        str_of(r, "id")?,
                        ReadState {
                            last_read: r["last_message_id"]
                                .as_str()
                                .map(snowflake)
                                .or_else(|| r["last_message_id"].as_u64())
                                .unwrap_or(0),
                            mentions: r["mention_count"].as_u64().unwrap_or(0) as u32,
                        },
                    ))
                })
                .collect()
        })
        .unwrap_or_default();

    let relationships = d["relationships"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    let user = User::from_json(&r["user"]).or_else(|| {
                        let id = str_of(r, "user_id").or_else(|| str_of(r, "id"))?;
                        users.get(&id).cloned()
                    })?;
                    Some(Relationship { user, kind: r["type"].as_u64().unwrap_or(0) as u8, since: str_of(r, "since") })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut presences = HashMap::new();
    let friend_presences = d["merged_presences"]["friends"].as_array().or_else(|| d["presences"].as_array());
    for p in friend_presences.into_iter().flatten() {
        if let Some(id) = str_of(p, "user_id").or_else(|| str_of(&p["user"], "id")) {
            presences.insert(id, Presence::from_json(p));
        }
    }

    let folders = d["user_settings"]["guild_folders"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|f| GuildFolder {
                    id: match &f["id"] {
                        Value::Number(n) => Some(n.to_string()),
                        Value::String(s) => Some(s.clone()),
                        _ => None,
                    },
                    name: str_of(f, "name").filter(|n| !n.is_empty()),
                    color: f["color"].as_u64().map(|c| c as u32),
                    guild_ids: f["guild_ids"]
                        .as_array()
                        .map(|ids| ids.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();

    let mut mutes = MuteSettings::default();
    let entries = d["user_guild_settings"]["entries"].as_array().or_else(|| d["user_guild_settings"].as_array());
    for e in entries.into_iter().flatten() {
        let Some(gid) = str_of(e, "guild_id") else { continue };
        if e["muted"].as_bool() == Some(true) {
            mutes.guilds.push(gid.clone());
        }
        if e["suppress_everyone"].as_bool() == Some(true) {
            mutes.suppress_everyone.push(gid.clone());
        }
        if let Some(n) = e["message_notifications"].as_u64().filter(|n| *n < 3) {
            mutes.notify.insert(gid.clone(), n as u8);
        }
        for o in e["channel_overrides"].as_array().into_iter().flatten() {
            if let (Some(c), Some(n)) = (str_of(o, "channel_id"), o["message_notifications"].as_u64().filter(|n| *n < 3)) {
                mutes.notify.insert(c, n as u8);
            }
            if o["muted"].as_bool() == Some(true) {
                if let Some(c) = str_of(o, "channel_id") {
                    mutes.channels.push(c);
                }
            }
        }
    }

    ReadyData { me: me.clone(), guilds, dms, read_states, relationships, presences, folders, mutes }
}

fn dispatch(kind: &str, d: &Value, n: &Notifier, s: &mut Session) {
    match kind {
        "READY" => {
            s.session_id = str_of(d, "session_id");
            if let Ok(mut g) = SESSION_ID.lock() {
                g.clone_from(&s.session_id);
            }
            s.resume_url = str_of(d, "resume_gateway_url");
            let Some(me) = User::from_json(&d["user"]) else { return };
            s.me = me.id.clone();
            if let Ok(mut g) = ME_ID.lock() {
                g.clone_from(&me.id);
            }
            crate::video::set_premium(me.premium_type);
            n.send(Event::Ready(Box::new(parse_ready(d, &me))));
            for g in d["guilds"].as_array().into_iter().flatten() {
                let gid = g["id"].as_str();
                for v in g["voice_states"].as_array().into_iter().flatten() {
                    if let Some(vs) = VoiceState::from_json(v, gid) {
                        n.send(Event::VoiceState(vs));
                    }
                }
            }
        }
        "RESUMED" => n.send(Event::Status(String::new())),
        "VOICE_CHANNEL_EFFECT_SEND" => {
            // Someone played a soundboard sound in our voice channel: fetch it and play it.
            if let Some(id) = crate::ui::vc_more::sound_id(d) {
                let volume = d["sound_volume"].as_f64().unwrap_or(1.0) as f32;
                tokio::spawn(async move {
                    let got = http_client().get(format!("https://cdn.discordapp.com/soundboard-sounds/{id}")).send().await;
                    if let Ok(resp) = got {
                        if let Ok(bytes) = resp.bytes().await {
                            // Sounds are small; ignore anything that isn't.
                            if bytes.len() <= 2 * 1024 * 1024 {
                                voice_send(crate::voice::VoiceCmd::PlaySound { bytes: bytes.to_vec(), volume: volume.clamp(0.0, 1.0) });
                            }
                        }
                    }
                });
            }
        }
        "VOICE_STATE_UPDATE" => {
            let Some(vs) = VoiceState::from_json(d, None) else { return };
            if vs.user_id == s.me {
                let ours = s.session_id.as_deref() == Some(vs.session_id.as_str());
                if ours {
                    voice_send(crate::voice::VoiceCmd::StateUpdate {
                        session_id: vs.session_id.clone(),
                        channel_id: vs.channel_id.clone(),
                    });
                } else if vs.channel_id.is_some() {
                    // You joined voice from another device, which takes over this one.
                    voice_send(crate::voice::VoiceCmd::StateUpdate { session_id: vs.session_id.clone(), channel_id: None });
                }
            }
            n.send(Event::VoiceState(vs));
        }
        "VOICE_SERVER_UPDATE" => {
            if let Some(token) = str_of(d, "token") {
                voice_send(crate::voice::VoiceCmd::ServerUpdate { token, endpoint: str_of(d, "endpoint") });
            }
        }
        "STREAM_CREATE" if is_watched(d) => {
            if let Some(rtc_server_id) = id_of(&d["rtc_server_id"]) {
                voice_send(crate::voice::VoiceCmd::WatchCreate { rtc_server_id, rtc_channel_id: id_of(&d["rtc_channel_id"]) });
            }
        }
        "STREAM_SERVER_UPDATE" if is_watched(d) => {
            if let Some(token) = str_of(d, "token") {
                voice_send(crate::voice::VoiceCmd::WatchServer { token, endpoint: str_of(d, "endpoint") });
            }
        }
        "STREAM_DELETE" if is_watched(d) => {
            stop_watching();
            voice_send(crate::voice::VoiceCmd::WatchEnd);
        }
        "STREAM_CREATE" if is_my_stream(d) => {
            if let Some(rtc_server_id) = id_of(&d["rtc_server_id"]) {
                voice_send(crate::voice::VoiceCmd::StreamCreate { rtc_server_id, rtc_channel_id: id_of(&d["rtc_channel_id"]) });
            }
        }
        "STREAM_SERVER_UPDATE" if is_my_stream(d) => {
            if let Some(token) = str_of(d, "token") {
                voice_send(crate::voice::VoiceCmd::StreamServer { token, endpoint: str_of(d, "endpoint") });
            }
        }
        "STREAM_DELETE" if is_my_stream(d) => {
            if let Ok(mut k) = STREAM_KEY.lock() {
                *k = None;
            }
            voice_send(crate::voice::VoiceCmd::StreamEnd);
            let reason = d["reason"].as_str().unwrap_or("");
            if !reason.is_empty() && reason != "user_requested" {
                n.send(Event::Voice(crate::voice::VoiceEvent::Notice(format!("Your stream ended ({}).", reason.replace('_', " ")))));
            }
        }
        "GUILD_CREATE" | "GUILD_UPDATE" => {
            if let Some(g) = Guild::from_json(d, &s.me, None) {
                n.send(Event::GuildCreate(g));
            }
            let gid = d["id"].as_str();
            for v in d["voice_states"].as_array().into_iter().flatten() {
                if let Some(vs) = VoiceState::from_json(v, gid) {
                    n.send(Event::VoiceState(vs));
                }
            }
        }
        "CALL_CREATE" | "CALL_UPDATE" | "CALL_DELETE" => {
            if let Some(channel_id) = str_of(d, "channel_id") {
                let ringing = d["ringing"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
                n.send(Event::Call { channel_id, ringing, ended: kind == "CALL_DELETE" });
            }
        }
        "GUILD_DELETE" => {
            if d["unavailable"].as_bool() != Some(true) {
                if let Some(id) = str_of(d, "id") {
                    n.send(Event::GuildRemove { id, kicked: true });
                }
            }
        }
        "CHANNEL_CREATE" | "CHANNEL_UPDATE" => {
            if let Some(c) = Channel::from_json(d, None, &HashMap::new()) {
                n.send(Event::ChannelUpsert(c));
            }
        }
        "CHANNEL_DELETE" => {
            if let Some(c) = Channel::from_json(d, None, &HashMap::new()) {
                n.send(Event::ChannelDelete(c));
            }
        }
        "THREAD_CREATE" | "THREAD_UPDATE" => {
            if let Some(thread) = Channel::from_json(d, None, &HashMap::new()) {
                let created = kind == "THREAD_CREATE" && d["newly_created"].as_bool().unwrap_or(false);
                n.send(Event::ThreadUpsert { thread, created });
            }
        }
        "THREAD_DELETE" => {
            if let Some(id) = str_of(d, "id") {
                n.send(Event::ThreadDelete { id });
            }
        }
        "THREAD_LIST_SYNC" => {
            let Some(guild_id) = str_of(d, "guild_id") else { return };
            // Which of these you're in comes separately.
            let mine: HashMap<&str, u64> = d["members"]
                .as_array()
                .map(|a| a.iter().filter_map(|m| Some((m["id"].as_str()?, m["flags"].as_u64().unwrap_or(0)))).collect())
                .unwrap_or_default();
            let threads = d["threads"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| Channel::from_json(t, Some(&guild_id), &HashMap::new()))
                        .map(|mut t| {
                            if let Some(flags) = mine.get(t.id.as_str()) {
                                t.joined = true;
                                t.notify_flags = *flags;
                            }
                            t
                        })
                        .collect()
                })
                .unwrap_or_default();
            let channel_ids = d["channel_ids"].as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_owned)).collect());
            n.send(Event::ThreadSync { guild_id, channel_ids, threads });
        }
        "THREAD_MEMBER_UPDATE" => {
            if let Some(thread_id) = str_of(d, "id") {
                n.send(Event::ThreadMember { thread_id, joined: true, flags: d["flags"].as_u64() });
            }
        }
        "THREAD_MEMBERS_UPDATE" => {
            let Some(thread_id) = str_of(d, "id") else { return };
            if let Some(count) = d["member_count"].as_u64() {
                n.send(Event::ThreadMemberCount { thread_id: thread_id.clone(), count });
            }
            let added = d["added_members"].as_array().is_some_and(|a| a.iter().any(|m| m["user_id"].as_str() == Some(&s.me)));
            let removed = d["removed_member_ids"].as_array().is_some_and(|a| a.iter().any(|m| m.as_str() == Some(&s.me)));
            if added || removed {
                n.send(Event::ThreadMember { thread_id, joined: added, flags: None });
            }
        }
        "CHANNEL_PINS_UPDATE" => {
            if let Some(channel_id) = str_of(d, "channel_id") {
                n.send(Event::PinsChanged { channel_id });
            }
        }
        "MESSAGE_ACK" => {
            if let (Some(channel_id), Some(message_id)) = (str_of(d, "channel_id"), str_of(d, "message_id")) {
                n.send(Event::Acked { channel_id, message_id, mentions: d["mention_count"].as_u64().unwrap_or(0) as u32 });
            }
        }
        "GUILD_EMOJIS_UPDATE" | "GUILD_STICKERS_UPDATE" => {
            let Some(guild_id) = str_of(d, "guild_id") else { return };
            // Reuse the server parser for the two lists.
            let parsed = Guild::from_json(&json!({ "id": guild_id, "emojis": d["emojis"], "stickers": d["stickers"] }), &s.me, None);
            let Some(g) = parsed else { return };
            n.send(Event::GuildExpressions {
                guild_id,
                emojis: d["emojis"].is_array().then_some(g.emojis),
                stickers: d["stickers"].is_array().then_some(g.stickers),
            });
        }
        "GUILD_ROLE_CREATE" | "GUILD_ROLE_UPDATE" => {
            let Some(guild_id) = str_of(d, "guild_id") else { return };
            let parsed = Guild::from_json(&json!({ "id": guild_id, "roles": [d["role"]] }), &s.me, None);
            if let Some(role) = parsed.and_then(|g| g.roles.into_iter().next()) {
                n.send(Event::RoleUpsert { guild_id, role });
            }
        }
        "GUILD_ROLE_DELETE" => {
            if let (Some(guild_id), Some(role_id)) = (str_of(d, "guild_id"), str_of(d, "role_id")) {
                n.send(Event::RoleDelete { guild_id, role_id });
            }
        }
        "USER_GUILD_SETTINGS_UPDATE" => {
            if let Some(guild_id) = str_of(d, "guild_id") {
                n.send(Event::ChannelNotify { guild_id, data: d.clone() });
            }
        }
        "MESSAGE_CREATE" => {
            if let Some(m) = Message::from_json(d) {
                n.send(Event::MessageCreate(m));
            }
        }
        "MESSAGE_UPDATE" => n.send(Event::MessageUpdate(d.clone())),
        "MESSAGE_DELETE" => {
            if let (Some(channel_id), Some(id)) = (str_of(d, "channel_id"), str_of(d, "id")) {
                n.send(Event::MessageDelete { channel_id, id });
            }
        }
        "MESSAGE_DELETE_BULK" => {
            if let Some(channel_id) = str_of(d, "channel_id") {
                for id in d["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str()) {
                    n.send(Event::MessageDelete { channel_id: channel_id.clone(), id: id.to_owned() });
                }
            }
        }
        "MESSAGE_REACTION_ADD" | "MESSAGE_REACTION_REMOVE" => {
            if let (Some(channel_id), Some(message_id), Some(user_id)) =
                (str_of(d, "channel_id"), str_of(d, "message_id"), str_of(d, "user_id"))
            {
                let emoji = ReactionEmoji::from_json(&d["emoji"]);
                n.send(if kind == "MESSAGE_REACTION_ADD" {
                    Event::ReactionAdd { channel_id, message_id, emoji, user_id }
                } else {
                    Event::ReactionRemove { channel_id, message_id, emoji, user_id }
                });
            }
        }
        "TYPING_START" => {
            if let (Some(channel_id), Some(user_id)) = (str_of(d, "channel_id"), str_of(d, "user_id")) {
                if user_id != s.me {
                    let name = str_of(&d["member"], "nick")
                        .or_else(|| User::from_json(&d["member"]["user"]).map(|u| u.display_name().to_owned()));
                    n.send(Event::Typing { channel_id, user_id, name });
                }
            }
        }
        "PRESENCE_UPDATE" => {
            if let Some(user_id) = str_of(&d["user"], "id") {
                n.send(Event::PresenceUpdate { user_id, presence: Presence::from_json(d) });
            }
        }
        "RELATIONSHIP_ADD" => {
            if let Some(user) = User::from_json(&d["user"]) {
                n.send(Event::RelationshipAdd(Relationship {
                    user,
                    kind: d["type"].as_u64().unwrap_or(0) as u8,
                    since: str_of(d, "since"),
                }));
            }
        }
        "RELATIONSHIP_REMOVE" => {
            if let Some(user_id) = str_of(d, "id") {
                n.send(Event::RelationshipRemove { user_id, kind: d["type"].as_u64().unwrap_or(0) as u8 });
            }
        }
        "GUILD_MEMBER_UPDATE" => {
            if let (Some(guild_id), Some(user_id)) = (str_of(d, "guild_id"), str_of(&d["user"], "id")) {
                let roles = d["roles"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|r| r.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default();
                n.send(Event::GuildMemberUpdate { guild_id, user_id, roles, nick: str_of(d, "nick") });
            }
        }
        "INTERACTION_SUCCESS" => {
            if let Some(nonce) = str_of(d, "nonce") {
                n.send(Event::InteractionDone { nonce });
            }
        }
        "INTERACTION_FAILURE" => {
            let nonce = str_of(d, "nonce").unwrap_or_default();
            n.send(Event::InteractionFailed { nonce, reason: "The application did not respond.".into() });
        }
        "INTERACTION_MODAL_CREATE" => n.send(Event::InteractionModal(d.clone())),
        "APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE" => {
            let choices = d["choices"]
                .as_array()
                .map(|a| a.iter().filter_map(|c| Some((str_of(c, "name")?, c["value"].clone()))).collect())
                .unwrap_or_default();
            n.send(Event::Autocomplete { nonce: str_of(d, "nonce").unwrap_or_default(), choices });
        }
        "GUILD_MEMBER_LIST_UPDATE" => {
            let Some(guild_id) = str_of(d, "guild_id") else { return };
            let ops = d["ops"].as_array().map(|a| a.iter().filter_map(parse_list_op).collect()).unwrap_or_default();
            n.send(Event::MemberList {
                guild_id,
                online: d["online_count"].as_u64().unwrap_or(0),
                total: d["member_count"].as_u64().unwrap_or(0),
                ops,
            });
        }
        _ => {}
    }
}

fn parse_list_op(o: &Value) -> Option<ListOp> {
    let range = |o: &Value| -> (usize, usize) {
        let r = &o["range"];
        (r[0].as_u64().unwrap_or(0) as usize, r[1].as_u64().unwrap_or(0) as usize)
    };
    match o["op"].as_str()? {
        "SYNC" => Some(ListOp::Sync {
            start: range(o).0,
            items: o["items"].as_array()?.iter().filter_map(MemberItem::from_json).collect(),
        }),
        "INSERT" => Some(ListOp::Insert { index: o["index"].as_u64()? as usize, item: MemberItem::from_json(&o["item"])? }),
        "UPDATE" => Some(ListOp::Update { index: o["index"].as_u64()? as usize, item: MemberItem::from_json(&o["item"])? }),
        "DELETE" => Some(ListOp::Delete { index: o["index"].as_u64()? as usize }),
        "INVALIDATE" => {
            let (start, end) = range(o);
            Some(ListOp::Invalidate { start, end })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notifier() -> (Notifier, std::sync::mpsc::Receiver<Event>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (Notifier { tx, ctx: egui::Context::default() }, rx)
    }

    #[test]
    fn ready_parses_servers_dms_permissions_unreads_friends_folders_mutes() {
        let ready = json!({
            "session_id": "abc", "resume_gateway_url": "wss://resume.example",
            "user": { "id": "10", "username": "me", "global_name": "Me" },
            "users": [{ "id": "20", "username": "friend" }],
            "guilds": [{
                "id": "100", "name": "Rust Fans", "icon": null, "owner_id": "99", "member_count": 42,
                "roles": [
                    { "id": "100", "name": "@everyone", "permissions": "1024", "position": 0, "color": 0 },
                    { "id": "300", "name": "Mods", "permissions": "0", "position": 1, "color": 16711680, "hoist": true }
                ],
                "channels": [
                    { "id": "201", "type": 4, "name": "Text", "position": 0 },
                    { "id": "202", "type": 0, "name": "general", "position": 0, "parent_id": "201", "last_message_id": "900" },
                    { "id": "203", "type": 0, "name": "secret", "position": 1, "parent_id": "201",
                      "permission_overwrites": [{ "id": "100", "type": 0, "allow": "0", "deny": "1024" }] }
                ]
            }, { "id": "101", "unavailable": true }],
            "merged_members": [[{ "user_id": "10", "roles": ["300"] }]],
            "private_channels": [{ "id": "400", "type": 1, "recipient_ids": ["20"], "last_message_id": "950" }],
            "read_state": { "entries": [{ "id": "202", "last_message_id": "800", "mention_count": 2 }] },
            "relationships": [{ "id": "20", "type": 1, "user_id": "20" }],
            "merged_presences": { "friends": [{ "user_id": "20", "status": "idle", "client_status": { "mobile": "idle" } }] },
            "user_settings": { "guild_folders": [{ "id": 5, "name": "Fun", "color": 255, "guild_ids": ["100"] }] },
            "user_guild_settings": { "entries": [{ "guild_id": "100", "muted": true, "channel_overrides": [{ "channel_id": "203", "muted": true }] }] }
        });
        let (n, rx) = notifier();
        let mut s = Session::default();
        dispatch("READY", &ready, &n, &mut s);
        assert_eq!(s.session_id.as_deref(), Some("abc"));
        let Ok(Event::Ready(r)) = rx.try_recv() else { panic!("no READY event") };
        assert_eq!(r.me.display_name(), "Me");
        assert_eq!(r.guilds.len(), 1, "unavailable server is skipped until GUILD_CREATE");
        let g = &r.guilds[0];
        assert_eq!(g.member_count, Some(42));
        let general = g.channels.iter().find(|c| c.name == "general").unwrap();
        let secret = g.channels.iter().find(|c| c.name == "secret").unwrap();
        assert!(g.can_view("10", general));
        assert!(!g.can_view("10", secret), "hidden channel must not show");
        assert_eq!(g.role_color(&["300".into()]), Some(0xFF0000));
        assert_eq!(r.dms[0].dm_title(), "friend");
        let rs = &r.read_states["202"];
        assert!(general.last_message() > rs.last_read && rs.mentions == 2);
        assert_eq!(r.relationships[0].user.username, "friend");
        assert_eq!(r.presences["20"].status, "idle");
        assert!(r.presences["20"].mobile);
        assert_eq!(r.folders[0].name.as_deref(), Some("Fun"));
        assert_eq!(r.folders[0].guild_ids, vec!["100".to_string()]);
        assert!(r.mutes.guilds.contains(&"100".to_string()));
        assert!(r.mutes.channels.contains(&"203".to_string()));
    }

    #[test]
    fn message_parses_reply_mentions_reactions_and_attachments() {
        let m = Message::from_json(&json!({
            "id": "1", "channel_id": "2", "content": "hi <@10>", "timestamp": "2026-12-08T10:00:00+00:00",
            "author": { "id": "20", "username": "friend" },
            "member": { "nick": "Buddy", "roles": ["300"] },
            "mentions": [{ "id": "10", "username": "me" }],
            "attachments": [{ "filename": "a.png", "url": "https://cdn.example/a.png", "size": 5, "content_type": "image/png" }],
            "message_reference": { "message_id": "0", "channel_id": "2" },
            "referenced_message": { "content": "earlier", "timestamp": "2026-12-08T09:00:00+00:00", "author": { "id": "10", "username": "me" } },
            "reactions": [{ "emoji": { "id": null, "name": "🔥" }, "count": 3, "me": true }],
            "edited_timestamp": null, "type": 19, "nonce": "123"
        }))
        .unwrap();
        assert_eq!(m.author_name(), "Buddy");
        assert!(m.mentions_user("10", &[]));
        assert!(m.attachments[0].is_image());
        assert_eq!(m.reply_to.as_ref().unwrap().1, "earlier");
        assert_eq!(m.reply_id.as_deref(), Some("0"));
        assert_eq!(m.reactions[0].count, 3);
        assert!(m.reactions[0].me);
        assert_eq!(m.nonce.as_deref(), Some("123"));
        assert!(!m.edited);
    }

    #[test]
    fn thread_events_parse() {
        let (n, rx) = notifier();
        let mut s = Session { me: "10".into(), ..Default::default() };
        let meta = json!({ "archived": false, "locked": true, "auto_archive_duration": 1440 });
        let t = |id: &str| json!({ "id": id, "type": 11, "name": "fix it", "parent_id": "5", "owner_id": "20", "message_count": 7, "member_count": 3, "thread_metadata": meta, "applied_tags": ["t1"], "flags": 2 });
        dispatch("THREAD_LIST_SYNC", &json!({ "guild_id": "1", "channel_ids": ["5"], "threads": [t("50"), t("51")], "members": [{ "id": "51", "user_id": "10", "flags": 4 }] }), &n, &mut s);
        let Ok(Event::ThreadSync { guild_id, channel_ids, threads }) = rx.try_recv() else { panic!() };
        assert_eq!((guild_id.as_str(), channel_ids), ("1", Some(vec!["5".to_string()])));
        assert!(!threads[0].joined && threads[1].joined);
        assert_eq!(threads[1].notify_flags, THREAD_ONLY_MENTIONS);
        assert!(threads[0].is_thread() && threads[0].is_text_like() && threads[0].locked() && threads[0].pinned_post());
        assert_eq!((threads[0].message_count, threads[0].applied_tags.len()), (7, 1));
        assert_eq!(threads[0].guild_id.as_deref(), Some("1"));

        dispatch("THREAD_MEMBERS_UPDATE", &json!({ "id": "50", "guild_id": "1", "member_count": 4, "added_members": [{ "user_id": "10" }] }), &n, &mut s);
        assert!(matches!(rx.try_recv(), Ok(Event::ThreadMemberCount { count: 4, .. })));
        assert!(matches!(rx.try_recv(), Ok(Event::ThreadMember { joined: true, .. })));
        dispatch("THREAD_MEMBERS_UPDATE", &json!({ "id": "50", "guild_id": "1", "member_count": 3, "removed_member_ids": ["10"] }), &n, &mut s);
        rx.try_recv().ok();
        assert!(matches!(rx.try_recv(), Ok(Event::ThreadMember { joined: false, .. })));
        dispatch("THREAD_DELETE", &json!({ "id": "50", "guild_id": "1", "parent_id": "5", "type": 11 }), &n, &mut s);
        assert!(matches!(rx.try_recv(), Ok(Event::ThreadDelete { id }) if id == "50"));
        dispatch("MESSAGE_ACK", &json!({ "channel_id": "5", "message_id": "9", "mention_count": 2 }), &n, &mut s);
        assert!(matches!(rx.try_recv(), Ok(Event::Acked { mentions: 2, .. })));
    }

    #[test]
    fn forum_tags_stickers_and_message_threads_parse() {
        let g = Guild::from_json(
            &json!({ "id": "1", "stickers": [{ "id": "8", "name": "wave", "format_type": 4 }],
                "roles": [{ "id": "1", "name": "@everyone", "permissions": "1024" }], "members": [{ "user": { "id": "10" }, "roles": [] }],
                "channels": [{ "id": "5", "type": 15, "name": "help", "flags": 16, "default_sort_order": 1, "default_forum_layout": 2,
                    "default_reaction_emoji": { "emoji_id": null, "emoji_name": "👍" },
                    "available_tags": [{ "id": "t1", "name": "Solved", "moderated": true, "emoji_id": null, "emoji_name": "✅" }, { "id": "t2", "name": "Bug" }] }],
                "threads": [{ "id": "50", "type": 11, "parent_id": "5", "thread_metadata": {}, "member": { "flags": 2 } },
                            { "id": "51", "type": 12, "parent_id": "5", "thread_metadata": {} }] }),
            "10",
            None,
        )
        .unwrap();
        let forum = &g.channels[0];
        assert!(forum.is_forum() && !forum.is_text_like() && forum.flags & CH_FLAG_REQUIRE_TAG != 0);
        assert_eq!(forum.tags[0].emoji.as_ref().unwrap().name, "✅");
        assert!(forum.tags[0].moderated && forum.tags[1].emoji.is_none());
        assert_eq!((forum.default_sort, forum.default_layout), (Some(1), 2));
        assert_eq!(forum.default_reaction.as_ref().unwrap().name, "👍");
        assert!(g.stickers[0].url(160).unwrap().contains(".gif"));
        assert!(g.threads[0].joined);
        assert!(g.can_view("10", &g.threads[0]), "thread follows its channel");
        assert!(!g.can_view("10", &g.threads[1]), "private thread you're not in stays hidden");

        let m = Message::from_json(&json!({ "id": "50", "channel_id": "5", "guild_id": "1", "author": { "id": "2" }, "pinned": true,
            "sticker_items": [{ "id": "9", "name": "hi", "format_type": 3 }],
            "thread": { "id": "50", "type": 11, "name": "talk", "parent_id": "5", "message_count": 3, "thread_metadata": { "archived": true } } }))
        .unwrap();
        assert!(m.pinned && m.thread.as_ref().unwrap().archived());
        assert!(m.stickers[0].url(160).is_none());
        let m = Message::from_json(&json!({ "id": "1", "channel_id": "5", "author": { "id": "2" } })).unwrap();
        assert!(m.thread.is_none());
    }

    #[test]
    fn member_list_ops_parse() {
        let (n, rx) = notifier();
        let mut s = Session::default();
        dispatch(
            "GUILD_MEMBER_LIST_UPDATE",
            &json!({
                "guild_id": "1", "online_count": 5, "member_count": 9,
                "ops": [{ "op": "SYNC", "range": [0, 99], "items": [
                    { "group": { "id": "online", "count": 1 } },
                    { "member": { "user": { "id": "20", "username": "friend" }, "roles": [], "presence": { "status": "dnd", "client_status": { "desktop": "dnd" } } } }
                ] }]
            }),
            &n,
            &mut s,
        );
        let Ok(Event::MemberList { online, total, ops, .. }) = rx.try_recv() else { panic!() };
        assert_eq!((online, total), (5, 9));
        let ListOp::Sync { items, .. } = &ops[0] else { panic!() };
        assert!(matches!(&items[1], MemberItem::Member { presence, .. } if presence.status == "dnd" && presence.desktop));
    }

    /// Talks to the real Discord gateway with a made-up token and checks
    /// the app treats the rejection as "sign in again" instead of retrying forever.
    #[tokio::test]
    #[ignore = "needs internet; run with --ignored"]
    async fn live_gateway_rejects_bad_token() {
        let (n, rx) = notifier();
        let (_tx, out) = tokio::sync::mpsc::unbounded_channel();
        let r = tokio::time::timeout(Duration::from_secs(30), gateway_loop("not-a-real-token".into(), n, out)).await;
        let events: Vec<String> = rx
            .try_iter()
            .map(|e| match e {
                Event::Status(s) => format!("status: {s}"),
                Event::Fatal(s) => format!("fatal: {s}"),
                _ => "other".into(),
            })
            .collect();
        println!("events: {events:#?}");
        assert!(r.is_ok(), "gateway loop should stop by itself");
        assert!(events.iter().any(|e| e.starts_with("fatal")), "expected a sign-in-again error");
    }

    #[tokio::test]
    #[ignore = "needs internet; run with --ignored"]
    async fn rest_reports_bad_token_readably() {
        let http = Http::new("not-a-real-token".into());
        let err = http.request(reqwest::Method::GET, "/users/@me", None).await.unwrap_err();
        println!("rest said: {err}");
        assert!(err.to_string().contains("401"));
    }
}

#[cfg(test)]
mod translate_tests {
    use super::parse_translation;
    use serde_json::json;

    #[test]
    fn the_translators_answer_is_joined_up() {
        let v = json!([[["Hello ", "Hola ", null], ["world", "mundo", null]], null, "es"]);
        assert_eq!(parse_translation(&v), Some(("Hello world".to_owned(), "es".to_owned())));
        assert_eq!(parse_translation(&json!({ "error": 1 })), None);
        assert_eq!(parse_translation(&json!([[], null, "es"])), None);
    }
}
