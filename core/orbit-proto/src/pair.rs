//! One-shot confirmation exchange with a host (Acrux or a phone), separate from the chat socket.

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::sync::mpsc as events;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest, http::Uri};

pub enum PairEvent {
    Code(String),
    Linked(String),
    Error(String),
}

pub struct PairClient {
    confirm: mpsc::Sender<()>,
    events: events::Receiver<PairEvent>,
}

impl PairClient {
    pub fn start(base: &str, invite: &str, fingerprint: &str, wake: impl Fn() + Send + 'static) -> Result<Self, String> {
        if invite.len() != 64 || !invite.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Invalid pairing invitation.".into());
        }
        if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("The pairing invitation is missing a valid certificate fingerprint.".into());
        }
        let fingerprint = fingerprint.to_owned();
        let base: Uri = base.parse().map_err(|_| "Invalid pairing address.")?;
        if base.scheme_str() != Some("wss") || base.authority().is_none_or(|a| a.as_str().contains('@'))
            || !matches!(base.path(), "" | "/") || base.query().is_some()
        {
            return Err("A pairing link must point directly to its host and port.".into());
        }
        let url = format!("wss://{}/pair?invite={invite}", base.authority().unwrap());
        let (confirm, input) = mpsc::channel(1);
        let (output, events) = events::channel();
        std::thread::Builder::new().name("orbit-pair".into()).spawn(move || {
            let emit = |event| {
                let _ = output.send(event);
                wake();
            };
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => runtime,
                Err(_) => {
                    emit(PairEvent::Error("Could not start pairing.".into()));
                    return;
                }
            };
            let result = runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(100), exchange(url, &fingerprint, input, &emit)).await
            });
            match result {
                Ok(Ok(())) => {}
                Ok(Err(message)) => emit(PairEvent::Error(message)),
                Err(_) => emit(PairEvent::Error("The pairing request expired.".into())),
            }
        }).map_err(|_| "Could not start pairing.")?;
        Ok(Self { confirm, events })
    }

    pub fn confirm(&self) {
        let _ = self.confirm.try_send(());
    }

    pub fn poll(&self) -> impl Iterator<Item = PairEvent> + '_ {
        self.events.try_iter()
    }
}

async fn exchange(
    url: String,
    fingerprint: &str,
    mut input: mpsc::Receiver<()>,
    emit: &impl Fn(PairEvent),
) -> Result<(), String> {
    let request = url.into_client_request().map_err(|_| "Invalid pairing invitation.")?;
    let mut socket = tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(10), crate::tls::connect(request, Some(fingerprint))) => {
            result.map_err(|_| "The host did not respond.")?
                .map_err(|err| format!("Could not open the encrypted pairing invitation: {err}"))?
        }
        _ = input.recv() => return Ok(()),
    };
    let mut code_received = false;
    let mut confirmed = false;
    loop {
        tokio::select! {
            item = socket.next() => {
                let Some(Ok(message)) = item else { return Err("The host closed the pairing request.".into()); };
                let Message::Text(text) = message else { continue };
                let value: Value = serde_json::from_str(&text).map_err(|_| "Invalid reply from the host.")?;
                match value["type"].as_str() {
                    Some("pair:code") if !code_received => {
                        let code = value["code"].as_str().filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit()))
                            .ok_or("Invalid matching code from the host.")?;
                        code_received = true;
                        emit(PairEvent::Code(code.to_owned()));
                    }
                    Some("pair:linked") if confirmed => {
                        let token = value["token"].as_str().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                            .ok_or("Invalid credential from the host.")?;
                        emit(PairEvent::Linked(token.to_owned()));
                        return Ok(());
                    }
                    Some("pair:error") => return Err(value["message"].as_str().unwrap_or("The host declined the request.").to_owned()),
                    _ => return Err("Unexpected pairing reply from the host.".into()),
                }
            }
            item = input.recv() => {
                match item {
                    None => {
                        let _ = socket.close(None).await;
                        return Ok(());
                    }
                    Some(()) if code_received && !confirmed => {
                        socket.send(Message::Text("confirm".into())).await.map_err(|_| "Could not confirm with the host.")?;
                        confirmed = true;
                    }
                    _ => {}
                }
            }
        }
    }
}
