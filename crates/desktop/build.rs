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
    // Not decoration: the folder picker imports `TaskDialogIndirect`, which
    // exists only in version 6 of the common controls, and Windows hands a
    // program version 5.82 unless its manifest asks for better. Without this
    // the program does not start at all.
    resource.set_manifest_file("assets/bms.manifest");
    resource.set("ProductName", "bms");
    resource.set("FileDescription", "bms — budget");
    if let Err(error) = resource.compile() {
        // Worth stopping for: an executable with no icon is one a person
        // cannot find on their own desktop.
        panic!("could not compile the Windows resources: {error}");
    }
}
