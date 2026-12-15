//! wss to a server held to its key: the certificate's key is the one the servers list has for it,
//! and neither its name nor its dates are believed.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error, SignatureScheme};
use tokio_tungstenite::Connector;

/// The TLS to meet a server's key over, and whether a certificate's key was not it.
pub(crate) struct Pinned {
    pub(crate) connector: Connector,
    /// Set when the server's certificate held another key: the attempt is told apart from one that
    /// was never answered.
    pub(crate) wrong: Arc<AtomicBool>,
}

/// The connector for a server whose key must be `pin` (65 bytes, uncompressed P-256). A pin that
/// isn't a key is one no certificate can meet.
pub(crate) fn pinned(pin: &[u8]) -> Pinned {
    let pin: Option<[u8; 65]> = pin.try_into().ok().filter(|key: &[u8; 65]| key[0] == 4);
    let wrong = Arc::new(AtomicBool::new(false));
    let config = ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(ByKey { pin, wrong: wrong.clone(), crypto: Arc::new(rustls::crypto::ring::default_provider()) }))
        .with_no_client_auth();
    Pinned {
        connector: Connector::Rustls(Arc::new(config)),
        wrong,
    }
}

/// Accepts the one certificate whose key is the pin, and proves the handshake with it: the
/// signature is checked by the crypto provider, which is the proof that its holder has the key.
struct ByKey {
    /// None: a pin that isn't a key, which nothing meets.
    pin: Option<[u8; 65]>,
    crypto: Arc<CryptoProvider>,
    wrong: Arc<AtomicBool>,
}
impl std::fmt::Debug for ByKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ByKey")
    }
}
impl ServerCertVerifier for ByKey {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let accepted = inbox_mesh::certificate_key(end_entity.as_ref()).is_some_and(|key| self.pin == Some(key.0));
        if accepted {
            Ok(ServerCertVerified::assertion())
        } else {
            self.wrong.store(true, Ordering::Release);
            Err(Error::InvalidCertificate(rustls::CertificateError::ApplicationVerificationFailure))
        }
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.crypto.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.crypto.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.crypto.signature_verification_algorithms.supported_schemes()
    }
}
