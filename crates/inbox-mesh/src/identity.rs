//! Keys.
use crate::{Error, b64, hex16, sha256, unb64};
use ring::signature::KeyPair as _;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// A P-256 point, uncompressed. In JSON and everywhere in text: base64url without padding.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PublicKey(pub [u8; 65]);
impl PublicKey {
    /// From its text; None for anything else.
    pub fn parse(text: &str) -> Option<PublicKey> {
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
        let bytes: [u8; 65] = URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok()?;
        (bytes[0] == 4).then_some(PublicKey(bytes))
    }
    pub fn text(&self) -> String {
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
        URL_SAFE_NO_PAD.encode(self.0)
    }
}
impl std::fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}
impl Serialize for PublicKey {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.text())
    }
}
impl<'de> Deserialize<'de> for PublicKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        PublicKey::parse(&text).ok_or_else(|| serde::de::Error::custom("not a key"))
    }
}
/// "s_" and 16 hex.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ServerId(pub String);

/// The signing algorithm this build uses for every key: P-256, SHA-256, DER signatures.
const SIGNING: &ring::signature::EcdsaSigningAlgorithm = &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING;

/// A server's own key. (No Debug: it holds it.)
pub struct Identity {
    pkcs8: Zeroizing<Vec<u8>>,
    public: PublicKey,
    id: ServerId,
}
impl Identity {
    /// A new one, and its PKCS#8 to keep.
    pub fn generate() -> Result<(Identity, Zeroizing<Vec<u8>>), Error> {
        let rng = ring::rand::SystemRandom::new();
        let der = ring::signature::EcdsaKeyPair::generate_pkcs8(SIGNING, &rng).map_err(|_| Error::Invalid)?;
        let me = Identity::from_pkcs8(der.as_ref())?;
        Ok((me, Zeroizing::new(der.as_ref().to_vec())))
    }
    pub fn from_pkcs8(der: &[u8]) -> Result<Identity, Error> {
        let rng = ring::rand::SystemRandom::new();
        let pair = ring::signature::EcdsaKeyPair::from_pkcs8(SIGNING, der, &rng).map_err(|_| Error::Invalid)?;
        // ring keeps the key's point as it goes on the wire: 65 bytes, uncompressed.
        let point: [u8; 65] = pair.public_key().as_ref().try_into().map_err(|_| Error::Invalid)?;
        if point[0] != 4 {
            return Err(Error::Invalid);
        }
        let public = PublicKey(point);
        Ok(Identity { pkcs8: Zeroizing::new(der.to_vec()), public, id: id_for(&public) })
    }
    /// For the listener's certificate.
    pub fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }
    pub fn public(&self) -> PublicKey {
        self.public
    }
    /// Made from the key: the same key is the same server.
    pub fn id(&self) -> ServerId {
        self.id.clone()
    }
    /// A DER ECDSA signature (P-256, SHA-256).
    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        let rng = ring::rand::SystemRandom::new();
        let Ok(pair) = ring::signature::EcdsaKeyPair::from_pkcs8(SIGNING, &self.pkcs8, &rng) else {
            return Vec::new();
        };
        match pair.sign(&rng, message) {
            Ok(signature) => signature.as_ref().to_vec(),
            Err(_) => Vec::new(),
        }
    }
}

/// The key file's bytes: the PKCS#8 and SHA-256("inbox-hw-v1" || machine id), so a copy of the
/// profile on another computer is known.
pub fn seal_key(pkcs8: &[u8], machine_id: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
    // Only a key this build can use is sealed: a file that can't be opened is worse than none.
    Identity::from_pkcs8(pkcs8)?;
    let mut encoded = Zeroizing::new(String::new());
    {
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
        URL_SAFE_NO_PAD.encode_string(pkcs8, &mut encoded);
    }
    let mut file = Zeroizing::new(Vec::with_capacity(encoded.len() + 96));
    file.extend_from_slice(b"inbox-key-v1\n");
    file.extend_from_slice(encoded.as_bytes());
    file.push(b'\n');
    file.extend_from_slice(hex(&hardware(machine_id)).as_bytes());
    file.push(b'\n');
    Ok(file)
}

/// The identity in a key file; OtherComputer when it was made on another.
pub fn open_key(file: &[u8], machine_id: &str) -> Result<Identity, Error> {
    let text = std::str::from_utf8(file).map_err(|_| Error::Invalid)?;
    let mut lines = text.lines();
    match (lines.next(), lines.next(), lines.next(), lines.next()) {
        (Some("inbox-key-v1"), Some(key), Some(made_on), None) => {
            let der = Zeroizing::new(unb64(key).ok_or(Error::Invalid)?);
            let digest = hardware(machine_id);
            if made_on.len() != 64 || !made_on.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                return Err(Error::Invalid);
            }
            if made_on != hex(&digest) {
                return Err(Error::OtherComputer);
            }
            Identity::from_pkcs8(&der)
        }
        _ => Err(Error::Invalid),
    }
}

/// Whether a DER ECDSA signature is this key's over the message.
pub fn verify(key: &PublicKey, message: &[u8], signature: &[u8]) -> bool {
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_ASN1, &key.0)
        .verify(message, signature)
        .is_ok()
}

/// The P-256 point in an X.509 certificate (DER); None for any other key, or bytes that aren't one.
/// The handshake proves its holder: nothing else in the certificate says anything here.
pub fn certificate_key(der: &[u8]) -> Option<PublicKey> {
    let (tag, certificate, rest) = tlv(der)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (tag, tbs, certificate) = tlv(certificate)?;
    if tag != 0x30 {
        return None;
    }
    let (tag, signature_algorithm, certificate) = tlv(certificate)?;
    if tag != 0x30 {
        return None;
    }
    let (tag, signature, certificate) = tlv(certificate)?;
    if tag != 0x03 || !certificate.is_empty() || signature.first() != Some(&0) || signature.len() < 2 {
        return None;
    }
    let mut at = tbs;
    if at.first() == Some(&0xa0) {
        let (tag, version, after) = tlv(at)?;
        if tag != 0xa0 {
            return None;
        }
        let (tag, number, rest) = tlv(version)?;
        if tag != 0x02 || !rest.is_empty() || number.len() != 1 || number[0] > 2 {
            return None;
        }
        at = after;
    }
    let (tag, serial, rest) = tlv(at)?;
    if tag != 0x02 || serial.is_empty() {
        return None;
    }
    let (tag, signed_with, mut at) = tlv(rest)?;
    if tag != 0x30 || signed_with != signature_algorithm {
        return None;
    }
    // issuer, validity, subject
    for expected in [0x30, 0x30, 0x30] {
        let (tag, _field, rest) = tlv(at)?;
        if tag != expected {
            return None;
        }
        at = rest;
    }
    let (tag, spki, rest) = tlv(at)?;
    if tag != 0x30 {
        return None;
    }
    // issuerUniqueID [1], subjectUniqueID [2] and extensions [3]: the only fields after the key,
    // in that order.
    let mut last = 0u8;
    let mut rest = rest;
    while !rest.is_empty() {
        let (tag, _field, after) = tlv(rest)?;
        if tag <= last || !matches!(tag, 0x81 | 0x82 | 0xa3) {
            return None;
        }
        last = tag;
        rest = after;
    }
    spki_point(spki).map(PublicKey)
}

/// One DER TLV: its tag, its value, and what follows. Bounds-checked, minimal lengths only: what
/// this build reads is a certificate's shape, not any DER ever made.
fn tlv(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    // A high tag number is never one of the fields a certificate's frame is made of.
    if tag & 0x1f == 0x1f {
        return None;
    }
    let (&first, rest) = rest.split_first()?;
    let (length, rest) = if first & 0x80 == 0 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 {
            return None;
        }
        let head = rest.get(..count)?;
        let rest = rest.get(count..)?;
        // A leading zero, or a long form for a short length, is not DER.
        if head.first() == Some(&0) {
            return None;
        }
        let mut length = 0usize;
        for &byte in head {
            length = length.checked_mul(256)?.checked_add(usize::from(byte))?;
        }
        if length < 128 {
            return None;
        }
        (length, rest)
    };
    let value = rest.get(..length)?;
    let rest = rest.get(length..)?;
    Some((tag, value, rest))
}

/// The uncompressed P-256 point of a SubjectPublicKeyInfo's value, if that is exactly what it is.
fn spki_point(body: &[u8]) -> Option<[u8; 65]> {
    const EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    const PRIME_256_V1: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    let (tag, algorithm, body) = tlv(body)?;
    if tag != 0x30 {
        return None;
    }
    let (tag, key_type, algorithm) = tlv(algorithm)?;
    if tag != 0x06 || key_type != EC_PUBLIC_KEY {
        return None;
    }
    let (tag, curve, algorithm) = tlv(algorithm)?;
    if tag != 0x06 || curve != PRIME_256_V1 || !algorithm.is_empty() {
        return None;
    }
    let (tag, bits, body) = tlv(body)?;
    if tag != 0x03 || !body.is_empty() {
        return None;
    }
    let (&unused, point) = bits.split_first()?;
    if unused != 0 {
        return None;
    }
    let point: [u8; 65] = point.try_into().ok()?;
    (point[0] == 4).then_some(point)
}

/// What a side shows of its nonce before it hears the other's, so neither can choose the code.
pub fn commitment(key: &PublicKey, nonce: &[u8; 32]) -> Result<[u8; 32], Error> {
    Ok(sha256(&[b"inbox-pair-commit-v1", &key.0, nonce]))
}

/// The short code two Macs' people compare, from both keys and both nonces: the Mac that asked first.
pub fn confirm_code(
    asks: (&PublicKey, &[u8; 32]),
    asked: (&PublicKey, &[u8; 32]),
) -> Result<String, Error> {
    // One Mac comparing with itself proves nothing.
    if asks.0 == asked.0 {
        return Err(Error::Invalid);
    }
    let digest = sha256(&[b"inbox-pair-code-v1", &asks.0.0, asks.1, &asked.0.0, asked.1]);
    let head: [u8; 8] = digest.get(..8).and_then(|bytes| bytes.try_into().ok()).ok_or(Error::Invalid)?;
    Ok(format!("{:06}", u64::from_be_bytes(head) % 1_000_000))
}

/// The bytes a device signs for a session:
/// inbox-device-session-v1, the server's id, the nonce (base64url) and the Host as sent, a line each.
pub fn device_proof(server: &ServerId, host: &str, nonce: &[u8; 32]) -> Vec<u8> {
    format!("inbox-device-session-v1\n{}\n{}\n{host}", server.0, b64(nonce)).into_bytes()
}

/// The bytes a device signs when it pairs with a key:
/// inbox-device-pair-v1, the server's id, the pairing code and the Host as sent, a line each.
pub fn pairing_proof(server: &ServerId, code: &str, host: &str) -> Vec<u8> {
    format!("inbox-device-pair-v1\n{}\n{code}\n{host}", server.0).into_bytes()
}

/// The bytes a device signs when it registers a key:
/// inbox-device-key-v1, the server's id, the calling session's device id and the Host as sent, a
/// line each.
pub fn key_claim_proof(server: &ServerId, device: &str, host: &str) -> Vec<u8> {
    format!("inbox-device-key-v1\n{}\n{device}\n{host}", server.0).into_bytes()
}

/// A server's id from its key.
fn id_for(key: &PublicKey) -> ServerId {
    ServerId(format!("s_{}", hex16(&sha256(&[&key.0]))))
}

/// SHA-256("inbox-hw-v1" || machine id): what makes a key file this computer's.
fn hardware(machine_id: &str) -> [u8; 32] {
    sha256(&[b"inbox-hw-v1", machine_id.as_bytes()])
}

/// Lowercase hex, two characters a byte.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ignored = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Identity {
        match Identity::generate() {
            Ok((key, _)) => key,
            Err(error) => panic!("no key: {error:?}"),
        }
    }

    fn sealed(me: &Identity, machine: &str) -> Zeroizing<Vec<u8>> {
        match seal_key(me.pkcs8(), machine) {
            Ok(file) => file,
            Err(error) => panic!("no key file: {error:?}"),
        }
    }

    const EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    const P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
    const ECDSA_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];

    fn der(tag: u8, value: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        if value.len() < 128 {
            out.push(value.len() as u8);
        } else {
            out.push(0x81);
            out.push(value.len() as u8);
        }
        out.extend_from_slice(value);
        out
    }
    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for part in parts {
            out.extend_from_slice(part);
        }
        out
    }
    fn seq(value: &[u8]) -> Vec<u8> {
        der(0x30, value)
    }
    fn oid(value: &[u8]) -> Vec<u8> {
        der(0x06, value)
    }
    fn spki(me: &Identity, curve: &[u8]) -> Vec<u8> {
        seq(&cat(&[
            seq(&cat(&[oid(EC), oid(curve)])),
            der(0x03, &cat(&[vec![0], me.public().0.to_vec()])),
        ]))
    }
    fn certificate(me: &Identity, curve: &[u8], signed_with: &[u8]) -> Vec<u8> {
        let signature = seq(&oid(signed_with));
        let name = seq(&[]);
        let validity = seq(&cat(&[der(0x17, b"260101000000Z"), der(0x17, b"270101000000Z")]));
        let tbs = seq(&cat(&[
            der(0xa0, &der(0x02, &[2])),
            der(0x02, &[1]),
            signature.clone(),
            name.clone(),
            validity,
            name,
            spki(me, curve),
            der(0xa3, &seq(&[])),
        ]));
        seq(&cat(&[tbs, signature, der(0x03, &[0, 1, 2, 3])]))
    }

    #[test]
    fn a_key_names_and_signs() {
        let me = key();
        let id = me.id();
        assert_eq!(id.0.len(), 18);
        assert!(id.0.starts_with("s_"));
        assert!(crate::is_hex16(id.0.get(2..).unwrap_or_default()));
        let message = b"a device's nonce";
        let signature = me.sign(message);
        assert_eq!(signature.first(), Some(&0x30));
        assert!(verify(&me.public(), message, &signature));
        assert!(!verify(&me.public(), b"another", &signature));
        assert!(!verify(&key().public(), message, &signature));
        assert!(!verify(&me.public(), message, &[]));
        let mut changed = signature.clone();
        if let Some(last) = changed.last_mut() {
            *last ^= 1;
        }
        assert!(!verify(&me.public(), message, &changed));
    }

    #[test]
    fn a_key_file_is_this_computers() {
        let me = key();
        let file = sealed(&me, "mac-a");
        let opened = match open_key(&file, "mac-a") {
            Ok(opened) => opened,
            Err(error) => panic!("not opened: {error:?}"),
        };
        assert_eq!(opened.id(), me.id());
        assert_eq!(opened.public(), me.public());
        assert!(matches!(open_key(&file, "mac-b"), Err(Error::OtherComputer)));
        assert!(matches!(open_key(b"", "mac-a"), Err(Error::Invalid)));
        assert!(matches!(open_key(b"inbox-key-v1\nnot base64!\n00\n", "mac-a"), Err(Error::Invalid)));
        assert!(matches!(seal_key(b"not a key", "mac-a"), Err(Error::Invalid)));
        for at in 0..file.len() - 1 {
            assert!(open_key(&file[..at], "mac-a").is_err());
            let mut changed = file.clone();
            changed[at] ^= 0x40;
            let _ignored = open_key(&changed, "mac-a");
        }
    }

    #[test]
    fn a_certificate_gives_its_p256_key() {
        let me = key();
        let cert = certificate(&me, P256, ECDSA_SHA256);
        assert_eq!(certificate_key(&cert), Some(me.public()));
        assert_eq!(certificate_key(&spki(&me, P256)), None);
        assert_eq!(certificate_key(&certificate(&me, P384, ECDSA_SHA256)), None);
        // How the certificate was signed is nothing to the key it carries.
        assert_eq!(
            certificate_key(&certificate(&me, P256, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01])),
            Some(me.public())
        );
        let mut longer = cert.clone();
        longer.push(0);
        assert_eq!(certificate_key(&longer), None);
        for at in 0..cert.len() {
            assert_eq!(certificate_key(&cert[..at]), None);
        }
        for at in 0..cert.len() {
            let mut changed = cert.clone();
            changed[at] ^= 0x80;
            let _ignored = certificate_key(&changed);
        }
        for malformed in [
            vec![],
            vec![0x30],
            vec![0x30, 0x80],
            vec![0x30, 0x81, 0x00],
            vec![0x3f, 0x00],
            vec![0x30, 0x84, 0xff, 0xff, 0xff, 0xff],
        ] {
            assert_eq!(certificate_key(&malformed), None);
        }
    }

    #[test]
    fn a_short_code_needs_both_macs() {
        let first = key();
        let second = key();
        let here = [3u8; 32];
        let there = [9u8; 32];
        let code = match confirm_code((&first.public(), &here), (&second.public(), &there)) {
            Ok(code) => code,
            Err(error) => panic!("no code: {error:?}"),
        };
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(
            confirm_code((&first.public(), &here), (&second.public(), &there)).ok(),
            Some(code)
        );
        assert!(matches!(
            confirm_code((&first.public(), &here), (&first.public(), &there)),
            Err(Error::Invalid)
        ));
        assert_eq!(commitment(&first.public(), &here), commitment(&first.public(), &here));
        assert_ne!(commitment(&first.public(), &here), commitment(&first.public(), &there));
    }

    #[test]
    fn a_device_signs_the_servers_words() {
        let nonce = [0x5a; 32];
        let server = ServerId("s_0011223344556677".to_owned());
        let proof = device_proof(&server, "100.90.7.1:49741", &nonce);
        let expected = format!("inbox-device-session-v1\ns_0011223344556677\n{}\n100.90.7.1:49741", b64(&nonce));
        assert_eq!(proof, expected.into_bytes());
        assert_eq!(b64(&nonce).len(), 43);
    }

    #[test]
    fn a_device_signs_the_pairing_code() {
        let server = ServerId("s_0011223344556677".to_owned());
        let proof = pairing_proof(&server, "ABCD-1234", "100.90.7.1:49741");
        let expected = "inbox-device-pair-v1\ns_0011223344556677\nABCD-1234\n100.90.7.1:49741";
        assert_eq!(proof, expected.as_bytes());
        let (device, _) = match Identity::generate() {
            Ok(pair) => pair,
            Err(error) => panic!("no key: {error:?}"),
        };
        let signature = device.sign(&proof);
        assert!(verify(&device.public(), &proof, &signature));
        let other = pairing_proof(&server, "WXYZ-5678", "100.90.7.1:49741");
        assert!(!verify(&device.public(), &other, &signature));
        let session = device_proof(&server, "100.90.7.1:49741", &[0x5a; 32]);
        assert_ne!(proof, session);
    }

    #[test]
    fn a_device_signs_its_key_claim() {
        let server = ServerId("s_0011223344556677".to_owned());
        let device_id = "026c10fd93a074cd";
        let proof = key_claim_proof(&server, device_id, "100.90.7.1:49741");
        let expected = "inbox-device-key-v1\ns_0011223344556677\n026c10fd93a074cd\n100.90.7.1:49741";
        assert_eq!(proof, expected.as_bytes());
        let (device, _) = match Identity::generate() {
            Ok(pair) => pair,
            Err(error) => panic!("no key: {error:?}"),
        };
        let signature = device.sign(&proof);
        assert!(verify(&device.public(), &proof, &signature));
        let other = key_claim_proof(&server, "b81c22d49e0f7751", "100.90.7.1:49741");
        assert!(!verify(&device.public(), &other, &signature));
        assert_ne!(proof, pairing_proof(&server, device_id, "100.90.7.1:49741"));
        assert_ne!(proof, device_proof(&server, "100.90.7.1:49741", &[0x5a; 32]));
    }

    #[test]
    fn only_a_p256_key_is_this_builds() {
        let (_, der) = match Identity::generate() {
            Ok(pair) => pair,
            Err(error) => panic!("no key: {error:?}"),
        };
        let rng = ring::rand::SystemRandom::new();
        let p384 = match ring::signature::EcdsaKeyPair::generate_pkcs8(&ring::signature::ECDSA_P384_SHA384_ASN1_SIGNING, &rng) {
            Ok(der) => der,
            Err(error) => panic!("no p384 key: {error:?}"),
        };
        assert!(matches!(Identity::from_pkcs8(p384.as_ref()), Err(Error::Invalid)));
        assert!(matches!(Identity::from_pkcs8(b"not a key"), Err(Error::Invalid)));
        for at in 0..der.len() {
            assert!(Identity::from_pkcs8(&der[..at]).is_err());
            let mut changed = der.to_vec();
            changed[at] ^= 0x20;
            let _ignored = Identity::from_pkcs8(&changed);
        }
        let me = key();
        let text = me.public().text();
        assert_eq!(PublicKey::parse(&text), Some(me.public()));
        assert_eq!(PublicKey::parse(""), None);
        assert_eq!(PublicKey::parse("AAAA"), None);
        let mut point = me.public().0;
        point[0] = 3;
        assert_eq!(PublicKey::parse(&b64(&point)), None);
    }
}
