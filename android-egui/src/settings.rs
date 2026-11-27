//! Settings that survive restarts: bridge targets (Phone, PC, added peers with their tokens),
//! the active target, agent, effects and agent colours. Same meaning as the web app's
//! localStorage keys (`web/src/App.tsx` `loadTargets`), stored as `settings.json` in
//! [`crate::platform::data_dir`]. Loading is lenient: anything missing or broken falls back to
//! the defaults, and the built-in Phone and PC targets always exist.

use crate::Effects;
use crate::backdrop::Link;
use orbit_proto::{Backend, Target};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Phone,
    Pc,
}

/// One bridge Orbit can connect to. `url` is `http://host:port` like the web app's
/// (`ws://` is accepted too).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeTarget {
    pub id: String,
    pub kind: TargetKind,
    pub label: String,
    pub url: String,
    #[serde(default)]
    pub hide_url: bool,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub default_workspace: String,
}

pub const PHONE_ID: &str = "phone";
pub const PC_ID: &str = "pc";
const TERMUX_HOME: &str = "/data/data/com.termux/files/home";

impl BridgeTarget {
    pub fn phone() -> Self {
        Self {
            id: PHONE_ID.into(),
            kind: TargetKind::Phone,
            label: "Phone".into(),
            url: "http://127.0.0.1:8787".into(),
            hide_url: false,
            token: String::new(),
            default_workspace: TERMUX_HOME.into(),
        }
    }

    pub fn pc() -> Self {
        Self {
            id: PC_ID.into(),
            kind: TargetKind::Pc,
            label: "PC".into(),
            url: "http://192.168.1.100:8787".into(),
            hide_url: false,
            token: String::new(),
            default_workspace: String::new(),
        }
    }

    /// Phone and PC are built in: they can be edited but not removed or renamed.
    pub fn is_builtin(&self) -> bool {
        self.id == PHONE_ID || self.id == PC_ID
    }

    pub fn is_localhost(&self) -> bool {
        let rest = self.url.trim().split_once("://").map_or(self.url.trim(), |(_, r)| r);
        let host = rest.split(['/', '?']).next().unwrap_or("");
        let host = host.rsplit_once(':').filter(|(h, _)| !h.ends_with(':') && *h != "[").map_or(host, |(h, _)| h);
        matches!(host, "127.0.0.1" | "localhost" | "[::1]")
    }

    /// The Termux bridge on this phone: the only one Orbit can start itself.
    pub fn is_this_phone(&self) -> bool {
        self.id == PHONE_ID && self.is_localhost()
    }

    /// Colour shift for this target (`linkMode` in the web app).
    pub fn link(&self) -> Link {
        match self.kind {
            TargetKind::Phone if self.is_this_phone() => Link::Phone,
            TargetKind::Phone => Link::PeerPhone,
            TargetKind::Pc => Link::Pc,
        }
    }

    /// What [`orbit_proto::BridgeClient`] connects to: `http(s)://` becomes `ws(s)://`, a bare
    /// `host:port` gets `ws://`.
    pub fn ws_target(&self) -> Target {
        let url = self.url.trim().trim_end_matches('/');
        let ws = if let Some(rest) = strip_prefix_ci(url, "http://") {
            format!("ws://{rest}")
        } else if let Some(rest) = strip_prefix_ci(url, "https://") {
            format!("wss://{rest}")
        } else if url.contains("://") {
            url.to_owned()
        } else {
            format!("ws://{url}")
        };
        let token = self.token.trim();
        Target { base_url: ws, token: (!token.is_empty()).then(|| token.to_owned()) }
    }

    /// Encodes this target in Orbit's `orbit://pair?...` format so another device can pair
    /// by scanning the QR code or pasting the link (PLAN Z3).
    pub fn pairing_link(&self) -> String {
        let mut qs = format!("url={}", percent_encode(self.url.trim()));
        let tok = self.token.trim();
        if !tok.is_empty() {
            qs.push_str(&format!("&token={}", percent_encode(tok)));
        }
        let kind = match self.kind {
            TargetKind::Phone => "phone",
            TargetKind::Pc => "pc",
        };
        qs.push_str(&format!("&kind={kind}"));
        let label = self.label.trim();
        if !label.is_empty() {
            qs.push_str(&format!("&label={}", percent_encode(label)));
        }
        format!("orbit://pair?{qs}")
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, tail) = s.split_at_checked(prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    #[default]
    Dark,
    BlackHole,
    Light,
    LightColor,
    Slate,
    Custom,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 6] = [
        ThemeMode::Dark,
        ThemeMode::BlackHole,
        ThemeMode::Light,
        ThemeMode::LightColor,
        ThemeMode::Slate,
        ThemeMode::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::BlackHole => "black-hole",
            ThemeMode::Light => "light",
            ThemeMode::LightColor => "light-color",
            ThemeMode::Slate => "slate",
            ThemeMode::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "Orbit (Dark)",
            ThemeMode::BlackHole => "Black Hole",
            ThemeMode::Light => "Starlight (Light)",
            ThemeMode::LightColor => "Aurora Light",
            ThemeMode::Slate => "Slate (Dark Gray)",
            ThemeMode::Custom => "Custom",
        }
    }

    pub fn is_light(self) -> bool {
        matches!(self, ThemeMode::Light | ThemeMode::LightColor)
    }

    /// Base agent palette used when "Agent colours" is off (user: "for aurora the default is local").
    pub fn base_agent(self) -> crate::backdrop::Agent {
        match self {
            ThemeMode::LightColor => crate::backdrop::Agent::Local,
            _ => crate::backdrop::Agent::Agy,
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontMode {
    #[default]
    Default,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomPalette {
    pub bg: String,
    pub surface: String,
    pub accent: String,
    pub text: String,
}

impl Default for CustomPalette {
    fn default() -> Self {
        Self {
            bg: "#32303c".into(),
            surface: "#423f50".into(),
            accent: "#a855f7".into(),
            text: "#f3effa".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub targets: Vec<BridgeTarget>,
    pub active_target: String,
    pub agent: Backend,
    /// `"full"` / `"fast"` like `<html data-effects>`.
    pub effects: String,
    /// Agent colours on (the palette follows the agent) or off (the theme's base palette).
    pub follow_agent: bool,
    pub theme: ThemeMode,
    pub font: FontMode,
    pub custom_palette: CustomPalette,
    pub recent_cwds: Vec<String>,
    pub recent_files: Vec<String>,
    /// Cloud conversations (web localStorage `agy-pocket.cloud.v1`); saving also sends
    /// `configure_request()`. Settings > Sync and the drawer's Cloud section.
    pub cloud: orbit_proto::sync::CloudConfig,
    /// Agent config git sync (web `agy-pocket.sync.v1`); saving also sends `configure_request()`.
    pub sync: orbit_proto::sync::SyncConfig,
    /// Preferred terminal editor (web `agy-pocket.editor.v1`): `auto` or a command name.
    pub editor_pref: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            targets: vec![BridgeTarget::phone(), BridgeTarget::pc()],
            active_target: PHONE_ID.into(),
            agent: Backend::Claude,
            effects: "full".into(),
            follow_agent: true,
            theme: ThemeMode::Dark,
            font: FontMode::Default,
            custom_palette: CustomPalette::default(),
            recent_cwds: Vec::new(),
            recent_files: Vec::new(),
            cloud: Default::default(),
            sync: Default::default(),
            editor_pref: "auto".into(),
        }
    }
}

impl Settings {
    const FILE: &'static str = "settings.json";

    /// Reads `settings.json` from `dir`; defaults when it's missing or unreadable.
    pub fn load(dir: &Path) -> Self {
        let parsed = std::fs::read_to_string(dir.join(Self::FILE)).ok().and_then(|s| serde_json::from_str::<Settings>(&s).ok());
        let mut s = parsed.unwrap_or_default();
        s.repair();
        s
    }

    /// Writes `settings.json` (to a temp file first, so a crash never leaves half a file).
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp: PathBuf = dir.join(format!("{}.tmp", Self::FILE));
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, dir.join(Self::FILE))
    }

    /// Built-in targets present (first), ids unique, active target valid.
    fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.targets.retain(|t| !t.id.is_empty() && seen.insert(t.id.clone()));
        for (i, builtin) in [BridgeTarget::phone(), BridgeTarget::pc()].into_iter().enumerate() {
            match self.targets.iter().position(|t| t.id == builtin.id) {
                Some(pos) => {
                    let mut t = self.targets.remove(pos);
                    t.kind = builtin.kind;
                    t.label = builtin.label;
                    self.targets.insert(i, t);
                }
                None => self.targets.insert(i, builtin),
            }
        }
        if !self.targets.iter().any(|t| t.id == self.active_target) {
            self.active_target = PHONE_ID.into();
        }
        if self.effects != "fast" {
            self.effects = "full".into();
        }
    }

    pub fn effects(&self) -> Effects {
        if self.effects == "fast" { Effects::Fast } else { Effects::Full }
    }

    pub fn set_effects(&mut self, e: Effects) {
        self.effects = match e {
            Effects::Full => "full",
            Effects::Fast => "fast",
        }
        .into();
    }

    pub fn target(&self, id: &str) -> Option<&BridgeTarget> {
        self.targets.iter().find(|t| t.id == id)
    }

    pub fn target_mut(&mut self, id: &str) -> Option<&mut BridgeTarget> {
        self.targets.iter_mut().find(|t| t.id == id)
    }

    pub fn active(&self) -> &BridgeTarget {
        self.target(&self.active_target).unwrap_or(&self.targets[0])
    }

    /// Adds a peer ("PC 2", "Phone 2", ...) and returns its id.
    pub fn add_peer(&mut self, kind: TargetKind, init: Option<Pairing>) -> String {
        let n = self.targets.iter().filter(|t| t.kind == kind).count() + 1;
        let mut id = format!("peer-{}-{n}", if kind == TargetKind::Phone { "phone" } else { "pc" });
        while self.target(&id).is_some() {
            id.push('x');
        }
        let init = init.unwrap_or_default();
        let label = init.label.unwrap_or_else(|| if kind == TargetKind::Phone { format!("Phone {n}") } else { format!("PC {n}") });
        self.targets.push(BridgeTarget {
            id: id.clone(),
            kind,
            label,
            url: init.url.unwrap_or_else(|| "http://192.168.1.100:8787".into()),
            hide_url: false,
            token: init.token.unwrap_or_default(),
            default_workspace: if kind == TargetKind::Phone { TERMUX_HOME.into() } else { String::new() },
        });
        id
    }

    /// Removes a peer (not Phone or PC); the active target falls back to Phone.
    pub fn remove(&mut self, id: &str) {
        if self.target(id).is_some_and(|t| !t.is_builtin()) {
            self.targets.retain(|t| t.id != id);
            if self.active_target == id {
                self.active_target = PHONE_ID.into();
            }
        }
    }

    /// Applies a pasted pairing link (web `applyPairing`): onto the PC target when that's being
    /// edited and the link is for a PC, else as a new peer. Returns the target id it went to.
    pub fn apply_pairing(&mut self, editing: &str, p: Pairing) -> String {
        let kind = p.kind.unwrap_or_else(|| self.target(editing).map_or(TargetKind::Pc, |t| t.kind));
        if kind == TargetKind::Pc
            && editing == PC_ID
            && let Some(pc) = self.target_mut(PC_ID)
        {
            if let Some(url) = p.url {
                pc.url = url;
            }
            if let Some(token) = p.token {
                pc.token = token;
            }
            return PC_ID.into();
        }
        self.add_peer(kind, Some(p))
    }
}

/// What a pairing link carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pairing {
    pub url: Option<String>,
    pub token: Option<String>,
    pub kind: Option<TargetKind>,
    pub label: Option<String>,
}

/// Parses `orbit://pair?url=..&token=..&kind=..&label=..` or a `<url> [token]` line
/// (web `parsePairingInput`).
pub fn parse_pairing(raw: &str) -> Option<Pairing> {
    let s = raw.trim();
    let lower = s.to_ascii_lowercase();
    if !(lower.starts_with("orbit://") || lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    if let Some((_, query)) = s.split_once('?') {
        let params: Vec<(String, String)> = query
            .split('&')
            .filter_map(|kv| {
                let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
                Some((percent_decode(k)?, percent_decode(v)?))
            })
            .collect();
        let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.clone()).filter(|v| !v.is_empty());
        if let Some(url) = get("url") {
            let kind = if get("kind").as_deref() == Some("phone") { TargetKind::Phone } else { TargetKind::Pc };
            let label = get("label").unwrap_or_else(|| if kind == TargetKind::Phone { "Linked Phone".into() } else { "Linked PC".into() });
            return Some(Pairing { url: Some(url), token: Some(get("token").unwrap_or_default()), kind: Some(kind), label: Some(label) });
        }
    }
    let mut parts = s.split_whitespace();
    let url = parts.next()?.to_owned();
    Some(Pairing { url: Some(url), token: Some(parts.next().unwrap_or_default().to_owned()), kind: None, label: None })
}

/// `%XX` and `+` decoding; `None` for invalid UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'+', ..) => out.push(b' '),
            (b'%', Some(hi), Some(lo)) => {
                out.push(hi << 4 | lo);
                i += 2;
            }
            (c, ..) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_repair() {
        let mut s: Settings = serde_json::from_str(r#"{"targets":[{"id":"peer-pc-2","kind":"pc","label":"Work","url":"http://10.0.0.2:8787"}],"activeTarget":"gone","effects":"weird"}"#).unwrap();
        s.repair();
        let ids: Vec<_> = s.targets.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["phone", "pc", "peer-pc-2"]);
        assert_eq!(s.active_target, "phone");
        assert_eq!(s.effects(), Effects::Full);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("orbit-native-test-{}", std::process::id()));
        let mut s = Settings::default();
        let id = s.add_peer(TargetKind::Pc, None);
        s.target_mut(&id).unwrap().token = "secret".into();
        s.active_target = id.clone();
        s.set_effects(Effects::Fast);
        s.follow_agent = false;
        s.save(&dir).unwrap();
        let back = Settings::load(&dir);
        assert_eq!(back, s);
        assert!(!back.follow_agent);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Settings::load(&dir), Settings::default(), "missing file = defaults");
    }

    #[test]
    fn ws_targets_and_links() {
        let phone = BridgeTarget::phone();
        assert_eq!(phone.ws_target(), Target { base_url: "ws://127.0.0.1:8787".into(), token: None });
        assert_eq!(phone.link(), Link::Phone);
        let mut pc = BridgeTarget::pc();
        pc.url = "HTTPS://box.lan:9000/".into();
        pc.token = " t0k ".into();
        assert_eq!(pc.ws_target(), Target { base_url: "wss://box.lan:9000".into(), token: Some("t0k".into()) });
        assert_eq!(pc.link(), Link::Pc);
        pc.url = "serveré.local:9000".into();
        assert_eq!(pc.ws_target().base_url, "ws://serveré.local:9000");
        let mut other_phone = BridgeTarget::phone();
        other_phone.url = "192.168.1.7:8787".into();
        assert_eq!(other_phone.ws_target().base_url, "ws://192.168.1.7:8787");
        assert_eq!(other_phone.link(), Link::PeerPhone);
        other_phone.url = "http://localhost:8787".into();
        assert!(other_phone.is_this_phone());
    }

    #[test]
    fn pairing_links() {
        let p = parse_pairing("orbit://pair?url=http%3A%2F%2F10.0.0.5%3A8787&token=abc&kind=phone").unwrap();
        assert_eq!(p.url.as_deref(), Some("http://10.0.0.5:8787"));
        assert_eq!((p.token.as_deref(), p.kind, p.label.as_deref()), (Some("abc"), Some(TargetKind::Phone), Some("Linked Phone")));
        let p = parse_pairing("http://10.0.0.9:8787 tok").unwrap();
        assert_eq!((p.url.as_deref(), p.token.as_deref(), p.kind), (Some("http://10.0.0.9:8787"), Some("tok"), None));
        assert!(parse_pairing("hello").is_none());

        let mut s = Settings::default();
        let to = s.apply_pairing(PC_ID, parse_pairing("orbit://pair?url=http://10.1.1.1:8787&token=x").unwrap());
        assert_eq!(to, PC_ID);
        assert_eq!((s.active().id.as_str(), s.target(PC_ID).unwrap().token.as_str()), ("phone", "x"));
        let to = s.apply_pairing(PHONE_ID, parse_pairing("orbit://pair?url=http://10.1.1.2:8787&kind=phone").unwrap());
        assert_eq!(s.target(&to).unwrap().label, "Linked Phone");
        s.remove(&to);
        s.remove(PC_ID);
        assert_eq!(s.targets.len(), 2, "built-ins stay");
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("a%20b+c%zz%").as_deref(), Some("a b c%zz%"));
    }

    #[test]
    fn pairing_link_round_trips() {
        let mut pc = BridgeTarget::pc();
        pc.url = "http://100.64.0.12:8787".into();
        pc.token = "tok+1/2=3".into();
        let link = pc.pairing_link();
        assert!(link.starts_with("orbit://pair?url="));
        let parsed = parse_pairing(&link).unwrap();
        assert_eq!(parsed.url.as_deref(), Some("http://100.64.0.12:8787"));
        assert_eq!(parsed.token.as_deref(), Some("tok+1/2=3"));
        assert_eq!(parsed.kind, Some(TargetKind::Pc));
        assert_eq!(parsed.label.as_deref(), Some("PC"));
    }
}
