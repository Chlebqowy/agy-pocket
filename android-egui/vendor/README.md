# Vendored crates

Patched copies of upstream crates, wired in with `[patch.crates-io]` in `../Cargo.toml`.
Keep each patch tiny and marked `ORBIT PATCH`; drop the copy once upstream fixes it.

| Crate | Version | License | Patch |
|---|---|---|---|
| `egui-winit/` | 0.37.0 (crates.io, unmodified apart from the patch) | MIT OR Apache-2.0 | `src/lib.rs`, `ORBIT PATCH`: on Android, don't turn the IME off and on again for `should_interrupt_composition`. On Android that hides + re-shows the soft keyboard and restarts the input connection on every tap inside a focused text field. |

Updating eframe/egui: copy the matching `egui-winit-<ver>` from `~/.cargo/registry/src/*/`,
re-apply the patch (search `should_interrupt_composition`) and bump the table.
