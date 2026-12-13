//! Smoke test against a real bridge: connect, create a Claude session (manual mode), send a
//! prompt, approve the first permission request, print the folded chat when the turn ends.
//!
//! cargo run -p naron-proto --example smoke -- ws://127.0.0.1:8790 [token|-] [claude|agy|codex]
//! With tools/fake-claude behind the bridge this uses no tokens (see tools/README.md).

use naron_proto::client::ClientEvent;
use naron_proto::request::{self, NewSession};
use naron_proto::{Backend, BridgeClient, ChatModel, ServerEvent, Target};
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let url = args.next().unwrap_or_else(|| "ws://127.0.0.1:8787".into());
    let token = args.next().filter(|t| t != "-");
    let backend = match args.next().as_deref() {
        Some("agy") => Backend::Agy,
        Some("codex") => Backend::Codex,
        _ => Backend::Claude,
    };
    let target = Target { base_url: url, token, fingerprint: std::env::var("NARON_BRIDGE_FINGERPRINT").or_else(|_| std::env::var("ORBIT_BRIDGE_FINGERPRINT")).ok() };
    let client = BridgeClient::connect(target, || {});
    let mut chat: Option<ChatModel> = None;
    let (mut asked_new, mut finished) = (false, false);
    let start = Instant::now();
    while !finished && start.elapsed() < Duration::from_secs(60) {
        for ev in client.poll() {
            match ev {
                ClientEvent::State(s) => println!("state: {s:?}"),
                ClientEvent::SendFailed { req_id } => println!("send failed: {req_id}"),
                ClientEvent::Event { event, .. } => {
                    match &event {
                        ServerEvent::Hello(h) if !asked_new => {
                            println!("hello: bridge {} on {} ({} sessions)", h.version, h.platform, h.sessions.len());
                            client.send(request::new_session(&NewSession { backend, mode: Some("manual".into()), ..Default::default() }));
                            asked_new = true;
                        }
                        ServerEvent::SessionCreated(s) if chat.is_none() => {
                            println!("created {}", s.id);
                            let mut c = ChatModel::new(&s.id);
                            c.send("hello from naron-proto");
                            client.send(request::prompt(&s.id, "hello from naron-proto", backend));
                            chat = Some(c);
                        }
                        ServerEvent::Error { message } => println!("bridge error: {message}"),
                        _ => {}
                    }
                    if let Some(c) = chat.as_mut() {
                        c.apply(&event);
                        if let Some(p) = c.permissions.first() {
                            println!("permission: {} -> allow_once", p.tool_call.title);
                            client.send(request::permission(&p.rpc_id, "allow_once"));
                            c.permissions.remove(0);
                        }
                        if matches!(event, ServerEvent::PromptFinished { .. }) && event_is_for(&event, &c.session_id) {
                            finished = true;
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let Some(c) = chat else { return eprintln!("no session") };
    for m in &c.messages {
        println!("--- {:?}{}: {:?}", m.role, if m.streaming { " (streaming)" } else { "" }, m.text);
        for t in &m.tool_calls {
            let indent = if t.parent_id.is_some() { "    " } else { "  " };
            println!("{indent}[{:?}] {} out={:?} agent={:?}", t.status, t.title, t.output, t.agent_text);
        }
    }
    println!("finished: {finished}");
}

fn event_is_for(ev: &ServerEvent, session: &str) -> bool {
    matches!(ev, ServerEvent::PromptFinished { session_id, .. } if session_id == session)
}
