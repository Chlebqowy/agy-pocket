//! Android changes launcher aliases in another process, which terminates this one.
use super::{LauncherIcon, NaronApp};

impl NaronApp {
    pub(crate) fn launcher_restart_blocker(&self) -> Option<&'static str> {
        if self.editor.saving() {
            Some("Wait for the file to finish saving before changing the icon")
        } else if self.editor.is_dirty() {
            Some("Save the open file first — changing the icon restarts Naron")
        } else if !self.composer.draft.is_empty() {
            Some("Send or clear the message draft first — changing the icon restarts Naron")
        } else {
            None
        }
    }

    pub(super) fn switch_launcher_icon(
        &mut self,
        icon: LauncherIcon,
        switch: impl FnOnce(&str) -> bool,
    ) -> Result<(), &'static str> {
        if let Some(reason) = self.launcher_restart_blocker() {
            return Err(reason);
        }
        let dir = self
            .store
            .as_deref()
            .ok_or("Settings storage is unavailable")?;
        let previous = self.settings.launcher_icon;
        self.settings.launcher_icon = icon;
        if let Err(error) = self.settings.save(dir) {
            self.settings.launcher_icon = previous;
            log::warn!("saving launcher icon: {error}");
            return Err("Could not save settings. The app icon is unchanged");
        }
        if !switch(icon.id()) {
            self.settings.launcher_icon = previous;
            if let Err(error) = self.settings.save(dir) {
                log::warn!("restoring launcher icon: {error}");
                self.mark_dirty();
            }
            return Err("Could not start the icon change");
        }
        self.dirty_since = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn draft_and_storage_failure_prevent_restart() {
        let mut app = NaronApp::for_tests();
        app.composer.set_draft("pending");
        assert!(app.launcher_restart_blocker().is_some());
        app.composer.set_draft("");
        app.store = Some(std::env::current_exe().unwrap());
        assert!(
            app.switch_launcher_icon(LauncherIcon::Kimi, |_| panic!("unexpected restart"))
                .is_err()
        );
        assert_eq!(app.settings.launcher_icon, LauncherIcon::Claude);
    }

    #[test]
    fn failed_handoff_restores_the_saved_icon() {
        let mut app = NaronApp::for_tests();
        let dir = std::env::temp_dir().join(format!("naron-icon-{}", std::process::id()));
        app.store = Some(dir.clone());
        assert!(
            app.switch_launcher_icon(LauncherIcon::Kimi, |_| {
                assert_eq!(Settings::load(&dir).launcher_icon, LauncherIcon::Kimi);
                false
            })
            .is_err()
        );
        assert_eq!(app.settings.launcher_icon, LauncherIcon::Claude);
        assert_eq!(Settings::load(&dir).launcher_icon, LauncherIcon::Claude);
        std::fs::remove_file(dir.join("settings.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
