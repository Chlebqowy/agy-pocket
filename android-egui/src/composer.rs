//! Orbit's chat composer (PLAN A4): native multiline text field, send/stop, slash commands,
//! mode / effort / model pills, model picker with effort-variant grouping and custom ID input,
//! and rate-limit / token usage summary & notices. UX mirrors `web/src/components/Composer.tsx`,
//! `web/src/agents.tsx`, `web/src/modelEffort.ts`, and `web/src/usage.ts`.

use crate::style::{self, ButtonKind, Icon, Palette, alpha, button, field_box, pill};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use egui::{Color32, RichText, Ui, vec2};
use orbit_proto::types::{Limits, ModelInfo, Usage};
use orbit_proto::Backend;
use std::collections::HashMap;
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
    pub fn colour(self, pal: &Palette) -> Color32 {
        match self {
            ModeTone::Exec => style::SUCCESS,
            ModeTone::Edit => pal.agent[0],
            ModeTone::Search => style::INFO,
            ModeTone::Read => style::TEXT_SECONDARY,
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
    SlashCommand { name: "/tui", description: "Open the agent TUI tab", hint: None },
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
    Ok,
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
    pub level: UsageLevel,
    pub notice: Option<UsageNotice>,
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

pub fn describe_usage(agent_name: &str, limits: Option<&Limits>, usage: Option<&Usage>, now_ms: f64) -> UsageView {
    let mut parts = Vec::new();
    let mut tips = Vec::new();
    let mut level = UsageLevel::Ok;
    let mut notice = None;

    if let Some(lim) = limits
        && !lim.no_limits
        && (lim.pct5h.is_some() || lim.pct7d.is_some() || lim.limit_hit)
    {
        let approx = if lim.exact { "" } else { "~" };
        let p5 = pct(lim.pct5h);
        let p7 = pct(lim.pct7d);
        parts.push(format!("5h {approx}{p5}% · 7d {approx}{p7}%"));
        let reset5 = lim.resets5h_at.map(|at| format!(", resets in {}", format_duration_ms(at - now_ms))).unwrap_or_default();
        let reset7 = lim.resets7d_at.map(|at| format!(", resets in {}", format_duration_ms(at - now_ms))).unwrap_or_default();
        tips.push(format!("5-hour window: {approx}{p5}%{reset5}"));
        tips.push(format!("7-day window: {approx}{p7}%{reset7}"));
        if !lim.exact {
            tips.push(format!(
                "Estimated from local transcripts (5h {}, 7d {} tokens): {agent_name} doesn't report its quota.",
                format_tokens(lim.tokens5h.unwrap_or(0)),
                format_tokens(lim.tokens7d.unwrap_or(0)),
            ));
        }
        if lim.limit_hit {
            level = UsageLevel::Limit;
            let key = format!("limit-{}", lim.limit_resets_at.map(|v| v as u64).unwrap_or(0));
            let body = if let Some(at) = lim.limit_resets_at {
                format!("Resets in {}.", format_duration_ms(at - now_ms))
            } else if let Some(msg) = &lim.limit_message {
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
            if worst_pct >= USAGE_WARN_AT {
                level = UsageLevel::Warn;
                let key = format!("warn-{worst}-{}", reset_at.map(|v| v as u64).unwrap_or((worst_pct * 20.0) as u64));
                let body = if let Some(at) = reset_at {
                    format!("The window resets in {}.", format_duration_ms(at - now_ms))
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
        if let Some(ctx) = u.context_window
            && ctx > 0
            && u.input_tokens > 0
        {
            let pct_ctx = ((u.input_tokens as f64 / ctx as f64) * 100.0).round().clamp(0.0, 100.0) as u32;
            parts.push(format!("ctx {pct_ctx}%"));
            tips.push(format!("Context window: {pct_ctx}% of {}", format_tokens(ctx)));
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
    UsageView { pill: (!parts.is_empty()).then(|| parts.join(" · ")), tooltip: tips.join("\n"), level, notice }
}

// --- Composer state & UI ---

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
        }
    }
}

pub struct ComposerProps<'a> {
    pub disabled: bool,
    pub disabled_reason: Option<&'a str>,
    pub is_streaming: bool,
    pub backend: Backend,
    pub agent_unavailable: bool,
    pub session_mode: Option<&'a str>,
    pub session_effort: Option<&'a str>,
    pub session_model: Option<&'a str>,
    pub available_models: &'a [ModelInfo],
    pub usage: Option<&'a Usage>,
    pub limits: Option<&'a Limits>,
    pub show_native_fields: bool,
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

    /// Renders popups (above the composer) and the composer itself. Returns any triggered actions.
    pub fn show(&mut self, ui: &mut Ui, pal: &Palette, props: &ComposerProps<'_>) -> Vec<ComposerAction> {
        let mut actions = Vec::new();
        let backend = props.backend;
        let current_mode = agent_mode(backend, props.session_mode.unwrap_or(&self.mode_pref));
        let current_model_id = self.selected_model(backend, props.session_model).to_owned();
        let current_effort_pref = props.session_effort.unwrap_or(&self.effort_pref).to_owned();

        // Raw model list (live from bridge, else registry fallback)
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
        let current_effort = variant.map_or(current_effort_pref.as_str(), |v| v.effort.as_str());
        let model_label = group
            .map(|g| g.label.as_str())
            .or_else(|| selected_raw.map(|m| m.label.as_str()))
            .filter(|s| !s.is_empty())
            .unwrap_or(&current_model_id)
            .to_owned();
        let selected_option_id = group.map_or(current_model_id.as_str(), |g| g.base.as_str());

        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64() * 1000.0;
        let usage_view = describe_usage(agent_full_name(backend), props.limits, props.usage, now_ms);

        // 1. Usage warning / limit notice (above composer)
        if let Some(notice) = &usage_view.notice
            && (notice.level == UsageLevel::Limit || notice.key != self.dismissed_notice)
        {
            let tint = if notice.level == UsageLevel::Limit { style::DANGER } else { style::INFO };
            style::card(ui, pal, Some(tint), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&notice.title).size(12.5).strong().color(tint));
                    if notice.level == UsageLevel::Warn {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Dismiss").clicked() {
                                self.dismissed_notice = notice.key.clone();
                            }
                        });
                    }
                });
                ui.add(egui::Label::new(RichText::new(&notice.body).size(12.0).color(style::TEXT_SECONDARY)).wrap());
            });
            ui.add_space(4.0);
        }

        // 2. Model picker popup (above composer, never over native EditText)
        if self.show_models && !model_options.is_empty() {
            style::card(ui, pal, None, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Select model").size(13.0).strong().color(style::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Close").clicked() {
                            self.show_models = false;
                        }
                    });
                });
                egui::ScrollArea::vertical().id_salt("model-picker").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
                    for m in model_options {
                        let is_selected = selected_option_id == m.id;
                        let desc = m.desc.as_deref().unwrap_or(&m.id);
                        let resp = ui
                            .push_id(&m.id, |ui| {
                                let bg = if is_selected { pal.soft() } else { style::SURFACE };
                                let border = if is_selected { pal.line() } else { style::BORDER };
                                egui::Frame::new()
                                    .fill(bg)
                                    .stroke(egui::Stroke::new(1.0, border))
                                    .corner_radius(8)
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(RichText::new(&m.label).size(13.0).strong().color(if is_selected { pal.ink } else { style::TEXT }));
                                            let desc_col = if m.restricted { style::DANGER } else { style::TEXT_MUTED };
                                            ui.label(RichText::new(desc).size(11.5).color(desc_col));
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click())
                            })
                            .inner;
                        if resp.clicked() {
                            let chosen = if let Some(g) = grouped.groups.get(&m.id) {
                                pick_variant(g, current_effort).to_owned()
                            } else {
                                m.id.clone()
                            };
                            actions.push(ComposerAction::ChangeModel(chosen));
                            self.show_models = false;
                        }
                    }
                });
                if props.show_native_fields {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let avail = (ui.available_width() - 62.0).max(80.0);
                        let opts = TextFieldOptions {
                            hint: "Other model ID…",
                            kind: FieldKind::Url,
                            accent: pal.agent[1],
                            font_size: 13.0,
                            ..Default::default()
                        };
                        let out = ui.allocate_ui_with_layout(vec2(avail, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            field_box(ui, false, pal, |ui| text_field(ui, "custom-model-id", &mut self.custom_model, &opts))
                        }).inner;
                        let can_use = !self.custom_model.trim().is_empty();
                        if (button(ui, ButtonKind::Secondary, None, "Use", pal, can_use).clicked() || out.submitted) && can_use {
                            let id = self.custom_model.trim().to_owned();
                            self.custom_model.clear();
                            self.show_models = false;
                            actions.push(ComposerAction::ChangeModel(id));
                        }
                    });
                }
            });
            ui.add_space(4.0);
        }

        // 3. Slash command menu popup (above composer)
        let filtered = if !self.show_models { self.filter_commands() } else { Vec::new() };
        if !filtered.is_empty() {
            style::card(ui, pal, None, |ui| {
                egui::ScrollArea::vertical().id_salt("slash-menu").max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
                    for cmd in &filtered {
                        let resp = ui
                            .push_id(cmd.name, |ui| {
                                egui::Frame::new()
                                    .fill(style::SURFACE)
                                    .stroke(egui::Stroke::new(1.0, style::BORDER))
                                    .corner_radius(8)
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(RichText::new(cmd.name).size(12.5).monospace().strong().color(pal.ink));
                                            ui.label(RichText::new(cmd.description).size(12.0).color(style::TEXT_SECONDARY));
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click())
                            })
                            .inner;
                        if resp.clicked() {
                            if cmd.hint.is_some() {
                                self.draft = format!("{} ", cmd.name);
                                self.show_slash = false;
                                self.focus_draft = true;
                            } else {
                                self.show_slash = false;
                                self.draft.clear();
                                actions.push(ComposerAction::RunCommand(cmd.name.to_owned()));
                            }
                        }
                    }
                });
            });
            ui.add_space(4.0);
        }

        // 4. Composer card: meta pills + input row
        style::card(ui, pal, None, |ui| {
            // Meta row: Mode, Effort, Model, Slash, Usage
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                // Mode pill
                let mode_chip = style::Chip {
                    icon: None,
                    dot: Some((current_mode.tone.colour(pal), current_mode.tone.colour(pal))),
                    text: current_mode.id,
                    fg: style::TEXT,
                    bg: style::SURFACE_RAISED,
                    border: style::BORDER,
                    max_width: 130.0,
                };
                if mode_chip.show(ui).on_hover_text("Cycle permission mode").clicked() {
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

                // Effort pill
                if !efforts.is_empty() {
                    let display_effort = if efforts.iter().any(|e| e == current_effort) {
                        current_effort
                    } else {
                        efforts[(efforts.len().saturating_sub(1)) / 2].as_str()
                    };
                    let effort_chip = style::Chip {
                        icon: None,
                        dot: None,
                        text: display_effort,
                        fg: style::TEXT_SECONDARY,
                        bg: style::SURFACE_RAISED,
                        border: style::BORDER,
                        max_width: 90.0,
                    };
                    if effort_chip.show(ui).on_hover_text("Cycle reasoning effort").clicked() {
                        let idx = efforts.iter().position(|e| e == display_effort).unwrap_or(0);
                        let next = &efforts[(idx + 1) % efforts.len()];
                        if let Some(g) = group {
                            actions.push(ComposerAction::ChangeModel(pick_variant(g, next).to_owned()));
                        } else {
                            actions.push(ComposerAction::ChangeEffort(next.clone()));
                        }
                    }
                }

                // Model pill
                let model_text = if props.agent_unavailable {
                    "Unavailable"
                } else if model_label.is_empty() {
                    default_model_for(backend, Some(current_mode.id))
                } else {
                    &model_label
                };
                let model_chip = style::Chip {
                    icon: Some(Icon::Bolt),
                    dot: None,
                    text: model_text,
                    fg: if props.agent_unavailable { style::TEXT_MUTED } else { pal.ink },
                    bg: if self.show_models { pal.soft() } else { style::SURFACE_RAISED },
                    border: if self.show_models { pal.line() } else { style::BORDER },
                    max_width: 180.0,
                };
                if model_chip.show(ui).on_hover_text("Choose model").clicked() && !props.agent_unavailable {
                    self.show_models = !self.show_models;
                    self.show_slash = false;
                }

                // Slash commands pill
                if pill(ui, "/", None, self.show_slash, pal).on_hover_text("Slash commands").clicked() {
                    self.show_slash = !self.show_slash;
                    self.show_models = false;
                }

                // Usage pill
                if let Some(pill_text) = &usage_view.pill {
                    let fg = match usage_view.level {
                        UsageLevel::Limit => style::DANGER,
                        UsageLevel::Warn => style::INFO,
                        UsageLevel::Ok => style::TEXT_MUTED,
                    };
                    let usage_chip = style::Chip {
                        icon: None,
                        dot: None,
                        text: pill_text,
                        fg,
                        bg: alpha(fg, 0.12),
                        border: alpha(fg, 0.28),
                        max_width: 240.0,
                    };
                    if usage_chip.show(ui).on_hover_text(&usage_view.tooltip).clicked() {
                        actions.push(ComposerAction::RefreshUsage);
                    }
                }
            });

            ui.add_space(6.0);

            // Input row: multiline native text field + Send / Stop button
            let placeholder = if props.disabled {
                props.disabled_reason.unwrap_or("Connect to send a prompt…").to_owned()
            } else {
                format!("Message {}", crate::agent_short(backend))
            };
            let mut submit_now = false;
            ui.horizontal(|ui| {
                let button_width = 76.0;
                let field_width = (ui.available_width() - button_width - 8.0).max(80.0);
                ui.allocate_ui_with_layout(vec2(field_width, 40.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(field_width);
                    if props.show_native_fields {
                        let focus = std::mem::take(&mut self.focus_draft);
                        let opts = TextFieldOptions {
                            hint: &placeholder,
                            kind: FieldKind::Text,
                            multiline: true,
                            request_focus: focus,
                            min_rows: 1,
                            max_rows: 5,
                            font_size: 15.0,
                            accent: pal.agent[1],
                            ..Default::default()
                        };
                        // Desktop Enter without Shift submits
                        let desktop_enter = !cfg!(target_os = "android")
                            && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                        let out = field_box(ui, false, pal, |ui| text_field(ui, "composer-input", &mut self.draft, &opts));
                        if out.changed && !self.draft.starts_with('/') {
                            self.show_slash = false;
                        }
                        if desktop_enter && (out.focused || out.response.has_focus()) {
                            if self.draft.ends_with('\n') {
                                self.draft.pop();
                            }
                            submit_now = true;
                        }
                    } else {
                        // Overlay open (drawer / sheet): reserve space without mounting a native EditText
                        field_box(ui, false, pal, |ui| {
                            let preview = if self.draft.is_empty() { placeholder.as_str() } else { self.draft.as_str() };
                            let col = if self.draft.is_empty() { style::TEXT_MUTED } else { style::TEXT };
                            ui.add(egui::Label::new(RichText::new(preview).size(15.0).color(col)).truncate());
                        });
                    }
                });

                if props.is_streaming {
                    if button(ui, ButtonKind::Danger, Some(Icon::Stop), "Stop", pal, true).on_hover_text("Cancel current turn").clicked() {
                        actions.push(ComposerAction::Stop);
                    }
                } else {
                    let can_send = !props.disabled && !self.draft.trim().is_empty();
                    if button(ui, ButtonKind::Primary, Some(Icon::Send), "Send", pal, can_send)
                        .on_hover_text(if props.disabled { props.disabled_reason.unwrap_or("Not connected") } else { "Send prompt" })
                        .clicked()
                    {
                        submit_now = true;
                    }
                }
            });

            if submit_now && !props.disabled {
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
        });

        actions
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
        assert_eq!(view.level, UsageLevel::Warn);
        assert!(view.notice.as_ref().unwrap().title.contains("92%"));
    }
}
