//! The app's crash log: `crash.log` in [`crate::platform::data_dir`]. Rust panics are written
//! here; Java exceptions are appended by `EguiActivity.recordCrashes` (same file and layout).

use std::fs;
#[cfg(any(target_os = "android", test))]
use std::io::Write;
use std::path::Path;
#[cfg(any(target_os = "android", test))]
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "crash.log";
/// Above this the log is moved to `crash.log.1`.
#[cfg(any(target_os = "android", test))]
const MAX_BYTES: u64 = 100_000;

/// Records every panic from now on, then runs the previous hook.
#[cfg(target_os = "android")]
pub fn install(dir: &Path) {
    let dir = dir.to_owned();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let trace = std::backtrace::Backtrace::force_capture();
        let report = format!("thread '{}' {info}\n{trace}", thread.name().unwrap_or("?"));
        log::error!("{report}");
        let _ = append(&dir, &report);
        previous(info);
    }));
}

#[cfg(any(target_os = "android", test))]
fn append(dir: &Path, report: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(FILE);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        fs::rename(&path, dir.join(format!("{FILE}.1")))?;
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(
        file,
        "=== app {} crash at unix time {secs} ===\n{}\n",
        env!("CARGO_PKG_VERSION"),
        report.trim_end()
    )
}

/// The newest part of the log; empty when nothing has crashed.
pub fn read(dir: &Path) -> String {
    let bytes = fs::read(dir.join(FILE)).unwrap_or_default();
    let start = bytes.len().saturating_sub(40_000);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_rotates_and_reads() {
        let dir = std::env::temp_dir().join(format!("naron-crash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(read(&dir), "");
        append(&dir, "first").unwrap();
        append(&dir, "second").unwrap();
        let text = read(&dir);
        assert!(text.contains("first") && text.contains("second"));
        append(&dir, &"x".repeat(MAX_BYTES as usize)).unwrap();
        append(&dir, "third").unwrap();
        assert!(read(&dir).contains("third") && !read(&dir).contains("second"));
        assert!(dir.join("crash.log.1").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
