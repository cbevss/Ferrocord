//! Auto-update from GitHub Releases.
//!
//! Every few hours (and when you press "Check for updates") this asks GitHub
//! for the latest release. If it's newer than this build it downloads
//! `Ferrocord-Setup.exe`, checks it against the published SHA-256, and keeps
//! it ready. The update is installed silently when you click the green arrow
//! in the title bar (Ferrocord restarts) or when you next close Ferrocord.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const REPO: &str = "cbevss/Ferrocord";
const ASSET: &str = "Ferrocord-Setup.exe";
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Downloading(String),
    /// Installer downloaded and verified.
    Ready { version: String, path: PathBuf },
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);
static RUNNING: AtomicBool = AtomicBool::new(false);
static INSTALLING: AtomicBool = AtomicBool::new(false);
static CTX: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);

pub fn state() -> State {
    STATE.lock().map(|s| s.clone()).unwrap_or(State::Idle)
}

fn set(s: State) {
    if let Ok(mut g) = STATE.lock() {
        *g = s;
    }
    if let Some(ctx) = CTX.lock().ok().and_then(|c| c.clone()) {
        ctx.request_repaint();
    }
}

/// Whether this build should look for updates at all (not for dev builds).
pub fn enabled() -> bool {
    cfg!(windows) && !cfg!(debug_assertions)
}

/// Installed with the installer (its uninstaller sits next to the exe).
/// Portable copies don't update themselves.
pub fn installed() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("unins000.exe").exists()))
        .unwrap_or(false)
}

/// Check now and then every few hours, in the background.
pub fn start_background(ctx: &eframe::egui::Context) {
    if let Ok(mut c) = CTX.lock() {
        *c = Some(ctx.clone());
    }
    let _ = std::thread::Builder::new().name("ferrocord-update".into()).spawn(|| {
        std::thread::sleep(Duration::from_secs(15));
        loop {
            run_check();
            if matches!(state(), State::Ready { .. }) {
                return;
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// "Check for updates" button.
pub fn check_now(ctx: &eframe::egui::Context) {
    if let Ok(mut c) = CTX.lock() {
        *c = Some(ctx.clone());
    }
    let _ = std::thread::Builder::new().name("ferrocord-update-now".into()).spawn(run_check);
}

fn run_check() {
    if matches!(state(), State::Ready { .. }) || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    set(State::Checking);
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
        .and_then(|rt| rt.block_on(check()));
    match result {
        Ok(Some((version, path))) => set(State::Ready { version, path }),
        Ok(None) => set(State::UpToDate),
        Err(e) => set(State::Failed(e)),
    }
    RUNNING.store(false, Ordering::SeqCst);
}

/// "1.2.3" or "v1.2.3" -> (1, 2, 3).
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

async fn check() -> Result<Option<(String, PathBuf)>, String> {
    let http = reqwest::Client::builder()
        .user_agent("Ferrocord-Updater")
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let rel: serde_json::Value = http
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Couldn't reach GitHub.".to_string())?
        .error_for_status()
        .map_err(|e| format!("GitHub said {}", e.status().map(|s| s.to_string()).unwrap_or_default()))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let tag = rel["tag_name"].as_str().unwrap_or_default().to_owned();
    if !is_newer(&tag, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    let asset_url = |name: &str| {
        rel["assets"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["name"].as_str() == Some(name)))
            .and_then(|x| x["browser_download_url"].as_str())
            .map(str::to_owned)
    };
    let (Some(exe_url), Some(sum_url)) = (asset_url(ASSET), asset_url(&format!("{ASSET}.sha256"))) else {
        return Err(format!("Release {tag} has no installer."));
    };
    set(State::Downloading(version.clone()));
    let sum = http.get(sum_url).send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;
    let want = sum.split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
    let bytes = http
        .get(exe_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Couldn't download the update.".to_string())?
        .bytes()
        .await
        .map_err(|_| "The update download was cut off.".to_string())?;
    let got = sha256_hex(&bytes);
    if want.len() != 64 || got != want {
        return Err("The downloaded update didn't match its checksum, so it wasn't kept.".into());
    }
    let path = std::env::temp_dir().join(format!("Ferrocord-Setup-{version}.exe"));
    std::fs::write(&path, &bytes).map_err(|e| format!("Couldn't save the update: {e}"))?;
    Ok(Some((version, path)))
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Run the downloaded installer silently. With `relaunch`, the installer
/// starts the new Ferrocord when it's done. Returns false if there's nothing
/// to install or it couldn't start.
pub fn install(relaunch: bool) -> bool {
    let State::Ready { path, .. } = state() else { return false };
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return false;
    }
    let mut cmd = std::process::Command::new(&path);
    cmd.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    if !relaunch {
        cmd.arg("/NORELAUNCH");
    }
    cmd.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("0.2"), Some((0, 2, 0)));
        assert_eq!(parse_version("v1.0.0-beta.1"), Some((1, 0, 0)));
        assert_eq!(parse_version("nope"), None);
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn hashes_sha256() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
