//! The listener's certificate, and whose key a connection proved.
//!
//! TLS 1.3 alone. A certificate is only a way to carry a key: its names, dates and signature say
//! nothing here. One parser reads the key (inbox_mesh::certificate_key) and the same key checks the
//! handshake's signature (inbox_mesh::verify), so no second reader can be given another key to find.
//! Neither side keeps sessions or tickets: every connection proves its key again, and nothing is sent
//! before a handshake ends.

use std::sync::{Arc, Mutex};

use inbox_mesh::{Identity, PublicKey, certificate_key};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::Resumption;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::NoServerSessionStorage;
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::sign::CertifiedKey;
use rustls::version::TLS13;
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme};

/// The longest certificate read: ours are under 500 bytes.
const CERTIFICATE: usize = 2048;

/// Why a certificate or configuration couldn't be made.
#[derive(Debug, thiserror::Error)]
#[error("the certificate could not be made")]
pub struct NoCertificate;

/// This server's certificate and the key behind it.
fn certified(identity: &Identity) -> Result<CertifiedKey, NoCertificate> {
    let pkcs8 = PrivatePkcs8KeyDer::from(identity.pkcs8().to_vec());
    let pair = rcgen::KeyPair::from_pkcs8_der_and_sign_algo(&pkcs8, &rcgen::PKCS_ECDSA_P256_SHA256).map_err(|_| NoCertificate)?;
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).map_err(|_| NoCertificate)?;
    // The same on every server: whoever connects learns the key and nothing else.
    let mut name = rcgen::DistinguishedName::new();
    name.push(rcgen::DnType::CommonName, "inbox");
    params.distinguished_name = name;
    let certificate = params.self_signed(&pair).map_err(|_| NoCertificate)?.der().to_vec();
    // What the others will read in it.
    if certificate.len() > CERTIFICATE || certificate_key(&certificate) != Some(identity.public()) {
        return Err(NoCertificate);
    }
    let key = rustls::crypto::ring::sign::any_ecdsa_type(&PrivateKeyDer::Pkcs8(pkcs8)).map_err(|_| NoCertificate)?;
    Ok(CertifiedKey::new(vec![CertificateDer::from(certificate)], key))
}

/// This server's certificate, as either side of a connection gives it.
#[derive(Clone, Debug)]
pub struct Own(Arc<CertifiedKey>);

impl Own {
    pub fn new(identity: &Identity) -> Result<Own, NoCertificate> {
        Ok(Own(Arc::new(certified(identity)?)))
    }
}

impl rustls::server::ResolvesServerCert for Own {
    fn resolve(&self, _hello: rustls::server::ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

impl rustls::client::ResolvesClientCert for Own {
    fn resolve(&self, _hints: &[&[u8]], schemes: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
        schemes.contains(&SignatureScheme::ECDSA_NISTP256_SHA256).then(|| self.0.clone())
    }
    fn has_certs(&self) -> bool {
        true
    }
}

/// The listener's side: a certificate is asked for and needn't be given, and its key is authorised
/// at the route, not here.
pub fn listener(own: &Own) -> Result<ServerConfig, NoCertificate> {
    let builder = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_protocol_versions(&[&TLS13]).map_err(|_| NoCertificate)?;
    let mut config = builder.with_client_cert_verifier(Arc::new(AnyKey)).with_cert_resolver(Arc::new(own.clone()));
    config.session_storage = Arc::new(NoServerSessionStorage {});
    config.send_tls13_tickets = 0;
    config.max_early_data_size = 0;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(config)
}

/// What a caller holds the server it reaches to.
#[derive(Clone, Debug)]
pub enum Expect {
    /// This key and no other.
    Key(PublicKey),
    /// Any: which it was is put here, for a person to compare (an offer, not yet trusted).
    Any(Arc<Mutex<Option<PublicKey>>>),
}

/// A caller's side; `own` is shown to a server only once that server has proved its own key.
pub fn caller(own: Option<&Own>, expect: Expect) -> Result<ClientConfig, NoCertificate> {
    let builder = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_protocol_versions(&[&TLS13]).map_err(|_| NoCertificate)?;
    let builder = builder.dangerous().with_custom_certificate_verifier(Arc::new(Pinned(expect)));
    let mut config = match own {
        Some(own) => builder.with_client_cert_resolver(Arc::new(own.clone())),
        None => builder.with_no_client_auth(),
    };
    config.resumption = Resumption::disabled();
    config.enable_early_data = false;
    config.enable_sni = false;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(config)
}

/// The key a connection proved, when it proved one.
pub fn proved(chain: Option<&[CertificateDer<'_>]>) -> Option<PublicKey> {
    match chain? {
        [only] => key_of(only),
        _ => None,
    }
}

fn key_of(certificate: &CertificateDer<'_>) -> Option<PublicKey> {
    (certificate.len() <= CERTIFICATE).then(|| certificate_key(certificate)).flatten()
}

/// The key in the one certificate a side gave.
fn read(end: &CertificateDer<'_>, others: &[CertificateDer<'_>]) -> Result<PublicKey, rustls::Error> {
    if !others.is_empty() {
        return Err(CertificateError::BadEncoding.into());
    }
    key_of(end).ok_or_else(|| CertificateError::BadEncoding.into())
}

/// Whether the handshake was signed by the key in the certificate: that key's holder is there.
fn signed(message: &[u8], certificate: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
    if signature.scheme != SignatureScheme::ECDSA_NISTP256_SHA256 {
        return Err(CertificateError::BadSignature.into());
    }
    let key = read(certificate, &[])?;
    if !inbox_mesh::verify(&key, message, signature.signature()) {
        return Err(CertificateError::BadSignature.into());
    }
    Ok(HandshakeSignatureValid::assertion())
}

/// TLS 1.2 is never spoken: the configurations name 1.3 alone.
fn never() -> rustls::Error {
    rustls::Error::PeerIncompatible(rustls::PeerIncompatible::Tls12NotOffered)
}

#[derive(Debug)]
struct AnyKey;

impl ClientCertVerifier for AnyKey {
    fn client_auth_mandatory(&self) -> bool {
        false
    }
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(&self, end: &CertificateDer<'_>, others: &[CertificateDer<'_>], _now: UnixTime) -> Result<ClientCertVerified, rustls::Error> {
        read(end, others).map(|_| ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, _message: &[u8], _certificate: &CertificateDer<'_>, _signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(never())
    }
    fn verify_tls13_signature(&self, message: &[u8], certificate: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        signed(message, certificate, signature)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}

#[derive(Debug)]
struct Pinned(Expect);

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, end: &CertificateDer<'_>, others: &[CertificateDer<'_>], _name: &ServerName<'_>, _ocsp: &[u8], _now: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        let key = read(end, others)?;
        if let Expect::Key(expected) = &self.0
            && *expected != key
        {
            return Err(CertificateError::ApplicationVerificationFailure.into());
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, _message: &[u8], _certificate: &CertificateDer<'_>, _signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(never())
    }
    fn verify_tls13_signature(&self, message: &[u8], certificate: &CertificateDer<'_>, signature: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        let valid = signed(message, certificate, signature)?;
        if let Expect::Any(seen) = &self.0 {
            *seen.lock().unwrap_or_else(|p| p.into_inner()) = key_of(certificate);
        }
        Ok(valid)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}
