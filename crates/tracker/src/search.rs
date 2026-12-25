//! Text search (B5, D-044): runs `grep` over the notes and stops it once
//! enough pages are found. No index, no ranking: pages come in grep's order.

use std::process::Stdio;

use anyhow::{Context, bail};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use ts_rs::TS;

/// Pages shown at most.
const MAX_PAGES: usize = 10;
/// Matching lines shown at most, per page.
const MAX_LINES: &str = "3";

#[derive(Debug, Default, Serialize, TS)]
#[ts(export)]
pub struct SearchResults {
    pub pages: Vec<SearchHit>,
    /// There are more pages than these.
    pub more: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SearchHit {
    pub title: String,
    /// The page's first matching lines.
    pub lines: Vec<MatchingLine>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MatchingLine {
    /// 1-based line number in the file.
    pub line: u32,
    /// The raw line, without its line ending.
    pub text: String,
}

/// Pages with a line containing `query` as it is (not a pattern), ignoring
/// case. Dropping the future stops grep, e.g. when the client went away.
pub async fn search(graph: &graph::Graph, query: &str) -> anyhow::Result<SearchResults> {
    // grep takes each line as a pattern of its own, and arguments can't hold NUL.
    let query = query.replace(char::is_control, " ");
    let query = query.trim();
    let dirs: Vec<_> = ["pages", "journals", graph::DONE_DIR]
        .into_iter()
        .filter(|dir| graph.root().join(dir).is_dir())
        .collect();
    let mut results = SearchResults::default();
    if query.is_empty() || dirs.is_empty() {
        return Ok(results);
    }

    let mut grep = Command::new("grep")
        .args(["--recursive", "--fixed-strings", "--ignore-case", "--text"])
        .args(["--with-filename", "--null", "--line-number"])
        .args(["--line-buffered", "--color=never", "--include=*.md"])
        .args(["--max-count", MAX_LINES, "-e", query, "--"])
        .args(dirs)
        .current_dir(graph.root())
        // UTF-8 whatever the server's locale (Docker has none), so that
        // ignoring case works beyond ASCII.
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("running grep")?;
    let mut out = BufReader::new(grep.stdout.take().expect("stdout is piped"));
    let mut current = Vec::new();
    let mut skip = false;
    let mut line = Vec::new();
    while out.read_until(b'\n', &mut line).await? > 0 {
        if let Some((path, number, text)) = parse(&line) {
            if path != current {
                current = path.to_vec();
                // `None`: not a page, such as a file in a subdirectory.
                let title = graph.title_of(&String::from_utf8_lossy(path));
                if title.is_some() && results.pages.len() == MAX_PAGES {
                    results.more = true;
                    return Ok(results);
                }
                skip = title.is_none();
                results.pages.extend(title.map(|title| SearchHit {
                    title,
                    lines: Vec::new(),
                }));
            }
            if let (false, Some(hit)) = (skip, results.pages.last_mut()) {
                let text = String::from_utf8_lossy(text).into_owned();
                hit.lines.push(MatchingLine { line: number, text });
            }
        }
        line.clear();
    }

    // 0: found, 1: nothing found. An unreadable file (2) doesn't take away
    // what was found elsewhere.
    let status = grep.wait().await?;
    if status.code() > Some(1) && results.pages.is_empty() {
        bail!("grep couldn't read the notes ({status})");
    }
    Ok(results)
}

/// Splits a line of output: `PATH NUL NUMBER:TEXT`.
fn parse(line: &[u8]) -> Option<(&[u8], u32, &[u8])> {
    let nul = line.iter().position(|b| *b == 0)?;
    let (path, rest) = (&line[..nul], &line[nul + 1..]);
    let colon = rest.iter().position(|b| *b == b':')?;
    let number = std::str::from_utf8(&rest[..colon]).ok()?.parse().ok()?;
    Some((path, number, rest[colon + 1..].trim_ascii_end()))
}
