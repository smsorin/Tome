//! File name ↔ page title mapping (`:file/name-format :triple-lowbar`).

/// Decodes a page file stem into its title: `a___b` → `a/b`, `%XX` → byte.
pub fn page_title_from_file_stem(stem: &str) -> String {
    percent_decode(&stem.replace("___", "/"))
}

/// Parses the default journal file name format `yyyy_MM_dd` into `yyyy-MM-dd`.
/// The configurable format (`:journal/file-name-format`) is not supported yet.
pub fn journal_date_from_file_stem(stem: &str) -> Option<String> {
    let b = stem.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if b.len() == 10
        && b[4] == b'_'
        && b[7] == b'_'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
    {
        Some(format!("{}-{}-{}", &stem[0..4], &stem[5..7], &stem[8..10]))
    } else {
        None
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                bytes.get(i + 1).and_then(|c| (*c as char).to_digit(16)),
                bytes.get(i + 2).and_then(|c| (*c as char).to_digit(16)),
            )
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_titles() {
        assert_eq!(page_title_from_file_stem("Plain Page"), "Plain Page");
        assert_eq!(
            page_title_from_file_stem("Books___Fiction"),
            "Books/Fiction"
        );
        assert_eq!(page_title_from_file_stem("Q%26A"), "Q&A");
        assert_eq!(page_title_from_file_stem("100%"), "100%");
        assert_eq!(page_title_from_file_stem("50%zz"), "50%zz");
        // Decodes to invalid UTF-8: keep the name as-is.
        assert_eq!(page_title_from_file_stem("bad%FF"), "bad%FF");
        assert_eq!(page_title_from_file_stem("%C3%A9t%C3%A9"), "été");
    }

    #[test]
    fn journal_dates() {
        assert_eq!(
            journal_date_from_file_stem("2026_12_24").as_deref(),
            Some("2026-12-24")
        );
        assert_eq!(journal_date_from_file_stem("2026-12-24"), None);
        assert_eq!(journal_date_from_file_stem("notes"), None);
    }
}
