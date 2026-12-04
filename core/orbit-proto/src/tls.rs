use ring::digest::{SHA256, digest};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme};
use std::sync::Arc;

pub(super) fn fingerprint(certificate: &[u8]) -> String {
    digest(&SHA256, certificate)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn client_config(pin: Option<&str>) -> Result<Arc<ClientConfig>, Error> {
    let builder = ClientConfig::builder();
    let algorithms = builder.crypto_provider().signature_verification_algorithms;
    let config = match pin {
        Some(pin) => {
            if pin.len() != 64 || !pin.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(Error::General("Invalid TLS certificate fingerprint".into()));
            }
            builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(PinnedCertificate {
                    fingerprint: pin.to_ascii_lowercase(),
                    algorithms,
                }))
                .with_no_client_auth()
        }
        None => builder
            .with_root_certificates(RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()))
            .with_no_client_auth(),
    };
    Ok(Arc::new(config))
}

// The invitation establishes trust in this certificate. Rustls still verifies that
// the peer holds its private key through the standard TLS handshake signature.
#[derive(Debug)]
struct PinnedCertificate {
    fingerprint: String,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedCertificate {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if fingerprint(end_entity.as_ref()) == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, sig, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, sig, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::http::Request;
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream, client_async_tls_with_config};

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(crate) async fn connect(request: Request<()>, pin: Option<&str>) -> Result<Socket, String> {
    let uri = request.uri();
    let host = uri.host().ok_or("Bridge address is missing a host.")?.trim_matches(['[', ']']);
    let secure = match uri.scheme_str() {
        Some("wss") => true,
        Some("ws") if pin.is_none() && (host.eq_ignore_ascii_case("localhost")
            || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())) => false,
        _ => return Err("Remote bridge links require HTTPS. Get a new link from the host.".into()),
    };
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let stream = TcpStream::connect((host, port)).await.map_err(|e| e.to_string())?;
    if !secure && !stream.peer_addr().is_ok_and(|addr| addr.ip().is_loopback()) {
        return Err("Plaintext bridge traffic is only allowed on loopback.".into());
    }
    let connector = if secure {
        Connector::Rustls(client_config(pin).map_err(|e| e.to_string())?)
    } else {
        Connector::Plain
    };
    let (ws, _) = client_async_tls_with_config(request, stream, None, Some(connector)).await
        .map_err(|e| e.to_string())?;
    Ok(ws)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    use std::time::Duration;
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    #[tokio::test]
    async fn encrypted_bridge_checks_the_pin_before_upgrading() {
        let identity = rcgen::generate_simple_self_signed(vec!["orbit-test".into()]).unwrap();
        let fingerprint = fingerprint(identity.cert.der().as_ref());
        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![identity.cert.der().clone()],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.signing_key.serialize_der())),
            ).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("wss://{}/ws", listener.local_addr().unwrap());
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let server = tokio::spawn(async move {
            let (wrong_pin, _) = listener.accept().await.unwrap();
            assert!(acceptor.accept(wrong_pin).await.is_err());
            let (untrusted, _) = listener.accept().await.unwrap();
            assert!(acceptor.accept(untrusted).await.is_err());
            let (correct, _) = listener.accept().await.unwrap();
            let tls = acceptor.accept(correct).await.unwrap();
            tokio_tungstenite::accept_async(tls).await.unwrap()
        });
        tokio::time::timeout(Duration::from_secs(8), async {
            let request = || url.as_str().into_client_request().unwrap();
            assert!(connect(request(), Some(&"00".repeat(32))).await.is_err());
            assert!(connect(request(), None).await.is_err());
            let _connected = connect(request(), Some(&fingerprint)).await.unwrap();
            server.await.unwrap();
        }).await.unwrap();
    }

    #[tokio::test]
    async fn remote_plaintext_is_rejected_before_connection() {
        let request = "ws://192.0.2.1:8787/ws".into_client_request().unwrap();
        let error = connect(request, None).await.err().unwrap();
        assert!(error.contains("require HTTPS"));
    }
}
