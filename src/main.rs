// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod camera;
mod games;
mod commands;
mod demo;
mod lottie;
mod model;
mod passkey;
mod plugins;
mod screen;
mod settings;
mod theme;
mod ui;
mod update;
mod video;
mod voice;

/// Pick the TLS crypto provider. Two are compiled in (ring through songbird's
/// HTTP client, aws-lc-rs through ours), and rustls refuses to guess, so
/// without this the first HTTPS/WSS connection panics.
fn install_tls() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

fn main() -> eframe::Result {
    install_tls();
    // CrashHandler: write panics to a file so the next start can say what happened.
    std::panic::set_hook(Box::new(|info| {
        let dir = settings::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let bt = std::backtrace::Backtrace::force_capture();
        let _ = std::fs::write(dir.join("crash.txt"), format!("{info}\n\n{bt}\n"));
        eprintln!("{info}\n{bt}");
    }));

    // One identity for the window, the Start menu shortcut and taskbar pins,
    // so Windows shows "Ferrocord" with its icon everywhere.
    #[cfg(windows)]
    unsafe {
        let id: Vec<u16> = "Ferrocord.Ferrocord\0".encode_utf16().collect();
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }

    let mut opts = ui::Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--demo" => opts.demo = true,
            "--screenshot" => opts.screenshot = args.next().map(Into::into),
            "--view" => opts.view = args.next(),
            "--theme" => opts.theme = args.next(),
            _ => {}
        }
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Ferrocord")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default())
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([940.0, 500.0])
            .with_decorations(false)
            .with_drag_and_drop(true),
        // Only redraw when something changes, so the app sits near 0% CPU when idle.
        run_and_return: false,
        // OpenGL renderer: far less GPU/driver memory than the default wgpu backend.
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("Ferrocord", options, Box::new(move |cc| Ok(Box::new(ui::FerroApp::new(cc, opts)))))
}

#[cfg(test)]
mod tests {
    /// Regression: with two TLS providers compiled in, building a TLS config
    /// panicked ("Could not automatically determine the process-level
    /// CryptoProvider"), which closed the app right after signing in.
    #[test]
    fn tls_config_builds() {
        super::install_tls();
        let _ = rustls::ClientConfig::builder();
    }
}
