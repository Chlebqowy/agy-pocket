//! Changed-line counts for edit cards ("+12 -3").

/// Splits like JS `s.split(/\r?\n/)`, but an empty string has no lines.
pub fn lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
}

/// Number of lines as JS `s.split(/\r?\n/).length` (0 for an empty string).
pub fn count_lines(s: &str) -> u32 {
    if s.is_empty() {
        0
    } else {
        s.bytes().filter(|&b| b == b'\n').count() as u32 + 1
    }
}

/// Longest edit distance the exact count explores before falling back to the trimmed
/// line counts (keeps huge rewrites O(n) instead of O(n·d)).
const MAX_D: usize = 4096;

/// `(added, removed)` lines turning `old` into `new`: common prefix/suffix trimmed, then the
/// exact LCS of the middle via Myers' O(ND) algorithm.
pub fn diff_counts(old: &str, new: &str) -> (u32, u32) {
    let a = lines(old);
    let b = lines(new);
    let mut start = 0;
    while start < a.len() && start < b.len() && a[start] == b[start] {
        start += 1;
    }
    let (mut ea, mut eb) = (a.len(), b.len());
    while ea > start && eb > start && a[ea - 1] == b[eb - 1] {
        ea -= 1;
        eb -= 1;
    }
    let (ma, mb) = (&a[start..ea], &b[start..eb]);
    match myers_distance(ma, mb) {
        // d = added + removed, and added - removed = len(b) - len(a)
        Some(d) => {
            let n = ma.len() as i64;
            let m = mb.len() as i64;
            let d = d as i64;
            (((d + m - n) / 2) as u32, ((d - m + n) / 2) as u32)
        }
        None => (mb.len() as u32, ma.len() as u32),
    }
}

/// Shortest edit script length (insertions + deletions), or `None` past [`MAX_D`].
fn myers_distance(a: &[&str], b: &[&str]) -> Option<usize> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    if n == 0 || m == 0 {
        return Some((n + m) as usize);
    }
    let max = ((n + m) as usize).min(MAX_D) as isize;
    let off = max + 1;
    let mut v = vec![0isize; (2 * max + 3) as usize];
    for d in 0..=max {
        let mut k = -d;
        while k <= d {
            let i = (k + off) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                return Some(d as usize);
            }
            k += 2;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        assert_eq!(diff_counts("", ""), (0, 0));
        assert_eq!(diff_counts("", "a\nb"), (2, 0));
        assert_eq!(diff_counts("a\nb\nc", "a\nB\nc"), (1, 1));
        // the old trim-only count said +3 -3 here; one line was really inserted
        assert_eq!(diff_counts("x\na\nb\ny", "x\nn\na\nb\ny"), (1, 0));
        assert_eq!(diff_counts("1\n2\n3\n4", "1\n3\n4\n5"), (1, 1));
        assert_eq!(diff_counts("a\r\nb", "a\nb"), (0, 0));
    }

    #[test]
    fn line_counts() {
        assert_eq!(count_lines(""), 0);
        assert_eq!(count_lines("a"), 1);
        assert_eq!(count_lines("a\n"), 2);
    }
}
