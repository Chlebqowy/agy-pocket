//! Orbit's chat composer (PLAN A4, Z4 U4): native multiline text field, send/stop, slash
//! commands, mode / effort / model / slash / usage pills, model menu with effort-variant
//! grouping and a custom model ID, and the usage notice. A 1:1 port of
//! `web/src/components/Composer.tsx` (+ `agents.tsx`, `modelEffort.ts`, `usage.ts`); every size,
//! colour and effect comes from the `styles.css` rules named next to the code (`.composer*`,
//! `.meta-pill`, `.pill-*`, `.effort-bars`, `.usage-*`, `.slash-menu`, `.slash-item`,
//! `.model-custom-row`, `.btn-send`).
//!
//! Layout: the caller's `ui` is the `.composer-wrap` minus its 12 px side padding (`lib.rs`
//! insets the body by 12 px and reserves the bottom safe area); this module adds the wrap's
//! 8 px top padding. The model and slash menus float above the wrap
//! (`bottom: calc(100% - 4px)`) in a foreground layer, so they never cover the composer's native
//! field; the custom model ID field inside the model menu is native too and is mounted once the
//! menu has finished floating in.


use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Ease, Floating, Fx, Motion};
use crate::style::{Icon, Palette, alpha, paint_icon};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::theme::{RADIUS_SM, TEXT_SM, TEXT_XS, Tone, hex, mix};
use egui::emath::TSTransform;
use egui::{Color32, Id, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use orbit_proto::types::{Limits, ModelInfo, Usage};
use orbit_proto::Backend;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub const USAGE_WARN_AT: f64 = 0.9;

#[derive(Debug, Clone, Copy)]
pub struct AgentMode {
    pub id: &'static str,
    pub tone: ModeTone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeTone {
    Exec,
    Edit,
    Search,
    Read,
}

impl ModeTone {
    /// `.mode-tone-*`: the theme tone the mode pill uses.
    pub fn tone(self) -> Tone {
        match self {
            ModeTone::Exec => Tone::Exec,
            ModeTone::Edit => Tone::Edit,
            ModeTone::Search => Tone::Search,
            ModeTone::Read => Tone::Read,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FallbackModel {
    pub id: &'static str,
    pub label: &'static str,
    pub mode: Option<&'static str>,
    pub via: Option<&'static str>,
}

const STD_MODES: &[AgentMode] = &[
    AgentMode { id: "auto", tone: ModeTone::Exec },
    AgentMode { id: "manual", tone: ModeTone::Read },
    AgentMode { id: "accept-edits", tone: ModeTone::Edit },
    AgentMode { id: "plan", tone: ModeTone::Search },
];

const CODEX_MODES: &[AgentMode] = &[
    AgentMode { id: "suggest", tone: ModeTone::Search },
    AgentMode { id: "auto-edit", tone: ModeTone::Edit },
    AgentMode { id: "full-auto", tone: ModeTone::Exec },
];

const LOCAL_MODES: &[AgentMode] = &[
    AgentMode { id: "code", tone: ModeTone::Exec },
    AgentMode { id: "chat", tone: ModeTone::Search },
];

pub fn modes_for(backend: Backend) -> &'static [AgentMode] {
    match backend {
        Backend::Agy | Backend::Claude => STD_MODES,
        Backend::Codex => CODEX_MODES,
        Backend::Local => LOCAL_MODES,
    }
}

pub fn agent_mode(backend: Backend, mode: &str) -> AgentMode {
    let list = modes_for(backend);
    list.iter().copied().find(|m| m.id == mode).unwrap_or(list[0])
}

pub fn default_efforts_for(backend: Backend) -> Option<&'static [&'static str]> {
    match backend {
        Backend::Agy | Backend::Claude => Some(&["low", "medium", "high", "max"]),
        Backend::Codex => Some(&["low", "medium", "high"]),
        Backend::Local => None,
    }
}

pub fn fallback_models_for(backend: Backend) -> &'static [FallbackModel] {
    match backend {
        Backend::Agy => &[
            FallbackModel { id: "gemini-4-neon", label: "Gemini 4 Neon", mode: None, via: None },
            FallbackModel { id: "gemini-3-pro", label: "Gemini 3 Pro", mode: None, via: None },
            FallbackModel { id: "gemini-3-flash", label: "Gemini 3 Flash", mode: None, via: None },
            FallbackModel { id: "claude-opus", label: "Claude Opus", mode: None, via: None },
            FallbackModel { id: "claude-sonnet", label: "Claude Sonnet", mode: None, via: None },
        ],
        Backend::Claude => &[
            FallbackModel { id: "claude-sonnet-5-5", label: "Sonnet (latest)", mode: None, via: None },
            FallbackModel { id: "claude-opus-5-5", label: "Opus (latest)", mode: None, via: None },
            FallbackModel { id: "claude-haiku-5-5", label: "Haiku (latest)", mode: None, via: None },
            FallbackModel { id: "claude-fable-5-2", label: "Fable (latest)", mode: None, via: None },
            FallbackModel { id: "claude-mythos-5-2", label: "Mythos (latest, verified organizations only)", mode: None, via: None },
        ],
        Backend::Codex => &[
            FallbackModel { id: "default", label: "Codex default", mode: None, via: None },
            FallbackModel { id: "gpt-6.2-sol", label: "GPT-6.2 Sol", mode: None, via: None },
            FallbackModel { id: "gpt-6.2-astra", label: "GPT-6.2 Astra", mode: None, via: None },
            FallbackModel { id: "gpt-6.1-terra", label: "GPT-6.1 Terra", mode: None, via: None },
            FallbackModel { id: "o4-mini", label: "o4-mini", mode: None, via: None },
            FallbackModel { id: "o3", label: "o3", mode: None, via: None },
            FallbackModel { id: "gpt-5-codex", label: "GPT-5 Codex", mode: None, via: None },
        ],
        Backend::Local => &[
            FallbackModel { id: "qwen2.5-coder-14b", label: "Qwen2.5-Coder 14B", mode: Some("code"), via: Some("localcoder") },
            FallbackModel { id: "gemma-4", label: "Gemma 4", mode: Some("chat"), via: Some("Ollama") },
        ],
    }
}

pub fn default_model_for(backend: Backend, mode: Option<&str>) -> &'static str {
    let list = fallback_models_for(backend);
    if let Some(mode) = mode
        && let Some(found) = list.iter().find(|m| m.mode.is_none() || m.mode == Some(mode))
    {
        return found.id;
    }
    list[0].id
}

pub fn agent_full_name(backend: Backend) -> &'static str {
    match backend {
        Backend::Agy => "Antigravity",
        Backend::Claude => "Claude Code",
        Backend::Codex => "Codex",
        Backend::Local => "Local LLM",
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SlashCommand {
    pub name: &'static str,
    pub description: &'static str,
    pub hint: Option<&'static str>,
}

pub const SLASH_COMMANDS: &[SlashCommand] = &[
    // Shell & CLI runners
    SlashCommand { name: "/run", description: "Run a shell command in workspace (or !cmd)", hint: Some("/run ls -la") },
    SlashCommand { name: "/sh", description: "Alias for /run — execute shell command", hint: Some("/sh git status") },
    SlashCommand { name: "/agy", description: "Switch to agy or run agy CLI subcommand", hint: Some("/agy mcp list") },
    SlashCommand { name: "/models", description: "Run `agy models`", hint: None },
    SlashCommand { name: "/agents", description: "Run `agy agents`", hint: None },
    SlashCommand { name: "/mcp", description: "Run `agy mcp list`", hint: None },
    SlashCommand { name: "/plugins", description: "Run `agy plugins list`", hint: None },
    // App & session commands
    SlashCommand { name: "/new", description: "Start a new session", hint: None },
    SlashCommand { name: "/rename", description: "Rename the current session", hint: Some("/rename My session title") },
    SlashCommand { name: "/cd", description: "Change working directory", hint: Some("/cd ~/projects") },
    SlashCommand { name: "/clear", description: "Clear chat stream", hint: None },
    SlashCommand { name: "/halt", description: "Stop active agent turn", hint: None },
    SlashCommand { name: "/theme", description: "Switch color theme", hint: None },
    SlashCommand { name: "/backend", description: "Switch agent (agy, claude, codex, local)", hint: Some("/backend claude") },
    SlashCommand { name: "/claude", description: "Switch to Claude Code (optional prompt)", hint: Some("/claude ") },
    SlashCommand { name: "/codex", description: "Switch to OpenAI Codex (optional prompt)", hint: Some("/codex ") },
    SlashCommand { name: "/local", description: "Switch to Local LLM on PC (optional prompt)", hint: Some("/local ") },
    SlashCommand { name: "/cloud", description: "Global cloud conversations (sync|save|list)", hint: Some("/cloud sync") },
    SlashCommand { name: "/rc", description: "Join a Claude Remote Control session or manage it on PC", hint: Some("/rc <link>") },
    SlashCommand { name: "/model", description: "Switch model", hint: Some("/model opus") },
    SlashCommand { name: "/mode", description: "Switch mode (auto, manual, accept-edits, plan)", hint: Some("/mode plan") },
    SlashCommand { name: "/effort", description: "Set effort (low, medium, high, max)", hint: Some("/effort high") },
    SlashCommand { name: "/sync", description: "Sync .claude & .gemini git setup (pull|push|status)", hint: Some("/sync pull") },
    SlashCommand { name: "/login", description: "Sign in to the active agent", hint: None },
    SlashCommand { name: "/files", description: "Open File Manager", hint: None },
    SlashCommand { name: "/edit", description: "Open a file in the Editor tab", hint: Some("/edit src/main.rs") },
    SlashCommand { name: "/shell", description: "Open the Shell tab (full terminal)", hint: None },
    SlashCommand { name: "/reconnect", description: "Restart / reconnect bridge", hint: None },
    SlashCommand { name: "/update-bridge", description: "Re-run termux-setup.sh and restart Termux bridge", hint: None },
    // Agent slash commands (forwarded to active backend)
    SlashCommand { name: "/plan", description: "Step-by-step planning before execution", hint: None },
    SlashCommand { name: "/goal", description: "Thorough long-running goal mode", hint: None },
    SlashCommand { name: "/compact", description: "Compact conversation context", hint: None },
    SlashCommand { name: "/boost", description: "Deep thinking & rigorous verification", hint: None },
    SlashCommand { name: "/grill-me", description: "Interactive interview on a plan", hint: None },
    SlashCommand { name: "/teamwork", description: "Multi-agent team workflow", hint: None },
    SlashCommand { name: "/swarm", description: "Shared-board agent swarm", hint: None },
    SlashCommand { name: "/browser", description: "Web browsing & interaction", hint: None },
    SlashCommand { name: "/schedule", description: "One-shot timer or recurring cron", hint: None },
    SlashCommand { name: "/learn", description: "Persist learned behavior", hint: None },
    SlashCommand { name: "/handoff", description: "Write a handoff for another session", hint: None },
    SlashCommand { name: "/pickup", description: "Pick up a handoff from another session", hint: None },
];

// --- Effort-variant grouping (`web/src/modelEffort.ts`) ---

#[derive(Debug, Clone)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    pub desc: Option<String>,
    pub efforts: Vec<String>,
    pub restricted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffortVariant {
    pub base: String,
    pub base_label: String,
    pub effort: String,
}

#[derive(Debug, Clone)]
pub struct EffortGroup {
    pub base: String,
    pub label: String,
    pub variants: Vec<(String, String)>, // (effort, full_model_id)
}

const EFFORT_ORDER: &[&str] = &["minimal", "low", "medium", "high", "xhigh", "max"];

fn effort_rank(e: &str) -> usize {
    EFFORT_ORDER.iter().position(|x| *x == e).unwrap_or(EFFORT_ORDER.len())
}

pub fn parse_variant(id: &str, label: &str) -> Option<EffortVariant> {
    let trimmed = label.trim_end();
    let open = trimmed.rfind('(')?;
    if !trimmed.ends_with(')') || open == 0 {
        return None;
    }
    let base_label = trimmed[..open].trim_end();
    if base_label.is_empty() {
        return None;
    }
    let inside = &trimmed[open + 1..trimmed.len() - 1];
    if inside.contains('(') || inside.contains(')') {
        return None;
    }
    let effort: String = inside.trim().to_ascii_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if effort.is_empty() {
        return None;
    }
    let suffix = format!("-{effort}");
    if !id.to_ascii_lowercase().ends_with(&suffix) || id.len() <= suffix.len() {
        return None;
    }
    let base = id[..id.len() - suffix.len()].to_owned();
    Some(EffortVariant { base, base_label: base_label.to_owned(), effort })
}

pub struct GroupedModels {
    pub options: Vec<ModelOption>,
    pub groups: HashMap<String, EffortGroup>,
    pub variant_of: HashMap<String, EffortVariant>,
}

pub fn group_by_effort(models: &[ModelOption]) -> GroupedModels {
    let mut groups: HashMap<String, EffortGroup> = HashMap::new();
    let mut variant_of: HashMap<String, EffortVariant> = HashMap::new();
    let mut options: Vec<ModelOption> = Vec::new();
    for m in models {
        let Some(v) = parse_variant(&m.id, &m.label) else {
            options.push(m.clone());
            continue;
        };
        variant_of.insert(m.id.clone(), v.clone());
        let entry = groups.entry(v.base.clone()).or_insert_with(|| {
            options.push(ModelOption { id: v.base.clone(), label: v.base_label.clone(), desc: None, efforts: Vec::new(), restricted: m.restricted });
            EffortGroup { base: v.base.clone(), label: v.base_label.clone(), variants: Vec::new() }
        });
        entry.variants.push((v.effort, m.id.clone()));
    }
    for g in groups.values_mut() {
        g.variants.sort_by_key(|(e, _)| effort_rank(e));
        if let Some(opt) = options.iter_mut().find(|o| o.id == g.base) {
            opt.desc = Some(g.variants.iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>().join(" · "));
        }
    }
    GroupedModels { options, groups, variant_of }
}

pub fn pick_variant<'a>(group: &'a EffortGroup, effort: &str) -> &'a str {
    if let Some((_, id)) = group.variants.iter().find(|(e, _)| e == effort) {
        return id;
    }
    if let Some((_, id)) = group.variants.iter().find(|(e, _)| e == "medium") {
        return id;
    }
    let mid = group.variants.len().saturating_sub(1) / 2;
    &group.variants[mid].1
}

// --- Usage presentation (`web/src/usage.ts`) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageLevel {
    Warn,
    Limit,
}

#[derive(Debug, Clone)]
pub struct UsageNotice {
    pub level: UsageLevel,
    pub key: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct UsageView {
    pub pill: Option<String>,
    pub tooltip: String,
    pub notice: Option<UsageNotice>,
    /// The fullest quota window, 0..=1 (1 at the limit); `None` without quota information.
    pub fraction: Option<f64>,
}

/// Colour stops of the usage ramp: (fraction used, dark theme, light theme). Uneven on purpose:
/// green stays calm for the first half, then the warm colours follow quickly.
const USAGE_RAMP: [(f32, Color32, Color32); 5] = [
    (0.0, hex(0x5ad08a), hex(0x1c7a45)),
    (0.5, hex(0xa6d85a), hex(0x5f8a12)),
    (0.7, hex(0xefd84a), hex(0x9a7d00)),
    (0.85, hex(0xf09a3e), hex(0xb35a00)),
    (1.0, hex(0xef6b5b), hex(0xbd382b)),
];

/// One figure for the two quota windows: the fuller one leads and the other pulls it down by up
/// to 30 %, less the closer the fuller one is to its limit (at 100 % it is exactly 1).
fn blend_windows(a: f64, b: f64) -> f64 {
    let (hi, lo) = (a.max(b).clamp(0.0, 1.0), a.min(b).clamp(0.0, 1.0));
    let pull = 0.3 * (1.0 - hi.powi(3));
    hi + (lo - hi) * pull
}

/// The colour for `fraction` of a quota used: green, lime, yellow, orange, red, with every
/// segment eased so the change is smooth and has no visible kinks at the stops.
pub fn usage_colour(pal: &Palette, fraction: f32) -> Color32 {
    let f = fraction.clamp(0.0, 1.0);
    let pick = |s: &(f32, Color32, Color32)| if pal.light { s.2 } else { s.1 };
    let i = USAGE_RAMP.iter().rposition(|s| s.0 <= f).unwrap_or(0).min(USAGE_RAMP.len() - 2);
    let (a, b) = (&USAGE_RAMP[i], &USAGE_RAMP[i + 1]);
    let t = ((f - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    crate::theme::lerp(pick(a), pick(b), t * t * (3.0 - 2.0 * t))
}

pub fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

pub fn format_duration_ms(ms: f64) -> String {
    let mins = (ms / 60_000.0).round().max(1.0) as u64;
    if mins < 60 {
        return format!("{mins} min");
    }
    let h = mins / 60;
    let m = mins % 60;
    if h < 24 {
        if m > 0 { format!("{h} h {m} min") } else { format!("{h} h") }
    } else {
        let d = h / 24;
        let rem = h % 24;
        if rem > 0 { format!("{d} d {rem} h") } else { format!("{d} d") }
    }
}

fn pct(x: Option<f64>) -> u32 {
    (x.unwrap_or(0.0) * 100.0).round().clamp(0.0, 100.0) as u32
}

/// `formatReset`: "15:40 (in 1 h 12 min)", with the weekday when it isn't today (local time
/// and the system's 12/24 h setting on Android; UTC on the desktop).
pub fn format_reset(at_ms: f64, now_ms: f64) -> String {
    format!("{} (in {})", clock::when(at_ms, now_ms), format_duration_ms(at_ms - now_ms))
}

pub fn describe_usage(agent_name: &str, limits: Option<&Limits>, usage: Option<&Usage>, now_ms: f64) -> UsageView {
    let mut parts = Vec::new();
    let mut tips = Vec::new();
    let mut notice = None;
    let mut fraction = None;

    if let Some(lim) = limits
        && !lim.no_limits
    {
        let approx = if lim.exact { "" } else { "~" };
        let p5 = pct(lim.pct5h);
        let p7 = pct(lim.pct7d);
        parts.push(format!("5h {approx}{p5}% · 7d {approx}{p7}%"));
        let reset5 = lim.resets5h_at.filter(|v| *v != 0.0).map(|at| format!(", resets {}", format_reset(at, now_ms))).unwrap_or_default();
        let reset7 = lim.resets7d_at.filter(|v| *v != 0.0).map(|at| format!(", resets {}", format_reset(at, now_ms))).unwrap_or_default();
        tips.push(format!("5-hour window: {approx}{p5}%{reset5}"));
        tips.push(format!("7-day window: {approx}{p7}%{reset7}"));
        if !lim.exact {
            tips.push(format!(
                "Estimated from local transcripts (5h {}, 7d {} tokens): {agent_name} doesn't report its quota.",
                format_tokens(lim.tokens5h.unwrap_or(0)),
                format_tokens(lim.tokens7d.unwrap_or(0)),
            ));
        }
        fraction = Some(if lim.limit_hit { 1.0 } else { blend_windows(lim.pct5h.unwrap_or(0.0), lim.pct7d.unwrap_or(0.0)) });
        if lim.limit_hit {
            let reset_at = lim.limit_resets_at.filter(|v| *v != 0.0);
            let key = format!("limit-{}", reset_at.map_or_else(|| "unknown".to_owned(), |v| (v as u64).to_string()));
            let body = if let Some(at) = reset_at {
                format!("It resets at {}.", format_reset(at, now_ms))
            } else if let Some(msg) = lim.limit_message.as_deref().filter(|m| !m.is_empty()) {
                format!("The reset time wasn't reported: {msg}")
            } else {
                "The reset time wasn't reported.".into()
            };
            notice = Some(UsageNotice { level: UsageLevel::Limit, key, title: format!("{agent_name} usage limit reached"), body });
        } else {
            let p5f = lim.pct5h.unwrap_or(0.0);
            let p7f = lim.pct7d.unwrap_or(0.0);
            let (worst, worst_pct, reset_at, window_name) =
                if p7f >= p5f { ("7d", p7f, lim.resets7d_at, "7-day") } else { ("5h", p5f, lim.resets5h_at, "5-hour") };
            let reset_at = reset_at.filter(|v| *v != 0.0);
            if worst_pct >= USAGE_WARN_AT {
                let key = format!("warn-{worst}-{}", reset_at.map(|v| v as u64).unwrap_or((worst_pct * 20.0).floor() as u64));
                let body = if let Some(at) = reset_at {
                    format!("The window resets at {}.", format_reset(at, now_ms))
                } else if lim.exact {
                    "Close to the limit.".into()
                } else {
                    "Estimated from local transcripts, the real limit may differ.".into()
                };
                notice = Some(UsageNotice {
                    level: UsageLevel::Warn,
                    key,
                    title: format!("{agent_name} {window_name} usage at {approx}{}%", pct(Some(worst_pct))),
                    body,
                });
            }
        }
    }

    if let Some(u) = usage {
        if u.total_input_tokens > 0 || u.total_output_tokens > 0 {
            let conv = u.total_input_tokens + u.total_output_tokens;
            parts.push(format!("{} tok", format_tokens(conv)));
            let mut tip = format!("This conversation: {} in / {} out", format_tokens(u.total_input_tokens), format_tokens(u.total_output_tokens));
            if u.total_cache_read_tokens > 0 {
                tip.push_str(&format!(" (+{} cache reads)", format_tokens(u.total_cache_read_tokens)));
            }
            if u.turns > 0 {
                tip.push_str(&format!(" over {} turn{}", u.turns, if u.turns == 1 { "" } else { "s" }));
            }
            tips.push(tip);
        } else if u.input_tokens > 0 || u.output_tokens > 0 {
            parts.push(format!("{} in / {} out", format_tokens(u.input_tokens), format_tokens(u.output_tokens)));
        }
        // `input_tokens` adds up every API call of a turn, so only the bridge's last-call count
        // says how full the window is.
        if let Some(ctx) = u.context_window
            && ctx > 0
            && let Some(used) = u.context_tokens.filter(|n| *n > 0)
        {
            let pct_ctx = ((used as f64 / ctx as f64) * 100.0).round().clamp(0.0, 100.0) as u32;
            parts.push(format!("ctx {pct_ctx}%"));
            tips.push(format!("Context window: {pct_ctx}% ({} of {})", format_tokens(used), format_tokens(ctx)));
        }
        if let Some(tps) = u.tokens_per_sec
            && tps.is_finite()
            && tps > 0.0
        {
            parts.push(format!("{tps:.1} tok/s"));
        }
        if let Some(cost) = u.cost_usd
            && cost.is_finite()
            && cost > 0.0
        {
            tips.push(format!("Last turn cost: ${cost:.3}"));
        }
    }

    tips.push("Tap to refresh.".into());
    UsageView { pill: (!parts.is_empty()).then(|| parts.join(" · ")), tooltip: tips.join("\n"), notice, fraction }
}

// --- Composer state & UI ---

/// `--space-1` / `--space-2` / `--space-3`.
const S1: f32 = 4.0;
const S2: f32 = 8.0;
const S3: f32 = 12.0;
/// `.meta-pill` min-height and radius (`--radius-pill` 1rem, capped at half the height).
const PILL_H: f32 = 30.0;
const PILL_R: f32 = 15.0;
/// `.composer` radius, `--control-h`, `.composer-textarea` max-height and radius.
const CONTROL_H: f32 = 44.0;
const TEXTAREA_MAX_H: f32 = 140.0;
const TEXTAREA_R: f32 = 14.0;
/// `.slash-menu` max-width / max-height, `.slash-item` min-height.
const MENU_MAX_W: f32 = 480.0;
const MENU_MAX_H: f32 = 300.0;
const ITEM_MIN_H: f32 = 40.0;
/// `.model-custom-row`: margin-top 4 + border 1 + padding 8 + input 32 + padding 4.
const CUSTOM_ROW_H: f32 = S1 + 1.0 + S2 + 32.0 + S1;
/// `button:disabled { opacity: .42 }`.
const DISABLED_OPACITY: f32 = 0.42;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ComposerMenu {
    Slash,
    Models,
}

pub struct ComposerState {
    pub draft: String,
    pub focus_draft: bool,
    pub show_slash: bool,
    pub show_models: bool,
    pub custom_model: String,
    pub dismissed_notice: String,
    pub mode_pref: String,
    pub effort_pref: String,
    pub model_prefs: HashMap<Backend, String>,
    /// `usePresentValue(notice)`: the last notice, kept while it sinks out.
    last_notice: Option<UsageNotice>,
    /// `lastCommands`: the last non-empty slash list, kept while the menu sinks out.
    last_commands: Vec<&'static SlashCommand>,
    mounted_menu: Option<ComposerMenu>,
    /// The textarea's height last frame (the composer box is painted before its content).
    input_h: f32,
    /// The composer field had focus last frame (`.composer:focus-within`).
    focused: bool,
    /// The custom model ID field had focus last frame (`.text-input:focus-visible`).
    custom_focused: bool,
}

impl Default for ComposerState {
    fn default() -> Self {
        let mut model_prefs = HashMap::new();
        for b in Backend::ALL {
            model_prefs.insert(b, default_model_for(b, None).to_owned());
        }
        Self {
            draft: String::new(),
            focus_draft: false,
            show_slash: false,
            show_models: false,
            custom_model: String::new(),
            dismissed_notice: String::new(),
            mode_pref: "auto".into(),
            effort_pref: "medium".into(),
            model_prefs,
            last_notice: None,
            last_commands: Vec::new(),
            mounted_menu: None,
            input_h: CONTROL_H,
            focused: false,
            custom_focused: false,
        }
    }
}

pub struct ComposerProps<'a> {
    pub disabled: bool,
    pub disabled_reason: Option<&'a str>,
    pub is_streaming: bool,
    /// The bridge accepts messages while a turn runs.
    pub can_queue: bool,
    pub backend: Backend,
    pub agent_unavailable: bool,
    pub session_mode: Option<&'a str>,
    pub session_effort: Option<&'a str>,
    pub session_model: Option<&'a str>,
    pub available_models: &'a [ModelInfo],
    pub usage: Option<&'a Usage>,
    pub limits: Option<&'a Limits>,
    pub show_native_fields: bool,
    /// The backdrop's blur source for the glass (`Backdrop::frost`); `None` = tinted fill only.
    pub frost: Option<fx::Frost>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposerAction {
    Send(String),
    RunCommand(String),
    Stop,
    ChangeMode(String),
    ChangeEffort(String),
    ChangeModel(String),
    RefreshUsage,
}

impl ComposerState {
    pub fn has_popup(&self) -> bool {
        self.show_models || self.show_slash
    }

    pub fn close_popups(&mut self) {
        self.show_models = false;
        self.show_slash = false;
    }

    /// The web's `prefill` prop (U4): replaces the draft, closes the slash menu and focuses the
    /// field (home suggestion cards, "edit and resend").
    pub fn set_draft(&mut self, text: &str) {
        self.draft = text.to_owned();
        self.show_slash = false;
        self.focus_draft = true;
    }

    pub fn selected_model<'a>(&'a self, backend: Backend, session_model: Option<&'a str>) -> &'a str {
        if let Some(m) = session_model.filter(|s| !s.is_empty()) {
            return m;
        }
        self.model_prefs.get(&backend).map(String::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| default_model_for(backend, None))
    }

    pub fn set_model_pref(&mut self, backend: Backend, model_id: &str) {
        self.model_prefs.insert(backend, model_id.to_owned());
    }

    pub fn filter_commands(&self) -> Vec<&'static SlashCommand> {
        if !self.show_slash && !self.draft.starts_with('/') {
            return Vec::new();
        }
        let raw = if self.draft.starts_with('/') { self.draft.trim().to_ascii_lowercase() } else { "/".into() };
        if raw == "/" {
            return SLASH_COMMANDS.iter().collect();
        }
        let token = raw.split_whitespace().next().unwrap_or("/");
        let needle = token.strip_prefix('/').unwrap_or(token);
        SLASH_COMMANDS
            .iter()
            .filter(|c| c.name.starts_with(token) || c.description.to_ascii_lowercase().contains(needle))
            .collect()
    }

    fn menu_presence(&mut self, ctx: &egui::Context, requested: Option<ComposerMenu>) -> Option<(ComposerMenu, fx::Presence)> {
        let transition = |menu, open| fx::presence(ctx, Id::unique(("composer-popup", menu)), open, Motion::Float);
        let mut visible = self.mounted_menu.or(requested).and_then(|menu| {
            let presence = transition(menu, requested == Some(menu));
            presence.mounted.then_some((menu, presence))
        });
        if visible.is_none() {
            visible = requested.map(|menu| (menu, transition(menu, true)));
        }
        self.mounted_menu = visible.map(|(menu, _)| menu);
        visible
    }

    /// The usage notice, the composer (`.composer-wrap` > `.composer`) and its menus. Returns
    /// the actions the user triggered.
    pub fn show(&mut self, ui: &mut Ui, pal: &Palette, props: &ComposerProps<'_>) -> Vec<ComposerAction> {
        let mut actions = Vec::new();
        let backend = props.backend;
        let ctx = ui.ctx().clone();
        let fxc = Fx::of(&ctx);
        let tokens = fx::Tokens::from_palette(pal);
        let env = fx::Env { t: &tokens, frost: props.frost, busy: props.is_streaming, launching: false, fx: fxc };

        let current_mode = agent_mode(backend, props.session_mode.unwrap_or(&self.mode_pref));
        let current_model_id = self.selected_model(backend, props.session_model).to_owned();
        let current_effort_pref = props.session_effort.unwrap_or(&self.effort_pref).to_owned();

        // Raw model list (live from the bridge, else the registry fallback)
        let raw_models = build_raw_models(backend, props.agent_unavailable, props.available_models, &current_model_id);
        let grouped = group_by_effort(&raw_models);
        let model_options: &[ModelOption] = if grouped.groups.is_empty() { &raw_models } else { &grouped.options };
        let variant = grouped.variant_of.get(&current_model_id);
        let group = grouped.groups.get(variant.map_or(current_model_id.as_str(), |v| v.base.as_str()));
        let selected_raw = raw_models.iter().find(|m| m.id == current_model_id);
        let efforts: Vec<String> = if let Some(g) = group {
            g.variants.iter().map(|(e, _)| e.clone()).collect()
        } else if let Some(raw) = selected_raw
            && !raw.efforts.is_empty()
        {
            raw.efforts.clone()
        } else if !grouped.groups.is_empty() {
            Vec::new()
        } else {
            default_efforts_for(backend).map(|list| list.iter().map(|s| (*s).to_owned()).collect()).unwrap_or_default()
        };
        let current_effort = variant.map_or(current_effort_pref.as_str(), |v| v.effort.as_str()).to_owned();
        let model_label = group
            .map(|g| g.label.as_str())
            .or_else(|| selected_raw.map(|m| m.label.as_str()))
            .filter(|s| !s.is_empty())
            .unwrap_or(&current_model_id)
            .to_owned();
        let selected_option_id = group.map_or(current_model_id.clone(), |g| g.base.clone());

        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64() * 1000.0;
        let usage_view = describe_usage(agent_full_name(backend), props.limits, props.usage, now_ms);

        // .composer-wrap: padding-top 8; the menus hang from its top edge
        let wrap_top = ui.cursor().top();
        let full = ui.available_rect_before_wrap();
        ui.add_space(S2);

        // the usage colour follows the quota smoothly (notice and pill share it)
        let usage_tone = usage_view.fraction.map(|f| {
            let f = fx::tween(&ctx, Id::unique("composer-usage-fraction"), f as f32, 0.6, Ease::STANDARD);
            usage_colour(pal, f)
        });
        let comp_w = (full.width() - 24.0).clamp(120.0, 820.0);

        // 1. .usage-notice (in the wrap's flow, above the composer)
        let notice_shown = usage_view
            .notice
            .clone()
            .filter(|n| n.level == UsageLevel::Limit || n.key != self.dismissed_notice);
        if let Some(n) = &notice_shown {
            self.last_notice = Some(n.clone());
        }
        let np = fx::presence(&ctx, Id::unique("composer-usage-notice"), notice_shown.is_some(), Motion::Float);
        if np.mounted {
            if let Some(notice) = self.last_notice.clone()
                && let Some(key) = self.usage_notice(ui, pal, &env, &notice, usage_tone.unwrap_or(pal.warning), comp_w + 2.0, np)
            {
                self.dismissed_notice = key;
            }
        } else {
            self.last_notice = None;
        }

        // 2. .composer (.composer-wrap has 12px horizontal padding)
        let comp_left = full.center().x - comp_w / 2.0;
        let inner_w = comp_w - 2.0 - 2.0 * S2;
        let disabled_model = props.agent_unavailable;

        // .composer-meta-row pills
        let mut pills: Vec<Pill> = Vec::new();
        let tone = current_mode.tone.tone();
        pills.push(Pill {
            id: "mode",
            label: format!("Mode: {}", current_mode.id),
            tooltip: format!("Mode: {}", modes_for(backend).iter().map(|m| m.id).collect::<Vec<_>>().join(" → ")),
            kind: PillKind::Mode(tone),
            content: PillContent::Text { lead: Lead::Dot, text: current_mode.id.to_owned() },
            enabled: true,
        });
        if !efforts.is_empty() {
            let shown = if efforts.contains(&current_effort) {
                current_effort.clone()
            } else {
                efforts[(efforts.len() - 1) / 2].clone()
            };
            let lookup = if current_effort.is_empty() { "medium" } else { current_effort.as_str() };
            let on = efforts.iter().position(|e| e == lookup).unwrap_or(0);
            pills.push(Pill {
                id: "effort",
                label: format!("Effort: {shown}"),
                tooltip: format!("Effort: {}{}", efforts.join(" → "), if group.is_some() { " (part of the model)" } else { "" }),
                kind: PillKind::Neutral,
                content: PillContent::Text { lead: Lead::Bars { n: efforts.len(), on }, text: shown },
                enabled: true,
            });
        }
        let model_text = if disabled_model {
            "Unavailable".to_owned()
        } else if model_label.is_empty() {
            default_model_for(backend, Some(current_mode.id)).to_owned()
        } else {
            model_label.clone()
        };
        pills.push(Pill {
            id: "model",
            label: "Choose model".into(),
            tooltip: if disabled_model { format!("Set up {} first to load models", agent_full_name(backend)) } else { "Choose model".into() },
            kind: PillKind::Model,
            content: PillContent::Text { lead: Lead::Icon(Icon::Bolt, 11.0), text: model_text },
            enabled: !disabled_model,
        });
        pills.push(Pill {
            id: "slash",
            label: "Slash commands".into(),
            tooltip: "Slash commands".into(),
            kind: PillKind::Neutral,
            content: PillContent::Icon(Icon::Slash, 13.0),
            enabled: true,
        });
        if let Some(text) = &usage_view.pill {
            pills.push(Pill {
                id: "usage",
                label: format!("Usage: {text}"),
                tooltip: usage_view.tooltip.clone(),
                kind: PillKind::Usage(usage_tone),
                content: PillContent::Text { lead: Lead::None, text: text.clone() },
                enabled: true,
            });
        }
        let pill_style = TextStyle::web(Family::Sans, Weight::W600, TEXT_XS);
        let measured: Vec<(f32, Option<Arc<egui::Galley>>)> = pills
            .iter()
            .map(|p| match &p.content {
                PillContent::Icon(..) => (PILL_H, None),
                PillContent::Text { lead, text } => {
                    let g = pill_style.galley(ui, text, Color32::PLACEHOLDER);
                    let w = (2.0 + 2.0 * S2 + lead.width() + g.size().x).min(inner_w);
                    (w, Some(g))
                }
            })
            .collect();
        // flex-wrap with gap 4 (rows and columns)
        let mut slots = Vec::with_capacity(pills.len());
        let (mut x, mut row) = (0.0f32, 0usize);
        for (w, _) in &measured {
            if x > 0.0 && x + w > inner_w + 0.5 {
                x = 0.0;
                row += 1;
            }
            slots.push((x, row));
            x += w + S1;
        }
        let rows = row + 1;
        let meta_h = rows as f32 * PILL_H + (rows - 1) as f32 * S1;
        let input_h = self.input_h.clamp(CONTROL_H, TEXTAREA_MAX_H);
        let comp_h = 2.0 + 2.0 * S2 + meta_h + S2 + input_h;
        let top = ui.cursor().top();
        let comp = Rect::from_min_size(pos2(comp_left, top), vec2(comp_w, comp_h));
        // The edge ring is drawn just outside `comp`: the panel must not end at its edge (it clips)
        ui.allocate_rect(Rect::from_min_max(pos2(full.left(), top), pos2(full.right(), comp.bottom() + S1)), Sense::hover());
        let painter = ui.painter();
        let focus_line = (self.focused || self.show_models || self.show_slash).then_some(pal.agent_line);
        fx::composer(painter, comp, &env, focus_line);
        let content = comp.shrink(1.0 + S2);

        // meta pills
        for ((pill, (w, galley)), (px, prow)) in pills.iter().zip(&measured).zip(&slots) {
            let rect = Rect::from_min_size(pos2(content.left() + px, content.top() + *prow as f32 * (PILL_H + S1)), vec2(*w, PILL_H));
            let id = Id::unique(("composer-pill", pill.id));
            let sense = if pill.enabled { Sense::click() } else { Sense::hover() };
            let resp = ui.interact(rect, id, sense);
            let (label, enabled) = (pill.label.clone(), pill.enabled);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
            let open = match pill.id {
                "model" => self.show_models,
                "slash" => self.show_slash,
                _ => false,
            };
            paint_pill(ui, pal, rect, id, pill, galley.clone(), &resp, open);
            let resp = resp.on_hover_text(&pill.tooltip);
            if !resp.clicked() {
                continue;
            }
            match pill.id {
                "mode" => {
                    let list = modes_for(backend);
                    let idx = list.iter().position(|m| m.id == current_mode.id).unwrap_or(0);
                    let next = list[(idx + 1) % list.len()].id;
                    actions.push(ComposerAction::ChangeMode(next.to_owned()));
                    // Local LLM: code and chat use different model families
                    if let Some(cur) = fallback_models_for(backend).iter().find(|m| m.id == current_model_id)
                        && cur.mode.is_some_and(|m| m != next)
                    {
                        actions.push(ComposerAction::ChangeModel(default_model_for(backend, Some(next)).to_owned()));
                    }
                }
                "effort" => {
                    // efforts[(indexOf(currentEffort) + 1) % length]
                    let idx = efforts.iter().position(|e| *e == current_effort).map_or(0, |i| i + 1);
                    let next = &efforts[idx % efforts.len()];
                    if let Some(g) = group {
                        actions.push(ComposerAction::ChangeModel(pick_variant(g, next).to_owned()));
                    } else {
                        actions.push(ComposerAction::ChangeEffort(next.clone()));
                    }
                }
                "model" => {
                    self.show_models = !self.show_models;
                    self.show_slash = false;
                }
                "slash" => {
                    self.show_slash = !self.show_slash;
                    self.show_models = false;
                }
                _ => actions.push(ComposerAction::RefreshUsage),
            }
        }

        // .composer-input-row: textarea + round send / stop
        let row_top = content.top() + meta_h + S2;
        let send = Rect::from_min_size(pos2(content.right() - CONTROL_H, row_top + input_h - CONTROL_H), Vec2::splat(CONTROL_H));
        // While a turn runs a draft can be queued: Stop moves left to make room for Send
        let queueing = props.is_streaming && props.can_queue && !self.draft.trim().is_empty();
        let stop = if queueing { send.translate(vec2(-(CONTROL_H + S2), 0.0)) } else { send };
        let area = Rect::from_min_max(pos2(content.left(), row_top), pos2(stop.left() - S2, row_top + input_h));
        let placeholder = if props.disabled {
            props.disabled_reason.unwrap_or("Connect to send a prompt…").to_owned()
        } else {
            format!("Message {}", crate::agent_short(backend))
        };
        // textarea:disabled while disconnected (but typing stays allowed while streaming)
        let field_enabled = !(props.disabled && !props.is_streaming);
        let mounted = props.show_native_fields && field_enabled;
        let mut submit_now = false;
        let inner = input_surface(ui, pal, area, self.focused && mounted);
        let field_h_guess = (input_h - 22.0).max(0.0);
        let field_rect = Rect::from_min_size(pos2(inner.left(), area.center().y - field_h_guess / 2.0), vec2(inner.width(), field_h_guess));
        let opts = TextFieldOptions {
            hint: &placeholder,
            kind: FieldKind::Text,
            multiline: true,
            request_focus: mounted && std::mem::take(&mut self.focus_draft),
            min_rows: 1,
            max_rows: 6,
            font_size: crate::fonts::web_size(TEXT_SM),
            text_colour: pal.text,
            hint_colour: pal.text_muted,
            accent: pal.agent[1],
            ..Default::default()
        };
        if mounted {
            // Desktop: Enter without Shift submits
            let desktop_enter = !cfg!(target_os = "android") && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
            // The field is centred in the textarea (11 px padding at its tallest)
            let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(field_rect.with_max_y(area.top() + TEXTAREA_MAX_H)));
            field_ui.set_clip_rect(ui.clip_rect().intersect(area));
            let out = text_field(&mut field_ui, "composer-input", &mut self.draft, &opts);
            let want = (out.response.rect.height() + 22.0).clamp(CONTROL_H, TEXTAREA_MAX_H);
            if (want - self.input_h).abs() > 0.5 {
                self.input_h = want;
                ctx.request_repaint();
            }
            self.focused = out.focused || out.response.has_focus();
            if out.changed && !self.draft.starts_with('/') {
                self.show_slash = false;
            }
            if desktop_enter && self.focused {
                if self.draft.ends_with('\n') {
                    self.draft.pop();
                }
                submit_now = true;
            }
        } else {
            // Overlay open or disabled: no native field, the text is painted in its place
            self.focused = false;
            crate::text_field::paint_hidden_field(ui, field_rect, &self.draft, &opts, field_enabled);
        }

        // .btn-send: round primary (send) or danger (stop)
        if props.is_streaming {
            if send_button(ui, pal, stop, Id::unique("composer-stop"), "Stop generation", true, true).on_hover_text("Cancel current turn").clicked() {
                actions.push(ComposerAction::Stop);
            }
            if queueing && send_button(ui, pal, send, Id::unique("composer-send"), "Queue message", false, !props.disabled).on_hover_text("Send when the agent can take it").clicked() {
                submit_now = true;
            }
        } else {
            let can_send = !props.disabled && !self.draft.trim().is_empty();
            let tip = if props.disabled { props.disabled_reason.unwrap_or("Not connected") } else { "Send prompt (Enter)" };
            if send_button(ui, pal, send, Id::unique("composer-send"), "Send prompt", false, can_send).on_hover_text(tip).clicked() {
                submit_now = true;
            }
        }

        if submit_now && !props.disabled && (!props.is_streaming || props.can_queue) {
            let trimmed = self.draft.trim().to_owned();
            if !trimmed.is_empty() {
                self.draft.clear();
                self.show_slash = false;
                self.show_models = false;
                if trimmed.starts_with('/') || trimmed.starts_with('!') {
                    actions.push(ComposerAction::RunCommand(trimmed));
                } else {
                    actions.push(ComposerAction::Send(trimmed));
                }
            }
        }
        // 3. Menus (`.slash-menu`), floating cleanly above the composer wrap
        let menu_w = comp_w.min(MENU_MAX_W);
        let menu_left = comp_left + (comp_w - menu_w) / 2.0;
        let menu_bottom = (wrap_top - S1).max(ctx.content_rect().top() + 104.0);
        let filtered = if self.show_models { Vec::new() } else { self.filter_commands() };
        let requested = if self.show_models && !model_options.is_empty() {
            Some(ComposerMenu::Models)
        } else if !filtered.is_empty() {
            self.last_commands = filtered;
            Some(ComposerMenu::Slash)
        } else {
            None
        };
        let visible = self.menu_presence(&ctx, requested);
        if let Some((ComposerMenu::Models, mp)) = visible {
            let picked = self.model_menu(ui, pal, &env, mp, (menu_left, menu_w, menu_bottom), model_options, &selected_option_id, props.show_native_fields);
            match picked {
                Some(MenuPick::Option(id)) => {
                    let chosen = if let Some(g) = grouped.groups.get(&id) { pick_variant(g, &current_effort).to_owned() } else { id };
                    actions.push(ComposerAction::ChangeModel(chosen));
                    self.show_models = false;
                }
                Some(MenuPick::Custom(id)) => {
                    actions.push(ComposerAction::ChangeModel(id));
                    self.custom_model.clear();
                    self.show_models = false;
                }
                None => {}
            }
        }
        if let Some((ComposerMenu::Slash, sp)) = visible {
            let list = self.last_commands.clone();
            if let Some(cmd) = slash_menu(ui, pal, &env, sp, (menu_left, menu_w, menu_bottom), &list) {
                if cmd.hint.is_some() {
                    self.set_draft(&format!("{} ", cmd.name));
                } else {
                    self.show_slash = false;
                    self.draft.clear();
                    actions.push(ComposerAction::RunCommand(cmd.name.to_owned()));
                }
            }
        }

        actions
    }

    /// `.usage-notice` (+ `.is-limit`): alert icon, bold tone title, body, dismiss (warn only).
    /// Returns the notice key when dismissed.
    #[allow(clippy::too_many_arguments)]
    fn usage_notice(&mut self, ui: &mut Ui, pal: &Palette, env: &fx::Env<'_>, n: &UsageNotice, tone: Color32, w: f32, p: fx::Presence) -> Option<String> {
        let limit = n.level == UsageLevel::Limit;
        let full = ui.available_rect_before_wrap();
        let left = full.center().x - w / 2.0;
        let close_w = if limit { 0.0 } else { 26.0 + S2 };
        let body_w = w - 2.0 - 2.0 * S3 - 15.0 - S2 - close_w;
        let lh = crate::fonts::web_size(TEXT_XS) * 1.45;
        let title = TextStyle::web(Family::Sans, Weight::W700, TEXT_XS).line_height(1.45).galley_wrapped(ui, &n.title, tone, body_w);
        let body = TextStyle::web(Family::Sans, Weight::W400, TEXT_XS).line_height(1.45).galley_wrapped(ui, &n.body, pal.text, body_w);
        let h = 2.0 + 2.0 * S2 + title.size().y.max(lh) + body.size().y.max(lh);
        let rect = Rect::from_min_size(pos2(left, ui.cursor().top()), vec2(w, h));
        ui.allocate_rect(Rect::from_min_max(pos2(full.left(), rect.top()), pos2(full.right(), rect.bottom())), Sense::hover());
        ui.add_space(S2); // margin-bottom
        let mut dismissed = None;
        let t = p.transform(rect);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.multiply_opacity(p.opacity);
        child.with_visual_transform(t, |ui| {
            let painter = ui.painter().clone();
            fx::floating(&painter, rect, Floating::UsageNotice { tone }, env);
            let inner = rect.shrink2(vec2(1.0 + S3, 1.0 + S2));
            paint_icon(&painter, Icon::Alert, pos2(inner.left() + 7.5, inner.top() + 1.0 + 7.5 + (lh - 15.0).max(0.0) / 2.0 - 1.0), 15.0, tone);
            let tx = inner.left() + 15.0 + S2;
            painter.galley(pos2(tx, inner.top()), title.clone(), tone);
            painter.galley(pos2(tx, inner.top() + title.size().y.max(lh)), body.clone(), pal.text);
            if !limit {
                let close = Rect::from_min_size(pos2(inner.right() - 26.0, inner.top()), Vec2::splat(26.0));
                let resp = ui.interact(close, Id::unique("usage-notice-close"), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Dismiss usage warning"));
                ghost_icon_button(ui, pal, close, Icon::Close, 13.0, &resp);
                if resp.clicked() && !p.exiting {
                    dismissed = Some(n.key.clone());
                }
            }
        });
        dismissed
    }

    /// The model menu (`.slash-menu` role=listbox "Select model") with the custom ID row.
    #[allow(clippy::too_many_arguments)]
    fn model_menu(
        &mut self,
        ui: &Ui,
        pal: &Palette,
        env: &fx::Env<'_>,
        p: fx::Presence,
        (left, w, bottom): (f32, f32, f32),
        options: &[ModelOption],
        selected: &str,
        native_fields: bool,
    ) -> Option<MenuPick> {
        let items: Vec<MenuItem> = options
            .iter()
            .map(|m| MenuItem { key: m.id.clone(), name: m.label.clone(), desc: m.desc.clone().unwrap_or_else(|| m.id.clone()), restricted: m.restricted, selected: m.id == selected })
            .collect();
        let mut pick = None;
        let custom_focused = self.custom_focused;
        let mut custom_out = (false, false, false);
        let (clicked, _) = menu(ui, pal, env, p, (left, w, bottom), "model-menu", &items, Some(CUSTOM_ROW_H), |ui, row| {
            custom_out = custom_row(ui, pal, row, &mut self.custom_model, native_fields && !p.animating && !p.exiting, custom_focused);
        });
        let (use_clicked, submitted, focused) = custom_out;
        self.custom_focused = focused;
        if let Some(i) = clicked {
            pick = Some(MenuPick::Option(items[i].key.clone()));
        }
        let id = self.custom_model.trim().to_owned();
        if (use_clicked || submitted) && !id.is_empty() {
            pick = Some(MenuPick::Custom(id));
        }
        pick
    }
}

enum MenuPick {
    Option(String),
    Custom(String),
}

/// One `.slash-item`: `.slash-name` (mono 12/700, agent-ink) and `.slash-desc` (12, muted,
/// right-aligned, at most 48 % wide; `.is-restricted` = warning + alert icon).
struct MenuItem {
    key: String,
    name: String,
    desc: String,
    restricted: bool,
    selected: bool,
}

/// The slash command menu (`.slash-menu` role=listbox "Slash commands").
fn slash_menu(ui: &Ui, pal: &Palette, env: &fx::Env<'_>, p: fx::Presence, place: (f32, f32, f32), list: &[&'static SlashCommand]) -> Option<&'static SlashCommand> {
    let items: Vec<MenuItem> = list
        .iter()
        .map(|c| MenuItem { key: c.name.to_owned(), name: c.name.to_owned(), desc: c.description.to_owned(), restricted: false, selected: false })
        .collect();
    let (clicked, _) = menu(ui, pal, env, p, place, "slash-menu", &items, None, |_, _| {});
    clicked.map(|i| list[i])
}

/// A `.slash-menu`: floating glass (`fx::floating`), scrolling items and an
/// optional footer row of `footer_h` (drawn by `footer`). `bottom` is its bottom edge. Returns
/// the clicked item.
#[allow(clippy::too_many_arguments)]
fn menu(
    ui: &Ui,
    pal: &Palette,
    env: &fx::Env<'_>,
    p: fx::Presence,
    (left, w, bottom): (f32, f32, f32),
    salt: &str,
    items: &[MenuItem],
    footer_h: Option<f32>,
    footer: impl FnOnce(&mut Ui, Rect),
) -> (Option<usize>, Rect) {
    let ctx = ui.ctx().clone();
    // item width = menu - border - padding 4 x 2; text box = item - padding 12 x 2
    let item_w = w - 2.0 - 2.0 * S1;
    let text_w = item_w - 2.0 * S3;
    let name_style = TextStyle::web(Family::Mono, Weight::W700, TEXT_XS);
    let desc_style = TextStyle::web(Family::Sans, Weight::W400, TEXT_XS);
    let laid: Vec<(Arc<egui::Galley>, Arc<egui::Galley>, f32)> = items
        .iter()
        .map(|it| {
            let icon_w = if it.restricted { 11.0 + 4.0 } else { 0.0 };
            let max_desc = text_w * 0.48;
            let desc = ui.fonts_mut(|f| {
                let mut job = desc_style.job(&it.desc, Color32::PLACEHOLDER, (max_desc - icon_w).max(10.0));
                job.halign = egui::Align::RIGHT;
                f.layout_job(job)
            });
            let desc_w = (desc.size().x + icon_w).min(max_desc);
            let name_w = (text_w - desc_w - S3).max(10.0);
            let name = name_style.galley_wrapped(ui, &it.name, Color32::PLACEHOLDER, name_w);
            let h = (2.0 * S2 + name.size().y.max(desc.size().y)).max(ITEM_MIN_H);
            (name, desc, h)
        })
        .collect();
    let items_h: f32 = laid.iter().map(|l| l.2).sum();
    let content_h = S1 + items_h + footer_h.unwrap_or(0.0) + S1;
    let avail_above = (bottom - (ctx.content_rect().top() + 8.0)).max(96.0);
    let h = (content_h + 2.0).min(MENU_MAX_H).min(avail_above);
    let rect = Rect::from_min_max(pos2(left, bottom - h), pos2(left + w, bottom));
    let mut clicked = None;
    egui::Area::new(Id::unique(("composer-menu", salt)))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(rect.min)
        .constrain(false)
        .show(&ctx, |ui| {
            ctx.set_transform_layer(ui.layer_id(), p.transform(rect));
            ui.set_opacity(p.opacity);
            if p.exiting {
                ui.disable();
            }
            ui.set_clip_rect(rect.expand(60.0));
            fx::floating(ui.painter(), rect, Floating::SlashMenu, env);
            let (pr, _) = fx::padding_box(rect, 14.0, 1.0);
            let mut scroll_ui = ui.new_child(egui::UiBuilder::new().max_rect(pr));
            scroll_ui.set_clip_rect(pr);
            egui::ScrollArea::vertical()
                .id_salt(("composer-menu-scroll", salt))
                .max_height(pr.height())
                .auto_shrink([false, false])
                .show(&mut scroll_ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.add_space(S1);
                    for (i, (it, (name, desc, ih))) in items.iter().zip(&laid).enumerate() {
                        let (r, _) = ui.allocate_exact_size(vec2(pr.width(), *ih), Sense::hover());
                        let item = Rect::from_min_max(pos2(r.left() + S1, r.top()), pos2(r.right() - S1, r.bottom()));
                        let resp = ui.interact(item, Id::unique(("composer-menu-item", salt, &it.key)), Sense::click());
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, it.selected, &it.name));
                        if menu_item(ui, pal, item, it, name.clone(), desc.clone(), &resp) {
                            clicked = Some(i);
                        }
                    }
                    if let Some(fh) = footer_h {
                        let (r, _) = ui.allocate_exact_size(vec2(pr.width(), fh), Sense::hover());
                        footer(ui, Rect::from_min_max(pos2(r.left() + S1, r.top()), pos2(r.right() - S1, r.bottom())));
                    }
                    ui.add_space(S1);
                });
        });
    if !p.animating {
        ctx.set_transform_layer(egui::LayerId::new(egui::Order::Foreground, Id::unique(("composer-menu", salt))), TSTransform::IDENTITY);
    }
    (clicked.filter(|_| !p.exiting), rect)
}

/// One `.slash-item`. Returns whether it was clicked.
fn menu_item(ui: &Ui, pal: &Palette, item: Rect, it: &MenuItem, name: Arc<egui::Galley>, desc: Arc<egui::Galley>, resp: &egui::Response) -> bool {
    let painter = ui.painter();
    let active = it.selected || resp.hovered() || resp.is_pointer_button_down_on();
    // transition: background var(--ease), padding-left 140ms ease
    let k = fx::tween(ui.ctx(), resp.id.with("active"), if active { 1.0 } else { 0.0 }, 0.14, Ease::EASE);
    if k > 0.0 {
        fx::fill_rrect(painter, item, RADIUS_SM, fx::Fill::Solid(pal.agent_soft.gamma_multiply(k)));
        // box-shadow: inset 3px 0 0 agent-1 (clipped by the 8 px radius)
        let bar = fx::clip_to_rect(&fx::rrect_path(item, RADIUS_SM), Rect::from_min_max(item.min, pos2(item.left() + 3.0, item.bottom())));
        if bar.len() >= 3 {
            painter.add(Shape::convex_polygon(bar, pal.agent[0].gamma_multiply(k), Stroke::NONE));
        }
    }
    let pad_l = S3 + 6.0 * k;
    let text = Rect::from_min_max(pos2(item.left() + pad_l, item.top() + S2), pos2(item.right() - S3, item.bottom() - S2));
    let cy = item.center().y;
    painter.galley(pos2(text.left(), cy - name.size().y / 2.0), name, pal.ink);
    let desc_col = if it.restricted { pal.warning } else { pal.text_muted };
    let dx = text.right() - desc.size().x;
    // the right-aligned galley's own rect starts left of 0 when lines are shorter than the wrap
    let dx = dx - desc.rect.left();
    painter.galley(pos2(dx, cy - desc.size().y / 2.0), desc.clone(), desc_col);
    if it.restricted {
        let first_line_left = desc.rows.first().map_or(0.0, |r| r.rect().left()) + dx;
        let first_line_y = cy - desc.size().y / 2.0 + desc.rows.first().map_or(desc.size().y, |r| r.rect().height()) / 2.0;
        paint_icon(painter, Icon::Alert, pos2(first_line_left - 4.0 - 5.5, first_line_y), 11.0, desc_col);
    }
    resp.clicked()
}

/// `.model-custom-row`: border-top, a mono `.text-input` (native field) and a `.btn-secondary
/// .btn-xs` "Use". Returns (Use clicked, field submitted, field focused).
fn custom_row(ui: &mut Ui, pal: &Palette, row: Rect, value: &mut String, mount: bool, focused: bool) -> (bool, bool, bool) {
    let painter = ui.painter().clone();
    let border_y = row.top() + S1;
    painter.rect_filled(Rect::from_min_max(pos2(row.left(), border_y), pos2(row.right(), border_y + 1.0)), 0.0, pal.border);
    let inner = Rect::from_min_max(pos2(row.left() + S2, border_y + 1.0 + S2), pos2(row.right() - S2, row.bottom() - S1));
    let use_label = TextStyle::web(Family::Sans, Weight::W600, TEXT_XS).galley(ui, "Use", Color32::PLACEHOLDER);
    let use_w = 2.0 + 2.0 * S3 + use_label.size().x;
    let cy = inner.center().y;
    let use_rect = Rect::from_center_size(pos2(inner.right() - use_w / 2.0, cy), vec2(use_w, 28.0));
    let input = Rect::from_min_max(pos2(inner.left(), cy - 16.0), pos2(use_rect.left() - S2, cy + 16.0));
    // .text-input (min-height 32 here): surface, 1 px border, radius 8; focus: agent-2 + 3 px soft ring
    if focused && mount {
        fx::box_shadows(&painter, input, RADIUS_SM, &[fx::BoxShadow::new(0.0, 0.0, 0.0, 3.0, pal.agent_soft)]);
    }
    fx::fill_rrect(&painter, input, RADIUS_SM, fx::Fill::Solid(pal.surface));
    let bc = if focused && mount { pal.agent[1] } else { pal.border };
    fx::ring(&painter, input, RADIUS_SM, 1.0, |_| bc);
    let field = input.shrink2(vec2(1.0 + S3, 1.0));
    let (mut submitted, mut now_focused) = (false, false);
    if mount {
        let opts = TextFieldOptions {
            hint: "Other model ID…",
            kind: FieldKind::Code,
            font_size: crate::fonts::web_size(TEXT_XS),
            text_colour: pal.text,
            hint_colour: pal.text_muted,
            accent: pal.agent[1],
            ..Default::default()
        };
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
            // centre the one-line field vertically
            let h = crate::fonts::web_size(TEXT_XS) * 1.35;
            ui.add_space(((field.height() - h) / 2.0).max(0.0));
            text_field(ui, "custom-model-id", value, &opts)
        });
        submitted = out.inner.submitted;
        now_focused = out.inner.focused || out.inner.response.has_focus();
    } else {
        let (text, colour) = if value.is_empty() { ("Other model ID…", pal.text_muted) } else { (value.as_str(), pal.text) };
        let g = TextStyle::web(Family::Mono, Weight::W400, TEXT_XS).galley(ui, text, colour);
        painter.with_clip_rect(field).galley(pos2(field.left(), cy - g.size().y / 2.0), g, colour);
    }
    let enabled = !value.trim().is_empty();
    let resp = ui.interact(use_rect, Id::unique("model-custom-use"), if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, "Use"));
    // .btn-secondary (agent-tinted sweep) .btn-xs (pill)
    let h = fx::tween(ui.ctx(), resp.id.with("hover"), if enabled && resp.hovered() { 1.0 } else { 0.0 }, 0.18, Ease::STANDARD);
    let mut p = painter.clone();
    if !enabled {
        p.multiply_opacity(DISABLED_OPACITY);
    }
    let (a, b) = neutral_sweep(pal, h);
    fx::fill_rrect(&p, use_rect, 14.0, fx::Fill::Linear(120.0, &[(0.0, a), (1.0, b)]));
    let border = crate::theme::lerp(pal.border, pal.border_strong, h);
    fx::ring(&p, use_rect, 14.0, 1.0, |_| border);
    p.galley(pos2(use_rect.center().x - use_label.size().x / 2.0, cy - use_label.size().y / 2.0), use_label, pal.text);
    (resp.clicked(), submitted, now_focused)
}

/// The neutral `.meta-pill` / `.btn-secondary` background: `linear-gradient(120deg,
/// surface-raised, color-mix(agent-2 10%, surface))`, on hover `(surface-hover,
/// color-mix(agent-2 16%, surface-raised))`; `h` = hover progress.
fn neutral_sweep(pal: &Palette, h: f32) -> (Color32, Color32) {
    let lerp = crate::theme::lerp;
    (
        lerp(pal.surface_raised, pal.surface_hover, h),
        lerp(mix(pal.agent[1], 0.10, pal.surface), mix(pal.agent[1], 0.16, pal.surface_raised), h),
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PillKind {
    /// `.pill-mode .mode-tone-*`
    Mode(Tone),
    /// `.meta-pill` (effort, slash)
    Neutral,
    /// `.pill-model`
    Model,
    /// `.usage-meta`, in the usage colour when a quota is known.
    Usage(Option<Color32>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Lead {
    None,
    /// `.pill-dot` (7 px, tone, glow 6 px)
    Dot,
    /// `.effort-bars`: `n` bars, the first `on + 1` lit
    Bars { n: usize, on: usize },
    Icon(Icon, f32),
}

impl Lead {
    /// Width including the 4 px gap after it.
    fn width(self) -> f32 {
        match self {
            Lead::None => 0.0,
            Lead::Dot => 7.0 + S1,
            Lead::Bars { n, .. } => n as f32 * 3.0 + n.saturating_sub(1) as f32 * 2.0 + S1,
            Lead::Icon(_, size) => size + S1,
        }
    }
}

enum PillContent {
    Text { lead: Lead, text: String },
    /// `.pill-icon` (30 x 30)
    Icon(Icon, f32),
}

struct Pill {
    id: &'static str,
    label: String,
    tooltip: String,
    kind: PillKind,
    content: PillContent,
    enabled: bool,
}

/// One `.meta-pill`: background + border per kind (hover tweened 180 ms), the inset top
/// highlight, the hover/active glint sweep, `:active { scale(.95) }`, and its content.
#[allow(clippy::too_many_arguments)]
fn paint_pill(ui: &mut Ui, pal: &Palette, rect: Rect, id: Id, pill: &Pill, galley: Option<Arc<egui::Galley>>, resp: &egui::Response, open: bool) {
    let hovered = pill.enabled && (resp.hovered() || resp.is_pointer_button_down_on());
    let pressed = pill.enabled && resp.is_pointer_button_down_on();
    let h = fx::tween(ui.ctx(), id.with("hover"), if hovered { 1.0 } else { 0.0 }, 0.18, Ease::STANDARD);
    let lerp = crate::theme::lerp;
    let (bg, border, fg) = match pill.kind {
        PillKind::Mode(t) => {
            let (c, c2) = (pal.tone(t), pal.tone_2(t));
            ((lerp(alpha(c, 0.14), alpha(c, 0.22), h), lerp(alpha(c2, 0.12), alpha(c2, 0.18), h)), alpha(c, 0.35), c)
        }
        PillKind::Model => ((alpha(pal.agent[0], 0.24), alpha(pal.agent[2], 0.24)), pal.agent_line, pal.ink),
        PillKind::Neutral => (neutral_sweep(pal, h), pal.border, lerp(pal.text_secondary, pal.text, h)),
        PillKind::Usage(Some(c)) => ((lerp(alpha(c, 0.14), alpha(c, 0.22), h), lerp(alpha(c, 0.08), alpha(c, 0.14), h)), alpha(c, 0.55), c),
        // no quota known: the inner `.tabular-meta` keeps `--text-muted`
        PillKind::Usage(None) => (neutral_sweep(pal, h), pal.border, pal.text_muted),
    };
    let _ = open;
    let scale = if pressed { 0.95 } else { 1.0 };
    let t = TSTransform::new(rect.center().to_vec2() * (1.0 - scale), scale);
    ui.with_visual_transform(t, |ui| {
        let mut painter = ui.painter().clone();
        if !pill.enabled {
            painter.multiply_opacity(DISABLED_OPACITY);
        }
        fx::fill_rrect(&painter, rect, PILL_R, fx::Fill::Linear(120.0, &[(0.0, bg.0), (1.0, bg.1)]));
        fx::ring(&painter, rect, PILL_R, 1.0, |_| border);
        if pill.enabled {
            let (pr, pc) = fx::padding_box(rect, PILL_R, 1.0);
            fx::inset_highlight(&painter, pr, pc, 1.0, Color32::from_white_alpha(36));
        }
        fx::pill_glint(&painter, id.with("glint"), rect, PILL_R, hovered);
        let cy = rect.center().y;
        match &pill.content {
            PillContent::Icon(icon, size) => paint_icon(&painter, *icon, rect.center(), *size, fg),
            PillContent::Text { lead, text: _ } => {
                let mut x = rect.left() + 1.0 + S2;
                match *lead {
                    Lead::None => {}
                    Lead::Dot => {
                        let c = pos2(x + 3.5, cy);
                        fx::glow_circle(&painter, c, 3.5, 6.0, fg);
                        painter.circle_filled(c, 3.5, fg);
                    }
                    Lead::Bars { n, on } => {
                        let edit = pal.tone(Tone::Edit);
                        for i in 0..n {
                            let bh = [4.0, 7.0, 10.0, 12.0].get(i).copied().unwrap_or(0.0);
                            if bh <= 0.0 {
                                continue;
                            }
                            let bar = Rect::from_min_max(pos2(x + i as f32 * 5.0, cy + 6.0 - bh), pos2(x + i as f32 * 5.0 + 3.0, cy + 6.0));
                            let lit = i <= on;
                            if lit {
                                fx::box_shadows(&painter, bar, 1.0, &[fx::BoxShadow::new(0.0, 0.0, 6.0, 0.0, alpha(edit, 0.75))]);
                            }
                            painter.rect_filled(bar, 1.0, if lit { edit } else { pal.border_strong });
                        }
                    }
                    Lead::Icon(icon, size) => paint_icon(&painter, icon, pos2(x + size / 2.0, cy), size, fg),
                }
                x += lead.width();
                if let Some(g) = galley {
                    let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(rect.right() - 1.0 - S2, rect.bottom()));
                    painter.with_clip_rect(clip.intersect(painter.clip_rect())).galley(pos2(x, cy - g.size().y / 2.0), g, fg);
                }
            }
        }
    });
}

fn input_surface(ui: &Ui, pal: &Palette, area: Rect, focused: bool) -> Rect {
    fx::fill_rrect(ui.painter(), area, TEXTAREA_R, fx::Fill::Solid(pal.surface));
    if focused {
        fx::ring(ui.painter(), area, TEXTAREA_R, 1.0, |_| pal.agent_line);
    }
    area.shrink2(vec2(1.0 + S3, 1.0))
}

pub(crate) const TERMINAL_INPUT_HEIGHT: f32 = CONTROL_H + 2.0 * S2;

/// The PTY text input uses the chat composer's glass, field and send affordance.
#[allow(clippy::too_many_arguments)]
pub(crate) fn terminal_input(
    ui: &mut Ui, pal: &Palette, rect: Rect, placeholder: &str, input: &mut String,
    connected: bool, show_native_fields: bool, id_prefix: &str, frost: Option<fx::Frost>,
    busy: bool, request_focus: bool,
) -> bool {
    let fx = Fx::of(ui.ctx());
    let tokens = fx::Tokens::from_palette(pal);
    let focused_id = ui.scope_id().with((id_prefix, "pty-input-focused"));
    let was_focused = ui.ctx().data(|d| d.get_temp::<bool>(focused_id).unwrap_or(false));
    let env = fx::Env { t: &tokens, frost, busy, launching: false, fx };
    fx::composer(ui.painter(), rect, &env, (was_focused && show_native_fields && connected).then_some(pal.agent_line));

    let inner = rect.shrink(S2);
    let send_rect = Rect::from_min_size(pos2(inner.right() - CONTROL_H, inner.top()), Vec2::splat(CONTROL_H));
    let text_rect = Rect::from_min_max(inner.min, pos2(send_rect.left() - S2, inner.bottom()));
    let mounted = show_native_fields && connected;
    let field_rect = input_surface(ui, pal, text_rect, was_focused && mounted);
    let mut submit = false;
    let mut focused = false;
    let opts = TextFieldOptions {
        hint: placeholder,
        request_focus,
        kind: FieldKind::Url,
        fixed_height: Some(field_rect.height()),
        font_size: crate::fonts::web_size(TEXT_SM),
        text_colour: pal.text,
        hint_colour: pal.text_muted,
        accent: pal.agent[1],
        ..Default::default()
    };
    if mounted {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let out = text_field(&mut child, (id_prefix, "pty-input"), input, &opts);
        submit = out.submitted;
        focused = out.focused;
    } else {
        crate::text_field::paint_hidden_field(ui, field_rect, input, &opts, connected);
    }
    ui.ctx().data_mut(|d| d.insert_temp(focused_id, focused));
    let send = send_button(ui, pal, send_rect, ui.scope_id().with((id_prefix, "pty-send")),
        "Send terminal input", false, connected);
    (send.clicked() || submit) && connected
}

/// `.btn-primary.btn-icon.btn-send` (send, SendIcon 18) or `.btn-danger…` (stop, StopIcon 16):
/// a 44 px circle; `:active` scale(.96) over 180 ms, hover brightness(1.12), disabled .42.
pub(crate) fn send_button(ui: &mut Ui, pal: &Palette, rect: Rect, id: Id, label: &str, stop: bool, enabled: bool) -> egui::Response {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let pressed = enabled && resp.is_pointer_button_down_on();
    let hovered = enabled && resp.hovered();
    let s = fx::tween(ui.ctx(), id.with("scale"), if pressed { 0.96 } else { 1.0 }, 0.18, Ease::STANDARD);
    let h = fx::tween(ui.ctx(), id.with("hover"), if hovered { 1.0 } else { 0.0 }, 0.18, Ease::STANDARD);
    let t = TSTransform::new(rect.center().to_vec2() * (1.0 - s), s);
    let r = rect.height() / 2.0;
    ui.with_visual_transform(t, |ui| {
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.multiply_opacity(DISABLED_OPACITY);
        }
        if stop {
            let (d, e2) = (pal.danger, pal.tone_2(Tone::Edit));
            let lerp = crate::theme::lerp;
            let stops = [(0.0, lerp(alpha(d, 0.16), alpha(d, 0.26), h)), (1.0, lerp(alpha(e2, 0.12), alpha(e2, 0.20), h))];
            fx::fill_rrect(&painter, rect, r, fx::Fill::Linear(120.0, &stops));
            fx::ring(&painter, rect, r, 1.0, |_| alpha(d, 0.4));
            paint_icon(&painter, Icon::Stop, rect.center(), 16.0, d);
        } else {
            if enabled {
                fx::box_shadows(&painter, rect, r, &[fx::BoxShadow::new(0.0, 4.0, 16.0, 0.0, alpha(pal.agent[1], 0.35))]);
            }
            let bright = 1.0 + 0.12 * h;
            let (a, b) = (fx::filter_colour(pal.fill[0], 1.0, bright), fx::filter_colour(pal.fill[1], 1.0, bright));
            fx::fill_rrect(&painter, rect, r, fx::Fill::Linear(120.0, &[(0.0, a), (1.0, b)]));
            if enabled {
                fx::inset_highlight(&painter, rect, r, 1.0, Color32::from_white_alpha(51));
            }
            paint_icon(&painter, Icon::Send, rect.center(), 18.0, pal.on_fill);
        }
    });
    resp
}

/// `.btn-ghost.btn-icon` (the notice's 26 px close): transparent, hover `--surface-raised`.
fn ghost_icon_button(ui: &Ui, pal: &Palette, rect: Rect, icon: Icon, size: f32, resp: &egui::Response) {
    let h = fx::tween(ui.ctx(), resp.id.with("hover"), if resp.hovered() { 1.0 } else { 0.0 }, 0.18, Ease::STANDARD);
    if h > 0.0 {
        fx::fill_rrect(ui.painter(), rect, RADIUS_SM, fx::Fill::Solid(pal.surface_raised.gamma_multiply(h)));
    }
    paint_icon(ui.painter(), icon, rect.center(), size, crate::theme::lerp(pal.text_secondary, pal.text, h));
}

/// Local clock text for [`format_reset`] (`toLocaleTimeString({hour: '2-digit', minute:
/// '2-digit'})`, weekday prefix on other days), cached per minute.
mod clock {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CACHE: RefCell<HashMap<(i64, i64), String>> = RefCell::new(HashMap::new());
    }

    pub fn when(at_ms: f64, now_ms: f64) -> String {
        let key = ((at_ms / 60_000.0).floor() as i64, (now_ms / 60_000.0).floor() as i64);
        if let Some(s) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
            return s;
        }
        let s = compute(at_ms as i64, now_ms as i64);
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 64 {
                c.clear();
            }
            c.insert(key, s.clone());
        });
        s
    }

    #[cfg(target_os = "android")]
    fn compute(at: i64, now: i64) -> String {
        java(at, now).unwrap_or_else(|| utc(at, now))
    }

    #[cfg(not(target_os = "android"))]
    fn compute(at: i64, now: i64) -> String {
        utc(at, now)
    }

    /// `HH:MM` in UTC (desktop fallback), weekday when not today.
    pub(super) fn utc(at: i64, now: i64) -> String {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        let day = |ms: i64| ms.div_euclid(86_400_000);
        let mins = at.rem_euclid(86_400_000) / 60_000;
        let time = format!("{:02}:{:02}", mins / 60, mins % 60);
        if day(at) == day(now) { time } else { format!("{} {time}", DAYS[(day(at) + 4).rem_euclid(7) as usize]) }
    }

    /// The device's time zone, locale and 12/24 h setting, through `SimpleDateFormat`.
    #[cfg(target_os = "android")]
    fn java(at: i64, now: i64) -> Option<String> {
        use jni::objects::{JObject, JString, JValue};
        let ctx = ndk_context::android_context();
        // Safety: android-activity initialised ndk-context with the process VM and the
        // application context (a global reference that lives as long as the process).
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let app = unsafe { JObject::from_raw(ctx.context().cast()) };
        let out = env.with_local_frame(16, |env| -> jni::errors::Result<String> {
            let is24 = env
                .call_static_method("android/text/format/DateFormat", "is24HourFormat", "(Landroid/content/Context;)Z", &[JValue::Object(&app)])?
                .z()?;
            let fmt = |env: &mut jni::JNIEnv, pattern: &str, ms: i64| -> jni::errors::Result<String> {
                let p = env.new_string(pattern)?;
                let f = env.new_object("java/text/SimpleDateFormat", "(Ljava/lang/String;)V", &[JValue::Object(&p)])?;
                let d = env.new_object("java/util/Date", "(J)V", &[JValue::Long(ms)])?;
                let s = env.call_method(&f, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[JValue::Object(&d)])?.l()?;
                let s: String = env.get_string(&JString::from(s))?.into();
                Ok(s)
            };
            let time = fmt(env, if is24 { "HH:mm" } else { "hh:mm a" }, at)?;
            let same = fmt(env, "yyyyMMdd", at)? == fmt(env, "yyyyMMdd", now)?;
            Ok(if same { time } else { format!("{} {time}", fmt(env, "EEE", at)?) })
        });
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        out.map_err(|e| log::warn!("format reset time: {e}")).ok()
    }
}

fn build_raw_models(backend: Backend, unavailable: bool, available: &[ModelInfo], current_model: &str) -> Vec<ModelOption> {
    if unavailable {
        return Vec::new();
    }
    if !available.is_empty() {
        let mut list: Vec<ModelOption> = available
            .iter()
            .map(|m| {
                let id = if !m.id.is_empty() {
                    m.id.clone()
                } else if !m.name.is_empty() {
                    m.name.clone()
                } else {
                    "default".into()
                };
                let label = if m.name.is_empty() { id.clone() } else { m.name.clone() };
                let restricted = m.restricted || label.to_ascii_lowercase().contains("verified organizations only");
                ModelOption { id, label, desc: m.description.clone(), efforts: m.efforts.clone(), restricted }
            })
            .collect();
        let prefix = format!("{current_model}-");
        if !current_model.is_empty() && !list.iter().any(|m| m.id == current_model || m.id.starts_with(&prefix)) {
            list.push(ModelOption {
                id: current_model.to_owned(),
                label: current_model.to_owned(),
                desc: Some("custom".into()),
                efforts: Vec::new(),
                restricted: false,
            });
        }
        return list;
    }
    fallback_models_for(backend)
        .iter()
        .map(|m| {
            let desc = match (m.mode, m.via) {
                (Some(mode), Some(via)) => Some(format!("{mode} · {via}")),
                (Some(mode), None) => Some(mode.to_owned()),
                _ => Some(m.id.to_owned()),
            };
            let restricted = m.label.to_ascii_lowercase().contains("verified organizations only");
            ModelOption { id: m.id.to_owned(), label: m.label.to_owned(), desc, efforts: Vec::new(), restricted }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ThemeMode;

    #[test]
    fn switching_menus_finishes_the_exit_before_entering() {
        let ctx = egui::Context::default();
        let mut composer = ComposerState::default();
        let mut frame = |time, target| {
            let mut state = None;
            let input = egui::RawInput { time: Some(time), ..Default::default() };
            let mut output = ctx.run_pass(input, |ctx| state = composer.menu_presence(ctx, Some(target)));
            output.textures_delta.clear();
            state.unwrap()
        };
        let (menu, _) = frame(0.0, ComposerMenu::Slash);
        assert_eq!(menu, ComposerMenu::Slash);
        let (menu, presence) = frame(0.3, ComposerMenu::Models);
        assert_eq!(menu, ComposerMenu::Slash);
        assert!(presence.exiting);
        let (menu, presence) = frame(0.55, ComposerMenu::Models);
        assert_eq!(menu, ComposerMenu::Models);
        assert!(presence.animating && !presence.exiting);
    }

    #[test]
    fn groups_effort_variants_and_picks_closest() {
        let raw = vec![
            ModelOption { id: "gemini-4-neon-high".into(), label: "Gemini 4 Neon (High)".into(), desc: None, efforts: vec![], restricted: false },
            ModelOption { id: "gemini-4-neon-low".into(), label: "Gemini 4 Neon (Low)".into(), desc: None, efforts: vec![], restricted: false },
            ModelOption { id: "gemini-4-neon-medium".into(), label: "Gemini 4 Neon (Medium)".into(), desc: None, efforts: vec![], restricted: false },
            ModelOption { id: "claude-sonnet-5-5".into(), label: "Sonnet (latest)".into(), desc: None, efforts: vec![], restricted: false },
        ];
        let grouped = group_by_effort(&raw);
        assert_eq!(grouped.options.len(), 2);
        let g = grouped.groups.get("gemini-4-neon").expect("grouped");
        let order: Vec<_> = g.variants.iter().map(|(e, _)| e.as_str()).collect();
        assert_eq!(order, ["low", "medium", "high"]);
        assert_eq!(pick_variant(g, "high"), "gemini-4-neon-high");
        assert_eq!(pick_variant(g, "max"), "gemini-4-neon-medium", "falls back to medium");
    }

    #[test]
    fn slash_command_filtering_matches_name_and_description() {
        let mut c = ComposerState::default();
        assert!(c.filter_commands().is_empty());
        c.draft = "/re".into();
        let names: Vec<_> = c.filter_commands().into_iter().map(|x| x.name).collect();
        assert!(names.contains(&"/rename"));
        assert!(names.contains(&"/reconnect"));
        c.draft = "/shell".into();
        let names: Vec<_> = c.filter_commands().into_iter().map(|x| x.name).collect();
        assert!(names.contains(&"/shell"));
        assert!(names.contains(&"/run"), "matches description containing 'shell'");
    }

    #[test]
    fn usage_view_formats_windows_and_notices() {
        let limits = Limits { pct5h: Some(0.92), pct7d: Some(0.41), exact: true, resets5h_at: Some(3_600_000.0), ..Default::default() };
        let usage = Usage { total_input_tokens: 1200, total_output_tokens: 300, input_tokens: 500, context_window: Some(1000), turns: 2, ..Default::default() };
        let view = describe_usage("Claude Code", Some(&limits), Some(&usage), 0.0);
        let pill = view.pill.as_deref().unwrap();
        assert!(pill.contains("5h 92% · 7d 41%"));
        assert!(pill.contains("1.5k tok"));
        assert!(pill.contains("ctx 50%"));
        assert_eq!(view.notice.as_ref().unwrap().level, UsageLevel::Warn);
        assert!(view.notice.as_ref().unwrap().title.contains("92%"));
        let f = view.fraction.unwrap();
        assert!(f < 0.92 && f > 0.85, "{f}: leans on the fuller window");
        assert_eq!(blend_windows(1.0, 0.0), 1.0);
        assert_eq!(blend_windows(0.4, 0.4), 0.4);
        assert!(blend_windows(0.5, 0.1) > blend_windows(0.3, 0.3) && blend_windows(0.5, 0.1) < 0.5);
    }

    #[test]
    fn usage_colour_runs_from_green_to_red_without_jumps() {
        let pal = Palette::of(ThemeMode::Dark, crate::backdrop::Agent::Agy, &Default::default());
        assert_eq!(usage_colour(&pal, 0.0), USAGE_RAMP[0].1);
        assert_eq!(usage_colour(&pal, 0.5), USAGE_RAMP[1].1);
        assert_eq!(usage_colour(&pal, 0.7), USAGE_RAMP[2].1);
        assert_eq!(usage_colour(&pal, 1.0), USAGE_RAMP[4].1);
        assert_eq!(usage_colour(&pal, 3.0), USAGE_RAMP[4].1, "clamped");
        let step = |a: Color32, b: Color32| (a.r() as i32 - b.r() as i32).abs().max((a.g() as i32 - b.g() as i32).abs()).max((a.b() as i32 - b.b() as i32).abs());
        for i in 0..1000 {
            let (a, b) = (usage_colour(&pal, i as f32 / 1000.0), usage_colour(&pal, (i + 1) as f32 / 1000.0));
            assert!(step(a, b) <= 3, "jump at {i}: {a:?} -> {b:?}");
        }
        let light = Palette::of(ThemeMode::Light, crate::backdrop::Agent::Agy, &Default::default());
        assert_eq!(usage_colour(&light, 0.0), USAGE_RAMP[0].2);
    }
}
