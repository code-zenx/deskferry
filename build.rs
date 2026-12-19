//! Two jobs, both decided by the system deskferry is built for.
//!
//! - **Roles.** What a machine does follows from its system: the Mac runs the
//!   menu bar app and hosts video; Linux and Windows show the extended display
//!   and share their screen. The code says `#[cfg(video_client)]` rather than
//!   listing the systems that happen to play that role today.
//! - **GStreamer on Windows** is only needed for the extended display and
//!   View Screen, and most machines do not have it. Linked normally, deskferry.exe
//!   would refuse to start without its DLLs. Delay-loaded, they are only looked
//!   for the first time a GStreamer function is called, which
//!   `platform/windows/display.rs` does only after it has found GStreamer and
//!   loaded it.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    roles(&os);
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if os == "windows" && msvc {
        delay_load_gstreamer();
    }
}

fn roles(os: &str) {
    let mac = os == "macos";
    for (role, on) in [
        // The menu bar app and the Arrange window.
        ("app", mac),
        // Makes the extended display and shows devices' screens (View Screen).
        ("video_host", mac),
        // Shows a server's extended display and sends its own screen.
        ("video_client", !mac),
    ] {
        println!("cargo::rustc-check-cfg=cfg({role})");
        if on {
            println!("cargo::rustc-cfg={role}");
        }
    }
}

fn delay_load_gstreamer() {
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
