use std::{env, path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    // Stamped releases and Studio source archives need no Git checkout. For ordinary cargo
    // builds watch the actual worktree HEAD and branch, so a commit refreshes --version.
    let mut build = env::var("CRYPT_BUILD_NUMBER").ok();
    let mut commit = env::var("CRYPT_RELEASE_COMMIT").ok();
    for key in ["CRYPT_BUILD_NUMBER", "CRYPT_RELEASE_COMMIT"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    if (build.is_none() || commit.is_none()) && Path::new("../../.git").exists() {
        for name in [Some("HEAD".to_owned()), git(&["symbolic-ref", "-q", "HEAD"]), Some("packed-refs".to_owned())].into_iter().flatten() {
            if let Some(path) = git(&["rev-parse", "--git-path", &name]) && Path::new(&path).exists() {
                println!("cargo:rerun-if-changed={path}");
            }
        }
        build = build.or_else(|| git(&["rev-list", "--count", "HEAD"]));
        commit = commit.or_else(|| git(&["rev-parse", "HEAD"]));
    }
    println!("cargo:rustc-env=CRYPT_BUILD_NUMBER={}", build.as_deref().unwrap_or("0"));
    println!("cargo:rustc-env=CRYPT_RELEASE_COMMIT={}", commit.as_deref().unwrap_or("unknown"));
}
