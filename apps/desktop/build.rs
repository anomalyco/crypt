#[path = "../../scripts/windows-resource.rs"]
mod windows_resource;

// Only the release workflow stamps a channel. Local, lab and debug binaries never start a checker.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    windows_resource::embed("inbox", "Crypt")?;
    for var in ["CRYPT_RELEASE_CHANNEL", "CRYPT_RELEASE_VERSION", "CRYPT_BUILD_NUMBER", "CRYPT_UPDATE_PUBLIC_KEY"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    if std::env::var_os("CARGO_FEATURE_LAB").is_some() || std::env::var("PROFILE").as_deref() != Ok("release") {
        return Ok(());
    }
    // The portable Linux packages carry winit's X11 keyboard bridge. Use RPATH so
    // its own libxcb-xkb dependency resolves too, without changing child processes.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-arg-bin=inbox=-Wl,--disable-new-dtags,-rpath,$ORIGIN/../lib/crypt");
    }
    let Ok(channel) = std::env::var("CRYPT_RELEASE_CHANNEL") else {
        return Ok(());
    };
    assert!(matches!(channel.as_str(), "stable" | "dev"), "unknown release channel");
    assert!(
        std::env::var("CRYPT_RELEASE_VERSION").is_ok_and(|v| !v.is_empty()),
        "missing release version"
    );
    assert!(
        std::env::var("CRYPT_UPDATE_PUBLIC_KEY").is_ok_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())),
        "missing Ed25519 public key"
    );
    println!("cargo:rustc-cfg=crypt_release");
    Ok(())
}
