//! Warning shown in the main view when the connected bridge or Acrux peer reports a
//! compatibility version different from this Orbit app's expected version.

use crate::connection::Status;
use crate::settings_ui::SettingsTab;
use crate::style::{self, ButtonKind, Palette, button};
use crate::version::{self, CompatKind, CompatMismatch};
use crate::{OrbitApp, platform};

/// Orbit's GitHub releases page, linked when the connected bridge/peer is newer than the app.
pub(crate) const GITHUB_RELEASES_URL: &str = "https://github.com/Chlebqowy/agy-pocket/releases";

/// Primary action button offered on the mismatch notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrimaryAction {
    UpdateBridge,
    OpenReleases,
}

fn primary_action(m: CompatMismatch, is_this_phone: bool) -> Option<PrimaryAction> {
    if m.remote.is_some_and(|r| r > m.app) {
        return Some(PrimaryAction::OpenReleases);
    }
    match m.kind {
        CompatKind::TermuxBridge if is_this_phone => Some(PrimaryAction::UpdateBridge),
        CompatKind::TermuxBridge | CompatKind::RegularBridge => Some(PrimaryAction::OpenReleases),
        CompatKind::Peer => None,
    }
}

/// Tracks dismissal for the current connection (`conn.origin`) and mismatch pair.
#[derive(Debug, Default)]
pub(crate) struct CompatNotice {
    dismissed: Option<(u64, CompatMismatch)>,
}

impl CompatNotice {
    pub(crate) fn visible_mismatch(
        &self,
        origin: u64,
        mismatch: Option<CompatMismatch>,
    ) -> Option<CompatMismatch> {
        let m = mismatch?;
        (self.dismissed != Some((origin, m))).then_some(m)
    }

    pub(crate) fn dismiss(&mut self, origin: u64, mismatch: CompatMismatch) {
        self.dismissed = Some((origin, mismatch));
    }
}

fn copy(m: CompatMismatch) -> (String, String) {
    let title = format!("{} compatibility mismatch", m.kind.label());
    let (channel, remote_noun) = match m.kind {
        CompatKind::TermuxBridge => ("Termux bridge", "the connected bridge"),
        CompatKind::RegularBridge => ("regular bridge", "the connected bridge"),
        CompatKind::Peer => ("PC link", "Acrux"),
    };
    let body = match m.remote {
        Some(r) => {
            let hint = match (m.kind, m.app > r) {
                (CompatKind::TermuxBridge, true) => "Update the Termux bridge so everything works properly.",
                (CompatKind::RegularBridge, true) => "Update the bridge on your host so everything works properly.",
                (CompatKind::Peer, true) => "Update Acrux on your PC so everything works properly.",
                (_, false) => "Update the Orbit app so everything works properly.",
            };
            format!("Orbit expects {channel} compatibility {}, but {remote_noun} reports {r}. {hint}", m.app)
        }
        None => format!(
            "Orbit expects {channel} compatibility {}, but {remote_noun} is older and does not report one. Update it so everything works properly.",
            m.app,
        ),
    };
    (title, body)
}

impl OrbitApp {
    pub(crate) fn compat_mismatch_notice(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        if self.conn.status() != Status::Connected {
            return;
        }
        let detected = version::detect_remote(
            self.settings_live.version_info.as_ref(),
            self.conn.hello.as_ref(),
        );
        let Some(m) = self.compat_notice.visible_mismatch(self.conn.origin, detected.and_then(version::mismatch)) else {
            return;
        };
        let action = primary_action(m, self.settings.active().is_this_phone());
        let (title, body) = copy(m);
        let mut trigger_primary = false;
        let mut about = false;
        let mut dismiss = false;
        style::warning_notice_card(ui, pal, &title, &body, |ui| {
            if let Some(a) = action {
                let label = match a {
                    PrimaryAction::UpdateBridge => "Update bridge",
                    PrimaryAction::OpenReleases => "GitHub releases",
                };
                trigger_primary = button(ui, ButtonKind::Secondary, None, label, pal, true).clicked();
            }
            about = button(ui, ButtonKind::Secondary, None, "Open About", pal, true).clicked();
            dismiss = button(ui, ButtonKind::Ghost, None, "Dismiss", pal, true).clicked();
        });
        if trigger_primary {
            match action {
                Some(PrimaryAction::UpdateBridge) => self.run_update_bridge(),
                Some(PrimaryAction::OpenReleases) => platform::open_url(ui.ctx(), GITHUB_RELEASES_URL),
                None => {}
            }
        }
        if about {
            self.open_settings(SettingsTab::About);
        }
        if dismiss {
            self.compat_notice.dismiss(self.conn.origin, m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dismissal_is_scoped_to_connection_and_mismatch() {
        let mut n = CompatNotice::default();
        let m1 = CompatMismatch { kind: CompatKind::TermuxBridge, app: 2, remote: Some(1) };
        let m2 = CompatMismatch { kind: CompatKind::RegularBridge, app: 2, remote: Some(1) };
        assert_eq!(n.visible_mismatch(1, Some(m1)), Some(m1));
        n.dismiss(1, m1);
        assert_eq!(n.visible_mismatch(1, Some(m1)), None);
        assert_eq!(n.visible_mismatch(2, Some(m1)), Some(m1), "new target shows again");
        assert_eq!(n.visible_mismatch(1, Some(m2)), Some(m2), "different mismatch shows again");
        assert_eq!(n.visible_mismatch(1, None), None);
    }

    #[test]
    fn primary_action_matches_which_side_is_newer() {
        let bridge_newer = CompatMismatch { kind: CompatKind::TermuxBridge, app: 1, remote: Some(2) };
        assert_eq!(primary_action(bridge_newer, true), Some(PrimaryAction::OpenReleases));
        let app_newer_local = CompatMismatch { kind: CompatKind::TermuxBridge, app: 2, remote: Some(1) };
        assert_eq!(primary_action(app_newer_local, true), Some(PrimaryAction::UpdateBridge));
        assert_eq!(primary_action(app_newer_local, false), Some(PrimaryAction::OpenReleases));
        let regular_bridge_newer = CompatMismatch { kind: CompatKind::RegularBridge, app: 1, remote: Some(2) };
        assert_eq!(primary_action(regular_bridge_newer, false), Some(PrimaryAction::OpenReleases));
    }

    #[test]
    fn copy_names_which_side_to_update() {
        let (_, body) = copy(CompatMismatch { kind: CompatKind::TermuxBridge, app: 2, remote: Some(1) });
        assert!(body.contains("Update the Termux bridge"));
        let (_, body) = copy(CompatMismatch { kind: CompatKind::RegularBridge, app: 1, remote: Some(2) });
        assert!(body.contains("Update the Orbit app"));
        let (_, body) = copy(CompatMismatch { kind: CompatKind::Peer, app: 2, remote: Some(1) });
        assert!(body.contains("Update Acrux"));
    }
}
