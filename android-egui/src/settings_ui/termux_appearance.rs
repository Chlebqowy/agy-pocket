//! Settings > Look > Termux appearance: the optional rice section and its "Restore backup" menu.

use super::*;

const MENU_W: f32 = 340.0;
const MENU_PAD: f32 = 16.0;

impl OrbitApp {
    /// Native-only: optional Termux appearance (Starship, ble.sh, rice packages + Orbit palette).
    pub(super) fn termux_appearance_section(
        &mut self,
        ui: &mut Ui,
        s: &mut SettingsSheet,
        pal: &Palette,
    ) {
        if !self.settings_live.termux_supported && self.settings.active().kind != TargetKind::Phone
        {
            return;
        }
        let connected = self.connected();
        let mut apply_clicked = false;
        section(ui, pal, |ui| {
            section_head(
                ui,
                pal,
                Tone::Exec,
                Icon::Shell,
                "Termux appearance (optional)",
                Some("Prompt, shell tools and colours that follow your theme"),
            );
            hint(
                ui,
                pal,
                "Installs Starship, ble.sh, and shell rice packages (eza, bat, fzf, fastfetch), sets up ~/.bashrc and ~/.bash_profile, and syncs Termux + prompt colors to your theme and active agent. Backs up existing configs before changing them.",
            );
            let l = &self.settings_live;
            let status = if l.termux_sync_paused {
                "Previous configuration restored · theme sync paused".into()
            } else if l.termux_applied {
                format!(
                    "Applied ({}) · original backup preserved",
                    l.termux_theme.as_deref().unwrap_or("orbit")
                )
            } else if l.termux_has_backup {
                "Backup available".into()
            } else {
                "Not applied".into()
            };
            line(
                ui,
                ts(Family::Sans, Weight::W600, 12.0),
                &status,
                if l.termux_applied {
                    pal.success
                } else {
                    pal.text_secondary
                },
            );
            actions(ui, |ui| {
                let apply = if l.termux_busy {
                    "Installing & applying…"
                } else if l.termux_applied {
                    "Reinstall / reapply rice"
                } else {
                    "Install & apply rice"
                };
                let idle = connected && !l.termux_busy;
                apply_clicked = btn(ui, pal, Kind::Primary, Size::Sm, None, apply, idle).clicked();
                let can_restore = idle && l.termux_has_backup;
                if btn(
                    ui,
                    pal,
                    Kind::Secondary,
                    Size::Sm,
                    None,
                    "Restore backup",
                    can_restore,
                )
                .clicked()
                {
                    s.restore_menu = true;
                }
            });
            if !l.termux_log.is_empty() {
                pre(ui, pal, "termux-log", &l.termux_log.clone(), 140.0, 12.0);
            }
        });
        if apply_clicked {
            self.send_termux_appearance(false);
        }
    }

    /// Closes the restore menu if it is open (Back / Escape).
    pub(crate) fn close_restore_menu(&mut self) -> bool {
        self.sheet
            .as_mut()
            .is_some_and(|s| std::mem::take(&mut s.restore_menu))
    }

    /// The menu over the sheet that picks which backup to restore.
    pub(super) fn restore_menu(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        s: &mut SettingsSheet,
        env: &fx::Env<'_>,
        pal: &Palette,
    ) {
        if !s.restore_menu {
            return;
        }
        let ready = self.connected() && !self.settings_live.termux_busy;
        let has_previous = self.settings_live.termux_has_previous;
        let width = (screen.width() - 32.0).min(MENU_W);
        let h_mem = Id::unique("termux-restore-height");
        let prev_h: Option<f32> = ctx.data(|d| d.get_temp(h_mem));
        let mut backup = None;
        let mut cancel = false;
        let modal = egui::Modal::new(Id::unique("termux-restore-menu"))
            .backdrop_color(pal.scrim)
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                ui.set_width(width);
                let top_left = ui.cursor().min;
                if let Some(h) = prev_h {
                    let rect = Rect::from_min_size(top_left, vec2(width, h));
                    fx::floating(ui.painter(), rect, Floating::WorkspacePopover, env);
                }
                let inner = Rect::from_min_size(
                    top_left + vec2(MENU_PAD, MENU_PAD),
                    vec2(width - MENU_PAD * 2.0, 10_000.0),
                );
                let body = ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                    ui.set_width(inner.width());
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    section_head(
                        ui,
                        pal,
                        Tone::Exec,
                        Icon::Shell,
                        "Restore backup",
                        Some("Choose what to go back to"),
                    );
                    let mut option = |ui: &mut Ui, id, label, about| {
                        if btn(ui, pal, Kind::Secondary, Size::Md, None, label, ready).clicked() {
                            backup = Some(id);
                        }
                        hint(ui, pal, about);
                    };
                    option(
                        ui,
                        "original",
                        "Original configuration",
                        "Your files from before the rice was first applied.",
                    );
                    if has_previous {
                        option(
                            ui,
                            "previous",
                            "Before last reapply",
                            "Undoes the last reapply and pauses theme sync.",
                        );
                    }
                    cancel = btn(ui, pal, Kind::Ghost, Size::Sm, None, "Cancel", true).clicked();
                });
                let h = body.response.rect.height() + MENU_PAD * 2.0;
                ui.allocate_rect(
                    Rect::from_min_size(top_left, vec2(width, h)),
                    Sense::hover(),
                );
                if prev_h.is_none_or(|prev| (prev - h).abs() > 0.5) {
                    ui.ctx().data_mut(|d| d.insert_temp(h_mem, h));
                    ui.ctx().request_repaint();
                }
            });
        if let Some(id) = backup {
            let sent = self.conn.send(request::termux_appearance_restore(id));
            self.settings_live.termux_busy = sent.is_some();
        }
        if backup.is_some() || cancel || modal.backdrop_response.clicked() {
            s.restore_menu = false;
        }
    }
}
