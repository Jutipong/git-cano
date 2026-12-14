//! File logger — the mirror of `src/main/logger.ts`: same file, line format, 5 MB rotation to a single `.old` file and 7-day reset.
//! It is a plain `log::Log` rather than `tauri-plugin-log` because that plugin names rotated files differently and cannot reset by age.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use log::{Level, LevelFilter, Log, Metadata, Record};
use serde_json::Value;

const MAX_STRING: usize = 200;
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const RETENTION_CHECK: Duration = Duration::from_secs(60 * 60);
/// `2026-01-02T03:04:05.678Z` — the retention check reads this many characters off the first line.
const TIMESTAMP_LEN: usize = 24;

struct FileLogger {
    file: PathBuf,
    filter: LevelFilter,
    /// `None` until the first write, so the retention check runs on the first line after launch, then at most hourly.
    /// The lock also keeps lines from two threads from interleaving.
    last_retention_check: Mutex<Option<Instant>>,
}

/// Installs the logger. Called from the host's setup with the resolved data dir and the app version; earlier records are dropped.
pub fn init(data_dir: &Path, version: &str) {
    let env_level = std::env::var("GIT_CANO_LOG_LEVEL").ok();
    let filter = level_filter(env_level.as_deref());
    let file = data_dir.join("logs").join("git-cano.log");
    let logger = FileLogger {
        file,
        filter,
        last_retention_check: Mutex::new(None),
    };
    if log::set_logger(Box::leak(Box::new(logger))).is_ok() {
        log::set_max_level(filter);
    }
    log::info!(
        target: "app",
        "ready (version {}, log level {})",
        version,
        env_level.as_deref().unwrap_or("auto")
    );
}

/// Only the four levels Electron accepts, lowercase; anything else falls back to debug in dev builds and info otherwise.
fn level_filter(value: Option<&str>) -> LevelFilter {
    match value {
        Some("debug") => LevelFilter::Debug,
        Some("info") => LevelFilter::Info,
        Some("warn") => LevelFilter::Warn,
        Some("error") => LevelFilter::Error,
        _ if cfg!(debug_assertions) => LevelFilter::Debug,
        _ => LevelFilter::Info,
    }
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // Our scopes are bare names ("git", "ipc"); dependencies log under module paths (`tauri::app`, `tao::…`) and would flood the
        // file at debug level, which Electron's logger never sees.
        metadata.level() <= self.filter && !metadata.target().contains("::")
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} [{}] {}",
            format_timestamp(now_ms()),
            record.level(),
            record.target(),
            record.args()
        );
        // Logging must never take the app down, so filesystem errors are swallowed.
        let _ = self.append(&line);
        // Not println!/eprintln!: they panic when the stream is gone (closed pipe), and panic = "abort" would kill the app.
        let _ = if record.level() <= Level::Warn {
            writeln!(std::io::stderr(), "{line}")
        } else {
            writeln!(std::io::stdout(), "{line}")
        };
    }

    fn flush(&self) {}
}

impl FileLogger {
    fn append(&self, line: &str) -> std::io::Result<()> {
        let mut last_check = self
            .last_retention_check
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        if last_check.is_none_or(|at| at.elapsed() >= RETENTION_CHECK) {
            *last_check = Some(Instant::now());
            reset_if_expired(&self.file, now_ms());
        }
        rotate_if_needed(&self.file, MAX_FILE_BYTES);
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)?;
        writeln!(file, "{line}")
    }
}

/// Once the first line is older than the retention window the file is truncated and the `.old` file removed. The first line's
/// timestamp is the file's start time; mtime would not do because every write refreshes it.
fn reset_if_expired(file: &Path, now_ms: i64) {
    let Ok(mut handle) = fs::File::open(file) else {
        return;
    };
    let mut head = [0u8; 64];
    let read = handle.read(&mut head).unwrap_or(0);
    let first_line = String::from_utf8_lossy(&head[..read]);
    let first_line = first_line.split('\n').next().unwrap_or("");
    let Some(started_at) = parse_timestamp(first_line.get(..TIMESTAMP_LEN).unwrap_or(first_line))
    else {
        return;
    };
    if now_ms - started_at > RETENTION_MS {
        let _ = fs::File::create(file);
        let _ = fs::remove_file(old_file(file));
    }
}

fn rotate_if_needed(file: &Path, max_bytes: u64) {
    if fs::metadata(file).is_ok_and(|meta| meta.len() > max_bytes) {
        let _ = fs::rename(file, old_file(file));
    }
}

fn old_file(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// `Date.prototype.toISOString()`: UTC with millisecond precision.
fn format_timestamp(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let in_day = ms.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1000 % 60,
        in_day % 1000
    )
}

/// Inverse of `format_timestamp`; `None` for anything that is not that exact layout (Electron's `Date.parse` gives NaN there).
fn parse_timestamp(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != TIMESTAMP_LEN || !text.is_ascii() {
        return None;
    }
    for (index, separator) in [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'.'),
        (23, b'Z'),
    ] {
        if bytes[index] != separator {
            return None;
        }
    }
    let field = |range: std::ops::Range<usize>| text[range].parse::<i64>().ok();
    let (year, month, day) = (field(0..4)?, field(5..7)?, field(8..10)?);
    let (hour, minute, second, millis) = (
        field(11..13)?,
        field(14..16)?,
        field(17..19)?,
        field(20..23)?,
    );
    Some(
        days_from_civil(year, month, day) * 86_400_000
            + hour * 3_600_000
            + minute * 60_000
            + second * 1000
            + millis,
    )
}

// Howard Hinnant's civil-calendar algorithms (proleptic Gregorian, days since 1970-01-01).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `summarize()` from the Electron logger, for `app:log` payloads: renderer messages are untrusted and may be huge.
pub fn summarize(value: Option<&Value>) -> String {
    match value {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Array(items)) => format!("Array({})", items.len()),
        Some(Value::String(text)) => {
            // JS string length counts UTF-16 units, so both the cut and the reported length do too.
            let units = text.encode_utf16().count();
            if units <= MAX_STRING {
                return text.clone();
            }
            let mut kept = String::new();
            let mut kept_units = 0;
            for ch in text.chars() {
                kept_units += ch.len_utf16();
                if kept_units > MAX_STRING {
                    break;
                }
                kept.push(ch);
            }
            format!("{kept}…({units} chars)")
        }
        Some(Value::Object(map)) if map.len() > 10 => format!("object{{{} keys}}", map.len()),
        Some(Value::Object(map)) => format!(
            "object{{{}}}",
            map.keys().cloned().collect::<Vec<_>>().join(",")
        ),
        Some(other) => other.to_string(),
    }
}

/// `value.replace(/(https?):\/\/([^@/\s]+)@/g, '$1://***@')` without a regex engine: hides the user info of every
/// `http(s)://<user[:token]>@` so credentials embedded in a remote URL never reach the log.
pub fn mask_url(value: &str) -> String {
    let mut masked = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(ch) = rest.chars().next() {
        if let Some((scheme, consumed)) = url_credentials_at(rest) {
            masked.push_str(scheme);
            masked.push_str("://***@");
            rest = &rest[consumed..];
        } else {
            masked.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    masked
}

/// Matches `https?://[^@/\s]+@` at the start of `text`; returns the scheme and the matched byte length.
fn url_credentials_at(text: &str) -> Option<(&str, usize)> {
    let after_http = text.strip_prefix("http")?;
    let after_scheme = after_http.strip_prefix('s').unwrap_or(after_http);
    let user_info = after_scheme.strip_prefix("://")?;
    let user_info_len =
        user_info.find(|c: char| c == '@' || c == '/' || c.is_whitespace() || c == '\u{feff}')?;
    if user_info_len == 0 || !user_info[user_info_len..].starts_with('@') {
        return None;
    }
    let scheme_len = text.len() - after_scheme.len();
    Some((
        &text[..scheme_len],
        scheme_len + "://".len() + user_info_len + 1,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_url_hides_user_info_for_http_and_https() {
        assert_eq!(
            mask_url("https://user:token@github.com/o/r.git"),
            "https://***@github.com/o/r.git"
        );
        assert_eq!(mask_url("http://user@host"), "http://***@host");
        assert_eq!(
            mask_url("git clone https://x-access-token:abc@github.com/o/r.git dest"),
            "git clone https://***@github.com/o/r.git dest"
        );
    }

    #[test]
    fn mask_url_masks_every_occurrence() {
        assert_eq!(
            mask_url("https://a@h1 and http://b:c@h2/p"),
            "https://***@h1 and http://***@h2/p"
        );
    }

    #[test]
    fn mask_url_keeps_text_without_user_info() {
        for text in [
            "https://github.com/o/r.git",
            "https://github.com/o/r@v1",
            "https://@host",
            "https://host name@x",
            "ssh://git@github.com/o/r.git",
            "HTTPS://user@host",
            "git@github.com:o/r.git",
            "https://",
            "",
        ] {
            assert_eq!(mask_url(text), text);
        }
    }

    #[test]
    fn mask_url_handles_multibyte_text() {
        assert_eq!(
            mask_url("ไฟล์ https://ผู้ใช้:รหัส@host/ไทย"),
            "ไฟล์ https://***@host/ไทย"
        );
    }

    #[test]
    fn timestamp_matches_to_iso_string_and_round_trips() {
        assert_eq!(format_timestamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format_timestamp(1_782_000_123_456),
            "2026-06-21T00:02:03.456Z"
        );
        assert_eq!(
            format_timestamp(951_782_400_000),
            "2000-02-29T00:00:00.000Z"
        );
        for ms in [0, 951_782_400_000, 1_782_000_123_456, 4_102_444_799_999] {
            assert_eq!(parse_timestamp(&format_timestamp(ms)), Some(ms));
        }
        assert_eq!(parse_timestamp("not a timestamp at all!"), None);
    }

    #[test]
    fn level_filter_accepts_only_the_four_lowercase_names() {
        assert_eq!(level_filter(Some("warn")), LevelFilter::Warn);
        assert_eq!(level_filter(Some("error")), LevelFilter::Error);
        assert_eq!(level_filter(Some("info")), LevelFilter::Info);
        assert_eq!(level_filter(Some("debug")), LevelFilter::Debug);
        let default = if cfg!(debug_assertions) {
            LevelFilter::Debug
        } else {
            LevelFilter::Info
        };
        assert_eq!(level_filter(Some("DEBUG")), default);
        assert_eq!(level_filter(Some("trace")), default);
        assert_eq!(level_filter(None), default);
    }

    #[test]
    fn summarize_follows_the_electron_rules() {
        assert_eq!(summarize(None), "undefined");
        assert_eq!(summarize(Some(&Value::Null)), "null");
        assert_eq!(summarize(Some(&serde_json::json!([1, 2, 3]))), "Array(3)");
        assert_eq!(summarize(Some(&serde_json::json!("short"))), "short");
        assert_eq!(
            summarize(Some(&serde_json::json!({ "a": 1, "b": 2 }))),
            "object{a,b}"
        );
        let many: serde_json::Map<String, Value> =
            (0..11).map(|i| (format!("k{i}"), Value::Null)).collect();
        assert_eq!(summarize(Some(&Value::Object(many))), "object{11 keys}");
        let long = "x".repeat(250);
        assert_eq!(
            summarize(Some(&Value::String(long))),
            format!("{}…(250 chars)", "x".repeat(200))
        );
    }

    #[test]
    fn retention_resets_an_old_file_and_rotation_moves_an_oversized_one() {
        let dir = std::env::temp_dir().join(format!("git-cano-logger-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("git-cano.log");
        let now = 1_782_000_000_000;
        let day = 24 * 60 * 60 * 1000;

        fs::write(
            &file,
            format!(
                "{} INFO  [app] first\nmore\n",
                format_timestamp(now - 6 * day)
            ),
        )
        .unwrap();
        fs::write(old_file(&file), "old").unwrap();
        reset_if_expired(&file, now);
        assert!(
            fs::metadata(&file).unwrap().len() > 0,
            "a 6-day-old file is kept"
        );
        assert!(old_file(&file).exists());

        fs::write(
            &file,
            format!(
                "{} INFO  [app] first\nmore\n",
                format_timestamp(now - 8 * day)
            ),
        )
        .unwrap();
        reset_if_expired(&file, now);
        assert_eq!(
            fs::metadata(&file).unwrap().len(),
            0,
            "an 8-day-old file is truncated"
        );
        assert!(!old_file(&file).exists());

        fs::write(&file, "0123456789").unwrap();
        rotate_if_needed(&file, 10);
        assert!(file.exists(), "at the limit nothing rotates");
        rotate_if_needed(&file, 9);
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(old_file(&file)).unwrap(), "0123456789");

        let _ = fs::remove_dir_all(&dir);
    }
}
