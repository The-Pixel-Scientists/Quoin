//! Settling what two people changed in the same place.
//!
//! Git joins two copies line by line. Where both changed the same lines the
//! person is shown the two, and says which to keep. Nothing is written until
//! every one is settled. Quoin's own lists, of comments and of words added
//! to the dictionary, are joined entry by entry, so nobody is asked about
//! those.

use std::path::Path;

use git2::{
    Commit, FileMode, Index, IndexEntry, IndexTime, MergeFileInput, MergeFileOptions, MergeOptions,
    Oid, Tree,
};
use serde::{Deserialize, Serialize};
use similar::{Algorithm, capture_diff_slices};

use crate::comments;
use crate::publish::{BroughtIn, PublishError};
use crate::{Error, Result, Versions, refuse};

/// Joins two texts, given what both began as.
type Join = fn(&str, &str, &str) -> Option<String>;

const COMMENTS: &str = ".quoin/comments.json";
const WORDS: &str = ".quoin/words.txt";

/// One place that both sides changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Place {
    /// Lines of text. Empty when that side took them out.
    Words { yours: String, theirs: String },
    /// A whole file that cannot be joined, such as a picture, and whether
    /// each side still has it.
    File { yours: bool, theirs: bool },
}

/// A file with places to settle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Clashing {
    pub path: String,
    pub places: Vec<Place>,
}

/// Everything to settle between two versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Clashes {
    /// The two versions, so that an answer is never used on others.
    pub yours: String,
    pub theirs: String,
    pub files: Vec<Clashing>,
}

/// What to keep in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Keep {
    Yours,
    Theirs,
    /// Yours, then theirs. Only for words.
    Both,
}

/// The answers for one file, in the order its places were given.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Settled {
    pub path: String,
    pub keep: Vec<Keep>,
}

/// A stretch of a joined file.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Joined(String),
    Clash { yours: String, theirs: String },
}

/// One file the two copies could not be joined in.
struct Unjoined {
    path: String,
    yours: Option<IndexEntry>,
    theirs: Option<IndexEntry>,
    /// Its text in pieces, or nothing when it has to be settled whole.
    pieces: Option<Vec<Piece>>,
}

impl Unjoined {
    fn places(&self) -> Vec<Place> {
        match &self.pieces {
            Some(pieces) => pieces
                .iter()
                .filter_map(|p| match p {
                    Piece::Joined(_) => None,
                    Piece::Clash { yours, theirs } => Some(Place::Words {
                        yours: yours.clone(),
                        theirs: theirs.clone(),
                    }),
                })
                .collect(),
            None => vec![Place::File {
                yours: self.yours.is_some(),
                theirs: self.theirs.is_some(),
            }],
        }
    }
}

impl Versions {
    /// What has to be settled before the versions fetched last can be
    /// joined with these. Empty when they no longer clash.
    pub fn clashes(&self) -> std::result::Result<Clashes, PublishError> {
        let (ours, theirs) = self.both_tips()?;
        let (mine, other) = (self.repo.find_commit(ours)?, self.repo.find_commit(theirs)?);
        let (_, unjoined) = self.merged(&mine, &other)?;
        Ok(Clashes {
            yours: ours.to_string(),
            theirs: theirs.to_string(),
            files: unjoined
                .iter()
                .map(|u| Clashing {
                    path: u.path.clone(),
                    places: u.places(),
                })
                .collect(),
        })
    }

    /// Joins the versions fetched last, keeping what the person chose in
    /// each place of the [`Clashes`] between `yours` and `theirs`.
    pub fn settle(
        &self,
        yours: &str,
        theirs: &str,
        settled: &[Settled],
        author: &str,
    ) -> std::result::Result<BroughtIn, PublishError> {
        self.ready()?;
        self.save("", author)?;
        let (ours, tip) = self.both_tips()?;
        if ours.to_string() != yours || tip.to_string() != theirs {
            return Err(Error(
                "The document has changed since these choices were shown, so nothing was brought in. Bring in new versions again to see them as they are now.".into(),
            )
            .into());
        }
        let (mine, other) = (self.repo.find_commit(ours)?, self.repo.find_commit(tip)?);
        let (mut index, unjoined) = self.merged(&mine, &other)?;
        for file in &unjoined {
            let keep = settled
                .iter()
                .find(|s| s.path == file.path)
                .map(|s| s.keep.as_slice())
                .unwrap_or_default();
            if keep.len() != file.places().len() {
                return Err(Error(format!("{} is not settled yet.", file.path)).into());
            }
            self.keep(&mut index, file, keep)?;
        }
        let tree = self.repo.find_tree(index.write_tree_to(&self.repo)?)?;
        self.bring(&mine, &other, &tree, author)
    }

    /// Joins two commits as far as that goes without asking. The index
    /// still lists the files that are left.
    pub(crate) fn join_trees(
        &self,
        mine: &Commit<'_>,
        other: &Commit<'_>,
    ) -> Result<std::result::Result<Tree<'_>, Vec<String>>> {
        let (mut index, unjoined) = self.merged(mine, other)?;
        if !unjoined.is_empty() {
            return Ok(Err(unjoined.into_iter().map(|u| u.path).collect()));
        }
        Ok(Ok(self.repo.find_tree(index.write_tree_to(&self.repo)?)?))
    }

    fn merged(&self, mine: &Commit<'_>, other: &Commit<'_>) -> Result<(Index, Vec<Unjoined>)> {
        let mut index = self.repo.merge_commits(mine, other, None)?;
        if index.has_conflicts() {
            // A file that one side renamed can clash under three names at
            // once. Without following renames, each has just the one.
            let mut options = MergeOptions::new();
            options.find_renames(false);
            index = self.repo.merge_commits(mine, other, Some(&options))?;
        }
        let base = self
            .repo
            .find_commit(self.repo.merge_base(mine.id(), other.id())?)?
            .tree()?;
        self.join_lists(&mut index, &base, &mine.tree()?, &other.tree()?)?;

        let mut unjoined = Vec::new();
        for clash in index.conflicts()? {
            let clash = clash?;
            let Some(entry) = clash
                .our
                .as_ref()
                .or(clash.their.as_ref())
                .or(clash.ancestor.as_ref())
            else {
                continue;
            };
            let Ok(path) = String::from_utf8(entry.path.clone()) else {
                return refuse(
                    "Both copies changed a file whose name Quoin cannot read. Settle that one in a git program.",
                );
            };
            let pieces = match (&clash.our, &clash.their) {
                (Some(our), Some(their)) => {
                    let base = clash.ancestor.as_ref();
                    self.pieces(base, our, their)?
                }
                _ => None,
            };
            unjoined.push(Unjoined {
                path,
                yours: clash.our,
                theirs: clash.their,
                pieces,
            });
        }
        unjoined.sort_by(|a, b| a.path.cmp(&b.path));
        Ok((index, unjoined))
    }

    /// The text of a file both sides have, joined where it can be. Nothing
    /// when any of it is not text.
    fn pieces(
        &self,
        base: Option<&IndexEntry>,
        ours: &IndexEntry,
        theirs: &IndexEntry,
    ) -> Result<Option<Vec<Piece>>> {
        let text = |entry: &IndexEntry| -> Result<Option<String>> {
            if !is_file(entry.mode) {
                return Ok(None);
            }
            let blob = self.repo.find_blob(entry.id)?;
            Ok(String::from_utf8(blob.content().to_vec())
                .ok()
                .filter(|t| !t.contains('\0')))
        };
        let base = match base {
            Some(base) => text(base)?,
            None => Some(String::new()),
        };
        match (base, text(ours)?, text(theirs)?) {
            (Some(base), Some(ours), Some(theirs)) => join_text(&base, &ours, &theirs),
            _ => Ok(None),
        }
    }

    /// Puts what was chosen for one file into `index`.
    fn keep(&self, index: &mut Index, file: &Unjoined, keep: &[Keep]) -> Result<()> {
        let entry = match (&file.pieces, &file.yours, &file.theirs) {
            (Some(pieces), Some(yours), _) => {
                let text = put_together(&file.path, pieces, keep);
                Some((self.repo.blob(text.as_bytes())?, yours.mode))
            }
            (_, yours, theirs) => {
                let side = match keep {
                    [Keep::Yours] => yours,
                    [Keep::Theirs] => theirs,
                    _ => return refuse("Only one of the two files can be kept."),
                };
                side.as_ref().map(|e| (e.id, e.mode))
            }
        };
        index.conflict_remove(Path::new(&file.path))?;
        if let Some((id, mode)) = entry {
            index.add(&entry_at(&file.path, id, mode))?;
        }
        Ok(())
    }

    /// Joins the lists Quoin keeps, whether or not git found a clash in
    /// them: joined as lines, a list could end up as no list at all.
    fn join_lists(
        &self,
        index: &mut Index,
        base: &Tree<'_>,
        ours: &Tree<'_>,
        theirs: &Tree<'_>,
    ) -> Result<()> {
        let joins: [(&str, Join); 2] = [(COMMENTS, comments::join), (WORDS, join_words)];
        for (path, join) in joins {
            let read = |tree: &Tree<'_>| -> Option<String> {
                let entry = tree.get_path(Path::new(path)).ok()?;
                if !is_file(entry.filemode() as u32) {
                    return None;
                }
                let blob = self.repo.find_blob(entry.id()).ok()?;
                String::from_utf8(blob.content().to_vec()).ok()
            };
            // A list only one side has, or changed, is git's to join.
            let (Some(ours), Some(theirs)) = (read(ours), read(theirs)) else {
                continue;
            };
            let base = read(base).unwrap_or_default();
            if ours == theirs || ours == base || theirs == base {
                continue;
            }
            let Some(joined) = join(&base, &ours, &theirs) else {
                continue;
            };
            let id = self.repo.blob(joined.as_bytes())?;
            if index.conflict_get(Path::new(path)).is_ok() {
                index.conflict_remove(Path::new(path))?;
            }
            index.add(&entry_at(path, id, FileMode::Blob.into()))?;
        }
        Ok(())
    }
}

fn is_file(mode: u32) -> bool {
    mode == u32::from(FileMode::Blob) || mode == u32::from(FileMode::BlobExecutable)
}

fn entry_at(path: &str, id: Oid, mode: u32) -> IndexEntry {
    IndexEntry {
        ctime: IndexTime::new(0, 0),
        mtime: IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id,
        flags: 0,
        flags_extended: 0,
        path: path.as_bytes().to_vec(),
    }
}

/// Every word either side has, without those either took out.
fn join_words(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let has = |list: &str, word: &str| list.lines().any(|w| w == word);
    let mut out: Vec<&str> = Vec::new();
    for word in ours.lines().chain(theirs.lines()) {
        let gone = has(base, word) && !(has(ours, word) && has(theirs, word));
        if !gone && !out.contains(&word) {
            out.push(word);
        }
    }
    Some(out.iter().map(|w| format!("{w}\n")).collect())
}

/// Joins two texts that both began as `base`.
fn join_text(base: &str, ours: &str, theirs: &str) -> Result<Option<Vec<Piece>>> {
    // Git marks the places with rows of these. A row longer than any in the
    // texts cannot be mistaken for the writer's own.
    let longest = [base, ours, theirs]
        .iter()
        .flat_map(|t| ['<', '=', '>'].map(|c| longest_row(t, c)))
        .max()
        .unwrap_or(0);
    let Ok(size) = u16::try_from(longest + 7) else {
        return Ok(None);
    };
    let input = |text| {
        let mut input = MergeFileInput::new();
        input.content(text);
        input
    };
    let mut options = MergeFileOptions::new();
    options.marker_size(size);
    let merged = git2::merge_file(
        &input(base.as_bytes()),
        &input(ours.as_bytes()),
        &input(theirs.as_bytes()),
        Some(&mut options),
    )?;
    let Ok(text) = std::str::from_utf8(merged.content()) else {
        return Ok(None);
    };
    let row = |c: char| c.to_string().repeat(size.into());
    let (start, middle, end) = (row('<'), row('='), row('>'));
    let mut pieces = Vec::new();
    let mut side = 0;
    let (mut joined, mut yours, mut other) = (String::new(), String::new(), String::new());
    for line in text.split_inclusive('\n') {
        if line.starts_with(&start) {
            side = 1;
            if !joined.is_empty() {
                pieces.push(Piece::Joined(std::mem::take(&mut joined)));
            }
        } else if line.starts_with(&middle) {
            side = 2;
        } else if line.starts_with(&end) {
            side = 0;
            pieces.push(Piece::Clash {
                yours: std::mem::take(&mut yours),
                theirs: std::mem::take(&mut other),
            });
        } else {
            [&mut joined, &mut yours, &mut other][side].push_str(line);
        }
    }
    if !joined.is_empty() {
        pieces.push(Piece::Joined(joined));
    } else if let Some(Piece::Clash {
        yours,
        theirs: other,
    }) = pieces.last_mut()
    {
        // Git ends the last line of each side, so that its marks start one.
        for (side, whole) in [(yours, ours), (other, theirs)] {
            if !whole.ends_with('\n') && side.ends_with('\n') {
                side.pop();
                if side.ends_with('\r') && !whole.ends_with('\r') {
                    side.pop();
                }
            }
        }
    }
    Ok(Some(pieces.into_iter().flat_map(narrowed).collect()))
}

/// Git takes places a few lines apart as one. To a writer those lines are
/// other paragraphs, so what both sides have the same comes out of it.
fn narrowed(piece: Piece) -> Vec<Piece> {
    let Piece::Clash { yours, theirs } = &piece else {
        return vec![piece];
    };
    let lines =
        |text: &str| -> Vec<String> { text.split_inclusive('\n').map(str::to_string).collect() };
    let (yours, theirs) = (lines(yours), lines(theirs));
    capture_diff_slices(Algorithm::Myers, &yours, &theirs)
        .into_iter()
        .map(|op| {
            let (yours, theirs) = (
                yours[op.old_range()].concat(),
                theirs[op.new_range()].concat(),
            );
            // The same words, but for how the text ends.
            if yours.trim_end() == theirs.trim_end() {
                Piece::Joined(yours)
            } else {
                Piece::Clash { yours, theirs }
            }
        })
        .collect()
}

fn longest_row(text: &str, of: char) -> usize {
    text.split(|c| c != of).map(str::len).max().unwrap_or(0)
}

fn put_together(path: &str, pieces: &[Piece], keep: &[Keep]) -> String {
    let mut out = String::new();
    let mut keep = keep.iter();
    for piece in pieces {
        match piece {
            Piece::Joined(text) => out.push_str(text),
            Piece::Clash { yours, theirs } => match keep.next() {
                Some(Keep::Theirs) => out.push_str(theirs),
                Some(Keep::Both) => {
                    out.push_str(yours);
                    out.push_str(between(path, yours, theirs));
                    out.push_str(theirs);
                }
                _ => out.push_str(yours),
            },
        }
    }
    out
}

/// What goes between two texts when both are kept. Typst runs lines that
/// follow each other into one paragraph, so two paragraphs need an empty
/// line. Items of a list do not.
fn between(path: &str, yours: &str, theirs: &str) -> &'static str {
    if yours.is_empty() || theirs.is_empty() {
        return "";
    }
    let crlf = yours.contains("\r\n") || theirs.contains("\r\n");
    let item = |line: Option<&str>| {
        line.is_some_and(|l| {
            l.trim_start()
                .starts_with(['-', '+', '/', '|', '#', ')', ']', '('])
        })
    };
    let apart = path.ends_with(".typ")
        && !item(yours.lines().last())
        && !item(theirs.lines().next())
        && yours.lines().last().is_some_and(|l| !l.trim().is_empty())
        && theirs.lines().next().is_some_and(|l| !l.trim().is_empty());
    match (yours.ends_with('\n'), apart, crlf) {
        (true, true, false) | (false, false, false) => "\n",
        (true, true, true) | (false, false, true) => "\r\n",
        (false, true, false) => "\n\n",
        (false, true, true) => "\r\n\r\n",
        (true, false, _) => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(base: &str, ours: &str, theirs: &str) -> Vec<Piece> {
        join_text(base, ours, theirs).unwrap().unwrap()
    }

    fn all(pieces: &[Piece], keep: Keep) -> String {
        put_together("main.typ", pieces, &vec![keep; pieces.len()])
    }

    #[test]
    fn either_side_comes_back_exactly() {
        for (base, ours, theirs) in [
            ("One.\n\nTwo.\n", "One!\n\nTwo.\n", "One?\n\nTwo.\n"),
            ("One.\n\nTwo.", "One.\n\nTwo!", "One.\n\nTwo?"),
            ("One.\n\nTwo.", "One.\n\nTwo!\n", "One.\n\nTwo?"),
            (
                "One.\r\n\r\nTwo.\r\n",
                "One!\r\n\r\nTwo.\r\n",
                "One?\r\n\r\nTwo.\r\n",
            ),
            ("One.\r\nTwo.", "One.\r\nTwo!", "One.\r\nTwo?"),
            ("", "Mine\n", "Yours\n"),
            ("One.\n", "", "One?\n"),
            (
                "<<<<<<< a\n=======\n>>>>>>> b\n",
                "<<<<<<<<<< a\n=======\n>>>>>>> b\n",
                "<<<<<<< c\n=======\n>>>>>>> b\n",
            ),
        ] {
            let pieces = joined(base, ours, theirs);
            assert_eq!(all(&pieces, Keep::Yours), ours, "{pieces:?}");
            assert_eq!(all(&pieces, Keep::Theirs), theirs, "{pieces:?}");
        }
    }

    #[test]
    fn what_does_not_clash_is_joined() {
        let pieces = joined(
            "= A\n\nOne.\n\nTwo.\n\nThree.\n",
            "= Mine\n\nOne.\n\nTwo!\n\nThree.\n",
            "= A\n\nOne.\n\nTwo?\n\nThree by Ben.\n",
        );
        assert_eq!(
            pieces,
            [
                Piece::Joined("= Mine\n\nOne.\n\n".into()),
                Piece::Clash {
                    yours: "Two!\n".into(),
                    theirs: "Two?\n".into()
                },
                Piece::Joined("\nThree by Ben.\n".into()),
            ],
        );
    }

    #[test]
    fn both_paragraphs_stay_paragraphs() {
        let both = |ours: &str, theirs: &str| all(&joined("x\n", ours, theirs), Keep::Both);
        assert_eq!(both("One.\n", "Two.\n"), "One.\n\nTwo.\n");
        assert_eq!(both("- One\n", "- Two\n"), "- One\n- Two\n");
        assert_eq!(both("One.", "Two."), "One.\n\nTwo.");
        assert_eq!(both("One.\r\n", "Two.\r\n"), "One.\r\n\r\nTwo.\r\n");
        assert_eq!(
            put_together(
                "refs.bib",
                &joined("x\n", "@book{a}\n", "@book{b}\n"),
                &[Keep::Both]
            ),
            "@book{a}\n@book{b}\n"
        );
    }

    #[test]
    fn words_are_joined_one_by_one() {
        let joined = join_words(
            "pier\nquoin\n",
            "pier\nquoin\ntide\n",
            "quoin\ngrit\ntide\n",
        );
        assert_eq!(joined.as_deref(), Some("quoin\ntide\ngrit\n"));
    }
}
