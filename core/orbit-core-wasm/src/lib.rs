//! wasm-bindgen surface of `orbit-core` for the web UI. Keep this a thin translation layer:
//! logic belongs in `orbit-core`, where the Android (UniFFI) and desktop builds share it.
//! Build: `powershell -File core/build-wasm.ps1` (writes the generated glue to web/src/core-wasm).

use orbit_core::{decor, files, fx};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(getter_with_clone)]
pub struct FileTouch {
    pub path: String,
    pub name: String,
    pub action: String,
    pub added: u32,
    pub removed: u32,
}

/// Files one chat message touched. Tool calls arrive as three parallel arrays.
#[wasm_bindgen(js_name = extractFiles)]
pub fn extract_files(titles: Vec<String>, inputs: Vec<String>, outputs: Vec<String>, text: &str) -> Vec<FileTouch> {
    let calls: Vec<files::ToolCall> = titles
        .iter()
        .zip(&inputs)
        .zip(&outputs)
        .map(|((t, i), o)| files::ToolCall { title: t, input: i, output: o })
        .collect();
    files::extract(&calls, text, &[])
        .into_iter()
        .map(|f| FileTouch { path: f.path, name: f.name, action: f.action.to_string(), added: f.added, removed: f.removed })
        .collect()
}

/// The CSS custom properties [`FxEngine`] animates, in channel order.
#[wasm_bindgen(js_name = fxTokens)]
pub fn fx_tokens() -> Vec<String> {
    fx::TOKENS.iter().map(|s| s.to_string()).collect()
}

/// Palette transitions + nebula backdrop (see `orbit_core::fx`).
#[wasm_bindgen]
pub struct FxEngine {
    t: fx::Transition,
    buf: Vec<u8>,
}

#[wasm_bindgen]
impl FxEngine {
    #[wasm_bindgen(constructor)]
    pub fn new() -> FxEngine {
        FxEngine { t: fx::Transition::new(fx::TOKENS.len()), buf: Vec::new() }
    }

    /// Target palette: computed CSS values of `fxTokens()`, in order.
    #[wasm_bindgen(js_name = setTargets)]
    pub fn set_targets(&mut self, css: Vec<String>, link_hue_deg: f32, link_sat: f32, snap: bool) {
        let refs: Vec<&str> = css.iter().map(String::as_str).collect();
        self.t.set_targets(&refs, link_hue_deg, link_sat, snap);
    }

    /// Advance by `dt_ms`; returns whether anything is still moving.
    pub fn step(&mut self, dt_ms: f32) -> bool {
        self.t.step(dt_ms / 1000.0)
    }

    /// Current CSS value per token.
    pub fn values(&self) -> Vec<String> {
        (0..self.t.len()).map(|i| self.t.css(i)).collect()
    }

    /// Final CSS value per token (the target of the running transition).
    #[wasm_bindgen(js_name = targetValues)]
    pub fn target_values(&self) -> Vec<String> {
        (0..self.t.len()).map(|i| self.t.target_css(i)).collect()
    }

    /// Decoration tile from the current (animated) palette, RGBA8 unpremultiplied:
    /// `kind` 0 = edge (`w` x 1, two periods), 1 = ribbons (one 115deg strip), 2 = blobs.
    /// `a1..a3` are the strengths (0..1) for ribbons and blobs.
    #[wasm_bindgen(js_name = renderDecor)]
    pub fn render_decor(&mut self, kind: u8, w: u32, h: u32, a1: f32, a2: f32, a3: f32) -> Vec<u8> {
        let black = orbit_core::color::Rgb(0.0, 0.0, 0.0);
        let agent = fx::NEBULA_AGENT.map(|i| self.t.rgb(i).unwrap_or(black));
        match kind {
            0 => decor::render_edge(w, agent, &mut self.buf),
            1 => decor::render_ribbons(w, h, agent, [a1, a2, a3], &mut self.buf),
            _ => decor::render_blobs(w, h, agent, [a1, a2, a3], &mut self.buf),
        }
        self.buf.clone()
    }

    /// Nebula backdrop as RGBA8 (`w * h * 4` bytes) from the current palette. `glow*` are 0..1.
    #[wasm_bindgen(js_name = renderBackdrop)]
    pub fn render_backdrop(&mut self, w: u32, h: u32, glow1: f32, glow2: f32, glow3: f32) -> Vec<u8> {
        let black = orbit_core::color::Rgb(0.0, 0.0, 0.0);
        let pick = |i: usize| self.t.rgb(i).unwrap_or(black);
        let p = fx::NebulaPalette {
            agent: fx::NEBULA_AGENT.map(pick),
            bg: fx::NEBULA_BG.map(pick),
            glow: [glow1, glow2, glow3],
        };
        fx::render_nebula(w, h, &p, &mut self.buf);
        self.buf.clone()
    }
}

impl Default for FxEngine {
    fn default() -> Self {
        Self::new()
    }
}
