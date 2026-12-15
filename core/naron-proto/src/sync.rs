//! Cloud conversations, setup (config) sync, Claude Remote Control, auth status and pairing:
//! serde shapes for the requests and replies of those bridge messages.
//!
//! Field names/defaults mirror `web/src/types.ts` (`SyncConfig`, `CloudLocation`, ...) and the
//! handlers in `bridge/server.mjs`. Parsing is lenient like [`crate::types`].

use crate::types::Backend;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn main_branch() -> String {
    "main".into()
}

/// One entry of `cloudLocations` (web `CloudLocation`). Sent in `sync:configure`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudLocation {
    pub id: String,
    pub name: String,
    pub repo_url: String,
    pub branch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_sync: Option<bool>,
}

impl Default for CloudLocation {
    fn default() -> Self {
        CloudLocation { id: "primary".into(), name: "Primary".into(), repo_url: String::new(), branch: main_branch(), local_path: None, enabled: true, auto_sync: Some(false) }
    }
}

/// Web `CloudConfig` (localStorage `naron.cloud.v1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudConfig {
    pub enabled: bool,
    pub repo_url: String,
    pub branch: String,
    pub auto_sync: bool,
    pub locations: Vec<CloudLocation>,
    pub active_location_id: String,
}

impl Default for CloudConfig {
    fn default() -> Self {
        CloudConfig { enabled: false, repo_url: String::new(), branch: main_branch(), auto_sync: false, locations: vec![CloudLocation::default()], active_location_id: "primary".into() }
    }
}

impl CloudConfig {
    /// The location to use (web `getActiveCloudLocation`): `location_id`, else the active one, else the first.
    pub fn active_location(&self, location_id: Option<&str>) -> CloudLocation {
        let fallback = CloudLocation::default();
        let pick = |id: &str| self.locations.iter().find(|l| l.id == id);
        location_id
            .and_then(pick)
            .or_else(|| pick(&self.active_location_id))
            .or_else(|| self.locations.first())
            .unwrap_or(&fallback)
            .clone()
    }

    /// The `sync:configure` message the web sends when saving this config.
    pub fn configure_request(&self) -> Value {
        let a = self.active_location(None);
        crate::request::sync_configure(&json!({
            "autoSyncCloud": self.enabled && (self.auto_sync || a.auto_sync.unwrap_or(false)),
            "cloudRepoUrl": a.repo_url,
            "cloudBranch": if a.branch.is_empty() { "main" } else { &a.branch },
            "cloudLocations": self.locations,
            "activeCloudLocationId": if self.active_location_id.is_empty() { &a.id } else { &self.active_location_id },
        }))
    }
}

/// `{enabled, branch}` of one agent in the setup sync (`SetupSyncTarget`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupSyncTarget {
    pub enabled: bool,
    pub branch: String,
}

impl Default for SetupSyncTarget {
    fn default() -> Self {
        SetupSyncTarget { enabled: true, branch: main_branch() }
    }
}

/// Web `SyncConfig` (localStorage `naron.sync.v1`): sync of the agents' config dirs
/// (`~/.claude`, `~/.gemini`, `~/.codex`) through a git repo. `targets` keys: `claude`, `gemini`, `codex`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncConfig {
    pub enabled: bool,
    pub repo_url: String,
    pub branch: String,
    pub gemini_branch: String,
    pub sync_gemini: bool,
    pub auto_sync: bool,
    /// `claude` | `gemini` | `codex`.
    pub base_agent: String,
    pub targets: BTreeMap<String, SetupSyncTarget>,
    pub sync_peer_branch: String,
}

impl Default for SyncConfig {
    fn default() -> Self {
        let tg = |enabled: bool, branch: &str| SetupSyncTarget { enabled, branch: branch.into() };
        SyncConfig {
            enabled: false,
            repo_url: String::new(),
            branch: main_branch(),
            gemini_branch: "gemini".into(),
            sync_gemini: true,
            auto_sync: false,
            base_agent: "claude".into(),
            targets: BTreeMap::from([("claude".into(), tg(true, "main")), ("gemini".into(), tg(true, "gemini")), ("codex".into(), tg(false, "codex"))]),
            sync_peer_branch: String::new(),
        }
    }
}

impl SyncConfig {
    fn target(&self, k: &str) -> SetupSyncTarget {
        self.targets.get(k).cloned().unwrap_or_default()
    }

    /// The `sync:configure` message the web sends when saving this config.
    pub fn configure_request(&self) -> Value {
        crate::request::sync_configure(&json!({
            "autoSyncAgentSetup": self.enabled && self.auto_sync,
            "setupRepoUrl": self.repo_url,
            "claudeBranch": self.target("claude").branch,
            "geminiBranch": self.target("gemini").branch,
            "syncGemini": self.target("gemini").enabled,
            "setupBaseAgent": self.base_agent,
            "setupTargets": self.targets,
        }))
    }
}

/// `sync:merge_branch` direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BranchSyncDirection {
    PullIntoBase,
    PushToOther,
    #[default]
    Bidirectional,
}

impl BranchSyncDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            BranchSyncDirection::PullIntoBase => "pull-into-base",
            BranchSyncDirection::PushToOther => "push-to-other",
            BranchSyncDirection::Bidirectional => "bidirectional",
        }
    }
}

/// A conversation in the cloud store (`cloud:list` entry, web `CloudConversationMeta`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudConversationMeta {
    pub id: String,
    pub title: String,
    pub backend: Backend,
    pub cwd: String,
    pub source_host: String,
    pub location_id: String,
    pub location_name: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub message_count: u32,
}

fn default_tool_status() -> String {
    "completed".into()
}

/// One tool/skill/sub-agent call used inside a saved assistant message (`CloudMessage.toolCalls`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudToolCall {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default = "default_tool_status")]
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_text: Option<String>,
}

/// One message of a saved conversation (`role` user|assistant|system).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudMessage {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend: Option<Backend>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<CloudToolCall>,
    pub timestamp: u64,
}

/// A full saved conversation (`cloud:loaded.conversation`, `cloud:saved.conversation`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudConversation {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub backend: Backend,
    pub cwd: String,
    pub source_host: String,
    pub location_id: String,
    pub location_name: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub messages: Vec<CloudMessage>,
    /// Messages still waiting to be sent (absent in older files).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<String>,
}

/// Reply to `cloud:init` (`cloud:inited`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudInited {
    pub ok: bool,
    pub location: CloudInitLocation,
    pub log: String,
    pub conversations: Vec<CloudConversationMeta>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudInitLocation {
    pub id: String,
    pub name: String,
    pub root_dir: String,
    pub branch: String,
    pub repo_url: String,
}

/// Reply to `cloud:status` / `cloud:sync` (`cloud:result`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudResult {
    /// `status` | `sync`.
    pub action: String,
    pub ok: bool,
    pub log: String,
    pub conversations: Vec<CloudConversationMeta>,
}

/// Reply to `cloud:save` (`cloud:saved`). `ok` is false when the optional push failed
/// (the conversation is still saved locally).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudSaved {
    pub ok: bool,
    pub conversation: CloudConversation,
    pub conversations: Vec<CloudConversationMeta>,
    pub log: String,
}

/// Reply to `sync:status|pull|push` (`sync:result`). `initialized/remote/branch/dirty` only on `status`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncResult {
    pub action: String,
    pub ok: bool,
    pub log: String,
    pub initialized: bool,
    pub remote: String,
    pub branch: String,
    pub dirty: bool,
}

/// Reply to `sync:merge_branch` (`sync:branch_result`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncBranchResult {
    pub direction: String,
    pub other_branch: String,
    pub ok: bool,
    pub log: String,
    /// Conflicting files when a merge was aborted.
    pub conflicts: Vec<String>,
}

/// Reply to `config_host:push` / `config_host:pull` (`config_host:result`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConfigHostResult {
    pub action: String,
    pub ok: bool,
    pub message: String,
    pub content: Option<String>,
}

/// Reply to `sync:all` (`sync:all_result`) and the broadcast `sync:auto_report` (same shape;
/// the broadcast is only sent when `summary` is non-empty).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncReport {
    pub ok: bool,
    pub summary: String,
    pub details: String,
    pub conversations: Vec<CloudConversationMeta>,
}

/// `syncDefaults` (in `bridge:hello` and `sync:configured`): what the bridge has stored.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncDefaults {
    pub auto_sync_cloud: bool,
    pub auto_sync_agent_setup: bool,
    pub cloud_repo_url: String,
    pub cloud_branch: String,
    pub cloud_locations: Vec<CloudLocation>,
    pub active_cloud_location_id: String,
    pub setup_repo_url: String,
    pub claude_branch: String,
    pub gemini_branch: String,
    pub setup_base_agent: String,
    pub setup_targets: BTreeMap<String, SetupSyncTarget>,
}

/// Reply to `sync:configure` (`sync:configured`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncConfigured {
    pub ok: bool,
    pub sync_defaults: SyncDefaults,
    /// The bridge's raw `naron-config.json` after the merge.
    pub config: Value,
}

/// `claude:rc_status.rc`: Claude Remote Control (`claude remote-control`, PC bridges only).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ClaudeRcStatus {
    pub available: bool,
    pub running: bool,
    /// The `https://claude.ai/code/...` session link, once printed.
    pub url: String,
    /// Last ~5000 chars of output.
    pub log: String,
}

/// `auth:status.authStatus` (also in `bridge:hello` and `auth:done`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct AuthStatus {
    pub agy: bool,
    pub claude: bool,
    pub codex: bool,
    pub kimi: bool,
    pub local: bool,
}

impl AuthStatus {
    pub fn get(&self, b: Backend) -> bool {
        match b {
            Backend::Agy => self.agy,
            Backend::Claude => self.claude,
            Backend::Codex => self.codex,
            Backend::Kimi => self.kimi,
            Backend::Local => self.local,
        }
    }
}

/// `bridge:pairing_info.pairing` (also in `bridge:hello`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PairingInfo {
    pub host: String,
    pub port: u16,
    pub is_lan: bool,
    pub ips: Vec<String>,
    pub token: String,
    /// `phone` | `pc`.
    pub kind: String,
    pub label: String,
    pub primary_url: String,
    /// `orbit://pair?url=..&kind=..&label=..[&token=..]`.
    pub pairing_uri: String,
}

/// `setup:started`: an install/update began (`target` absent for `setup:install_agy`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetupStarted {
    pub target: Option<Backend>,
    pub update: bool,
}

/// `setup:done`: end of an install/update. `available` is the `<target>Available` flag.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetupDone {
    pub target: Backend,
    pub ok: bool,
    pub exit_code: Option<i64>,
    pub available: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::ServerEvent;
    use crate::request;

    fn ev(v: Value) -> ServerEvent {
        ServerEvent::parse(&v).unwrap()
    }

    #[test]
    fn cloud_replies() {
        // shapes from listCloudConversations / saveCloudConversation / initCloudRepo
        let meta = json!({"id": "claude-1", "title": "Fix bug", "backend": "claude", "cwd": "C:/p", "sourceHost": "PC", "locationId": "primary", "locationName": "Primary", "createdAt": 1700000000000u64, "updatedAt": 1700000100000u64, "messageCount": 4});
        let ServerEvent::CloudList(l) = ev(json!({"type": "cloud:list", "ok": true, "conversations": [meta.clone()]})) else { panic!() };
        assert_eq!(l[0].backend, Backend::Claude);
        assert_eq!(l[0].message_count, 4);
        assert_eq!(l[0].location_name, "Primary");

        let ServerEvent::CloudInited(i) = ev(json!({"type": "cloud:inited", "ok": false, "location": {"id": "primary", "name": "Primary", "rootDir": "/h/.naron-cloud", "branch": "main", "repoUrl": "https://x/y.git"}, "log": "Initialized git repo", "conversations": []})) else { panic!() };
        assert!(!i.ok);
        assert_eq!(i.location.root_dir, "/h/.naron-cloud");

        let ServerEvent::CloudResult(r) = ev(json!({"type": "cloud:result", "action": "sync", "ok": true, "log": "ok", "conversations": [meta]})) else { panic!() };
        assert_eq!((r.action.as_str(), r.conversations.len()), ("sync", 1));

        let conv = json!({"version": 1, "id": "c1", "title": "T", "backend": "agy", "cwd": "", "sourceHost": "h", "locationId": "primary", "locationName": "Primary", "createdAt": 1, "updatedAt": 2,
            "messages": [{"role": "user", "text": "hi", "timestamp": 5}, {"role": "assistant", "backend": "agy", "text": "yo", "thinking": "hm", "toolCalls": [{"id": "t1", "title": "Read a.rs", "kind": "read", "status": "completed", "input": "{\"file_path\":\"a.rs\"}"}], "timestamp": 6}]});
        let ServerEvent::CloudSaved(s) = ev(json!({"type": "cloud:saved", "ok": true, "conversation": conv.clone(), "conversations": [], "log": "Saved cloud conversation c1 (Primary)"})) else { panic!() };
        assert_eq!(s.conversation.messages[1].thinking.as_deref(), Some("hm"));
        assert_eq!(s.conversation.messages[1].tool_calls.len(), 1);
        assert_eq!(s.conversation.messages[1].tool_calls[0].title, "Read a.rs");
        let ServerEvent::CloudLoaded(c) = ev(json!({"type": "cloud:loaded", "ok": true, "conversation": conv})) else { panic!() };
        assert_eq!(c.messages[0].role, "user");
        assert!(c.messages[0].tool_calls.is_empty());
        assert_eq!(c.messages[1].backend, Some(Backend::Agy));
        assert_eq!(c.messages[1].tool_calls[0].status, "completed");
    }

    #[test]
    fn sync_replies() {
        let ServerEvent::SyncResult(r) = ev(json!({"type": "sync:result", "action": "status", "ok": true, "initialized": true, "remote": "git@x:y.git", "branch": "main", "dirty": true, "log": "Base agent: claude"})) else { panic!() };
        assert!(r.initialized && r.dirty && r.action == "status");
        let ServerEvent::SyncResult(r) = ev(json!({"type": "sync:result", "action": "pull", "ok": false, "log": "Set a Git repository URL"})) else { panic!() };
        assert!(!r.ok && !r.initialized);
        let ServerEvent::SyncBranchResult(b) = ev(json!({"type": "sync:branch_result", "direction": "bidirectional", "otherBranch": "main-laptop", "ok": false, "conflicts": ["a.md"], "log": "Merge conflict"})) else { panic!() };
        assert_eq!(b.conflicts, vec!["a.md"]);
        let rep = json!({"ok": true, "summary": "Synced: cloud(Primary) ok", "details": "[claude] up to date", "conversations": []});
        let mut all = rep.clone();
        all["type"] = "sync:all_result".into();
        assert!(matches!(ev(all), ServerEvent::SyncAllResult(r) if r.summary.starts_with("Synced")));
        let mut auto = rep;
        auto["type"] = "sync:auto_report".into();
        assert!(matches!(ev(auto), ServerEvent::SyncAutoReport(_)));
        let ServerEvent::SyncConfigured(c) = ev(json!({"type": "sync:configured", "ok": true,
            "syncDefaults": {"autoSyncCloud": true, "autoSyncAgentSetup": false, "cloudRepoUrl": "u", "cloudBranch": "main", "cloudLocations": [{"id": "primary", "name": "Primary", "repoUrl": "u", "branch": "main", "enabled": true}], "activeCloudLocationId": "primary", "setupRepoUrl": "", "claudeBranch": "main", "geminiBranch": "gemini", "setupBaseAgent": "claude", "setupTargets": {"claude": {"enabled": true, "branch": "main"}, "gemini": {"enabled": true, "branch": "gemini"}, "codex": {"enabled": false, "branch": "codex"}}},
            "config": {"cloudRepoUrl": "u"}})) else { panic!() };
        assert!(c.sync_defaults.auto_sync_cloud);
        assert!(!c.sync_defaults.setup_targets["codex"].enabled);
        assert_eq!(c.sync_defaults.cloud_locations[0].repo_url, "u");
    }

    #[test]
    fn rc_auth_pairing_setup() {
        let ServerEvent::ClaudeRc(rc) = ev(json!({"type": "claude:rc_status", "rc": {"available": true, "running": true, "url": "https://claude.ai/code/abc", "log": "Starting"}})) else { panic!() };
        assert!(rc.running && rc.url.ends_with("abc"));
        let ServerEvent::AuthStatus(a) = ev(json!({"type": "auth:status", "authStatus": {"agy": false, "claude": true, "codex": false, "local": true}})) else { panic!() };
        assert!(a.get(Backend::Claude) && !a.get(Backend::Agy));
        let ServerEvent::PairingInfo(p) = ev(json!({"type": "bridge:pairing_info", "pairing": {"host": "0.0.0.0", "port": 8787, "isLan": true, "ips": ["192.168.1.5"], "token": "tk", "kind": "pc", "label": "PC", "primaryUrl": "http://192.168.1.5:8787", "pairingUri": "orbit://pair?url=x&kind=pc&label=PC&token=tk"}})) else { panic!() };
        assert!(p.is_lan && p.port == 8787 && p.ips.len() == 1);
        assert!(matches!(ev(json!({"type": "bridge:update_started", "written": 8, "buildTag": "b1"})), ServerEvent::BridgeUpdateStarted { written: 8, .. }));
        assert_eq!(ev(json!({"type": "setup:started", "target": "claude", "update": true})), ServerEvent::SetupStarted(SetupStarted { target: Some(Backend::Claude), update: true }));
        assert_eq!(ev(json!({"type": "setup:started"})), ServerEvent::SetupStarted(SetupStarted { target: None, update: false }));
        assert_eq!(ev(json!({"type": "setup:accepted"})), ServerEvent::SetupAccepted);
        let ServerEvent::SetupDone(d) = ev(json!({"type": "setup:done", "target": "codex", "ok": false, "exitCode": 1, "codexAvailable": false})) else { panic!() };
        assert_eq!((d.target, d.ok, d.exit_code, d.available), (Backend::Codex, false, Some(1), Some(false)));
        let ServerEvent::Hello(h) = ev(json!({"type": "bridge:hello", "syncDefaults": {"cloudRepoUrl": "u"}})) else { panic!() };
        assert_eq!(h.sync_defaults.unwrap().cloud_repo_url, "u");
    }

    #[test]
    fn request_shapes() {
        let cfg = SyncConfig { repo_url: "r".into(), enabled: true, auto_sync: true, ..Default::default() };
        let m = request::sync_action("pull", &cfg, None);
        assert_eq!(m["type"], "sync:pull");
        assert_eq!(m["branch"], "main");
        assert_eq!(m["geminiBranch"], "gemini");
        assert_eq!(m["syncGemini"], true);
        assert_eq!(m["targets"]["codex"], json!({"enabled": false, "branch": "codex"}));
        assert!(m.get("message").is_none());
        let c = cfg.configure_request();
        assert_eq!((c["type"].as_str(), c["autoSyncAgentSetup"].as_bool(), c["setupBaseAgent"].as_str()), (Some("sync:configure"), Some(true), Some("claude")));
        let mb = request::sync_merge_branch(&cfg, "main-laptop", BranchSyncDirection::PullIntoBase);
        assert_eq!((mb["baseBranch"].as_str(), mb["direction"].as_str()), (Some("main"), Some("pull-into-base")));

        let cloud = CloudConfig { enabled: true, auto_sync: true, ..Default::default() };
        let c = cloud.configure_request();
        assert_eq!(c["autoSyncCloud"], true);
        assert_eq!(c["cloudLocations"][0]["id"], "primary");
        assert!(c["cloudLocations"][0].get("localPath").is_none());
        let loc = CloudLocation { repo_url: "u".into(), ..Default::default() };
        let m = request::cloud_action("sync", &loc);
        assert_eq!((m["type"].as_str(), m["repoUrl"].as_str(), m["localPath"].as_str()), (Some("cloud:sync"), Some("u"), Some("")));
        let msgs = [CloudMessage { role: "user".into(), text: "hi".into(), timestamp: 1, ..Default::default() }];
        let m = request::cloud_save("s1", "T", Backend::Claude, "/w", &msgs, &["next".into()], &loc, true);
        assert_eq!((m["autoPush"].as_bool(), m["backend"].as_str(), m["repoUrl"].as_str()), (Some(true), Some("claude"), Some("u")));
        assert_eq!(m["queued"], json!(["next"]));
        assert_eq!(m["messages"][0], json!({"role": "user", "text": "hi", "timestamp": 1}));
        assert_eq!(request::cloud_save("s", "T", Backend::Agy, "", &[], &[], &loc, false)["repoUrl"], "");
        assert_eq!(request::cloud_load("c", Some("p"), None), json!({"type": "cloud:load", "id": "c", "locationId": "p", "localPath": ""}));
        assert_eq!(request::cloud_list(None), json!({"type": "cloud:list"}));
        assert_eq!(request::claude_rc_start(Some("/w")), json!({"type": "claude:rc_start", "cwd": "/w"}));
        assert_eq!(request::auth_status(), json!({"type": "auth:status"}));
        assert_eq!(request::bridge_update_files(&[("server.mjs".into(), "QQ==".into())], "t")["files"]["server.mjs"], "QQ==");
    }
}
