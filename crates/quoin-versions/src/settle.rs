//! Settling what two people changed in the same place.
//!
//! Git joins two copies line by line. Where both changed the same lines the
//! person is shown the two, and says which to keep. Nothing is written until
//! every one is settled. Quoin's own lists, of comments and of words added
//! to the dictionary, are joined entry by entry, so nobody is asked about
//! those.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use git2::{
    Commit, Delta, DiffFindOptions, FileMode, Index, IndexEntry, IndexTime, MergeFileInput,
    MergeFileOptions, MergeOptions, ObjectType, Oid, Tree,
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
        let base = self
            .repo
            .find_commit(self.repo.merge_base(mine.id(), other.id())?)?
            .tree()?;
        let (ours, theirs) = (mine.tree()?, other.tree()?);
        let mut index = self.repo.merge_commits(mine, other, None)?;
        self.join_lists(&mut index, &base, &ours, &theirs)?;
        if index.has_conflicts() {
            // A file that one side renamed can clash under three names at
            // once. So it gets its new name on every side first, where the
            // other side's changes to it join or clash like any others.
            let mut options = MergeOptions::new();
            options.find_renames(false);
            index = match self.with_new_names(&base, &ours, &theirs)? {
                Some([base, ours, theirs]) => {
                    self.repo
                        .merge_trees(&base, &ours, &theirs, Some(&options))?
                }
                None => self.repo.merge_commits(mine, other, Some(&options))?,
            };
            self.join_lists(&mut index, &base, &ours, &theirs)?;
        }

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
        // Some have the same words on both sides after all.
        let (mut unjoined, joined): (Vec<_>, Vec<_>) =
            unjoined.into_iter().partition(|u| !u.places().is_empty());
        for file in &joined {
            self.keep(&mut index, file, &[])?;
        }
        unjoined.sort_by(|a, b| a.path.cmp(&b.path));
        Ok((index, unjoined))
    }

    /// The three trees, in which each file that one side renamed has its new
    /// name everywhere. Nothing when there is no such file.
    ///
    /// A file that both renamed differently, or whose new name another file
    /// has, stays as it is: both copies of it are then kept or asked about.
    fn with_new_names<'r>(
        &'r self,
        base: &Tree<'r>,
        ours: &Tree<'r>,
        theirs: &Tree<'r>,
    ) -> Result<Option<[Tree<'r>; 3]>> {
        let (mine, other) = (self.renamed(base, ours)?, self.renamed(base, theirs)?);
        let mut trees = [base.clone(), ours.clone(), theirs.clone()];
        let mut any = false;
        for old in mine.keys().chain(other.keys()).collect::<BTreeSet<_>>() {
            let (new, sides): (_, &[usize]) = match (mine.get(old), other.get(old)) {
                (Some(a), Some(b)) if a == b => (a, &[0]),
                (Some(new), None) => (new, &[0, 2]),
                (None, Some(new)) => (new, &[0, 1]),
                _ => continue,
            };
            if !sides
                .iter()
                .all(|&i| trees[i].get_path(old).is_ok() && is_free(&trees[i], new))
            {
                continue;
            }
            for &i in sides {
                trees[i] = self.moved(&trees[i], old, new)?;
            }
            any = true;
        }
        Ok(any.then_some(trees))
    }

    /// Files that have another name in `side`, by the one they had.
    fn renamed(&self, base: &Tree<'_>, side: &Tree<'_>) -> Result<BTreeMap<PathBuf, PathBuf>> {
        let mut diff = self.repo.diff_tree_to_tree(Some(base), Some(side), None)?;
        diff.find_similar(Some(DiffFindOptions::new().renames(true)))?;
        Ok(diff
            .deltas()
            .filter(|d| d.status() == Delta::Renamed)
            .filter_map(|d| Some((d.old_file().path()?.into(), d.new_file().path()?.into())))
            .filter(|(_, new): &(PathBuf, PathBuf)| new.to_str().is_some())
            .collect())
    }

    fn moved(&self, tree: &Tree<'_>, old: &Path, new: &Path) -> Result<Tree<'_>> {
        let mut index = Index::new()?;
        index.read_tree(tree)?;
        let mut entry = index
            .get_path(old, 0)
            .ok_or_else(|| Error(format!("{} could not be found.", old.display())))?;
        index.remove(old, 0)?;
        // Trees have `/` between folders, on Windows as well.
        entry.path = git_path(new);
        index.add(&entry)?;
        Ok(self.repo.find_tree(index.write_tree_to(&self.repo)?)?)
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
        let path = String::from_utf8_lossy(&ours.path);
        match (base, text(ours)?, text(theirs)?) {
            (Some(base), Some(ours), Some(theirs)) => {
                join_text(&base, &ours, &theirs, spaces_in(&path, &ours, &theirs))
            }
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

/// Whether a file can have this name in `tree`.
fn is_free(tree: &Tree<'_>, path: &Path) -> bool {
    tree.get_path(path).is_err()
        && path
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
            .filter_map(|p| tree.get_path(p).ok())
            .all(|e| e.kind() == Some(ObjectType::Tree))
}

fn git_path(path: &Path) -> Vec<u8> {
    let parts: Vec<_> = path.iter().map(|p| p.to_string_lossy()).collect();
    parts.join("/").into_bytes()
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

/// What spaces at the ends of lines, and empty lines, say in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spaces {
    /// Only where a paragraph ends, as in Typst.
    Breaks,
    /// Anything at all, as in a listing, or in Markdown.
    Exact,
}

fn spaces_in(path: &str, ours: &str, theirs: &str) -> Spaces {
    let listing = |text: &str| text.contains('`') || text.contains("raw(");
    if path.ends_with(".typ") && !listing(ours) && !listing(theirs) {
        Spaces::Breaks
    } else {
        Spaces::Exact
    }
}

/// Joins two texts that both began as `base`.
fn join_text(base: &str, ours: &str, theirs: &str, spaces: Spaces) -> Result<Option<Vec<Piece>>> {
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
    Ok(Some(with_breaks(
        pieces
            .into_iter()
            .flat_map(|p| narrowed(p, spaces))
            .collect(),
        spaces,
    )))
}

/// Git takes places a few lines apart as one. To a writer those lines are
/// other paragraphs, so what both sides have the same comes out of it.
fn narrowed(piece: Piece, spaces: Spaces) -> Vec<Piece> {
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
            // The same lines, but for how they end.
            let line = |l| line_says(l, spaces);
            if yours.lines().map(line).eq(theirs.lines().map(line)) {
                Piece::Joined(yours)
            } else {
                Piece::Clash { yours, theirs }
            }
        })
        .collect()
}

fn line_says(line: &str, spaces: Spaces) -> &str {
    match spaces {
        Spaces::Breaks => line.trim_end(),
        Spaces::Exact => line,
    }
}

/// The lines that have words on them, without how they end.
fn written(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim_end).filter(|l| !l.is_empty())
}

/// Settles the places where only spaces and empty lines differ. Where that
/// says something, the place takes in the lines around it, since nobody can
/// choose between an empty line and none without seeing them.
fn with_breaks(pieces: Vec<Piece>, spaces: Spaces) -> Vec<Piece> {
    let mut rest = VecDeque::from(pieces);
    let mut out: Vec<Piece> = Vec::new();
    while let Some(piece) = rest.pop_front() {
        let (yours, theirs) = match piece {
            Piece::Clash { yours, theirs } if written(&yours).eq(written(&theirs)) => {
                (yours, theirs)
            }
            Piece::Joined(text) => {
                push_joined(&mut out, &text);
                continue;
            }
            piece => {
                out.push(piece);
                continue;
            }
        };
        while let Some(Piece::Joined(_)) = rest.get(1)
            && let Some(Piece::Joined(first)) = rest.front()
        {
            let first = first.clone();
            rest.pop_front();
            if let Some(Piece::Joined(text)) = rest.front_mut() {
                text.insert_str(0, &first);
            }
        }
        let before = match out.last() {
            Some(Piece::Joined(text)) => text[last_words(text)..].to_string(),
            _ => String::new(),
        };
        let after = match rest.front() {
            Some(Piece::Joined(text)) => text[..first_words(text)].to_string(),
            _ => String::new(),
        };
        let blank = |text: &str| text.trim().is_empty();
        let pieces_before = out.len() - usize::from(!before.is_empty());
        let pieces_after = rest.len() - usize::from(!after.is_empty());
        let around = |text: &str| format!("{before}{text}{after}");
        let told = |text: &str| -> Vec<String> {
            let text = around(text);
            let mut lines = says(&text, spaces);
            // Empty lines at either end of a file set nothing apart.
            if pieces_after == 0 {
                while lines.last().is_some_and(|l| blank(l)) {
                    lines.pop();
                }
            }
            let start = lines.iter().take_while(|l| pieces_before == 0 && blank(l));
            let start = start.count();
            lines[start..].iter().map(ToString::to_string).collect()
        };
        if told(&yours) == told(&theirs) {
            push_joined(&mut out, &yours);
            continue;
        }
        if let Some(Piece::Joined(text)) = out.last_mut() {
            text.truncate(text.len() - before.len());
        }
        if let Some(Piece::Joined(text)) = rest.front_mut() {
            text.drain(..after.len());
        }
        let some = |p: &Piece| !matches!(p, Piece::Joined(text) if text.is_empty());
        out.retain(some);
        rest.retain(some);
        // With no words between it and another place, it is part of that one.
        match (out.last_mut(), rest.front_mut()) {
            (
                Some(Piece::Clash {
                    yours: a,
                    theirs: b,
                }),
                _,
            ) if blank(&before) => {
                a.push_str(&format!("{before}{yours}"));
                b.push_str(&format!("{before}{theirs}"));
                push_joined(&mut out, &after);
            }
            (
                _,
                Some(Piece::Clash {
                    yours: a,
                    theirs: b,
                }),
            ) if blank(&after) => {
                a.insert_str(0, &format!("{yours}{after}"));
                b.insert_str(0, &format!("{theirs}{after}"));
                push_joined(&mut out, &before);
            }
            _ => out.push(Piece::Clash {
                yours: around(&yours),
                theirs: around(&theirs),
            }),
        }
    }
    out
}

fn push_joined(out: &mut Vec<Piece>, more: &str) {
    if more.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(Piece::Joined(text)) => text.push_str(more),
        _ => out.push(Piece::Joined(more.to_string())),
    }
}

/// Where the last line with words on it starts, or 0.
fn last_words(text: &str) -> usize {
    let mut at = text.len();
    for line in text.split_inclusive('\n').rev() {
        at -= line.len();
        if !line.trim().is_empty() {
            break;
        }
    }
    at
}

/// Where the first line with words on it ends, or the end.
fn first_words(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        at += line.len();
        if !line.trim().is_empty() {
            break;
        }
    }
    at
}

/// The lines of a text, down to what they say in its kind of file.
fn says(text: &str, spaces: Spaces) -> Vec<&str> {
    let mut lines: Vec<&str> = text.lines().map(|l| line_says(l, spaces)).collect();
    if spaces == Spaces::Breaks {
        lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    }
    lines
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
        join_text(base, ours, theirs, Spaces::Breaks)
            .unwrap()
            .unwrap()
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
    fn a_paragraph_break_is_never_dropped_unasked() {
        for (base, ours, theirs) in [
            ("Old\n", "A\nB\n", "A\n\nB\n"),
            ("Old\n", "A\n\nB\n", "A\nB\n"),
            ("Old\n", "A\nB\nC\n", "A\n\nB\nD\n"),
            ("X\nOld\nY\n", "X\nA\nB\nY\n", "X\nA\n\nB\nY\n"),
            ("X\nOld\nY\n", "X\nY\n", "X\n\nY\n"),
            ("Old\r\n", "A\r\nB\r\n", "A\r\n\r\nB\r\n"),
        ] {
            let pieces = joined(base, ours, theirs);
            assert_eq!(all(&pieces, Keep::Yours), ours, "{pieces:?}");
            assert_eq!(all(&pieces, Keep::Theirs), theirs, "{pieces:?}");
            // Each place shows words to choose by.
            for piece in &pieces {
                if let Piece::Clash { yours, theirs } = piece {
                    assert!(!yours.trim().is_empty() && !theirs.trim().is_empty());
                    assert_ne!(says(yours, Spaces::Breaks), says(theirs, Spaces::Breaks));
                }
            }
        }
        // An empty line beside another place is not at the end of the file.
        let theirs = "B\n\nC\nB\r\nC\n";
        let pieces = joined("Old\n", "C\n\nB\n\n\n", theirs);
        let kept = all(&pieces, Keep::Theirs);
        assert_eq!(says(&kept, Spaces::Breaks), says(theirs, Spaces::Breaks));
        // Nothing to ask about: one empty line or two, and how a file ends.
        for (base, ours, theirs) in [
            ("Old\n", "A\n\nB\n", "A\n\n\nB\n"),
            ("Old\n", "A\n", "A\n\n"),
            ("Old\n", "A", "A\n"),
            ("Old\n", "A\nB\n", "A \nB\r\n"),
        ] {
            let pieces = joined(base, ours, theirs);
            assert!(
                pieces.iter().all(|p| matches!(p, Piece::Joined(_))),
                "{pieces:?}"
            );
            assert_eq!(all(&pieces, Keep::Yours), ours);
        }
    }

    #[test]
    fn spaces_are_asked_about_where_they_say_something() {
        let (one, two) = ("```\nA\n\nB\n```\n", "```\nA\n\n\nB\n```\n");
        for (path, ours, theirs) in [
            ("main.typ", one, two),
            ("notes.md", "A\nB\n", "A  \nB\n"),
            ("notes.md", "A\n\nB\n", "A\n\n\nB\n"),
        ] {
            let spaces = spaces_in(path, ours, theirs);
            assert_eq!(spaces, Spaces::Exact);
            let pieces = join_text("Old\n", ours, theirs, spaces).unwrap().unwrap();
            assert!(
                pieces.iter().any(|p| matches!(p, Piece::Clash { .. })),
                "{pieces:?}"
            );
            assert_eq!(all(&pieces, Keep::Yours), ours, "{pieces:?}");
            assert_eq!(all(&pieces, Keep::Theirs), theirs, "{pieces:?}");
        }
        // How lines end says nothing anywhere.
        let pieces = join_text("Old\n", "A\nB\n", "A\r\nB\r\n", Spaces::Exact);
        assert_eq!(pieces.unwrap().unwrap(), [Piece::Joined("A\nB\n".into())]);
        assert_eq!(spaces_in("main.typ", "A\n", "B\n"), Spaces::Breaks);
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
