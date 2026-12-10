//! Headless gallery of every effect in `orbit_egui::fx` and the planet scene (egui_kittest +
//! offscreen wgpu, no window), rendered at fixed times so motion can be compared frame by frame.
//!
//! cargo run --example fx_gallery -- --out-dir shots/fx [--times 0,1.5,3] [--agent claude]
//!     [--theme dark|black-hole|light|light-color|slate|custom] [--fast] [--scale 1] [--planets]
//! Writes `<out-dir>/gallery-<agent>-<theme>[-fast]-t<time>.png` per time; `--planets` also writes
//! `planets-t<time>.png` (all five agents, large + small).

use egui::{Align2, Color32, FontId, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use orbit_egui::backdrop::{Agent, Backdrop, Link};
use orbit_egui::fx::{self, BlobMotion, Env, Floating, Fx, Motion, Tokens};
use orbit_egui::settings::{CustomPalette, ThemeMode};
use orbit_egui::style::Palette;
use orbit_egui::{Effects, planet};
use orbit_proto::Backend;
use std::path::PathBuf;

fn backend(agent: Agent) -> Backend {
    match agent {
        Agent::Agy => Backend::Agy,
        Agent::Claude => Backend::Claude,
        Agent::Codex => Backend::Codex,
        Agent::Kimi => Backend::Kimi,
        Agent::Local => Backend::Local,
    }
}

fn label(p: &egui::Painter, at: Pos2, text: &str, light: bool) {
    let c = if light { Color32::from_rgb(0x16, 0x1a, 0x33) } else { Color32::from_rgb(0xbc, 0xc4, 0xe4) };
    p.text(at, Align2::LEFT_BOTTOM, text, FontId::proportional(11.0), c);
}

#[derive(Clone, Copy)]
struct Opts {
    agent: Agent,
    theme: ThemeMode,
    effects: Effects,
}

fn gallery(ui: &mut egui::Ui, backdrop: &mut Backdrop, o: &Opts, t: f64) {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let p = ui.painter().clone();
    backdrop.paint(&ctx, &p, screen);
    let pal = Palette::from_tokens(|i| backdrop.token(i));
    let tokens = Tokens::resolve(o.theme, &pal, None);
    let fx = Fx::at(t, o.effects);
    let env = Env { t: &tokens, frost: backdrop.frost(), busy: true, launching: false, fx };
    let light = o.theme.is_light();
    let agent = pal.agent;
    let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pos2(x, y), vec2(w, h));

    // top bar (busy: edge flows, ribbons sway)
    fx::topbar(&p, r(0.0, 0.0, screen.width(), 64.0), &env);
    label(&p, pos2(12.0, 40.0), &format!("topbar busy  t={t:.2}s  {:?} {:?}", o.theme, o.effects), light);

    // drawer (open, busy)
    let dr = r(0.0, 80.0, 304.0, 470.0);
    fx::drawer(&p, dr, &env, true);
    label(&p, dr.left_top() + vec2(14.0, 20.0), "drawer (blobs fx-drift, ribbons, edge-v)", light);
    fx::floating(&p, r(0.0, 470.0, 303.0, 80.0), Floating::DirPicker, &env);
    label(&p, pos2(14.0, 492.0), "dir-picker", light);

    // planets
    let b = backend(o.agent);
    planet::paint(&p, pos2(420.0, 170.0), planet::LARGE, false, b, &pal, fx);
    planet::paint(&p, pos2(620.0, 150.0), planet::SMALL, true, b, &pal, fx);
    label(&p, pos2(340.0, 270.0), "orbit-scene 168 / small 118", light);

    // slash menu + workspace popover
    let sm = r(330.0, 290.0, 360.0, 150.0);
    fx::floating(&p, sm, Floating::SlashMenu, &env);
    label(&p, sm.left_top() + vec2(14.0, 24.0), "slash-menu (blobs 12s)", light);
    let wp = r(330.0, 452.0, 360.0, 96.0);
    fx::floating(&p, wp, Floating::WorkspacePopover, &env);
    label(&p, wp.left_top() + vec2(14.0, 24.0), "workspace-popover", light);

    // composer, toast, permission card
    let cr = r(16.0, 580.0, 400.0, 110.0);
    fx::composer(&p, cr, &env, Some(pal.agent_line));
    label(&p, cr.left_top() + vec2(14.0, 24.0), "composer focused busy (ring flows)", light);
    let cr2 = r(16.0, 706.0, 400.0, 60.0);
    fx::composer(&p, cr2, &Env { busy: false, ..env }, None);
    label(&p, cr2.left_top() + vec2(14.0, 24.0), "composer idle", light);
    let tr = r(440.0, 590.0, 240.0, 36.0);
    fx::floating(&p, tr, Floating::Toast, &env);
    label(&p, tr.left_top() + vec2(16.0, 24.0), "toast (agent-grad border)", light);
    let pc = r(440.0, 642.0, 360.0, 110.0);
    fx::floating(&p, pc, Floating::PermissionCard, &env);
    let icon = r(456.0, 658.0, 32.0, 32.0);
    fx::glow_warn(&p, icon, 8.0, tokens.warning, fx);
    fx::fill_rrect(&p, icon, 8.0, fx::Fill::Linear(135.0, &[(0.0, orbit_egui::style::alpha(tokens.warning, 0.22)), (1.0, orbit_egui::style::alpha(tokens.tone_edit_2, 0.16))]));
    label(&p, pc.left_top() + vec2(56.0, 36.0), "permission-card + glow-warn icon", light);

    // sheet, notices, cards
    let sh = r(16.0, 790.0, 400.0, 300.0);
    fx::floating(&p, sh, Floating::ModalSheet, &env);
    fx::sheet_header(&p, r(16.0, 790.0, 400.0, 56.0), &env);
    label(&p, sh.left_top() + vec2(16.0, 36.0), "modal-sheet + sheet-top prism", light);
    let un = r(440.0, 770.0, 360.0, 56.0);
    fx::floating(&p, un, Floating::UsageNotice { tone: Color32::from_rgb(0xf0, 0xb5, 0x4a) }, &env);
    label(&p, un.left_top() + vec2(14.0, 30.0), "usage-notice", light);
    let uc = r(440.0, 838.0, 360.0, 90.0);
    fx::floating(&p, uc, Floating::UnavailableCallout, &env);
    label(&p, uc.left_top() + vec2(14.0, 30.0), "unavailable-callout (decor blobs)", light);
    let eh = r(440.0, 940.0, 360.0, 90.0);
    fx::floating(&p, eh, Floating::EditorHomeCard, &env);
    label(&p, eh.left_top() + vec2(14.0, 30.0), "editor-home-card", light);

    // status loops
    let y = 1120.0;
    fx::spinner(&p, pos2(40.0, y), 24.0, tokens.border_strong, agent[1], fx);
    fx::dot_pulse(&p, pos2(90.0, y), agent[0], fx);
    fx::typing_dots(&p, pos2(120.0, y), agent, fx);
    fx::launch_ring(&p, pos2(190.0, y), agent, fx);
    let badge = Rect::from_center_size(pos2(250.0, y), vec2(22.0, 22.0));
    fx::step_glow(&p, badge, 11.0, pal.soft(), agent[1], fx);
    fx::fill_rrect(&p, badge, 11.0, fx::Fill::Linear(120.0, &[(0.0, pal.fill[0]), (1.0, pal.fill[1])]));
    let pill = r(290.0, y - 14.0, 96.0, 28.0);
    fx::fill_rrect(&p, pill, 16.0, fx::Fill::Solid(tokens.glass));
    fx::pill_glint_at(&p, pill, 16.0, ((t * 0.9).fract()) as f32);
    fx::inset_highlight(&p, pill, 16.0, 1.0, Color32::from_white_alpha(36));
    label(&p, pos2(16.0, y + 36.0), "spinner  dot-pulse  typing-dots  launch-ring  step-glow  pill-glint", light);

    // presence: float-in every 40 ms, then the exit
    for (row, exit) in [(0, false), (1, true)] {
        for k in 0..7 {
            let el = k as f32 * 0.04;
            let pr = if exit { fx::exit_at(Motion::Float, el, fx::entry_at(Motion::Float, 1.0)) } else { fx::entry_at(Motion::Float, el) };
            let base = r(16.0 + 112.0 * k as f32, 1190.0 + row as f32 * 84.0, 100.0, 60.0);
            if !pr.mounted {
                continue;
            }
            let rect = pr.apply(base);
            let mut pp = p.clone();
            pp.multiply_opacity(pr.opacity);
            fx::glass(&pp, rect, 14.0, &fx::Glass { border: Some((1.0, tokens.border_strong)), ..fx::Glass::new(fx::Fill::Solid(tokens.glass_strong)) }, fx);
            fx::menu_blobs(&pp, rect.shrink(1.0), 13.0, fx::blob_colours(agent, tokens.fx.blob), BlobMotion::Still, fx);
            label(&p, base.left_bottom() + vec2(0.0, 14.0), &format!("{} {:.0}ms", if exit { "exit" } else { "in" }, el * 1000.0), light);
        }
    }
}

fn planets(ui: &mut egui::Ui, backdrop: &mut Backdrop, effects: Effects, t: f64) {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let p = ui.painter().clone();
    backdrop.paint(&ctx, &p, screen);
    for (i, agent) in [Agent::Agy, Agent::Claude, Agent::Codex, Agent::Kimi, Agent::Local].into_iter().enumerate() {
        let tokens = Backdrop::new(agent, Link::Phone);
        let pal = Palette::from_tokens(|k| tokens.token(k));
        let x = 110.0 + 200.0 * i as f32;
        planet::paint(&p, pos2(x, 110.0), planet::LARGE, false, backend(agent), &pal, Fx::at(t, effects));
        planet::paint(&p, pos2(x, 290.0), planet::SMALL, true, backend(agent), &pal, Fx::at(t, effects));
        label(&p, pos2(x - 60.0, 380.0), &format!("{agent:?} t={t:.2}s"), false);
    }
}

/// The web's phone layout (412 x 915, `tools/webshot.mjs`): home (`#state=empty`) or the open
/// drawer (`#state=populated&open=drawer`), effects only, for region-by-region comparison.
fn parity(ui: &mut egui::Ui, backdrop: &mut Backdrop, o: &Opts, t: f64, drawer: bool) {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let p = ui.painter().clone();
    backdrop.paint(&ctx, &p, screen);
    let pal = Palette::from_tokens(|i| backdrop.token(i));
    let tokens = Tokens::resolve(o.theme, &pal, None);
    let env = Env { t: &tokens, frost: backdrop.frost(), busy: false, launching: false, fx: Fx::at(t, o.effects) };
    let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pos2(x, y), vec2(w, h));
    fx::topbar(&p, r(0.0, 0.0, screen.width(), 64.0), &env);
    // .workspace-bar: color-mix(--glass 82%, transparent), border-bottom
    fx::glass(&p, r(0.0, 64.0, screen.width(), 41.0), 0.0, &fx::Glass { frost: env.frost, ..fx::Glass::new(fx::Fill::Solid(tokens.glass.gamma_multiply(0.82))) }, env.fx);
    p.rect_filled(r(0.0, 104.0, screen.width(), 1.0), 0.0, tokens.border);
    if !drawer {
        planet::paint(&p, pos2(206.0, 352.0), planet::LARGE, false, backend(o.agent), &pal, env.fx);
    }
    fx::composer(&p, r(13.0, 803.0, 386.0, 100.0), &env, None);
    if drawer {
        p.rect_filled(screen, 0.0, tokens.scrim);
        let frost = env.frost.map(|f| fx::Frost { tint: Some(tokens.scrim), ..f });
        fx::drawer(&p, r(0.0, 0.0, 304.0, screen.height()), &Env { frost, ..env }, true);
    }
}

fn parse_theme(s: &str) -> Result<ThemeMode, String> {
    ThemeMode::ALL.into_iter().find(|t| t.id() == s).ok_or(format!("unknown theme {s}"))
}

fn main() -> Result<(), String> {
    let mut out_dir = PathBuf::from("shots/fx");
    let mut times = vec![0.0f64, 1.5, 3.0];
    let mut opts = Opts { agent: Agent::Agy, theme: ThemeMode::Dark, effects: Effects::Full };
    let mut scale = 1.0f32;
    let mut with_planets = false;
    let mut with_parity = false;
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--out-dir" => out_dir = value()?.into(),
            "--times" => times = value()?.split(',').map(|v| v.trim().parse().map_err(|_| format!("bad time {v}"))).collect::<Result<_, _>>()?,
            "--agent" => {
                opts.agent = match value()?.as_str() {
                    "agy" => Agent::Agy,
                    "claude" => Agent::Claude,
                    "codex" => Agent::Codex,
                    "kimi" => Agent::Kimi,
                    "local" => Agent::Local,
                    other => return Err(format!("unknown agent {other}")),
                }
            }
            "--theme" => opts.theme = parse_theme(&value()?)?,
            "--fast" => opts.effects = Effects::Fast,
            "--scale" => scale = value()?.parse().map_err(|_| "bad scale")?,
            "--planets" => with_planets = true,
            "--parity" => with_parity = true,
            other => return Err(format!("unknown flag {other}")),
        }
    }
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let agent_id = format!("{:?}", opts.agent).to_lowercase();
    let suffix = if opts.effects == Effects::Fast { "-fast" } else { "" };
    for &t in &times {
        let mut backdrop = Backdrop::new(opts.agent, Link::Phone);
        backdrop.set_theme(opts.theme, &CustomPalette::default(), true);
        let theme = opts.theme;
        let mut harness = Harness::builder()
            .with_size(vec2(820.0, 1380.0))
            .with_pixels_per_point(scale)
            .with_max_steps(8)
            .wgpu()
            .build_ui(|ui| gallery(ui, &mut backdrop, &Opts { theme, ..opts }, t));
        harness.run_steps(3);
        let image = harness.render()?;
        let path = out_dir.join(format!("gallery-{agent_id}-{}{suffix}-t{t}.png", opts.theme.id()));
        image.save(&path).map_err(|e| format!("writing {}: {e}", path.display()))?;
        println!("wrote {}", path.display());
        if with_parity {
            for drawer in [false, true] {
                let mut backdrop = Backdrop::new(opts.agent, Link::Phone);
                backdrop.set_theme(opts.theme, &CustomPalette::default(), true);
                let mut harness = Harness::builder()
                    .with_size(vec2(412.0, 915.0))
                    .with_pixels_per_point(scale)
                    .with_max_steps(8)
                    .wgpu()
                    .build_ui(|ui| parity(ui, &mut backdrop, &opts, t, drawer));
                harness.run_steps(3);
                let image = harness.render()?;
                let name = if drawer { "drawer" } else { "home" };
                let path = out_dir.join(format!("parity-{name}-{agent_id}-{}{suffix}-t{t}.png", opts.theme.id()));
                image.save(&path).map_err(|e| format!("writing {}: {e}", path.display()))?;
                println!("wrote {}", path.display());
            }
        }
        if with_planets {
            let mut backdrop = Backdrop::new(Agent::Agy, Link::Phone);
            let effects = opts.effects;
            let mut harness = Harness::builder()
                .with_size(vec2(820.0, 400.0))
                .with_pixels_per_point(scale)
                .with_max_steps(8)
                .wgpu()
                .build_ui(|ui| planets(ui, &mut backdrop, effects, t));
            harness.run_steps(3);
            let image = harness.render()?;
            let path = out_dir.join(format!("planets{suffix}-t{t}.png"));
            image.save(&path).map_err(|e| format!("writing {}: {e}", path.display()))?;
            println!("wrote {}", path.display());
        }
    }
    Ok(())
}
