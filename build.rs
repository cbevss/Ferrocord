// Embed the app icon in Ferrocord.exe so Explorer and a pinned taskbar
// shortcut show it (Windows reads it from the exe, not the running window).
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Ferrocord");
        res.set("FileDescription", "Ferrocord");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Couldn't embed the app icon: {e}");
        }
    }
}
