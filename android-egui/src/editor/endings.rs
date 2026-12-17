use std::borrow::Cow;

/// TextEdit uses LF. Preserve existing line terminators by row, and use the first
/// line's convention for additional lines in mixed files.
#[derive(Clone, Debug, Default)]
pub(super) enum LineEndings {
    #[default]
    Lf,
    Crlf,
    Mixed(Vec<bool>),
}

impl LineEndings {
    pub(super) fn detect(text: &str) -> Self {
        if !text.contains("\r\n") {
            return Self::Lf;
        }
        let rows: Vec<_> =
            text.split_inclusive('\n').filter(|s| s.ends_with('\n')).map(|s| s.ends_with("\r\n")).collect();
        if rows.iter().all(|&cr| cr) { Self::Crlf } else { Self::Mixed(rows) }
    }

    pub(super) fn encode<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match self {
            Self::Lf => Cow::Borrowed(text),
            Self::Crlf => Cow::Owned(text.replace('\n', "\r\n")),
            Self::Mixed(rows) => {
                let mut out = String::with_capacity(text.len());
                for (i, line) in text.split('\n').enumerate() {
                    if i > 0 {
                        if *rows.get(i - 1).unwrap_or(&rows[0]) {
                            out.push('\r');
                        }
                        out.push('\n');
                    }
                    out.push_str(line);
                }
                Cow::Owned(out)
            }
        }
    }
}
