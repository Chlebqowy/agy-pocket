//! Changes to the open text made by the toolbar, keys and commands; each is one undo step.

use super::EditorState;

impl EditorState {
    /// Nothing to edit, and typing then saving would overwrite the file.
    pub(super) fn locked(&self) -> bool {
        self.open_path.is_none() || self.loading_file || self.unreadable
    }

    pub(super) fn set_draft(&mut self, text: String) {
        if text != self.draft {
            self.draft = text;
            self.record_edit();
        }
    }

    /// Puts the caret on a 1-based line and column.
    pub(crate) fn goto_line(&mut self, line: usize, col: usize) {
        self.active_line = line.clamp(1, self.draft.split('\n').count());
        self.tools.reveal = Some((self.active_line, col.max(1)));
    }

    /// First and last selected line; only the active one once the app itself moved the caret.
    pub(super) fn selected_lines(&self) -> (usize, usize) {
        let total = self.draft.split('\n').count();
        let first = self.active_line.clamp(1, total);
        let last = if self.selection.0 == first { self.selection.1 } else { first };
        (first, last.clamp(first, total))
    }

    pub(super) fn toggle_find(&mut self) {
        self.find_open = !self.find_open;
        self.focus_find = self.find_open;
        self.focus_text = !self.find_open;
    }

    pub(super) fn find_first(&mut self) -> bool {
        self.search.refresh(&self.draft, &self.find_query, self.draft.split('\n').count());
        let Some((line, col)) = self.search.first() else { return false };
        self.goto_line(line, col);
        true
    }

    pub(super) fn step_match(&mut self, forward: bool) {
        self.search.refresh(&self.draft, &self.find_query, self.draft.split('\n').count());
        if let Some((line, col)) = self.search.step(forward) {
            self.goto_line(line, col);
        }
    }

    /// Edits the lines, with the index of 1-based `line` among them.
    fn with_lines<T>(&mut self, line: usize, edit: impl FnOnce(&mut Vec<String>, usize) -> T) -> T {
        let mut lines: Vec<String> = self.draft.split('\n').map(str::to_owned).collect();
        let at = line.saturating_sub(1).min(lines.len() - 1);
        let out = edit(&mut lines, at);
        self.set_draft(lines.join("\n"));
        out
    }

    pub(super) fn change_line(&mut self, line: usize, change: impl FnOnce(&str) -> String) {
        self.with_lines(line, |lines, at| lines[at] = change(&lines[at]));
    }

    pub(super) fn remove_line(&mut self, line: usize) -> Option<String> {
        if self.draft.is_empty() {
            return None;
        }
        let removed = self.with_lines(line, |lines, at| {
            let removed = lines.remove(at);
            if lines.is_empty() {
                lines.push(String::new());
            }
            removed
        });
        self.active_line = line.min(self.draft.split('\n').count());
        self.tools.reveal = Some((self.active_line, 1));
        Some(removed)
    }

    pub fn duplicate_line(&mut self, line: usize) {
        self.with_lines(line, |lines, at| lines.insert(at + 1, lines[at].clone()));
        self.goto_line(line + 1, 1);
    }

    pub(super) fn move_line(&mut self, line: usize, down: bool) {
        let to = self.with_lines(line, |lines, at| {
            let to = if down { (at + 1).min(lines.len() - 1) } else { at.saturating_sub(1) };
            lines.swap(at, to);
            to
        });
        self.goto_line(to + 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str) -> EditorState {
        let mut e = EditorState::default();
        e.demo_open("/a.rs", super::super::EditorMode::Visual, text);
        e
    }

    #[test]
    fn lines_move_and_go_in_one_undo_step() {
        let mut e = editor("a\nb\nc");
        e.move_line(1, true);
        assert_eq!((e.draft.as_str(), e.active_line), ("b\na\nc", 2));
        e.move_line(1, false);
        assert_eq!(e.draft, "b\na\nc");
        assert_eq!(e.remove_line(3).as_deref(), Some("c"));
        assert_eq!((e.draft.as_str(), e.active_line), ("b\na", 2));
        e.undo();
        assert_eq!(e.draft, "b\na\nc");
        e.duplicate_line(2);
        assert_eq!(e.draft, "b\na\na\nc");
    }
}
