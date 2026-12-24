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

/// Encodes a page title as a file stem (inverse of
/// [`page_title_from_file_stem`]): `/` → `___`, and characters that are
/// unsafe in file names, plus `%` itself, are `%XX`-encoded.
pub fn page_file_stem(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for (i, c) in title.trim().chars().enumerate() {
        match c {
            '/' => out.push_str("___"),
            '%' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '#' => {
                out.push_str(&format!("%{:02X}", c as u32))
            }
            '.' if i == 0 => out.push_str("%2E"),
            c if c.is_control() => {
                let mut buf = [0; 4];
                for b in c.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            c => out.push(c),
        }
    }
    out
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
    fn page_file_stems_round_trip() {
        for (title, stem) in [
            ("Plain Page", "Plain Page"),
            ("Books/Fiction", "Books___Fiction"),
            ("Q&A", "Q&A"),
            ("100%", "100%25"),
            ("a:b*c?\"<>|\\#d", "a%3Ab%2Ac%3F%22%3C%3E%7C%5C%23d"),
            (".hidden", "%2Ehidden"),
            ("tab\there", "tab%09here"),
            ("été", "été"),
        ] {
            assert_eq!(page_file_stem(title), stem);
            assert_eq!(page_title_from_file_stem(stem), title);
        }
        assert_eq!(page_file_stem("  padded "), "padded");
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
