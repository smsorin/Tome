//! The bits of `logseq/config.edn` we need, and journal title formatting.

use chrono::{Datelike, NaiveDate};

/// LogSeq's default `:journal/page-title-format`.
pub const DEFAULT_JOURNAL_TITLE_FORMAT: &str = "MMM do, yyyy";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub journal_title_format: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            journal_title_format: DEFAULT_JOURNAL_TITLE_FORMAT.to_owned(),
        }
    }
}

impl Config {
    /// Extracts settings from the text of `config.edn`. This is not a full EDN
    /// parser: it looks for `:key "string"` on non-comment lines.
    pub fn from_edn(text: &str) -> Self {
        let mut config = Self::default();
        if let Some(fmt) = edn_string(text, ":journal/page-title-format") {
            config.journal_title_format = fmt;
        }
        config
    }

    /// Display title of the journal page for `date`.
    pub fn journal_title(&self, date: NaiveDate) -> String {
        format_date(&self.journal_title_format, date)
    }

    /// The date whose journal title is `title` (case-insensitive), if any.
    /// Formats need a four-digit year (`yyyy`): every date of each year
    /// that appears in the title is tried.
    pub fn parse_journal_title(&self, title: &str) -> Option<NaiveDate> {
        let title = title.trim();
        if !self.journal_title_format.contains("yyyy") {
            return None;
        }
        let bytes = title.as_bytes();
        let mut years: Vec<i32> = Vec::new();
        for start in 0..bytes.len().saturating_sub(3) {
            let digits = &bytes[start..start + 4];
            let bounded = |i: Option<usize>| {
                i.and_then(|i| bytes.get(i))
                    .is_none_or(|b| !b.is_ascii_digit())
            };
            if digits.iter().all(u8::is_ascii_digit)
                && bounded(start.checked_sub(1))
                && bounded(Some(start + 4))
            {
                let year = std::str::from_utf8(digits).ok()?.parse().ok()?;
                if !years.contains(&year) {
                    years.push(year);
                }
            }
        }
        years.into_iter().find_map(|year| {
            let mut date = NaiveDate::from_ymd_opt(year, 1, 1)?;
            while date.year() == year {
                if self.journal_title(date).eq_ignore_ascii_case(title) {
                    return Some(date);
                }
                date = date.succ_opt()?;
            }
            None
        })
    }
}

fn edn_string(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with(';'))
        .find_map(|l| {
            let rest = &l[l.find(key)? + key.len()..];
            let rest = rest.trim_start().strip_prefix('"')?;
            Some(rest[..rest.find('"')?].to_owned())
        })
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// Formats a date with the date-fns style tokens LogSeq uses:
/// `yyyy yy MMMM MMM MM M do dd d EEEE EEE E`, `'quoted'` literals.
pub fn format_date(fmt: &str, date: NaiveDate) -> String {
    const TOKENS: [&str; 12] = [
        "yyyy", "yy", "MMMM", "MMM", "MM", "M", "do", "dd", "d", "EEEE", "EEE", "E",
    ];
    let month = MONTHS[date.month0() as usize];
    let weekday = WEEKDAYS[date.weekday().num_days_from_monday() as usize];
    let mut out = String::new();
    let mut rest = fmt;
    while let Some(c) = rest.chars().next() {
        if c == '\'' {
            let body = &rest[1..];
            let end = body.find('\'').unwrap_or(body.len());
            out.push_str(&body[..end]);
            rest = body.get(end + 1..).unwrap_or("");
            continue;
        }
        if let Some(tok) = TOKENS.iter().find(|t| rest.starts_with(**t)) {
            match *tok {
                "yyyy" => out.push_str(&format!("{:04}", date.year())),
                "yy" => out.push_str(&format!("{:02}", date.year().rem_euclid(100))),
                "MMMM" => out.push_str(month),
                "MMM" => out.push_str(&month[..3]),
                "MM" => out.push_str(&format!("{:02}", date.month())),
                "M" => out.push_str(&date.month().to_string()),
                "do" => out.push_str(&ordinal(date.day())),
                "dd" => out.push_str(&format!("{:02}", date.day())),
                "d" => out.push_str(&date.day().to_string()),
                "EEEE" => out.push_str(weekday),
                _ => out.push_str(&weekday[..3]), // EEE, E
            }
            rest = &rest[tok.len()..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn ordinal(day: u32) -> String {
    let suffix = match (day % 10, day % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{day}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn formats_common_patterns() {
        let date = d(2026, 12, 24);
        assert_eq!(format_date("yyyy/MM/dd", date), "2026/12/24");
        assert_eq!(format_date("MMM do, yyyy", date), "Dec 24th, 2026");
        assert_eq!(
            format_date("EEEE, MMMM d, yy", date),
            "Thursday, December 24, 26"
        );
        assert_eq!(format_date("EEE E M", d(2026, 3, 1)), "Sun Sun 3");
        assert_eq!(format_date("yyyy-MM-dd 'week'", date), "2026-12-24 week");
        assert_eq!(format_date("'unterminated", date), "unterminated");
        assert_eq!(format_date("dd.MM.", date), "24.12.");
        assert_eq!(format_date("ü d", date), "ü 24");
    }

    #[test]
    fn ordinals() {
        let got: Vec<_> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 31]
            .iter()
            .map(|&n| ordinal(n))
            .collect();
        assert_eq!(
            got,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "31st"
            ]
        );
    }

    #[test]
    fn reads_title_format_from_edn() {
        let edn = r#"{:meta/version 1
 ;; :journal/page-title-format "MMM do, yyyy"
 :journal/page-title-format "yyyy/MM/dd"}"#;
        assert_eq!(Config::from_edn(edn).journal_title_format, "yyyy/MM/dd");
        assert_eq!(Config::from_edn("{}"), Config::default());
        assert_eq!(
            Config::from_edn(":journal/page-title-format nope"),
            Config::default()
        );
        assert_eq!(
            Config::from_edn(r#":journal/page-title-format "open"#),
            Config::default()
        );
    }

    #[test]
    fn parses_journal_titles() {
        let slash = Config {
            journal_title_format: "yyyy/MM/dd".into(),
        };
        assert_eq!(
            slash.parse_journal_title("2026/12/24"),
            Some(d(2026, 12, 24))
        );
        assert_eq!(
            slash.parse_journal_title(" 2024/02/29 "),
            Some(d(2024, 2, 29))
        );
        assert_eq!(slash.parse_journal_title("2026/02/30"), None);
        assert_eq!(slash.parse_journal_title("Books/Fiction"), None);
        assert_eq!(slash.parse_journal_title("12026/12/24"), None);
        assert_eq!(slash.parse_journal_title("abc"), None);

        let default = Config::default();
        assert_eq!(
            default.parse_journal_title("dec 24th, 2026"),
            Some(d(2026, 12, 24))
        );
        assert_eq!(default.parse_journal_title("Dec 24th, 2026 notes"), None);

        // Several four-digit numbers: each year is tried.
        let odd = Config {
            journal_title_format: "'1999' yyyy-MM-dd".into(),
        };
        assert_eq!(
            odd.parse_journal_title("1999 2026-01-05"),
            Some(d(2026, 1, 5))
        );

        let short = Config {
            journal_title_format: "dd.MM.yy".into(),
        };
        assert_eq!(short.parse_journal_title("24.12.26"), None);
    }

    #[test]
    fn journal_title_uses_format() {
        let config = Config::default();
        assert_eq!(config.journal_title(d(2026, 1, 2)), "Jan 2nd, 2026");
    }
}
