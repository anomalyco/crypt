//! The release stamp is shared with the CLI and updater. Explorer also needs
//! a numeric VERSIONINFO tuple; its fourth component is the CI build number.
use std::env;
use winresource::{VersionInfo, WindowsResource};

pub fn embed(binary: &str, description: &str) -> Result<(), Box<dyn std::error::Error>> {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let icon = "../desktop/assets/Crypt.ico";
    println!("cargo:rerun-if-changed={icon}");
    for var in ["CRYPT_RELEASE_VERSION", "CRYPT_BUILD_NUMBER"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let version =
        env::var("CRYPT_RELEASE_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into());
    let release = version.split(['-', '+']).next().unwrap_or(&version);
    let parts = release
        .split('.')
        .map(str::parse::<u16>)
        .collect::<Result<Vec<_>, _>>()?;
    let [major, minor, patch] = parts.as_slice() else {
        return Err("expected major.minor.patch".into());
    };
    let build = env::var("CRYPT_BUILD_NUMBER")
        .ok()
        .map(|s| s.parse::<u64>())
        .transpose()?
        .unwrap_or(0);
    let number = [*major, *minor, *patch, build.min(u16::MAX.into()) as u16]
        .into_iter()
        .fold(0u64, |v, part| (v << 16) | u64::from(part));
    WindowsResource::new()
        .set_icon(icon)
        .set("ProductName", "Crypt")
        .set("CompanyName", "Anomaly Innovations, Inc.")
        .set("FileDescription", description)
        .set("OriginalFilename", &format!("{binary}.exe"))
        .set("FileVersion", &version)
        .set("ProductVersion", &version)
        .set_version_info(VersionInfo::FILEVERSION, number)
        .set_version_info(VersionInfo::PRODUCTVERSION, number)
        .compile_for(binary)?;
    Ok(())
}
