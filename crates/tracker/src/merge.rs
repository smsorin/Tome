//! Three-way merges of stale edits, by line and then by block. See
//! `documents/offline-and-sync.md` ("Write path") and D-055.

use std::collections::{HashMap, HashSet};

use graph::parse::{block_lines, parse_property};

/// Labels on the conflict markers left in a file when a merge conflicts.
pub const OURS_LABEL: &str = "your edit";
pub const THEIRS_LABEL: &str = "saved version";

/// Pairs of blocks to compare at most, in the parts of a page that changed.
const MAX_PAIRS: usize = 250_000;
/// Blocks less alike than this aren't versions of the same one.
const SIMILAR: f32 = 0.5;

#[derive(Debug, PartialEq, Eq)]
pub struct Merged {
    pub content: String,
    /// Something is left for the user to look at: two versions of a block, a
    /// block that was removed on one side and is back, or conflict markers.
    pub conflict: bool,
}

/// Merges the client's text (`ours`, an edit of `base`) with the current
/// file (`theirs`). Changes on both sides that don't overlap are combined.
/// Where lines overlap, blocks are compared instead, and then the words in
/// them. Only what's left is put between git-style conflict markers.
pub fn merge(base: &str, ours: &str, theirs: &str) -> Merged {
    let by_line = merge_lines(base, ours, theirs);
    let marked = |s: &str| s.lines().any(|l| l.starts_with("<<<<<<<"));
    if !by_line.conflict || [base, ours, theirs].into_iter().any(marked) {
        return by_line;
    }
    merge_blocks(base, ours, theirs).unwrap_or(by_line)
}

fn merge_lines(base: &str, ours: &str, theirs: &str) -> Merged {
    let mut options = diffy::MergeOptions::new();
    options.set_conflict_style(diffy::ConflictStyle::Merge);
    match options.merge(base, ours, theirs) {
        Ok(content) => Merged {
            content,
            conflict: false,
        },
        Err(content) => Merged {
            content: relabel(&content),
            conflict: true,
        },
    }
}

fn relabel(content: &str) -> String {
    content
        .split_inclusive('\n')
        .map(|line| match line.trim_end_matches(['\r', '\n']) {
            "<<<<<<< ours" => line.replace("ours", OURS_LABEL),
            ">>>>>>> theirs" => line.replace("theirs", THEIRS_LABEL),
            _ => line.to_owned(),
        })
        .collect()
}

/// A block without the ones under it.
#[derive(Debug, Clone)]
struct Piece {
    /// What each line starts with; not part of `body`.
    indent: String,
    /// Width of the indentation, with tabs as 4 like in the parser.
    width: usize,
    body: String,
    /// Blank lines after it.
    blanks: String,
}

impl Piece {
    fn new(raw: &str) -> Self {
        let end = raw.trim_end().len();
        let end = raw[end..].find('\n').map_or(raw.len(), |i| end + i + 1);
        let (raw, blanks) = raw.split_at(end);
        let indent = &raw[..raw.len() - raw.trim_start_matches([' ', '\t']).len()];
        let mut piece = Self {
            indent: indent.to_owned(),
            width: indent.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum(),
            body: raw
                .split_inclusive('\n')
                .map(|l| l.strip_prefix(indent).unwrap_or(l))
                .collect(),
            blanks: blanks.to_owned(),
        };
        // Lines indented in another way stay as they are.
        if piece.text() != raw {
            piece.indent.clear();
            piece.body = raw.to_owned();
        }
        piece
    }

    fn text(&self) -> String {
        let lines = self.body.split_inclusive('\n');
        lines
            .flat_map(|l| {
                let blank = l.trim_end_matches(['\r', '\n']).is_empty();
                [if blank { "" } else { &self.indent }, l]
            })
            .collect()
    }

    fn is_empty(&self) -> bool {
        self.body.trim() == "-"
    }

    fn same(&self, other: &Self) -> bool {
        self.body == other.body && self.width == other.width
    }

    /// How alike two blocks are: 0 for unrelated ones.
    fn likeness(&self, other: &Self) -> f32 {
        if self.body == other.body {
            let place = if self.width == other.width { 0.1 } else { 0.0 };
            return if self.is_empty() { 0.3 } else { 2.0 } + place;
        }
        if self.is_empty() || other.is_empty() {
            return 0.0;
        }
        let [a, b] = [self, other].map(|p| p.body.trim().trim_start_matches("- "));
        let same = |(x, y): &(char, char)| x == y;
        let start = a.chars().zip(b.chars()).take_while(same).count();
        let end = a.chars().rev().zip(b.chars().rev()).take_while(same);
        let [len_a, len_b] = [a, b].map(|s| s.chars().count());
        let (short, long) = (len_a.min(len_b), len_a.max(len_b));
        let affixes = (start + end.count()).min(short);
        let affixes = if affixes == short {
            0.75
        } else {
            affixes as f32 / long as f32
        };

        let mut words: HashMap<&str, i32> = HashMap::new();
        a.split_whitespace()
            .for_each(|w| *words.entry(w).or_default() += 1);
        let total = a.split_whitespace().count() + b.split_whitespace().count();
        let shared = b.split_whitespace().filter(|w| {
            let left = words.get_mut(w).filter(|n| **n > 0);
            left.map(|n| *n -= 1).is_some()
        });
        let shared = 2.0 * shared.count() as f32 / total as f32;
        let likeness = affixes.max(shared).min(1.0);
        if likeness < SIMILAR { 0.0 } else { likeness }
    }
}

/// A page's header (what's before the first bullet) and its blocks.
fn cut(content: &str) -> (String, Vec<Piece>) {
    let mut content = content.to_owned();
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    let lines: Vec<_> = content.split_inclusive('\n').collect();
    let starts = block_lines(&content);
    let header = lines[..starts.first().copied().unwrap_or(lines.len())].concat();
    let ends = starts.iter().skip(1).copied().chain([lines.len()]);
    let pieces = starts.iter().zip(ends);
    let pieces = pieces.map(|(&start, end)| Piece::new(&lines[start..end].concat()));
    (header, pieces.collect())
}

/// Pairs up `a` and `b` in order, so that they're as alike as possible: for
/// each of `a`, its partner in `b`. `None` if that would take too long.
fn align(
    a: &[Piece],
    b: &[Piece],
    likeness: impl Fn(&Piece, &Piece) -> f32,
) -> Option<Vec<Option<usize>>> {
    let same = |(x, y): &(&Piece, &Piece)| x.same(y);
    let start = a.iter().zip(b).take_while(same).count();
    let (rest_a, rest_b) = (&a[start..], &b[start..]);
    let ends = rest_a.iter().rev().zip(rest_b.iter().rev());
    let end = ends.take_while(same).count();
    let (n, m) = (rest_a.len() - end, rest_b.len() - end);
    if n * m > MAX_PAIRS {
        return None;
    }
    // best[i][j]: the best sum for what's from i and from j on.
    let mut best = vec![vec![0f32; m + 1]; n + 1];
    let mut alike = vec![vec![0f32; m]; n];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            alike[i][j] = likeness(&rest_a[i], &rest_b[j]);
            best[i][j] = best[i + 1][j].max(best[i][j + 1]);
            if alike[i][j] > 0.0 {
                best[i][j] = best[i][j].max(alike[i][j] + best[i + 1][j + 1]);
            }
        }
    }
    let mut partners: Vec<_> = (0..start).map(Some).collect();
    partners.resize(start + n, None);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if alike[i][j] > 0.0 && best[i][j] == alike[i][j] + best[i + 1][j + 1] {
            partners[start + i] = Some(start + j);
            (i, j) = (i + 1, j + 1);
        } else if best[i][j] == best[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    partners.extend((start + m..b.len()).map(Some));
    Some(partners)
}

/// One side's blocks, and what became of the base's.
struct Side {
    pieces: Vec<Piece>,
    /// For each block of the base, where it is now, if it wasn't removed.
    now: Vec<Option<usize>>,
    /// The other way around.
    was: Vec<Option<usize>>,
}

impl Side {
    fn new(base: &[Piece], pieces: Vec<Piece>) -> Option<Self> {
        let now = align(base, &pieces, Piece::likeness)?;
        let mut was = vec![None; pieces.len()];
        for (i, now) in now.iter().enumerate() {
            if let Some(now) = now {
                was[*now] = Some(i);
            }
        }
        Some(Self { pieces, now, was })
    }

    /// Blocks of the base above the ones that were added or edited here, so
    /// that these don't end up under another one.
    fn needed(&self, base: &[Piece]) -> HashSet<usize> {
        let mut needed = HashSet::new();
        let mut above: Vec<usize> = Vec::new();
        for (i, piece) in self.pieces.iter().enumerate() {
            while above
                .last()
                .is_some_and(|&a| self.pieces[a].width >= piece.width)
            {
                above.pop();
            }
            let changed = self.was[i].is_none_or(|w| base[w].body != piece.body);
            if changed && !piece.is_empty() {
                needed.extend(above.iter().filter_map(|&a| self.was[a]));
            }
            above.push(i);
        }
        needed
    }

    /// The blocks added after the base's block `after`, or before all of them.
    fn added(&self, after: Option<usize>) -> impl Iterator<Item = Piece> {
        let from = match after {
            None => Some(0),
            Some(i) => self.now[i].map(|now| now + 1),
        };
        let from = from.unwrap_or(self.pieces.len());
        let new = (from..self.pieces.len()).take_while(|&i| self.was[i].is_none());
        new.map(|i| self.pieces[i].clone())
    }
}

fn merge_blocks(base: &str, ours: &str, theirs: &str) -> Option<Merged> {
    let [base, ours, theirs] = [base, ours, theirs].map(cut);
    let header = merge_header(&base.0, &ours.0, &theirs.0);
    let mut conflict = header.conflict;
    let base = base.1;
    let ours = Side::new(&base, ours.1)?;
    let theirs = Side::new(&base, theirs.1)?;
    let (our_needs, their_needs) = (ours.needed(&base), theirs.needed(&base));

    let mut out: Vec<Piece> = Vec::new();
    // Added since the last block that stays.
    let mut new = Added {
        ours: ours.added(None).collect(),
        theirs: theirs.added(None).collect(),
        replaced: false,
    };
    for (i, was) in base.iter().enumerate() {
        let our = ours.now[i].map(|now| &ours.pieces[now]);
        let their = theirs.now[i].map(|now| &theirs.pieces[now]);
        let kept = match (our, their) {
            (Some(our), Some(their)) => match merge_piece(was, our, their) {
                Some(piece) => vec![piece],
                None => {
                    conflict = true;
                    // It's there already if this edit was merged before.
                    let again = theirs.added(Some(i)).any(|p| p.same(our));
                    let mut both = vec![their.clone()];
                    both.extend((!again).then(|| our.clone()));
                    both
                }
            },
            (Some(piece), None) | (None, Some(piece)) => {
                let needs = if our.is_some() {
                    &our_needs
                } else {
                    &their_needs
                };
                let keep = piece.body != was.body || needs.contains(&i);
                conflict |= keep;
                keep.then(|| piece.clone()).into_iter().collect()
            }
            (None, None) => {
                new.replaced |= !was.is_empty();
                Vec::new()
            }
        };
        if !kept.is_empty() {
            conflict |= new.put(&mut out)?;
            out.extend(kept);
        }
        new.ours.extend(ours.added(Some(i)));
        new.theirs.extend(theirs.added(Some(i)));
    }
    conflict |= new.put(&mut out)?;

    let blocks = out.iter().flat_map(|p| [p.text(), p.blanks.clone()]);
    Some(Merged {
        content: header.content + &blocks.collect::<String>(),
        conflict,
    })
}

/// Blocks added on both sides in the same place.
struct Added {
    ours: Vec<Piece>,
    theirs: Vec<Piece>,
    /// Both sides removed a block there.
    replaced: bool,
}

impl Added {
    /// Adds all of them to `out`, but the ones added on both sides only once.
    /// Whether they may be two versions of a block that was rewritten.
    fn put(&mut self, out: &mut Vec<Piece>) -> Option<bool> {
        let ours = std::mem::take(&mut self.ours);
        let theirs = std::mem::take(&mut self.theirs);
        let replaced = std::mem::take(&mut self.replaced);
        let same = |a: &Piece, b: &Piece| if a.same(b) { 1.0 } else { 0.0 };
        let partners = align(&theirs, &ours, same)?;
        let mut both = false;
        let (mut t, mut o) = (0, 0);
        let anchors = partners.iter().enumerate();
        let anchors = anchors.filter_map(|(t, o)| Some((t, (*o)?)));
        for (next_t, next_o) in anchors.chain([(theirs.len(), ours.len())]) {
            both |= next_t > t && next_o > o;
            interleave(&theirs[t..next_t], &ours[o..next_o], out);
            out.extend(theirs.get(next_t).cloned());
            (t, o) = (next_t + 1, next_o + 1);
        }
        Some(replaced && both)
    }
}

/// `a` and then `b`, but first those of both that belong under a block before
/// them, so that no block ends up under another one.
fn interleave(a: &[Piece], b: &[Piece], out: &mut Vec<Piece>) {
    let Some(top) = a.iter().chain(b).map(|p| p.width).min() else {
        return;
    };
    let split = |pieces: &[Piece]| {
        let first = pieces.iter().position(|p| p.width == top);
        first.unwrap_or(pieces.len())
    };
    let (split_a, split_b) = (split(a), split(b));
    interleave(&a[..split_a], &b[..split_b], out);
    out.extend_from_slice(&a[split_a..]);
    out.extend_from_slice(&b[split_b..]);
}

/// The one that was changed; `None` if both were, in different ways.
fn pick<T: PartialEq>(base: T, ours: T, theirs: T) -> Option<T> {
    if ours == theirs || ours == base {
        Some(theirs)
    } else if theirs == base {
        Some(ours)
    } else {
        None
    }
}

/// `None` if the same words were changed on both sides.
fn merge_piece(base: &Piece, ours: &Piece, theirs: &Piece) -> Option<Piece> {
    let body = match pick(&base.body, &ours.body, &theirs.body) {
        Some(body) => body.clone(),
        None => merge_words(&base.body, &ours.body, &theirs.body)?,
    };
    let moved = |p: &Piece| (p.indent.clone(), p.width);
    let (indent, width) =
        pick(moved(base), moved(ours), moved(theirs)).unwrap_or_else(|| moved(theirs));
    let blanks = pick(&base.blanks, &ours.blanks, &theirs.blanks);
    let longer = || std::cmp::max_by_key(&ours.blanks, &theirs.blanks, |b| b.len());
    Some(Piece {
        indent,
        width,
        body,
        blanks: blanks.unwrap_or_else(longer).clone(),
    })
}

fn merge_words(base: &str, ours: &str, theirs: &str) -> Option<String> {
    // Both went on writing, one of them further.
    for (short, long) in [(ours, theirs), (theirs, ours)] {
        let short = short.trim_end();
        if short.starts_with(base.trim_end()) && long.starts_with(short) {
            return Some(long.to_owned());
        }
    }
    // One word or space on each line.
    let split = |text: &str| -> String {
        let mut out = String::new();
        let mut last = None;
        for c in text.chars() {
            let kind = (c.is_whitespace(), c == '\n');
            if last.is_some_and(|last| last != kind || c == '\n') {
                out.push('\n');
            }
            last = Some(kind);
            out.push(if c == '\n' { '\0' } else { c });
        }
        out + "\n"
    };
    let merged = diffy::merge(&split(base), &split(ours), &split(theirs)).ok()?;
    let merged = merged.replace('\n', "").replace('\0', "\n");
    // Still one block?
    (block_lines(&merged) == [0]).then_some(merged)
}

/// By line, and if that conflicts, by property.
fn merge_header(base: &str, ours: &str, theirs: &str) -> Merged {
    let by_line = merge_lines(base, ours, theirs);
    if !by_line.conflict {
        return by_line;
    }
    match merge_properties(base, ours, theirs) {
        Some(content) => Merged {
            content,
            conflict: false,
        },
        None => by_line,
    }
}

/// `None` if the same one was changed on both sides, or there's other text.
fn merge_properties(base: &str, ours: &str, theirs: &str) -> Option<String> {
    fn properties(header: &str) -> Option<Vec<(String, &str)>> {
        let mut seen = HashSet::new();
        let lines = header.split_inclusive('\n');
        lines
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let key = parse_property(l.trim_end())?.0.to_ascii_lowercase();
                seen.insert(key.clone()).then_some((key, l))
            })
            .collect()
    }
    let [base, our, their] = [properties(base)?, properties(ours)?, properties(theirs)?];
    let find = |list: &[(String, &str)], key: &str| {
        let found = list.iter().find(|(k, _)| k == key);
        found.map(|(_, line)| line.to_string())
    };
    let mut out = String::new();
    let added = our.iter().filter(|(key, _)| find(&their, key).is_none());
    for (key, _) in their.iter().chain(added) {
        let line = pick(find(&base, key), find(&our, key), find(&their, key))?;
        out.extend(line);
    }
    let blanks = |header: &str| -> String {
        let blank = |l: &&str| l.trim().is_empty();
        let end = header.split_inclusive('\n').rev().take_while(blank);
        end.collect()
    };
    let longer = std::cmp::max_by_key(blanks(ours), blanks(theirs), String::len);
    Some(out + &longer)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without anything to look at.
    #[track_caller]
    fn clean(base: &str, ours: &str, theirs: &str, expected: &str) {
        check(base, ours, theirs, expected, false);
    }

    #[track_caller]
    fn check(base: &str, ours: &str, theirs: &str, expected: &str, conflict: bool) {
        let merged = merge(base, ours, theirs);
        assert_eq!(merged.content, expected);
        assert_eq!(merged.conflict, conflict);
        // Sent again, after the answer got lost.
        assert_eq!(merge(base, ours, expected).content, expected, "again");
    }

    #[test]
    fn combines_changes_of_different_lines() {
        clean(
            "- a\n- b\n- c\n",
            "- a!\n- b\n- c\n",
            "- a\n- b\n- c\n- d\n",
            "- a!\n- b\n- c\n- d\n",
        );
        clean("- a\n", "- b\n", "- b\n", "- b\n");
    }

    #[test]
    fn keeps_all_blocks_added_in_the_same_place() {
        clean(
            "- a\n",
            "- a\n- mine\n",
            "- a\n- saved\n",
            "- a\n- saved\n- mine\n",
        );
        clean("", "- mine\n", "- saved\n", "- saved\n- mine\n");
        // Without a newline at the end.
        clean(
            "- a",
            "- a\n- mine",
            "- a\n- saved",
            "- a\n- saved\n- mine\n",
        );
        // The same one on both sides, with others under it.
        clean(
            "- a\n",
            "- a\n- new\n\t- mine\n",
            "- a\n- new\n\t- saved\n",
            "- a\n- new\n\t- saved\n\t- mine\n",
        );
        // An empty one that was filled in on one side.
        clean(
            "- a\n-\n",
            "- a\n- mine\n",
            "- a\n-\n- saved\n",
            "- a\n- saved\n- mine\n",
        );
    }

    #[test]
    fn keeps_blocks_under_their_parent() {
        clean(
            "- a\n",
            "- a\n\t- under a\n",
            "- a\n- saved\n",
            "- a\n\t- under a\n- saved\n",
        );
        clean(
            "- a\n\t- b\n",
            "- a\n\t- b\n\t\t- under b\n- mine\n",
            "- a\n\t- b\n\t- under a\n- saved\n",
            "- a\n\t- b\n\t\t- under b\n\t- under a\n- saved\n- mine\n",
        );
    }

    #[test]
    fn combines_edits_of_neighbours_and_additions() {
        clean(
            "- one\n- two\n",
            "- one!\n- two\n",
            "- one\n- two!\n",
            "- one!\n- two!\n",
        );
        clean("- one\n", "- one!\n", "- one\n- two\n", "- one!\n- two\n");
        // Indented on one side, edited on the other.
        clean(
            "- a\n- b\n  more\n",
            "- a\n\t- b\n\t  more\n",
            "- a\n- b\n  more!\n",
            "- a\n\t- b\n\t  more!\n",
        );
        // Blank lines typed at the end of a block stay.
        clean(
            "- a\n- b\n",
            "- a!\n\n\n- b\n",
            "- a\n- b!\n",
            "- a!\n\n\n- b!\n",
        );
        clean(
            "- a\n- b\n",
            "- a\n\n\n- b!\n",
            "- a\n\n- b\n",
            "- a\n\n\n- b!\n",
        );
    }

    #[test]
    fn combines_words_in_one_block() {
        clean(
            "- call Anna on Monday\n",
            "- call Anna on Tuesday\n",
            "- phone Anna on Monday\n",
            "- phone Anna on Tuesday\n",
        );
        clean(
            "- one\n",
            "- one two\n",
            "- one two three\n",
            "- one two three\n",
        );
        clean(
            "- one\n",
            "- one two three\n",
            "- one two\n",
            "- one two three\n",
        );
        clean(
            "- a b\n  second line\n",
            "- a c\n  second line\n",
            "- a b\n  second row\n",
            "- a c\n  second row\n",
        );
    }

    #[test]
    fn keeps_both_versions_when_the_same_words_changed() {
        check(
            "- meet on Monday\n\t- under\n",
            "- meet on Tuesday\n\t- under\n",
            "- meet on Friday\n\t- under\n",
            "- meet on Friday\n- meet on Tuesday\n\t- under\n",
            true,
        );
        // Rewritten altogether.
        check(
            "- a\n",
            "- mine\n",
            "- theirs\n",
            "- theirs\n- mine\n",
            true,
        );
        // Continuation lines indented in another way.
        check(
            "\t- a b\nx\n",
            "\t- a c\nx\n",
            "\t- a d\nx\n",
            "\t- a d\nx\n\t- a c\nx\n",
            true,
        );
    }

    #[test]
    fn keeps_what_was_edited_and_removed() {
        check(
            "- a\n- b\n",
            "- a\n- b edited\n",
            "- a\n",
            "- a\n- b edited\n",
            true,
        );
        check(
            "- a\n- b\n",
            "- a\n",
            "- a\n- b edited\n",
            "- a\n- b edited\n",
            true,
        );
        // With what it was under.
        check(
            "- a\n- top\n\t- b\n",
            "- a\n- top\n\t- b\n\t- mine\n",
            "- a\n",
            "- a\n- top\n\t- mine\n",
            true,
        );
        clean(
            "- a\n- b\n- c\n",
            "- a\n- c\n",
            "- a!\n- b\n- c\n",
            "- a!\n- c\n",
        );
    }

    #[test]
    fn merges_header_properties_by_key() {
        clean(
            "type:: task\nstate:: a\n\n- x\n",
            "type:: task\nstate:: b\n\n- x\n",
            "type:: Task\nstate:: a\nowner:: me\n\n- x\n",
            "type:: Task\nstate:: b\nowner:: me\n\n- x\n",
        );
        clean(
            "a:: 1\nb:: 2\n",
            "b:: 2\nc:: 3\n",
            "a:: 1\nd:: 4\n",
            "d:: 4\nc:: 3\n",
        );
    }

    #[test]
    fn leaves_markers_for_the_rest() {
        // Blocks are merged all the same.
        let merged = merge(
            "state:: a\n- x\n",
            "state:: b\n- x\n- mine\n",
            "state:: c\n- x\n- saved\n",
        );
        assert!(merged.conflict);
        assert_eq!(
            merged.content,
            "<<<<<<< your edit\nstate:: b\n=======\nstate:: c\n>>>>>>> saved version\n- x\n- saved\n- mine\n"
        );
        let text = merge("Text\n", "Mine\n", "Saved\n");
        assert!(text.conflict && text.content.starts_with("<<<<<<< your edit\nMine\n"));
        // A property that's there twice.
        assert!(merge("a:: 1\na:: 2\n", "a:: 3\na:: 2\n", "a:: 4\na:: 2\n").conflict);

        // There are some already.
        let marked = "- a\n<<<<<<< x\n- b\n=======\n- c\n>>>>>>> y\n";
        let merged = merge("- a\n", "- a\n- mine\n", marked).content;
        assert_eq!(merged.matches("<<<<<<<").count(), 2);

        // Too long to compare.
        let page = |word: &str| -> String { (0..600).map(|i| format!("- {word}{i}\n")).collect() };
        let merged = merge(&page("a"), &page("b"), &page("c"));
        assert!(merged.conflict && merged.content.contains("<<<<<<<"));
    }

    #[test]
    fn code_is_not_cut_into_blocks() {
        clean(
            "- ```\n  - a\n  - b\n  ```\n",
            "- ```\n  - a!\n  - b\n  ```\n",
            "- ```\n  - a\n  - b!\n  ```\n",
            "- ```\n  - a!\n  - b!\n  ```\n",
        );
    }

    #[test]
    fn relabels_only_marker_lines() {
        assert_eq!(
            relabel("<<<<<<< ours\r\nours\n>>>>>>> theirs"),
            "<<<<<<< your edit\r\nours\n>>>>>>> saved version"
        );
    }

    /// Small, repeatable random numbers (xorshift).
    struct Random(u64);
    impl Random {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 20) as usize % n
        }
    }

    /// Changes a few blocks; every word that's typed is a new one.
    fn edit(page: &[(usize, String)], random: &mut Random, name: &str) -> Vec<(usize, String)> {
        let mut page = page.to_vec();
        for n in 0..1 + random.below(3) {
            let word = format!("{name}{n}");
            let i = random.below(page.len() + 1);
            match random.below(5) {
                0 if i < page.len() => drop(page.remove(i)),
                1 if i < page.len() => page[i].1 += &format!(" {word}"),
                2 if i < page.len() => page[i].1 = format!("{word} {}", page[i].1),
                3 if i < page.len() => {
                    let mut words: Vec<_> = page[i].1.split(' ').collect();
                    let at = random.below(words.len());
                    words[at] = &word;
                    page[i].1 = words.join(" ");
                }
                _ => page.insert(i, (random.below(3), word)),
            }
        }
        page
    }

    #[test]
    fn loses_nothing_and_can_be_repeated() {
        let text = |page: &[(usize, String)]| -> String {
            let line =
                |(depth, text): &(usize, String)| format!("{}- {text}\n", "\t".repeat(*depth));
            page.iter().map(line).collect()
        };
        let mut random = Random(42);
        let mut changed = 0;
        for case in 0..20_000 {
            let blocks = 1 + random.below(5);
            let base: Vec<_> = (0..blocks)
                .map(|b| {
                    (
                        random.below(3),
                        format!("b{b}u b{b}v b{b}w b{b}x b{b}y b{b}z"),
                    )
                })
                .collect();
            let ours = text(&edit(&base, &mut random, "our"));
            let theirs = text(&edit(&base, &mut random, "their"));
            let base = text(&base);
            let merged = merge(&base, &ours, &theirs).content;
            let shown = format!("case {case}\n{base}---\n{ours}---\n{theirs}---\n{merged}");
            assert!(!merged.contains("<<<<<<<"), "{shown}");
            // Sent again, after the answer got lost.
            let again = merge(&base, &ours, &merged).content;
            changed += (again != merged) as usize;
            for merged in [&merged, &again] {
                let words: HashSet<_> = merged.split_whitespace().collect();
                let typed = ours.split_whitespace().chain(theirs.split_whitespace());
                for word in typed.filter(|w| !base.contains(w)) {
                    assert!(words.contains(word), "{word} is lost: {shown}\n{again}");
                }
            }
            for line in base.lines() {
                let count = |page: &str| page.lines().filter(|l| *l == line).count();
                if count(&ours) == 1 && count(&theirs) == 1 {
                    assert_eq!(count(&merged), 1, "{line}: {shown}");
                }
            }
        }
        // Rarely, a block changed so much that it isn't recognised, or one that
        // was brought back for what's under it isn't needed there any more.
        assert!(changed < 200, "{changed} changed when sent again");
    }
}
