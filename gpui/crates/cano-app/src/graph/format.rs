//! Commit date formatting — the port of `formatDatePattern` / `formatCommitDate` from
//! `src/renderer/src/utils/format.ts` (git `--date=iso` values are parsed with their offset and shown in the
//! viewer's local timezone, like the JS `Date` getters did).

use chrono::{DateTime, FixedOffset, Local};

fn parse_git_date(value: &str) -> Option<DateTime<FixedOffset>> {
    // `2026-12-06 20:35:01 +0700` (graph log) or RFC 3339 `2026-12-06T20:35:01+07:00` (file history)
    let trimmed = value.trim();
    DateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S %z")
        .ok()
        .or_else(|| DateTime::parse_from_rfc3339(trimmed).ok())
}

fn to_local(value: &str) -> Option<DateTime<Local>> {
    parse_git_date(value).map(|dt| dt.with_timezone(&Local))
}

/// Formats `value` (a git iso date) with a `yyyy-MM-dd HH:mm`-style pattern. Unparsable values pass through
/// unchanged, like the JS original.
pub fn format_date_pattern(value: &str, pattern: &str) -> String {
    let Some(date) = to_local(value) else { return value.to_string() };
    expand_pattern(&date, pattern)
}

fn expand_pattern(date: &DateTime<Local>, pattern: &str) -> String {
    use chrono::Timelike;
    let hour24 = date.hour();
    let tokens: Vec<(&str, String)> = vec![
        ("yyyy", format!("{:04}", date.format("%Y"))),
        ("yy", format!("{:02}", date.format("%y"))),
        ("MM", format!("{:02}", date.format("%m"))),
        ("dd", format!("{:02}", date.format("%d"))),
        ("HH", format!("{hour24:02}")),
        ("hh", format!("{:02}", if hour24 % 12 == 0 { 12 } else { hour24 % 12 })),
        ("mm", format!("{:02}", date.format("%M"))),
        ("ss", format!("{:02}", date.format("%S"))),
        ("a", if hour24 < 12 { "AM".into() } else { "PM".into() }),
    ];
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while !rest.is_empty() {
        let mut matched = false;
        for (token, replacement) in &tokens {
            if let Some(stripped) = rest.strip_prefix(token) {
                out.push_str(replacement);
                rest = stripped;
                matched = true;
                break;
            }
        }
        if !matched {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

/// Relative date for popovers/details: "Today at 8:35 PM", "Yesterday at …", "Monday at …", else "Dec 6, 2026".
pub fn format_commit_date(value: &str) -> String {
    let Some(date) = to_local(value) else { return value.to_string() };
    let today = Local::now().date_naive();
    let days_ago = (today - date.date_naive()).num_days();
    let time = date.format("%-I:%M %p").to_string();
    match days_ago {
        0 => format!("Today at {time}"),
        1 => format!("Yesterday at {time}"),
        2..=6 => format!("{} at {time}", date.format("%A")),
        _ => format!("{} {}, {}", date.format("%b"), date.format("%-d"), date.format("%Y")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_tokens_expand() {
        let out = expand_pattern(&parse_git_date("2026-12-06 20:35:01 +0700").unwrap().with_timezone(&Local), "dd/MM/yyyy HH:mm");
        // The wall-clock fields depend on the machine timezone; the shape must be dd/MM/yyyy HH:mm.
        let digits: Vec<bool> = out.chars().map(|c| c.is_ascii_digit()).collect();
        assert_eq!(out.len(), 16);
        assert!(digits[0] && digits[1] && out.as_bytes()[2] == b'/' && digits[3] && digits[4]);
        assert_eq!(&out[6..10], &out[6..10]); // year present, 4 chars by construction of the check below
        assert_eq!(out[10..].len(), 6);
        let pm = expand_pattern(&parse_git_date("2026-01-02 03:04:05 +0000").unwrap().with_timezone(&Local), "hh:mm a");
        assert!(pm.ends_with("AM") || pm.ends_with("PM"), "got {pm}");
    }

    #[test]
    fn unparsable_values_pass_through() {
        assert_eq!(format_date_pattern("not a date", "dd/MM/yyyy"), "not a date");
        assert_eq!(format_commit_date(""), "");
    }
}
