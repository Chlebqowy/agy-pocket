//! Numbered setup steps (the Termux card, the PC bridge guide) in one shared style.

use crate::fonts::{Family, TextStyle, Weight};
use crate::style::Palette;
use crate::theme;

/// One run of text in a step.
#[derive(Clone, Copy)]
pub(crate) enum Span<'a> {
    Text(&'a str),
    Strong(&'a str),
    Code(&'a str),
}

/// Optional Android settings for phones that still close Termux (it already holds a wake lock).
pub(crate) const KEEP_RUNNING_TIP: &str = "Optional, if the bridge stops while the phone is locked: set Termux's battery usage to Unrestricted, allow its background activity, and on Android 14+ turn on \"Disable child process restrictions\" in Developer options. Uses more battery.";

/// A numbered step list `width` wide, first number `first`.
pub(crate) fn step_list(ui: &mut egui::Ui, pal: &Palette, width: f32, first: u32, steps: &[&[Span]]) {
    let body = TextStyle::web(Family::Sans, Weight::W400, theme::TEXT_XS).line_height(1.5);
    let strong = TextStyle::web(Family::Sans, Weight::W600, theme::TEXT_XS).line_height(1.5);
    let code = TextStyle::web(Family::Mono, Weight::W400, 11.0).line_height(1.45);
    let text_w = (width - 22.0).max(80.0);
    for (i, spans) in steps.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(strong.rich(format!("{}.", first + i as u32)).color(pal.text_muted));
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = text_w;
            for span in *spans {
                let (text, fmt) = match *span {
                    Span::Text(t) => (t, body.format(pal.text_secondary)),
                    Span::Strong(t) => (t, strong.format(pal.text)),
                    Span::Code(t) => (t, code.format(pal.ink)),
                };
                job.append(text, 0.0, fmt);
            }
            let g = ui.fonts_mut(|f| f.layout_job(job));
            let (r, _) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
            ui.painter().galley(r.min, g, pal.text_secondary);
        });
    }
}

/// How to run Orbit's bridge on a PC and connect to it. `in_settings`: shown above the PC's
/// fields in Settings > Bridges (else on the connection card, which points there).
pub(crate) fn pc_bridge_steps(ui: &mut egui::Ui, pal: &Palette, width: f32, in_settings: bool) {
    use Span::*;
    let where_: &[Span] = if in_settings {
        &[Text("It prints the PC's address and token. Enter them under "), Strong("PC"), Text(" below as Bridge URL and Auth token, then tap "), Strong("Save"), Text(".")]
    } else {
        &[Text("It prints the PC's address and token. Enter them in "), Strong("Bridge settings"), Text(" (PC: Bridge URL and Auth token) and tap "), Strong("Save"), Text(".")]
    };
    step_list(
        ui,
        pal,
        width,
        1,
        &[
            &[
                Text("On the PC, install "),
                Strong("Node.js 20 or newer"),
                Text(" and the agent CLIs you want (Claude Code, Codex, Antigravity), and sign in to them there."),
            ],
            &[Text("Get Orbit's "), Code("bridge"), Text(" folder (from the Orbit release or the source) and open a terminal in it.")],
            &[
                Text("Windows: run "),
                Code("powershell -ExecutionPolicy Bypass -File start-pc.ps1"),
                Text(". Linux or macOS: run "),
                Code("npm install"),
                Text(", then "),
                Code("node server.mjs --lan --token <a long random token>"),
                Text("."),
            ],
            where_,
            &[
                Text("Phone and PC must reach each other: the same Wi-Fi, or a private network such as Tailscale. "),
                Text("Don't expose the bridge to the internet; the token is its only lock."),
            ],
        ],
    );
}
