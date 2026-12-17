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
  channels, threads and images, profile popouts, image viewer.
- Threads: listed under their channel, opened beside the chat or on their
  own, with a Threads browser and a New Thread form. Forums: posts in list or
  gallery view, tags, sorting, search and New Post.
- Pinned messages, the Inbox (For You, Unreads, Mentions), per-channel and
  per-server notification settings, marking messages unread, jumping to a
  message from a reply or a result.
- Message search with a results panel, and one picker for GIFs, stickers and
  emoji above the message box.
- Creating or joining a server, inviting people, creating and deleting
  channels, editing, closing, locking and deleting threads.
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
- `translate.googleapis.com`: when you use **Translate** on a message, and for
  every message you send while the plugin's **Auto Translate** is on.
- `sponsor.ajay.app`: YouTube embed titles, only if **DeArrow** is on.
- Google Lens, Bing, Yandex, TinEye: only when you pick that engine under
  **Reverse Image Search** on an image.

## Not built yet

Video is new and has never been tried on a real call: turning on your
camera, seeing other people's cameras, and watching a Go Live stream (click
the LIVE badge of someone in your voice channel), including its sound.
If voice stops connecting, turn off "Video in calls" in Settings > Voice &
Video. Animated (Lottie) stickers are drawn by Ferrocord itself, so effects it
doesn't know yet may be missing from some stickers.

Voice also has, all untested on a real call: a right-click menu on people in
a voice channel (your own volume and mute for them; server mute, server
deafen, move and disconnect if you have the permission; on stage channels
request to speak, speak, invite to speak and move to audience), a soundboard
(send the server's and Discord's sounds, and hear sounds others play), and
bitrate and user limit in a voice channel's Edit Channel window. Not built:
echo cancellation, voice channel status text, the connection details (ping)
window, activities, and choosing a voice region.

Screen share uses the quality your account includes: 720p 30 without Nitro,
1080p 60 with Nitro. There is no way to get Nitro quality without Nitro.

User Settings has My Account, Profiles (display name, pronouns, About Me),
Authorized Apps, Devices, Connections, Friend Invites, Appearance,
Privacy & Safety and Activity Privacy (the settings Discord still accepts the
old way: message filter, DMs from server members, friend requests, activity
sharing), Accessibility, Voice & Video (noise suppression, off by default, and
push-to-talk on a key picked from a list),
Chat, Notifications, Keybinds (mute, deafen, back, forward and settings can be
re-bound), Registered Games (add a program yourself and your status shows
"Playing" while it runs; nothing is detected automatically), Streamer Mode and
Advanced. Not built: the family centre, data requests, other languages, automatic game
detection, the in-game overlay, and anything to do with payment, which
stays on discord.com.

BetterDiscord: a theme file's colours can be imported (Settings > Appearance).
BetterDiscord plugins, and themes that restyle Discord's web page, cannot run
in Ferrocord because it is not a web page.

Server Settings shows Overview (name and description can be changed), Roles
(create, edit, delete, move up and down), Emoji (upload, rename, delete), Stickers,
Invites (revoke), Bans (unban), Members (first 100; search, give roles, time
out for an hour, kick, ban) and Audit Log (last 50 changes). Right-click a
channel > Edit Permissions sets a role's allow/deny overrides for it (roles
and members, added by username). Stickers can be uploaded (PNG, APNG or GIF). Events can be viewed,
marked Interested, created, edited and cancelled. Right-click a server >
Edit Server Nickname changes your name there. Your avatar can be changed in
Settings > Profiles, and your banner too if the account has Nitro. DM calls are voice only.

The newer screens (threads, forums, pins, inbox, search, the GIF and sticker
picker, the server and channel menus, server and channel settings, events, DM
calls, video, the new settings pages, roles, emoji, members, audit log,
channel permissions) have so far only been checked with the
built-in demo data (`ferrocord --demo`), not against a real account.

## Files

Settings and custom themes are saved in `%APPDATA%\Ferrocord\settings.json`.
If the app crashes, the details go to `%APPDATA%\Ferrocord\crash.txt` and the
next start tells you.

## Tests

```
cargo test                 # parsing and permission tests
cargo test -- --ignored    # live checks against Discord (no account needed)
```
