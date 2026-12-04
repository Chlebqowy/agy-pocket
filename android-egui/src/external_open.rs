//! Files another app asked Orbit to edit: `orbit-edit` run in the Termux app starts the
//! activity with the path (installed by `bridge/termux-setup.sh`).

use crate::connection::Status;
use crate::editor::EditorMode;
use crate::{OrbitApp, platform, settings};

impl OrbitApp {
    /// The path is on this phone, so switch to its bridge and open the file once connected.
    pub(crate) fn poll_external_open(&mut self, ctx: &egui::Context) {
        if let Some(path) = platform::take_external_open() {
            let phone = self.settings.target(settings::PHONE_ID).filter(|t| t.is_this_phone()).cloned();
            if self.editor.is_dirty() || self.editor.saving {
                self.toast("Save the current file before opening another one");
            } else if let Some(phone) = phone {
                if self.settings.active_target != phone.id {
                    self.editor.close_file();
                    self.switch_target(phone, ctx);
                }
                self.active_tab = crate::ViewTab::Editor;
                self.external_open = Some(path);
            } else {
                self.toast("Set the Phone bridge back to this phone to open Termux files");
            }
        }
        if self.settings.active_target != settings::PHONE_ID {
            self.external_open = None; // the user moved on to another bridge
        } else if self.conn.status() == Status::Connected
            && let Some(path) = self.external_open.take()
        {
            self.open_editor_tab(&path, EditorMode::Visual);
        }
    }
}
