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
    fn journal_title_uses_format() {
        let config = Config::default();
        assert_eq!(config.journal_title(d(2026, 1, 2)), "Jan 2nd, 2026");
    }
}
