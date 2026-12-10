//! Orbit bridge client, UI-agnostic (PLAN-egui-android.md P1).
//!
//! - [`types`]: what the bridge sends (sessions, permissions, usage), parsed leniently.
//! - [`event`]: server -> client messages as [`event::ServerEvent`].
//! - [`request`]: client -> server messages.
//! - [`sync`]: cloud conversations, setup sync, Claude Remote Control, auth/pairing shapes.
//! - [`chat`]: folds the event stream into a chat model exactly like the web client
//!   (`web/src/App.tsx`), filtered to one session.
//! - [`client`]: the WebSocket connection (tokio), reconnecting, with request/reply matching.
//!
//! Protocol reference: `tools/protocol-notes.md`.

pub mod chat;
pub mod client;
pub mod direct_api;
pub mod event;
pub mod https;
pub mod pair;
pub mod pty;
pub mod request;
pub mod sync;
pub mod types;
mod tls;

pub use chat::{ChatMessage, ChatModel, Role, ToolCallItem, ToolStatus};
pub use client::{BridgeClient, ClientEvent, ConnState, Target};
pub use event::{AcpUpdate, ServerEvent};
pub use pty::{PtyClient, PtyEvent, PtyKind, PtySpec};
pub use types::{Backend, Permission, SessionMeta};
