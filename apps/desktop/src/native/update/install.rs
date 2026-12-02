use super::Result;
#[cfg(unix)]
use std::fs;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

pub(super) struct Location {
    root: PathBuf,
    direct: bool,
    kind: &'static str,
}

pub(super) struct Staged {
    dir: TempDir,
    location: Location,
    payload: PathBuf,
    pub(super) sha256: String,
}

fn success(cmd: &mut Command) -> Result<()> {
    if !cmd.status()?.success() {
        return Err("platform update verification or installation failed".into());
    }
    Ok(())
}

impl Location {
    #[cfg(target_os = "macos")]
    pub(super) fn running() -> Result<Self> {
        use rustix::fs::{Access, access};
        let exe = env::current_exe()?.canonicalize()?;
        let root = exe.ancestors().nth(3).ok_or("not an app bundle")?.to_owned();
        let direct = root.extension().is_some_and(|s| s == "app")
            && !root.components().any(|c| c.as_os_str() == "AppTranslocation")
            && root.parent().is_some_and(|p| access(p, Access::WRITE_OK).is_ok())
            && access(&root, Access::WRITE_OK).is_ok();
        Ok(Self {
            root,
            direct,
            kind: if direct { "" } else { "-dmg" },
        })
    }

    #[cfg(target_os = "linux")]
    pub(super) fn running() -> Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let exe = env::current_exe()?.canonicalize()?;
        let root = env::var_os("APPIMAGE").map(PathBuf::from).unwrap_or_else(|| exe.clone());
        let parent = root.parent().ok_or("missing install directory")?;
        let safe = |p: &Path| {
            fs::symlink_metadata(p).is_ok_and(|m| !m.is_symlink() && m.uid() == rustix::process::getuid().as_raw() && m.mode() & 0o022 == 0)
        };
        let receipt = parent.join("install.json");
        let direct = root.file_name().is_some_and(|n| n == "Inbox.AppImage")
            && safe(&root)
            && safe(parent)
            && safe(&receipt)
            && fs::read(&receipt)
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .is_some_and(|v| {
                    v["app"] == "crypt"
                        && v["artifact"] == "desktop"
                        && v["method"] == "direct"
                        && v["channel"] == env!("CRYPT_RELEASE_CHANNEL")
                        && v["root"].as_str().map(Path::new) == Some(parent)
                });
        Ok(Self {
            root,
            direct,
            kind: if exe == Path::new("/usr/bin/inbox") { "-deb" } else { "-appimage" },
        })
    }

    #[cfg(windows)]
    pub(super) fn running() -> Result<Self> {
        let exe = env::current_exe()?.canonicalize()?;
        let root = exe.parent().ok_or("no install directory")?.to_owned();
        let programs = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("no local app data")?).join("Programs");
        let installed = ["Crypt", "Inbox"].into_iter().map(|name| programs.join(name))
            .find(|dir| dir.canonicalize().is_ok_and(|p| p == root) && dir.join("uninstall.exe").is_file());
        let direct = installed.is_some();
        Ok(Self {
            root: installed.unwrap_or(root),
            direct,
            kind: if direct { "-setup" } else { "" },
        })
    }

    pub(super) fn direct(&self) -> bool {
        self.direct
    }

    pub(super) fn target(&self) -> String {
        let os = env::consts::OS;
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
        format!("{os}-{arch}{}", self.kind)
    }

    pub(super) fn open_download(&self, url: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        let mut cmd = Command::new("/usr/bin/open");
        #[cfg(target_os = "linux")]
        let mut cmd = Command::new("xdg-open");
        #[cfg(windows)]
        let mut cmd = {
            let mut c = Command::new(system_powershell()?);
            c.args(["-NoProfile", "-NonInteractive", "-Command", "Start-Process $env:INBOX_DOWNLOAD"]);
            c.env("INBOX_DOWNLOAD", url);
            c
        };
        #[cfg(not(windows))]
        cmd.arg(url);
        success(&mut cmd)
    }

    pub(super) fn filename(&self) -> &'static str {
        if cfg!(windows) {
            "setup.exe"
        } else if cfg!(target_os = "macos") {
            "update.zip"
        } else {
            "Inbox.AppImage"
        }
    }

    pub(super) fn staging(&self) -> Result<TempDir> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(".inbox-update-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        Ok(builder.tempdir_in(self.root.parent().ok_or("no install parent")?)?)
    }

    pub(super) fn prepare(self, dir: TempDir, archive: &Path, sha256: String) -> Result<Staged> {
        #[cfg(target_os = "macos")]
        let payload = {
            success(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(archive).arg(dir.path()))?;
            let app = dir.path().join("Crypt.app");
            verify_bundle(&app)?;
            fs::remove_file(archive)?;
            app
        };
        #[cfg(target_os = "linux")]
        let payload = {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(archive, fs::Permissions::from_mode(0o755))?;
            archive.to_owned()
        };
        #[cfg(windows)]
        let payload = {
            verify_publisher(archive)?;
            archive.to_owned()
        };
        Ok(Staged {
            dir,
            location: self,
            payload,
            sha256,
        })
    }
}

#[cfg(target_os = "macos")]
fn verify_bundle(app: &Path) -> Result<()> {
    success(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict", "-R"])
            .arg(inbox_mac::DISTRIBUTION_REQUIREMENT)
            .arg(app),
    )?;
    success(Command::new("/usr/sbin/spctl").args(["--assess", "--type", "execute"]).arg(app))
}

#[cfg(windows)]
pub(super) fn verify_publisher(file: &Path) -> Result<()> {
    let script = "$s=Get-AuthenticodeSignature -LiteralPath $env:INBOX_SIGNED_FILE; if ($s.Status -ne 'Valid' -or !$s.TimeStamperCertificate -or $s.SignerCertificate.GetNameInfo('SimpleName',$false) -ne 'Anomaly Innovations, Inc https://anoma.ly/') {exit 1}";
    success(
        Command::new(system_powershell()?)
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("INBOX_SIGNED_FILE", file),
    )
}

#[cfg(windows)]
fn system_powershell() -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os("SystemRoot").ok_or("missing Windows directory")?).join("System32/WindowsPowerShell/v1.0/powershell.exe"))
}

impl Staged {
    #[cfg(unix)]
    pub(super) fn apply(self, restart: bool) -> Result<()> {
        // Both paths are on the same volume. On Mac this swaps whole bundles in one syscall.
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        // The download may have been staged hours ago; check the actual payload again.
        #[cfg(target_os = "macos")]
        verify_bundle(&self.payload)?;
        #[cfg(target_os = "linux")]
        {
            use ring::digest;
            use std::io::{BufRead as _, BufReader};
            let mut input = BufReader::new(fs::File::open(&self.payload)?);
            let mut hash = digest::Context::new(&digest::SHA256);
            loop {
                let bytes = input.fill_buf()?;
                if bytes.is_empty() {
                    break;
                }
                hash.update(bytes);
                let n = bytes.len();
                input.consume(n);
            }
            if hex::encode(hash.finish()) != self.sha256 {
                return Err("staged AppImage changed".into());
            }
        }
        let root = self.location.root;
        #[cfg(target_os = "linux")]
        let _install_lock = {
            // A channel switch can replace the AppImage while this process has an update
            // staged. Under the same directory lock as the installer, check who is there now.
            let lock = fs::File::open(root.parent().ok_or("no install directory")?)?;
            lock.try_lock()?;
            let installed = Command::new(&root).args(["--appimage-extract-and-run", "--version"]).output()?;
            let running = format!("Inbox {}", super::super::version());
            if !installed.status.success() || std::str::from_utf8(&installed.stdout)?.lines().next() != Some(running.as_str()) {
                return Err("installed Crypt changed; discarding the staged update".into());
            }
            lock
        };
        renameat_with(CWD, &self.payload, CWD, &root, RenameFlags::EXCHANGE)?;
        if restart {
            let launch = if cfg!(target_os = "macos") {
                "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec /usr/bin/open \"$2\""
            } else {
                "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$2\""
            };
            if let Err(e) = Command::new("/bin/sh")
                .args(["-c", launch, "inbox", &std::process::id().to_string()])
                .arg(&root)
                .spawn()
            {
                renameat_with(CWD, &self.payload, CWD, &root, RenameFlags::EXCHANGE)?;
                return Err(e.into());
            }
        }
        // The only old copy removed is the one exchanged into our private staging directory.
        self.dir.close()?;
        Ok(())
    }

    #[cfg(windows)]
    pub(super) fn apply(self, restart: bool) -> Result<()> {
        use std::os::windows::process::CommandExt;
        // The signed setup installs only after the GUI and background service release their
        // files. Back up the installer-owned files; restore them on any failed setup.
        let script = r#"
$ErrorActionPreference='Stop'
$p=Get-Process -Id ([int]$env:INBOX_PARENT) -ErrorAction SilentlyContinue
if ($p) { $p.WaitForExit() }
if ((Get-FileHash -LiteralPath $env:INBOX_SETUP -Algorithm SHA256).Hash -ne $env:INBOX_SETUP_HASH) { throw 'staged setup changed' }
$root=$env:INBOX_INSTALL
$work=Split-Path -LiteralPath $env:INBOX_SETUP
$names='crypt.exe','inbox.exe','inboxctl.exe','Inbox.ico','README.txt','uninstall.exe'
$backedUp = @($names | Where-Object { Test-Path -LiteralPath (Join-Path $root $_) })
foreach ($n in $backedUp) { Copy-Item -LiteralPath (Join-Path $root $n) -Destination (Join-Path $work $n) }
$restart = $env:INBOX_RESTART -eq 'yes'
# This helper knows the new location. Only older callers need setup to reopen a moved app.
$env:INBOX_RESTART = 'no'
try {
  & $env:INBOX_SETUP | Out-Host
  if ($LASTEXITCODE -ne 0) { throw 'setup failed' }
} catch {
  foreach ($n in $backedUp) { Copy-Item -Force -LiteralPath (Join-Path $work $n) -Destination (Join-Path $root $n) }
  throw
}
if ($restart) {
  $new = Join-Path $env:LOCALAPPDATA 'Programs\Crypt\inbox.exe'
  Start-Process -FilePath $(if (Test-Path -LiteralPath $new) { $new } else { Join-Path $root 'inbox.exe' })
}
Remove-Item -LiteralPath $work -Recurse -Force
"#;
        Command::new(system_powershell()?)
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("INBOX_PARENT", std::process::id().to_string())
            .env("INBOX_SETUP", &self.payload)
            .env("INBOX_SETUP_HASH", &self.sha256)
            .env("INBOX_INSTALL", &self.location.root)
            .env("INBOX_RESTART", if restart { "yes" } else { "no" })
            .creation_flags(0x08000000)
            .current_dir(self.dir.path().parent().ok_or("missing staging parent")?)
            .spawn()?;
        let _owned_by_helper = self.dir.keep();
        Ok(())
    }
}
