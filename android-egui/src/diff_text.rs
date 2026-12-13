//! Unified diffs in tool output and approval cards, coloured by line.

use crate::fonts::TextStyle;
use crate::style::Palette;
use egui::Color32;
use egui::text::LayoutJob;

/// A diff has a `--- name` line and a `@@` hunk.
fn is_diff(text: &str) -> bool {
    text.lines().any(|l| l.starts_with("--- ")) && text.lines().any(|l| l.starts_with("@@"))
}

/// `text` wrapped at `width`; added, removed and hunk lines coloured when it is a diff.
pub(crate) fn job(style: TextStyle, text: &str, base: Color32, pal: &Palette, width: f32) -> LayoutJob {
    if !is_diff(text) {
        return style.job(text, base, width);
    }
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut in_hunk = false;
    for line in text.split_inclusive('\n') {
        // Names come before the first hunk; a blank line ends the diff.
        in_hunk = line.starts_with("@@") || (in_hunk && !line.trim_end_matches('\n').is_empty());
        let colour = match line.chars().next() {
            Some('@') if in_hunk => pal.info,
            Some('+') if in_hunk => pal.success,
            Some('-') if in_hunk => pal.danger,
            _ => base,
        };
        job.append(line, 0.0, style.format(colour));
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_diffs_are_split_into_lines() {
        assert!(is_diff("--- a\n+++ a\n@@ -1 +1 @@\n-x\n+y"));
        assert!(!is_diff("- a list\n- of things"));
        assert!(!is_diff("--- \njust a rule"));
    }
}
