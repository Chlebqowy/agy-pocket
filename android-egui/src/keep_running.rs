//! The notice shown after the phone bridge drops on its own: which Android settings stop that.
//! Orbit can't change them itself, so it explains them and opens the screens.

use crate::style::{self, ButtonKind, Palette, button};
use crate::{OrbitApp, platform};

/// Whether to show the notice. Planned restarts don't count, and "Got it" lasts until Orbit exits.
#[derive(Debug, Default)]
pub(crate) struct DropNotice {
    planned: bool,
    show: bool,
    dismissed: bool,
}

impl DropNotice {
    /// The bridge said it is about to restart.
    pub(crate) fn restart_planned(&mut self) {
        self.planned = true;
    }

    pub(crate) fn connected(&mut self) {
        self.planned = false;
    }

    /// A working connection to the bridge in this phone's Termux was lost.
    pub(crate) fn dropped(&mut self) {
        self.show |= !self.planned && !self.dismissed;
    }

    fn dismiss(&mut self) {
        self.show = false;
        self.dismissed = true;
    }

    pub(crate) fn visible(&self) -> bool {
        self.show
    }
}

impl OrbitApp {
    pub(crate) fn keep_running_notice(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        if !self.conn.drop_notice.visible() {
            return;
        }
        let mut battery = false;
        let mut developer = false;
        let mut got_it = false;
        style::warning_notice_card(
            ui,
            pal,
            "The phone bridge disconnected",
            "Android may be closing Termux in the background, even while Orbit is open. A reply that was in progress may be lost. To stop this:\n1. In Developer options, turn on \"Disable child process restrictions\" (Android 14+). To show Developer options, tap Build number seven times in About phone.\n2. In Termux's battery usage, allow background activity or choose Unrestricted.",
            |ui| {
                developer = button(ui, ButtonKind::Secondary, None, "Developer options", pal, true).clicked();
                battery = button(ui, ButtonKind::Secondary, None, "Termux battery settings", pal, true).clicked();
                got_it = button(ui, ButtonKind::Ghost, None, "Got it", pal, true).clicked();
            },
        );
        if developer && !platform::open_developer_options() {
            self.toast("Could not open Developer options");
        }
        if battery && !platform::open_termux_settings() {
            self.toast("Could not open Termux's settings");
        }
        if got_it {
            self.conn.drop_notice.dismiss();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unplanned_drops_show_until_dismissed() {
        let mut n = DropNotice::default();
        n.restart_planned();
        n.dropped();
        assert!(!n.visible());
        n.connected();
        n.dropped();
        assert!(n.visible());
        n.connected();
        assert!(n.visible(), "stays up after the bridge comes back");
        n.dismiss();
        n.dropped();
        assert!(!n.visible());
    }
}
