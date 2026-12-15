#![allow(clippy::unwrap_used, clippy::expect_used, reason = "a build script stops the build with its message")]
use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=platform/network-path.c");
    // The helper ships inside the app: it must run on the app's oldest macOS, whatever this
    // Mac is (clang would otherwise target the running system), and be rebuilt when that
    // changes, since every build of the profile shares its copy in target/<profile>.
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    let minimum = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "13.0".to_owned());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("inbox-network-path");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => return,
    };
    let status = Command::new("xcrun")
        .args([
            "--sdk",
            "macosx",
            "clang",
            "-Os",
            "-fblocks",
            "-arch",
            arch,
            &format!("-mmacosx-version-min={minimum}"),
            "platform/network-path.c",
            "-framework",
            "Network",
            "-framework",
            "IOKit",
            "-o",
        ])
        .arg(&out)
        .status()
        .expect("macOS SDK for path monitor");
    assert!(status.success());
    let profile = out
        .parent()
        .and_then(|p| p.ancestors().nth(3))
        .expect("Cargo profile directory");
    std::fs::copy(&out, profile.join("inbox-network-path")).expect("install Cargo network helper");
    println!("cargo:rustc-env=INBOX_DEV_PATH_MONITOR={}", out.display());
}
