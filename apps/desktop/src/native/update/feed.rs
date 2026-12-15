use super::{Result, install};
use ring::{digest, signature};
use rustls_platform_verifier::BuilderVerifierExt as _;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

const CHANNEL: &str = env!("CRYPT_RELEASE_CHANNEL");
const VERSION: &str = env!("CRYPT_RELEASE_VERSION");
// Both release channels use the same workflow run counter. Never take this floor from disk.
const BUILD: u64 = match u64::from_str_radix(env!("CRYPT_BUILD_NUMBER"), 10) {
    Ok(build) if build > 0 => build,
    _ => panic!("CRYPT_BUILD_NUMBER must be a positive integer"),
};
const KEY: &str = env!("CRYPT_UPDATE_PUBLIC_KEY");
const ORIGIN: &str = "https://anoma.ly";

pub(super) enum Outcome {
    #[cfg(windows)]
    Ineligible,
    Current,
    Ready(install::Staged),
    Deferred,
}

#[derive(Deserialize)]
struct Feed {
    schema: u32,
    app: String,
    artifact: String,
    channel: String,
    release: Release,
}
#[derive(Deserialize)]
struct Release {
    version: String,
    rollout_percent: u8,
    #[serde(default)]
    required: bool,
    targets: BTreeMap<String, File>,
}
#[derive(Deserialize)]
struct File {
    url: String,
    sha256: String,
    size: u64,
}
// A detached Ed25519 signature authenticates these exact JSON bytes. The service itself
// intentionally serves unsigned rollout metadata; do not treat its hashes as signatures.
#[derive(Deserialize)]
struct Signed {
    app: String,
    artifact: String,
    channel: String,
    version: String,
    build: u64,
    targets: BTreeMap<String, String>,
}

impl Feed {
    fn verified_update(&self, json: &[u8], sig: &[u8], key: &[u8], target: &str) -> Result<Option<&File>> {
        signature::UnparsedPublicKey::new(&signature::ED25519, key)
            .verify(json, sig)
            .map_err(|_| "invalid release signature")?;
        let signed: Signed = serde_json::from_slice(json)?;
        if signed.app != self.app || signed.artifact != self.artifact || signed.channel != CHANNEL || signed.version != self.release.version {
            return Err("signed release does not match manifest".into());
        }
        if signed.build <= BUILD {
            return Ok(None);
        }
        let file = self.release.targets.get(target).ok_or("missing release target")?;
        if signed.targets.get(target) != Some(&file.sha256) {
            return Err("unsigned release target".into());
        }
        Ok(Some(file))
    }
}

impl File {
    fn url(&self, cap: u64) -> Result<String> {
        let prefix = format!("/release/crypt/files/{}/", self.sha256);
        let name = self.url.strip_prefix(&prefix).ok_or("wrong file path")?;
        if self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || name.is_empty()
            || name.starts_with('.')
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || self.size == 0
            || self.size > cap
        {
            return Err("invalid release file".into());
        }
        Ok(format!("{ORIGIN}{}", self.url))
    }

    async fn read(&self, client: &reqwest::Client, cap: u64, mut dest: impl Write) -> Result<()> {
        let mut response = client.get(self.url(cap)?).send().await?.error_for_status()?;
        let mut hash = digest::Context::new(&digest::SHA256);
        let mut size = 0;
        while let Some(chunk) = response.chunk().await? {
            size += chunk.len() as u64;
            if size > self.size {
                return Err("oversized update".into());
            }
            hash.update(&chunk);
            dest.write_all(&chunk)?;
        }
        if size != self.size || hex::encode(hash.finish()) != self.sha256 {
            return Err("update checksum mismatch".into());
        }
        Ok(())
    }
}

fn bucket(support: &Path) -> Result<u8> {
    let path = support.join("update-bucket");
    if let Ok(text) = fs::read_to_string(&path) {
        return Ok(text.trim().parse::<u8>()? % 100);
    }
    use ring::rand::{SecureRandom, SystemRandom};
    let mut byte = [0];
    let rng = SystemRandom::new();
    loop {
        rng.fill(&mut byte).map_err(|_| "random source unavailable")?;
        if byte[0] < 200 {
            break;
        }
    }
    let mut file = tempfile::NamedTempFile::new_in(support)?;
    writeln!(file, "{}", byte[0] % 100)?;
    file.persist(path)?;
    Ok(byte[0] % 100)
}

pub(super) async fn check(support: PathBuf, staged: Option<install::Staged>, manual: bool) -> Result<Outcome> {
    #[cfg(windows)]
    if install::verify_publisher(&std::env::current_exe()?).is_err() {
        return Ok(Outcome::Ineligible);
    }
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_platform_verifier()?
        .with_no_client_auth();
    let client = reqwest::Client::builder()
        .use_preconfigured_tls(tls)
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .user_agent(format!("crypt/{CHANNEL}/{VERSION}"))
        .build()?;
    let response = client
        .get(format!("{ORIGIN}/release/crypt/desktop/{CHANNEL}.json"))
        .send()
        .await?
        .error_for_status()?;
    let feed: Feed = serde_json::from_slice(
        &inbox_server::mesh::peers::read(response, 128 * 1024)
            .await
            .ok_or("invalid manifest size")?,
    )?;
    if feed.schema != 1
        || feed.app != "crypt"
        || feed.artifact != "desktop"
        || feed.channel != CHANNEL
        || feed.release.rollout_percent > 100
    {
        return Err("invalid release identity or rollout".into());
    }
    let release = &feed.release;
    let entry = |key: &str| release.targets.get(key).ok_or("missing release target");
    let mut json = Vec::new();
    entry("update-json")?.read(&client, 64 * 1024, &mut json).await?;
    let mut sig = Vec::new();
    entry("update-sig")?.read(&client, 64, &mut sig).await?;
    let location = install::Location::running()?;
    let Some(file) = feed.verified_update(&json, &sig, &hex::decode(KEY)?, &location.target())? else {
        return Ok(Outcome::Current);
    };
    if !release.required && bucket(&support)? >= release.rollout_percent {
        return Ok(Outcome::Deferred);
    }
    if !location.direct() {
        if manual {
            location.open_download(&file.url(1024 * 1024 * 1024)?)?;
        }
        return Ok(Outcome::Deferred);
    }
    if let Some(staged) = staged
        && staged.sha256 == file.sha256
    {
        return Ok(Outcome::Ready(staged));
    }
    let dir = location.staging()?;
    let archive = dir.path().join(location.filename());
    {
        let mut dest = fs::File::create_new(&archive)?;
        file.read(&client, 1024 * 1024 * 1024, &mut dest).await?;
        dest.sync_all()?;
    }
    Ok(Outcome::Ready(location.prepare(dir, &archive, file.sha256.clone())?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;

    #[test]
    fn signed_mock_feed_requires_a_strictly_newer_build() -> Result<()> {
        let signing_key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).map_err(|_| "invalid test seed")?;
        let hash = hex::encode(digest::digest(&digest::SHA256, b"mock download"));
        let target = "macos-arm64";
        for (build, version, offered) in [
            (BUILD - 1, "9999.0.0-dev", false),
            (BUILD, "a-different-version", false),
            (BUILD + 1, VERSION, true),
        ] {
            let feed: Feed = serde_json::from_value(json!({
                "schema": 1, "app": "crypt", "artifact": "desktop", "channel": CHANNEL,
                "release": {
                    "version": version, "required": true, "rollout_percent": 100,
                    "targets": { (target): { "url": format!("/release/crypt/files/{hash}/mock.zip"), "sha256": hash, "size": 13 } }
                }
            }))?;
            let mut metadata = json!({
                "app": "crypt", "artifact": "desktop", "channel": CHANNEL, "version": version,
                "build": build, "targets": { (target): hash }
            });
            let bytes = serde_json::to_vec(&metadata)?;
            let sig = signing_key.sign(&bytes);
            let key = signing_key.public_key().as_ref();
            let selected = feed.verified_update(&bytes, sig.as_ref(), key, target)?;
            assert_eq!(selected.map(|file| &file.sha256), offered.then_some(&hash), "signed build {build}");

            metadata["build"] = json!(BUILD + 2);
            assert!(feed.verified_update(&serde_json::to_vec(&metadata)?, sig.as_ref(), key, target).is_err());
        }
        Ok(())
    }
}
