//! On Windows, GStreamer is only needed for the extended display and View
//! Screen, and most machines do not have it. Linked normally, glide.exe would
//! refuse to start without its DLLs. Delay-loaded, they are only looked for
//! the first time a GStreamer function is called, which `display_windows.rs`
//! does only after it has found GStreamer and loaded it.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !(windows && msvc) {
        return;
    }
    for dll in [
        "gstreamer-1.0-0.dll",
        "gstapp-1.0-0.dll",
        "gobject-2.0-0.dll",
        "glib-2.0-0.dll",
    ] {
        println!("cargo::rustc-link-arg=/DELAYLOAD:{dll}");
    }
    println!("cargo::rustc-link-arg=delayimp.lib");
}
