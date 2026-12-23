use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo::rustc-check-cfg=cfg(simul_render_test)");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let ghostty = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Vendor/Ghostty/zig-out");
    let archive = ghostty.join("lib/libghostty.a");
    assert!(archive.is_file(), "Run scripts/build-ghostty.sh first");
    println!(
        "cargo::rerun-if-changed={}",
        ghostty.join("include/ghostty.h").display()
    );
    println!("cargo::rerun-if-changed={}", archive.display());
    println!("cargo::rerun-if-changed=native");
    for name in ["mac", "settings", "updates", "clipboard", "terminal"] {
        let object = output.join(format!("{name}.o"));
        let status = Command::new("/usr/bin/clang")
            .args([
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fobjc-arc",
                "-O2",
                "-mmacosx-version-min=14.0",
                "-I",
            ])
            .arg(ghostty.join("include"))
            .arg("-c")
            .arg(format!("native/{name}.m"))
            .arg("-o")
            .arg(&object)
            .status()
            .expect("Apple Command Line Tools are required");
        assert!(status.success(), "Failed to compile native/{name}.m");
        println!("cargo::rustc-link-arg-bin=simul={}", object.display());
    }
    println!("cargo::rustc-link-arg-bin=simul={}", archive.display());
    for name in [
        "AppKit",
        "IOSurface",
        "Metal",
        "MetalKit",
        "QuartzCore",
        "CoreText",
        "CoreFoundation",
        "IOKit",
        "AudioToolbox",
        "Carbon",
        "UserNotifications",
        "ImageIO",
        "CoreGraphics",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo::rustc-link-lib=framework={name}");
    }
    for name in ["objc", "z", "c++"] {
        println!("cargo::rustc-link-lib={name}");
    }
}
