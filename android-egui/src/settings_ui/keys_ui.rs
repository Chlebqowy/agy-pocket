//! Settings > Keys tab: editable hardware-keyboard shortcuts with validation and reset.
//! Ported from Acrux's `src/ui/menus/settings/general.rs` (`keys`).

use super::{Kind, SettingsSheet, Size, btn, field, hint, input, section, section_head};
use crate::NaronApp;
use crate::keyboard::shortcuts::{self, BINDINGS, Group};
use crate::style::{Icon, Palette};
use crate::text_field::FieldKind;
use crate::theme::Tone;
use egui::{RichText, Ui};

impl NaronApp {
    pub(super) fn keys_tab(&mut self, ui: &mut Ui, s: &mut SettingsSheet, pal: &Palette) {
        let live = s.fields_live;

        section(ui, pal, |ui| {
            section_head(
                ui,
                pal,
                Tone::Read,
                Icon::Code,
                "Hardware keyboard",
                Some(if crate::platform::hardware_keyboard() {
                    "Physical keyboard connected"
                } else {
                    "Connect a USB or Bluetooth keyboard to use shortcuts"
                }),
            );
            hint(
                ui,
                pal,
                "Enter a shortcut such as Ctrl+Shift+K or F8. Clear a field to restore its original binding.",
            );
            ui.horizontal(|ui| {
                if btn(
                    ui,
                    pal,
                    Kind::Secondary,
                    Size::Sm,
                    None,
                    "Reset shortcuts",
                    !s.shortcuts.is_empty(),
                )
                .clicked()
                {
                    s.shortcuts.clear();
                    s.keys_error.clear();
                }
            });
            if !s.keys_error.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(&s.keys_error)
                        .size(12.0)
                        .color(pal.danger),
                );
            }
        });

        for group in Group::ALL {
            section(ui, pal, |ui| {
                section_head(ui, pal, Tone::Search, Icon::Code, group.label(), None);
                for def in BINDINGS.iter().filter(|b| b.group == group) {
                    let what = if def.slash.is_empty() {
                        def.label.to_owned()
                    } else {
                        format!("{}  {}", def.label, def.slash)
                    };
                    if def.editable {
                        let original = shortcuts::canonical_key(def);
                        let mut value = s.shortcuts.get(&original).cloned().unwrap_or_default();
                        let field_id = format!("keybind-{original}");
                        field(ui, pal, &[(&what, false)], |ui| {
                            let out = input(
                                ui,
                                pal,
                                live,
                                field_id,
                                &mut value,
                                &original,
                                FieldKind::Text,
                                true,
                            );
                            if out.changed {
                                s.keys_error.clear();
                                if value.trim().is_empty() {
                                    s.shortcuts.remove(&original);
                                } else {
                                    s.shortcuts.insert(original.clone(), value);
                                }
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.add_sized(
                                [150.0, 24.0],
                                egui::Label::new(
                                    RichText::new(def.default_key)
                                        .monospace()
                                        .size(12.0)
                                        .color(pal.ink),
                                ),
                            );
                            ui.label(RichText::new(what).size(12.0).color(pal.text_secondary));
                        });
                    }
                }
            });
        }

        section(ui, pal, |ui| {
            section_head(
                ui,
                pal,
                Tone::Edit,
                Icon::Code,
                "Editor (micro)",
                Some("Configured by the host's ~/.config/micro/bindings.json"),
            );
            for (key, action) in [
                ("Ctrl+S", "Save editor file"),
                ("Ctrl+F", "Find in editor"),
                ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                ("Ctrl+E", "Command bar (>)"),
                ("Ctrl+Q", "Close editor file"),
            ] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.add_sized(
                        [150.0, 24.0],
                        egui::Label::new(RichText::new(key).monospace().size(12.0).color(pal.ink)),
                    );
                    ui.label(RichText::new(action).size(12.0).color(pal.text_secondary));
                });
            }
        });
    }
}
