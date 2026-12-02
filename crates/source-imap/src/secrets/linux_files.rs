//! Opt-in Linux storage for account credentials. Opening the system store always comes first.
use super::{Governed, Keychain, Result, SecretStore, SERVICE};
use rustix::process::geteuid;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const FOLDER: &str = "credential-files";
const MAX: u64 = 64 * 1024;

#[derive(Debug)]
pub(super) struct NoService;
impl std::fmt::Display for NoService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(inbox_source::ProviderFailure::local(inbox_source::FailureKind::Unavailable, "noSecretService").sentence())
    }
}
impl std::error::Error for NoService {}

fn private_dir(path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() || m.uid() != geteuid().as_raw() || m.mode() & 0o777 != 0o700 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "credential storage requires an owner-only directory (0700)"));
    }
    Ok(())
}

/// Invoked only by the local CLI. The private directory itself records consent.
pub fn enable(profile: &Path) -> Result<()> {
    private_dir(profile)?;
    let dir = profile.join(FOLDER);
    match DirBuilder::new().mode(0o700).create(&dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        result => result?,
    }
    private_dir(&dir)?;
    File::open(profile)?.sync_all()?;
    Ok(())
}

/// Probes the same session as account storage; a locked or denied keyring is never absence.
pub fn has_secret_service() -> Result<bool> {
    match zbus_secret_service_keyring_store::Store::new() {
        Ok(_) => Ok(true),
        Err(keyring_core::Error::PlatformFailure(ref cause)) if absent(cause.as_ref()) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Upgrade only Crypt's old automatic labels. Never read a password, unlock a
/// collection, overwrite a person's label or touch an item outside this profile.
pub fn label_accounts(accounts: &[(String, String)]) -> Result<()> {
    use secret_service::{EncryptionType, blocking::SecretService};
    use std::collections::HashMap;

    if accounts.is_empty() || super::policy() != super::Policy::Write || super::standin_log().is_some() {
        return Ok(());
    }
    let service = SecretService::connect(EncryptionType::Plain)?;
    for (key, address) in accounts {
        let items = service.search_items(HashMap::from([("service", SERVICE), ("username", key.as_str())]))?;
        if let [item] = items.unlocked.as_slice()
            && items.locked.is_empty()
            && item.get_label()? == format!("keyring:{key}@{SERVICE}")
        {
            item.set_label(&format!("Crypt: {address}"))?;
        }
    }
    Ok(())
}

pub(super) fn open(profile: &Path, service: &'static str, key: &str, address: Option<&str>) -> Result<Box<dyn SecretStore>> {
    let system = zbus_secret_service_keyring_store::Store::new();
    // Only failed session establishment (no bus or provider) can select files. A denial,
    // locked collection, missing item or write error from a working store never can.
    let store = match system {
        Ok(store) => {
            let backend: std::sync::Arc<keyring_core::CredentialStore> = store;
            let entry = if let Some(address) = address {
                let label = format!("Crypt: {address}");
                keyring_core::Entry::new_in_store_with_modifiers(&backend, service, key,
                    &std::collections::HashMap::from([("label", label.as_str())]))?
            } else {
                keyring_core::Entry::new_in_store(&backend, service, key)?
            };
            Some(Keychain(entry, key.to_owned(), service))
        }
        Err(keyring_core::Error::PlatformFailure(ref cause)) if absent(cause.as_ref()) => None,
        Err(e) => return Err(e.into()),
    };
    let dir = profile.join(FOLDER);
    let opted_in = service == SERVICE && dir.try_exists()?;
    if !opted_in {
        return match store {
            Some(store) => Ok(Box::new(Governed(Box::new(store)))),
            None => Err(NoService.into()),
        };
    }
    private_dir(profile)?;
    private_dir(&dir)?;
    Ok(Box::new(Governed(Box::new(AccountSecret { file: dir.join(key), system: store }))))
}

fn absent(cause: &(dyn std::error::Error + 'static)) -> bool {
    use secret_service::Error as E;
    match cause.downcast_ref::<E>() {
        Some(E::Unavailable) => true,
        Some(E::Zbus(zbus::Error::MethodError(name, _, _))) => matches!(name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown" | "org.freedesktop.DBus.Error.NameHasNoOwner"),
        Some(E::ZbusFdo(zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_))) => true,
        _ => false,
    }
}

struct AccountSecret {
    file: PathBuf,
    system: Option<Keychain>,
}

impl AccountSecret {
    fn save(&self, secret: &str, replace: bool) -> Result<()> {
        let dir = self.lock_directory()?;
        let next = self.file.with_extension("new");
        super::unlink(&next)?;
        if let Some(store) = &self.system {
            store.put(secret)?;
            super::unlink(&self.file)?;
            dir.sync_all()?;
            return Ok(());
        }
        if secret.len() as u64 > MAX {
            return Err("credential is too long".into());
        }
        if replace {
            // A credential kept in the system store must not change stores during a bus outage.
            self.open_file()?;
        }
        let mut staged = File::options().write(true).create_new(true).mode(0o600).open(&next)?;
        if let Err(e) = staged.write_all(secret.as_bytes()).and_then(|()| staged.sync_all()).and_then(|()| fs::rename(&next, &self.file)) {
            super::unlink(&next)?;
            return Err(e.into());
        }
        dir.sync_all()?;
        Ok(())
    }

    // Serializes changes by the service and a local CLI, including cleanup of a staging file
    // left by an interrupted write. A reader sees either complete version.
    fn lock_directory(&self) -> Result<File> {
        let dir = File::open(self.file.parent().ok_or("missing credential directory")?)?;
        dir.lock()?;
        Ok(dir)
    }

    fn open_file(&self) -> Result<File> {
        let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
        let file = File::options().read(true).custom_flags(flags.bits() as i32).open(&self.file)?;
        let m = file.metadata()?;
        if !m.is_file() || m.uid() != geteuid().as_raw() || m.mode() & 0o777 != 0o600 || m.len() > MAX {
            return Err("credential file must be an owner-only regular file (0600)".into());
        }
        Ok(file)
    }
}

impl SecretStore for AccountSecret {
    fn put(&self, secret: &str) -> Result<()> { self.save(secret, false) }
    fn replace(&self, secret: &str) -> Result<()> { self.save(secret, true) }
    fn get(&self) -> Result<Zeroizing<String>> {
        if let Some(store) = &self.system {
            return store.get();
        }
        let mut secret = Zeroizing::new(String::new());
        self.open_file()?.take(MAX + 1).read_to_string(&mut secret)?;
        if secret.len() as u64 > MAX { return Err("credential is too long".into()); }
        Ok(secret)
    }
    fn remove(&self) -> Result<()> {
        let dir = self.lock_directory()?;
        super::unlink(&self.file.with_extension("new"))?;
        if let Some(store) = &self.system {
            store.remove()?;
            super::unlink(&self.file)?;
        } else {
            // If it is not here, it may belong to the currently unreachable system store.
            fs::remove_file(&self.file)?;
        }
        dir.sync_all()?;
        Ok(())
    }
}
