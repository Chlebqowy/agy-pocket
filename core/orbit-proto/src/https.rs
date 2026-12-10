//! Small asynchronous HTTPS existence probe for optional linked sites.

use crate::tls;
use rustls::pki_types::ServerName;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

pub struct HttpsProbe {
    rx: Receiver<bool>,
}

impl HttpsProbe {
    pub fn start<F>(url: &str, wake: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let url = url.to_owned();
        std::thread::Builder::new()
            .name("orbit-https-probe".into())
            .spawn(move || {
                let exists = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .is_ok_and(|rt| rt.block_on(check(&url)));
                let _ = tx.send(exists);
                wake();
            })
            .expect("spawn orbit-https-probe thread");
        Self { rx }
    }

    pub fn poll(&self) -> Option<bool> {
        self.rx.try_recv().ok()
    }
}

async fn check(url: &str) -> bool {
    tokio::time::timeout(Duration::from_secs(8), check_inner(url))
        .await
        .unwrap_or(false)
}

async fn check_inner(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = authority
        .rsplit_once(':')
        .and_then(|(host, port)| port.parse::<u16>().ok().map(|port| (host, port)))
        .unwrap_or((authority, 443));
    if host.is_empty() {
        return false;
    }
    let Ok(tcp) = TcpStream::connect((host, port)).await else {
        return false;
    };
    let Ok(config) = tls::client_config(None) else {
        return false;
    };
    let Ok(server_name) = ServerName::try_from(host.to_owned()) else {
        return false;
    };
    let Ok(mut stream) = TlsConnector::from(config).connect(server_name, tcp).await else {
        return false;
    };
    let host_header = if port == 443 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let request = format!(
        "HEAD /{path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: Orbit\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).await.is_err() {
        return false;
    }
    let mut status = String::new();
    BufReader::new(stream)
        .read_line(&mut status)
        .await
        .ok()
        .and_then(|_| status.split_whitespace().nth(1)?.parse::<u16>().ok())
        .is_some_and(status_exists)
}

fn status_exists(status: u16) -> bool {
    (200..400).contains(&status)
}

#[cfg(test)]
mod tests {
    use super::status_exists;

    #[test]
    fn only_success_and_redirects_make_a_site_visible() {
        assert!(status_exists(200));
        assert!(status_exists(301));
        assert!(!status_exists(404));
        assert!(!status_exists(500));
    }
}
