//! Goto, find, insert, fill and truncate: one input line shared by five buttons.

use super::HexEditorState;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Command {
    #[default]
    Goto,
    Find,
    Insert,
    Fill,
    Truncate,
}

impl Command {
    pub(super) const ALL: [Self; 5] = [Self::Goto, Self::Find, Self::Insert, Self::Fill, Self::Truncate];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Goto => "Go",
            Self::Find => "Find",
            Self::Insert => "Ins",
            Self::Fill => "Fill",
            Self::Truncate => "Cut",
        }
    }

    pub(super) fn changes_bytes(self) -> bool {
        matches!(self, Self::Insert | Self::Fill | Self::Truncate)
    }
}

// The syntax is Acrux's (`ui/editor/hex.rs` and `commands.rs` there).

/// A decimal or `0x` hexadecimal number.
fn parse_number(text: &str) -> Option<usize> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => usize::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// An offset: `255`, `0xFF`, or `+16` / `-16` relative to `from`.
fn parse_offset(text: &str, from: usize) -> Option<usize> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('+') {
        parse_number(rest).map(|n| from.saturating_add(n))
    } else if let Some(rest) = text.strip_prefix('-') {
        parse_number(rest).map(|n| from.saturating_sub(n))
    } else {
        parse_number(text)
    }
}

/// `DE AD be ef`, `0xDEAD`, `de,ad`: pairs of hex digits, with spaces, commas and `0x` ignored.
fn parse_hex_bytes(text: &str) -> Option<Vec<u8>> {
    let digits: String = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(|w| w.strip_prefix("0x").or_else(|| w.strip_prefix("0X")).unwrap_or(w))
        .collect();
    if digits.is_empty() || !digits.len().is_multiple_of(2) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).ok()).collect()
}

/// Hex pairs as bytes; `"quoted"` or anything else as its own text. The flag says the input was
/// read as text.
fn parse_pattern(input: &str) -> Option<(Vec<u8>, bool)> {
    let quoted = input.strip_prefix('"').and_then(|a| a.strip_suffix('"'));
    let (bytes, text) = match quoted {
        Some(text) => (text.as_bytes().to_vec(), true),
        None => match parse_hex_bytes(input) {
            Some(bytes) => (bytes, false),
            None => (input.as_bytes().to_vec(), true),
        },
    };
    (!bytes.is_empty()).then_some((bytes, text))
}

/// First match at or after `from`, wrapping to the start of the file.
fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let last = haystack.len() - needle.len();
    let from = if from > last { 0 } else { from };
    (from..=last).chain(0..from).find(|&i| haystack[i..].starts_with(needle))
}

impl HexEditorState {
    /// Runs `command` on the command line's text and returns what happened.
    pub(super) fn run(&mut self, command: Command) -> String {
        self.last_command = command;
        let input = self.command_input.clone();
        self.apply(command, &input).unwrap_or_else(|error| error)
    }

    /// The editor's `>` bar, with Acrux's command words. None for a word it does not know.
    pub(crate) fn command(&mut self, word: &str, arg: &str) -> Option<String> {
        let command = match word {
            "goto" => Command::Goto,
            "find" => Command::Find,
            "insert" => Command::Insert,
            "fill" => Command::Fill,
            "truncate" => Command::Truncate,
            "findnext" | "findprevious" | "findprev" => {
                let input = std::mem::take(&mut self.command_input);
                let message = if self.last_command == Command::Find && !input.is_empty() {
                    self.apply(Command::Find, &input).unwrap_or_else(|error| error)
                } else {
                    "No search yet: find first".into()
                };
                self.command_input = input;
                return Some(message);
            }
            "delete" => {
                let count = if arg.is_empty() {
                    1
                } else {
                    let Some(count) = parse_number(arg) else { return Some("Delete: [count]".into()) };
                    count
                };
                let start = self.cursor.min(self.bytes.len());
                let count = count.min(self.bytes.len() - start);
                self.bytes.drain(start..start + count);
                self.commit();
                return Some(format!("Deleted {count} B"));
            }
            _ => return None,
        };
        self.command_input = arg.to_owned();
        Some(self.run(command))
    }

    fn apply(&mut self, command: Command, input: &str) -> Result<String, String> {
        let len = self.bytes.len();
        match command {
            Command::Goto => {
                let at = parse_offset(input, self.cursor).ok_or("Go: 255, 0xFF, +16 or -16")?;
                if at >= len {
                    return Err("Past the end".into());
                }
                self.select(at, self.focus_ascii);
                Ok(format!("At 0x{at:04X}"))
            }
            Command::Find => {
                let (needle, text) = parse_pattern(input).ok_or("Find: DE AD or \"text\"")?;
                let at = find(&self.bytes, &needle, self.cursor + 1).ok_or("No match")?;
                self.select(at, text);
                Ok(format!("Found at 0x{at:04X}"))
            }
            Command::Insert => {
                let (new, _) = parse_pattern(input).ok_or("Ins: DE AD or \"text\"")?;
                check_size(len.saturating_add(new.len()))?;
                let at = self.cursor.min(len);
                let count = new.len();
                self.bytes.splice(at..at, new);
                self.cursor = at;
                self.commit();
                Ok(format!("Inserted {count} B"))
            }
            Command::Fill => {
                const USAGE: &str = "Fill: byte [count]";
                let mut words = input.split_whitespace();
                let value = words.next().and_then(parse_hex_bytes).and_then(|b| b.first().copied()).ok_or(USAGE)?;
                let count = match words.next() {
                    Some(word) => parse_number(word).ok_or(USAGE)?,
                    None => 1,
                };
                // Overwrites from the cursor on, growing the file at its end.
                let start = self.cursor.min(len);
                if count == 0 || words.next().is_some() {
                    return Err(USAGE.into());
                }
                let end = start.saturating_add(count);
                check_size(end.max(len))?;
                self.bytes.resize(end.max(len), 0);
                self.bytes[start..end].fill(value);
                self.commit();
                Ok(format!("Filled {} B", end - start))
            }
            Command::Truncate => {
                let new_len = if input.trim().is_empty() {
                    self.cursor
                } else {
                    parse_offset(input, 0).ok_or("Cut: length, empty for cursor")?
                };
                check_size(new_len)?;
                self.bytes.resize(new_len, 0);
                self.commit();
                Ok(format!("{new_len} B long"))
            }
        }
    }
}

fn check_size(len: usize) -> Result<(), String> {
    if len > super::MAX_HEX_BYTES { Err("Over the size limit".into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(bytes: &[u8]) -> HexEditorState {
        let mut h = HexEditorState::default();
        h.load(bytes.to_vec());
        h
    }

    fn run(h: &mut HexEditorState, command: Command, input: &str) -> String {
        h.command_input = input.into();
        h.run(command)
    }

    #[test]
    fn parses_offsets_and_patterns() {
        assert_eq!(parse_offset(" 0x1F ", 0), Some(31));
        assert_eq!(parse_offset("+4", 8), Some(12));
        assert_eq!(parse_offset("-30", 8), Some(0));
        assert_eq!(parse_offset("0x", 0), None);
        assert_eq!(parse_pattern("DE ad"), Some((vec![0xDE, 0xAD], false)));
        assert_eq!(parse_pattern("0xDE,0xAD"), Some((vec![0xDE, 0xAD], false)));
        assert_eq!(parse_pattern("\"dead\""), Some((b"dead".to_vec(), true)));
        assert_eq!(parse_pattern("abc"), Some((b"abc".to_vec(), true)));
        assert_eq!(parse_pattern(""), None);
    }

    #[test]
    fn the_command_bar_words_run_on_the_bytes() {
        let mut h = editor(&[1, 2, 3, 2]);
        assert_eq!(h.command("delete", "2").unwrap(), "Deleted 2 B");
        assert_eq!(h.bytes, [3, 2]);
        assert_eq!(h.command("findnext", "").unwrap(), "No search yet: find first");
        h.command("find", "02").unwrap();
        assert_eq!(h.cursor, 1);
        assert_eq!(h.command("delete", "9").unwrap(), "Deleted 1 B");
        assert_eq!(h.command("set", "tabsize 2"), None);
    }

    #[test]
    fn invalid_counts_leave_bytes_intact_and_large_deletes_stop_at_eof() {
        let mut h = editor(&[1, 2, 3]);
        h.cursor = 1;
        for count in ["0".to_owned(), usize::MAX.to_string(), "99999999999999999999999999".into()] {
            h.command("fill", &format!("ff {count}"));
        }
        h.command("delete", "not-a-number");
        assert_eq!(h.bytes, [1, 2, 3]);
        h.command("delete", &usize::MAX.to_string());
        assert_eq!(h.bytes, [1]);
    }

    #[test]
    fn goto_stays_inside_the_file() {
        let mut h = editor(&[0; 64]);
        run(&mut h, Command::Goto, "0x10");
        assert_eq!(h.cursor, 16);
        run(&mut h, Command::Goto, "+4");
        assert_eq!(h.cursor, 20);
        assert_eq!(run(&mut h, Command::Goto, "999"), "Past the end");
        assert_eq!(h.cursor, 20);
        assert!(!h.is_dirty());
    }

    #[test]
    fn find_wraps_around() {
        let mut h = editor(b"abcabc");
        run(&mut h, Command::Find, "abc");
        assert_eq!(h.cursor, 3);
        run(&mut h, Command::Find, "abc");
        assert_eq!(h.cursor, 0);
        assert_eq!(run(&mut h, Command::Find, "zz"), "No match");
    }

    #[test]
    fn insert_fill_and_truncate_can_be_undone() {
        let mut h = editor(b"abcd");
        run(&mut h, Command::Goto, "2");
        run(&mut h, Command::Insert, "\"XY\"");
        assert_eq!(h.bytes, b"abXYcd");
        run(&mut h, Command::Fill, "2E 5");
        assert_eq!(h.bytes, b"ab.....");
        run(&mut h, Command::Truncate, "");
        assert_eq!(h.bytes, b"ab");
        assert_eq!(h.cursor, 1);
        h.undo();
        h.undo();
        h.undo();
        assert_eq!(h.bytes, b"abcd");
        assert!(!h.is_dirty());
    }

    #[test]
    fn works_on_an_empty_file() {
        let mut h = editor(b"");
        assert_eq!(run(&mut h, Command::Goto, "0"), "Past the end");
        assert_eq!(run(&mut h, Command::Find, "00"), "No match");
        run(&mut h, Command::Insert, "41");
        assert_eq!(h.bytes, b"A");
        run(&mut h, Command::Truncate, "3");
        assert_eq!(h.bytes, b"A\0\0");
    }
}
