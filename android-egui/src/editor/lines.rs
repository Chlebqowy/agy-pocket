//! Pure line operations on the editor's text, and the diff gutter's marks.

/// Gutter marks, as the bytes the native field takes.
pub mod mark {
    pub const NONE: u8 = 0;
    pub const ADDED: u8 = 1;
    pub const MODIFIED: u8 = 2;
    pub const DELETED_BELOW: u8 = 3;
}

/// Past this many cells (changed old lines × changed new lines) the middle is not aligned.
const MAX_DIFF_CELLS: usize = 1 << 22;

/// One mark per line of `current` against `baseline`.
pub fn diff_marks(baseline: &str, current: &str) -> Vec<u8> {
    let old: Vec<&str> = baseline.split('\n').collect();
    let new: Vec<&str> = current.split('\n').collect();
    let mut marks = vec![mark::NONE; new.len()];
    if old == new {
        return marks;
    }
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..].iter().rev().zip(new[prefix..].iter().rev()).take_while(|(a, b)| a == b).count();
    let a = &old[prefix..old.len() - suffix];
    let b = &new[prefix..new.len() - suffix];

    // Longest common subsequence of the changed middle: `lcs[i][j]` for `a[i..]` and `b[j..]`.
    let width = b.len() + 1;
    let cells = (a.len() + 1).saturating_mul(width);
    let lcs = (cells <= MAX_DIFF_CELLS).then(|| {
        let mut lcs = vec![0u32; cells];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                lcs[i * width + j] = if a[i] == b[j] {
                    lcs[(i + 1) * width + j + 1] + 1
                } else {
                    lcs[(i + 1) * width + j].max(lcs[i * width + j + 1])
                };
            }
        }
        lcs
    });

    // Walk the two sides; each run of removals and additions between kept lines is one hunk.
    let (mut i, mut j) = (0, 0);
    let (mut removed, mut added) = (0, 0);
    while i < a.len() || j < b.len() {
        match &lcs {
            Some(lcs) if i < a.len() && j < b.len() && a[i] == b[j] && lcs[i * width + j] > 0 => {
                close_hunk(&mut marks, prefix + j, removed, added);
                (removed, added) = (0, 0);
                i += 1;
                j += 1;
            }
            Some(lcs) if j == b.len() || (i < a.len() && lcs[(i + 1) * width + j] >= lcs[i * width + j + 1]) => {
                removed += 1;
                i += 1;
            }
            Some(_) => {
                added += 1;
                j += 1;
            }
            None => {
                (removed, added) = (a.len(), b.len());
                (i, j) = (a.len(), b.len());
            }
        }
    }
    close_hunk(&mut marks, prefix + j, removed, added);
    marks
}

/// Marks a hunk ending before line `end`: replaced lines are modified, extra ones added, and a
/// pure removal leaves a tick under the line above it.
fn close_hunk(marks: &mut [u8], end: usize, removed: usize, added: usize) {
    if added == 0 {
        if removed > 0 {
            marks[end.saturating_sub(1)] = mark::DELETED_BELOW;
        }
        return;
    }
    for (n, slot) in marks[end - added..end].iter_mut().enumerate() {
        *slot = if n < removed { mark::MODIFIED } else { mark::ADDED };
    }
}

/// `L12` or `L12–18`, for the Link key.
pub fn line_label((first, last): (usize, usize)) -> String {
    if first == last { format!("L{first}") } else { format!("L{first}–{last}") }
}

/// `12`, `12-18` or `12:18` as a first and last line within `total`.
pub fn parse_lines(text: &str, total: usize) -> Option<(usize, usize)> {
    let (first, last) = text.split_once(['-', ':']).unwrap_or((text, text));
    let (first, last): (usize, usize) = (first.trim().parse().ok()?, last.trim().parse().ok()?);
    (1 <= first && first <= last && first <= total).then_some((first, last.min(total)))
}

/// The line-comment prefix (and suffix) of a filetype as `detect_filetype` names it.
fn comment_of(filetype: &str) -> (&'static str, &'static str) {
    match filetype.to_ascii_lowercase().as_str() {
        "python" | "ruby" | "perl" | "toml" | "yaml" | "makefile" | "dockerfile" | "r" | "powershell" => ("#", ""),
        name if name.contains("shell") || name.contains("bash") || name.contains("fish") => ("#", ""),
        "lua" | "sql" | "haskell" => ("--", ""),
        "lisp" | "clojure" => (";", ""),
        "html" | "xml" | "markdown" => ("<!--", "-->"),
        "css" => ("/*", "*/"),
        "plain text" => ("#", ""),
        _ => ("//", ""),
    }
}

/// `line` commented out, or back in.
pub fn toggle_comment(line: &str, filetype: &str) -> String {
    let (open, close) = comment_of(filetype);
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    if body.is_empty() {
        return line.to_owned();
    }
    if let Some(rest) = body.strip_prefix(open) {
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        let rest = rest.strip_suffix(close).map_or(rest, |r| if close.is_empty() { r } else { r.trim_end() });
        format!("{indent}{rest}")
    } else if close.is_empty() {
        format!("{indent}{open} {body}")
    } else {
        format!("{indent}{open} {body} {close}")
    }
}

/// `line` with one indent level less; a tab, or up to `width` spaces.
pub fn outdent(line: &str, width: usize) -> &str {
    line.strip_prefix('\t').unwrap_or_else(|| {
        let spaces = line.bytes().take(width).take_while(|&b| b == b' ').count();
        &line[spaces..]
    })
}

/// Every `from` replaced by `to`, and how many there were.
pub fn replace_all(text: &str, from: &str, to: &str) -> (String, usize) {
    if from.is_empty() {
        return (text.to_owned(), 0);
    }
    (text.replace(from, to), text.matches(from).count())
}

#[cfg(test)]
mod tests {
    use super::mark::*;
    use super::*;

    #[test]
    fn marks_added_modified_and_deleted_lines() {
        assert_eq!(diff_marks("a\nb\nc", "a\nb2\nc\nd"), [NONE, MODIFIED, NONE, ADDED]);
        assert_eq!(diff_marks("a\nb\nc", "a\nc"), [DELETED_BELOW, NONE]);
        assert_eq!(diff_marks("a\nb", "a"), [DELETED_BELOW]);
        assert_eq!(diff_marks("a", "a"), [NONE]);
        assert_eq!(diff_marks("a\na", "a\na\na"), [NONE, NONE, ADDED]);
        // Separate edits leave what is between them unmarked.
        assert_eq!(diff_marks("a\nb\nc\nd", "x\na\nb\nc\nd2"), [ADDED, NONE, NONE, NONE, MODIFIED]);
    }

    #[test]
    fn comments_follow_the_filetype_and_toggle_back() {
        for (filetype, plain, commented) in [
            ("Rust", "    let a;", "    // let a;"),
            ("Python", "x = 1", "# x = 1"),
            ("HTML", "<p>", "<!-- <p> -->"),
        ] {
            assert_eq!(toggle_comment(plain, filetype), commented);
            assert_eq!(toggle_comment(commented, filetype), plain);
        }
        assert_eq!(toggle_comment("", "Rust"), "");
    }

    #[test]
    fn line_ranges_parse_and_read_back() {
        assert_eq!(parse_lines("12", 40), Some((12, 12)));
        assert_eq!(parse_lines("12-18", 40), Some((12, 18)));
        assert_eq!(parse_lines("12 : 99", 40), Some((12, 40)));
        for bad in ["", "0", "x", "9-3", "41"] {
            assert_eq!(parse_lines(bad, 40), None, "{bad}");
        }
        assert_eq!(line_label((3, 3)), "L3");
        assert_eq!(line_label((3, 9)), "L3–9");
    }

    #[test]
    fn outdent_and_replace() {
        assert_eq!(outdent("\t\tx", 4), "\tx");
        assert_eq!(outdent("  x", 4), "x");
        assert_eq!(outdent("      x", 4), "  x");
        assert_eq!(replace_all("aXaXa", "X", "-"), ("a-a-a".into(), 2));
        assert_eq!(replace_all("a", "", "b"), ("a".into(), 0));
    }
}
