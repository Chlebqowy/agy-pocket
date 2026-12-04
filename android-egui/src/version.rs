//! Orbit's version scheme (README "Version numbers"): `A.B.C+D`.
//!
//! Cargo and npm need all of `A.B.C`, so their manifests keep it (`2.3.0`, `2.4.0+1`). Everywhere
//! people see the version, a zero `C` is dropped (`2.3`, `2.4+1`), as is `+0`.

use orbit_proto::event::Hello;
use serde_json::Value;

/// Compatibility of the app with the Termux bridge. Raise it when a change breaks that, together
/// with `TERMUX_BRIDGE_COMPAT` in `bridge/server.mjs`.
pub const TERMUX_BRIDGE_COMPAT: u32 = 1;
/// Compatibility of the app with the regular (standalone / PC) bridge. Raise it when a change
/// breaks that, together with `BRIDGE_COMPAT` in `bridge/server.mjs`.
pub const BRIDGE_COMPAT: u32 = 1;
/// Compatibility between Orbit and Acrux (PC link). Raise it when a change breaks that.
///
/// **Changing it?** Acrux (the PC app, `acrux` repo) has the same number: `PEER_COMPAT` in its
/// `src/lib.rs`. Raise both in the same piece of work. Never change one side only.
pub const PEER_COMPAT: u32 = 1;

/// Which compatibility channel applies to a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatKind {
    TermuxBridge,
    RegularBridge,
    Peer,
}

impl CompatKind {
    pub const ALL: [Self; 3] = [Self::TermuxBridge, Self::RegularBridge, Self::Peer];

    /// Plain-language label shown in Settings → About and notices.
    pub fn label(self) -> &'static str {
        match self {
            Self::TermuxBridge => "Termux bridge",
            Self::RegularBridge => "Regular bridge",
            Self::Peer => "PC link (Acrux)",
        }
    }

    /// Short name for the remote side in value strings (`App 1 · <remote> 1`).
    pub fn remote_label(self) -> &'static str {
        match self {
            Self::TermuxBridge | Self::RegularBridge => "Bridge",
            Self::Peer => "Acrux",
        }
    }

    /// The compatibility version compiled into this Orbit app.
    pub fn app_compat(self) -> u32 {
        match self {
            Self::TermuxBridge => TERMUX_BRIDGE_COMPAT,
            Self::RegularBridge => BRIDGE_COMPAT,
            Self::Peer => PEER_COMPAT,
        }
    }
}

/// Compatibility version reported by the currently connected bridge or peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteCompat {
    pub kind: CompatKind,
    /// `None` when connected to an older bridge that doesn't report a compatibility version.
    pub reported: Option<u32>,
}

/// A mismatch between this app's compatibility version and the connected bridge/peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompatMismatch {
    pub kind: CompatKind,
    pub app: u32,
    pub remote: Option<u32>,
}

/// Whether `versionInfo` describes a bridge running inside Termux.
pub fn is_termux_host(v: &Value) -> bool {
    v.get("termuxVersion").and_then(Value::as_str).is_some_and(|s| !s.is_empty())
        || v.get("hostKind").and_then(Value::as_str) == Some("termux")
}

fn u32_field(v: &Value, key: &str) -> Option<u32> {
    v.get(key).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

/// Extracts the compatibility channel and reported version for the active connection.
pub fn detect_remote(version_info: Option<&Value>, hello: Option<&Hello>) -> Option<RemoteCompat> {
    if let Some(peer) = hello.and_then(|h| h.peer_compat)
        && version_info.is_none()
    {
        return Some(RemoteCompat { kind: CompatKind::Peer, reported: Some(peer) });
    }
    let v = version_info?;
    if is_termux_host(v) {
        // Older bridges reported only `bridgeCompat` before Termux got its own number.
        let reported = u32_field(v, "termuxBridgeCompat").or_else(|| u32_field(v, "bridgeCompat"));
        Some(RemoteCompat { kind: CompatKind::TermuxBridge, reported })
    } else {
        let reported = u32_field(v, "bridgeCompat");
        Some(RemoteCompat { kind: CompatKind::RegularBridge, reported })
    }
}

/// Checks whether a connected bridge/peer has a different compatibility version than this app.
pub fn mismatch(remote: RemoteCompat) -> Option<CompatMismatch> {
    mismatch_against(remote, remote.kind.app_compat())
}

fn mismatch_against(remote: RemoteCompat, expected: u32) -> Option<CompatMismatch> {
    match remote.reported {
        Some(r) if r != expected => Some(CompatMismatch { kind: remote.kind, app: expected, remote: Some(r) }),
        Some(_) => None,
        // Pre-compat bridges (before compat numbers existed) match baseline 1, not higher.
        None if expected > 1 => Some(CompatMismatch { kind: remote.kind, app: expected, remote: None }),
        None => None,
    }
}

/// The shown form of a manifest version.
pub fn display(version: &str) -> String {
    let (core, fixes) = version.split_once('+').unwrap_or((version, "0"));
    let core = match core.split('.').collect::<Vec<_>>()[..] {
        [a, b, "0"] => format!("{a}.{b}"),
        _ => core.to_owned(),
    };
    if fixes == "0" { core } else { format!("{core}+{fixes}") }
}

/// Android `versionCode`: `A*1000000 + B*10000 + C*100 + D`.
#[cfg(test)]
pub fn code(version: &str) -> u32 {
    let (core, fixes) = version.split_once('+').unwrap_or((version, "0"));
    let mut parts = core.split('.').chain([fixes]).map(|p| p.parse::<u32>().expect("numeric version part"));
    let mut next = || parts.next().expect("A.B.C version");
    let (a, b, c, d) = (next(), next(), next(), next());
    a * 1_000_000 + b * 10_000 + c * 100 + d
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn display_drops_only_a_zero_third_part_and_zero_fixes() {
        for (manifest, shown) in
            [("3.0.0", "3.0"), ("2.3.0", "2.3"), ("2.4.0+1", "2.4+1"), ("2.4.1", "2.4.1"), ("2.4.1+3", "2.4.1+3"), ("2.4.1+0", "2.4.1")]
        {
            assert_eq!(display(manifest), shown);
        }
    }

    #[test]
    fn code_orders_releases() {
        assert_eq!(code("2.3.0"), 2_030_000);
        assert_eq!(code("2.4.1+3"), 2_040_103);
        assert!(code("2.4.0+9") < code("2.4.1") && code("2.4.9") < code("2.5.0"));
    }

    #[test]
    fn detects_separate_termux_and_regular_compat() {
        let termux = json!({ "hostKind": "termux", "bridgeCompat": 1, "termuxBridgeCompat": 2 });
        let detected = detect_remote(Some(&termux), None).unwrap();
        assert_eq!(detected, RemoteCompat { kind: CompatKind::TermuxBridge, reported: Some(2) });
        assert_eq!(
            mismatch_against(detected, 1),
            Some(CompatMismatch { kind: CompatKind::TermuxBridge, app: 1, remote: Some(2) })
        );
        assert_eq!(mismatch_against(detected, 2), None);

        // Regular bridge reads bridgeCompat, ignoring termuxBridgeCompat.
        let pc = json!({ "hostKind": "pc", "bridgeCompat": 1, "termuxBridgeCompat": 2 });
        let detected = detect_remote(Some(&pc), None).unwrap();
        assert_eq!(detected, RemoteCompat { kind: CompatKind::RegularBridge, reported: Some(1) });
        assert_eq!(mismatch_against(detected, 1), None);
        assert_eq!(
            mismatch_against(detected, 2),
            Some(CompatMismatch { kind: CompatKind::RegularBridge, app: 2, remote: Some(1) })
        );
    }

    #[test]
    fn termux_falls_back_to_legacy_bridge_compat_and_handles_unreported() {
        let legacy = json!({ "hostKind": "termux", "bridgeCompat": 1 });
        let detected = detect_remote(Some(&legacy), None).unwrap();
        assert_eq!(detected, RemoteCompat { kind: CompatKind::TermuxBridge, reported: Some(1) });

        let older = json!({ "hostKind": "termux" });
        let detected = detect_remote(Some(&older), None).unwrap();
        assert_eq!(detected, RemoteCompat { kind: CompatKind::TermuxBridge, reported: None });
        assert_eq!(mismatch_against(detected, 1), None);
        assert_eq!(
            mismatch_against(detected, 2),
            Some(CompatMismatch { kind: CompatKind::TermuxBridge, app: 2, remote: None })
        );
    }

    #[test]
    fn detects_acrux_peer_compat_from_hello() {
        let hello = Hello { peer_compat: Some(3), ..Hello::default() };
        let detected = detect_remote(None, Some(&hello)).unwrap();
        assert_eq!(detected, RemoteCompat { kind: CompatKind::Peer, reported: Some(3) });
        assert_eq!(
            mismatch_against(detected, 1),
            Some(CompatMismatch { kind: CompatKind::Peer, app: 1, remote: Some(3) })
        );
        assert_eq!(mismatch_against(detected, 3), None);
    }
}
