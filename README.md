# Ferrocord

A lightweight Discord client written in Rust (egui + OpenGL). It looks and
works like the Discord desktop app, with your real account, servers, channels
and DMs, and Vencord's plugins rebuilt natively. It also comes with its own
set of themes.

> **Heads-up:** Discord's Terms of Service don't allow third-party clients.
> Using this can get your account banned. You use it at your own risk.

## How light is it?

Measured on this PC, Ferrocord's release build sitting idle:

| | Memory (working set) | CPU when idle |
|---|---|---|
| Ferrocord | ~120 MB, 1 process | ~0% (it only redraws when something changes) |
| Discord desktop | ~1.2 GB across 6 processes | — |

## Install

Download **Ferrocord-Setup.exe** from the
[latest release](https://github.com/cbevss/Ferrocord/releases/latest) and run
it. It installs for your Windows user only (no admin prompt) and adds
Ferrocord to the Start menu, so Windows search finds it as "Ferrocord".
Uninstall it from Settings → Apps like any other app.

**Updates are automatic.** An installed Ferrocord checks GitHub every few
hours, downloads a new version in the background and shows a green arrow in
the title bar. Click it to restart into the new version, or it installs when
you next close Ferrocord. You can turn this off or check by hand in
Settings → About. `Ferrocord-Portable.exe` runs without installing but
doesn't update itself.

## Build it yourself

```
cargo build --release
```

Building needs the Visual Studio C++ Build Tools with CMake, which compile
the Opus voice codec and the OpenH264 video encoder. `.cargo/config.toml`
points at the CMake that comes with the Build Tools.

To look around without signing in: `Ferrocord.exe --demo` (made-up servers
and people, no network except images). Add `--theme Nightfall` (or any theme
name) to try a theme for one run without changing your saved choice.

## Sign in

- **Passkey**: "Sign in with a passkey" opens the Windows passkey prompt
  (Windows Hello, your phone, or a security key). No email or password.
  You first need a passkey on your account: in Discord, User Settings → My
  Account → Security Keys.
- **Email + password**, then your 2FA step if you use it: an authenticator
  code, a backup code, or "Use security key or passkey".
- **Token**: if Discord asks for a captcha (this app can't show one), use
  "Sign in with a token instead".
- **Stay signed in** saves your session in Windows Credential Manager, not
  in a plain file. **Log Out** (Settings → Log Out) deletes it and also ends
  the session on Discord's side.
- Developers can also set the `DISCORD_TOKEN` environment variable.

## Looks like Discord

- Same layout: server rail with folders, unread pills and mention badges;
  channel list with categories; chat; member list with role groups; floating
  account panel; custom title bar.
- Friends page (Online / All / Pending / Blocked / Add Friend), DM list,
  DM profile side panel.
- Messages: grouping, replies, mentions, role colours, markdown, code blocks,
  spoilers, quotes, timestamps, embeds, attachments, reactions, Twemoji,
  custom emoji, "(edited)", typing indicator.
- Hover bar on messages, right-click menus for messages, users, servers,
  channels and images, profile popouts, image viewer, emoji picker.
- Settings screen laid out like Discord's: My Account, Devices, Friend
  Invites, Appearance, Chat, Voice & Audio, Notifications, Plugins, About.
- Slash commands from bots and apps, with option autocomplete; bot buttons,
  select menus and forms.

## Voice and screen sharing

- Click a voice channel to join. Everyone in it is listed under the channel,
  with a green ring while they talk and icons when they're muted or deafened.
- Mute and deafen from the account panel. Right-click someone in voice to
  change their volume.
- Settings → Voice & Audio: microphone and speaker, volumes, and how loud you
  need to be before your mic opens.
- Voice is end-to-end encrypted the way Discord's own apps do it (DAVE).
- **Share your screen** with the button on the voice panel. It streams your
  main monitor at up to 720p and 30 fps, Discord's limit without Nitro.
- Not yet: noise suppression, echo cancellation, camera video, watching other
  people's streams, and calls in DMs.

## Themes

Ten built-in themes of its own (Dark, Light, Nightfall, Midnight Ink, Ember,
Glacier, Sakura, Forest, Synthwave, Mocha). In Settings → Appearance you can
customise any of them or right-click one to edit a copy. Changes show live.

Nightfall and Midnight Ink use **floating panels**: the server list, channel
list, chat, member list and account panel sit on the window as separate
rounded cards with gaps between them. Nightfall also has round coloured
window buttons. Both are switches in the theme editor, so any theme can
use them.

## Vencord plugins

Settings → Plugins lists every Vencord plugin. 93 are rebuilt natively in
Rust and can be switched on and off (MessageLogger, ShowHiddenChannels,
Translate, ReverseImageSearch, oneko, PlatformIndicators, SilentTyping and
many more). Some have their own options (the gear button). Every other plugin
shows why it isn't available: built in already, needs a feature that isn't
built yet, only makes sense inside Discord's web app, or deliberately left
out (FakeNitro, SpotifyCrack). FakeNitro is left out because it gets around
what Discord charges for, and that includes stream quality above 720p 30 fps.

**Import Vencord plugin settings** (Settings → My Account) reads your local
Vencord settings file and switches on the same plugins here.

Ferrocord doesn't run Vencord's code. Each plugin's behaviour was written
again from scratch.

## Other services it contacts

Besides Discord, Ferrocord only contacts these, and only for the features
listed:

- `cdn.jsdelivr.net`: Twemoji emoji images.
- `api.github.com` and `github.com`: checking for and downloading updates,
  every few hours, only in an installed copy with **Update automatically**
  on (Settings → About).
- `translate.googleapis.com`: when you use **Translate** on a message.
- `sponsor.ajay.app`: YouTube embed titles, only if **DeArrow** is on.
- Google Lens, Bing, Yandex, TinEye: only when you pick that engine under
  **Reverse Image Search** on an image.

## Not built yet

Camera video, watching streams, DM calls, threads and forums, message search, the GIF and sticker
pickers, pinned messages, the mentions inbox, marking messages unread,
per-channel notification settings, creating or joining servers, and server
management screens. Where these would appear, the app says so instead of
pretending to work.

## Files

Settings and custom themes are saved in `%APPDATA%\Ferrocord\settings.json`.
If the app crashes, the details go to `%APPDATA%\Ferrocord\crash.txt` and the
next start tells you.

## Tests

```
cargo test                 # parsing and permission tests
cargo test -- --ignored    # live checks against Discord (no account needed)
```
