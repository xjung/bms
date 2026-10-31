//! What has to happen before and after the desktop app is compiled.
//!
//! One thing cargo cannot work out on its own: the icon has to be compiled
//! into the executable.
//!
//! `winresource` does that with `rc.exe` on Windows, and with `llvm-rc` when
//! the build is a cross-compile — which is the one from this repository, so the
//! LLVM that `cargo xwin` needs anyway covers this too.

use std::env;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    println!("cargo::rerun-if-changed=assets/bms.ico");
    println!("cargo::rerun-if-changed=assets/bms.manifest");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/bms.ico");
    resource.set_manifest_file("assets/bms.manifest");
    resource.set("ProductName", "bms");
    resource.set("FileDescription", "bms — budget");
    if let Err(error) = resource.compile() {
        panic!("could not compile the Windows resources: {error}");
    }
}
