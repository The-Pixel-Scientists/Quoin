//! Versions of a document, kept in git (issue #29).
//!
//! A document is a folder, and its versions are ordinary commits in a git
//! repository: the one the folder is already in, or a new one made when
//! the person first asks to keep versions. libgit2 is built in, so git
//! need not be installed. It runs no hooks and no filter programs, so
//! opening a stranger's folder cannot run anything.
//!
//! When the folder is part of a larger repository, only the document's own
//! files are ever saved, listed or put back. Whatever else is changed or
//! staged there is left exactly as it was.

mod address;
mod comments;
mod compare;
mod copy;
mod net;
mod publish;
mod settle;
pub mod words;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use git2::build::CheckoutBuilder;
use git2::{
    AttrCheckFlags, Delta, DiffOptions, ErrorClass, ErrorCode, Index, ObjectFormat, ObjectType,
    Oid, Repository, RepositoryInitOptions, RepositoryOpenFlags, RepositoryState, Signature, Sort,
    Tree,
};
use serde::Serialize;

pub use address::{Address, Kind};
pub use copy::copy_published;
pub use net::Login;
pub use publish::{BroughtIn, Destination, PublishError, Published, Why};
pub use settle::{Clashes, Clashing, Keep, Place, Settled};

/// How many versions a list holds before the person asks for older ones.
pub const PAGE: usize = 50;

/// Where the person's choice to save a version with every save is kept: the
/// repository's own settings, which are never shared.
const ON_SAVE: &str = "quoin.versiononsave";

/// Files no version should hold, for a repository Quoin makes. They go in
/// git's private list, so no new file appears in the person's folder.
const NEVER_KEPT: &str = "\n# Added by Quoin\n.DS_Store\nThumbs.db\ndesktop.ini\n*.quoin-tmp\n";

/// What git's private list of file rules says in a repository Quoin makes.
/// It outranks any `.gitattributes`, which a folder may bring with it and
/// which could otherwise have line endings changed on the way in and out.
const AS_THEY_ARE: &str = "\n# Added by Quoin: files are kept exactly as they are\n* -text -ident -working-tree-encoding\n";

/// The address on versions by someone who has not set git up. `.invalid` is
/// kept free for this, so it can never be somebody's.
const NO_EMAIL: &str = "versions@quoin.invalid";

/// Why something could not be done, in words for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<git2::Error> for Error {
    fn from(e: git2::Error) -> Self {
        let words = match (e.class(), e.code()) {
            (_, ErrorCode::Owner) => {
                "This folder belongs to another account on this computer, so its versions are left alone.".into()
            }
            (ErrorClass::Index | ErrorClass::Os | ErrorClass::Reference, ErrorCode::Locked) => {
                "Another program is using this document's versions. Wait a moment and try again.".into()
            }
            _ if let Some(why) = words::in_git(e.message()) => {
                format!("The versions could not be changed: {why}.")
            }
            _ => format!("Git could not do that: {}.", e.message().trim_end_matches('.')),
        };
        Self(words)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self(words::words(e))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn refuse<T>(why: &str) -> Result<T> {
    Err(Error(why.into()))
}

/// What happened to one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Changed,
    Removed,
}

/// One file that differs between two versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// Relative to the document folder, with forward slashes.
    pub path: String,
    pub kind: ChangeKind,
}

/// One saved version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// Git's name for it.
    pub id: String,
    /// The first line of what the person wrote about it.
    pub note: String,
    pub author: String,
    /// Seconds since 1970.
    pub at: i64,
}

/// Some versions, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionList {
    pub versions: Vec<Version>,
    /// Whether there are older ones.
    pub more: bool,
}

/// What keeping versions of a folder would take in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FolderSize {
    pub files: usize,
    pub bytes: u64,
}

/// What putting a version back did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    /// Files written or removed.
    pub files: Vec<String>,
    /// The version saved first, if anything had changed since the last one.
    pub saved_first: Option<Version>,
}

/// The files and size of a folder, without git's own. Stops counting at
/// 20,000 files, which no document has.
pub fn folder_size(root: &Path) -> FolderSize {
    fn walk(dir: &Path, depth: usize, out: &mut FolderSize) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if out.files >= 20_000 {
                return;
            }
            // Links are kept as links, so what they lead to is not counted.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if entry.file_name() != ".git" && depth < 32 {
                    walk(&entry.path(), depth + 1, out);
                }
            } else {
                out.files += 1;
                out.bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    let mut out = FolderSize::default();
    walk(root, 0, &mut out);
    out
}

/// The name in `config`, if one is set.
fn name_in(config: &git2::Config) -> Option<String> {
    let name = config.get_string("user.name").ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The name this computer's git is set up to use, if it is.
pub fn default_author() -> Option<String> {
    name_in(&git2::Config::open_default().ok()?)
}

/// The versions of one document folder.
pub struct Versions {
    repo: Repository,
    /// The document folder within the repository, with forward slashes;
    /// empty when they are the same folder.
    prefix: String,
}

impl Versions {
    /// The versions of the document in `root`, or nothing if none are kept.
    pub fn open(root: &Path) -> Result<Option<Self>> {
        let repo = match Repository::open_ext(
            root,
            RepositoryOpenFlags::empty(),
            std::iter::empty::<&std::ffi::OsStr>(),
        ) {
            Ok(repo) => repo,
            Err(e) if e.code() == ErrorCode::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let Some(work) = repo.workdir() else {
            return Ok(None);
        };
        let inner = fs::canonicalize(root)?;
        let outer = fs::canonicalize(work)?;
        let Ok(rel) = inner.strip_prefix(&outer) else {
            return Ok(None);
        };
        let parts: Vec<_> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect();
        let prefix = parts.join("/");
        // A larger repository that ignores this folder does not keep it.
        if !prefix.is_empty() && repo.is_path_ignored(Path::new(&format!("{prefix}/")))? {
            return Ok(None);
        }
        Ok(Some(Self { repo, prefix }))
    }

    /// Starts keeping versions of the document in `root`.
    pub fn start(root: &Path) -> Result<Self> {
        match Self::open(root)? {
            Some(found) => Ok(found),
            None => Self::begin(root),
        }
    }

    /// Makes the repository versions are kept in, in `root` itself.
    pub(crate) fn begin(root: &Path) -> Result<Self> {
        Self::make(root, false)
    }

    /// Takes on the versions that came to `root` with a document (#279): what
    /// they hold is there, and every setting is made here.
    pub fn adopt(root: &Path) -> Result<Self> {
        let made = Self::make(root, true)?;
        {
            let last = made.repo.head()?.peel_to_tree()?;
            let mut index = made.repo.index()?;
            index.read_tree(&last)?;
            index.write()?;
        }
        Ok(made)
    }

    fn make(root: &Path, there: bool) -> Result<Self> {
        let mut options = RepositoryInitOptions::new();
        options
            .initial_head("main")?
            .no_reinit(!there)
            .mkdir(false)
            // The computer's own git templates may carry hooks; leave them.
            .external_template(false);
        let repo = Repository::init_opts(root, &options)?;
        // Every version holds the files exactly as they are, whatever this
        // computer's git does with line endings. A repository made elsewhere
        // keeps its own rules, since other people's git follows them too.
        let mut config = repo.config()?.open_level(git2::ConfigLevel::Local)?;
        config.set_bool("core.autocrlf", false)?;
        // Without this, on Windows, a document deep in other folders cannot
        // be saved as a version once a file's whole path passes 260 letters.
        config.set_bool("core.longpaths", true)?;
        let info = repo.path().join("info");
        fs::create_dir_all(&info)?;
        for (list, rules) in [("exclude", NEVER_KEPT), ("attributes", AS_THEY_ARE)] {
            let list = info.join(list);
            let mut text = fs::read_to_string(&list).unwrap_or_default();
            text.push_str(rules);
            fs::write(&list, text)?;
        }
        Ok(Self {
            repo,
            prefix: String::new(),
        })
    }

    /// The larger repository's folder, when the document is only part of it.
    pub fn larger_folder(&self) -> Option<PathBuf> {
        if self.prefix.is_empty() {
            return None;
        }
        self.repo.workdir().map(Path::to_path_buf)
    }

    /// The name git is set up to put on versions, if it is.
    pub fn git_author(&self) -> Option<String> {
        name_in(&self.repo.config().ok()?)
    }

    /// Whether each save should also save a version.
    pub fn on_save(&self) -> bool {
        self.repo
            .config()
            .and_then(|c| c.get_bool(ON_SAVE))
            .unwrap_or(false)
    }

    pub fn set_on_save(&self, on: bool) -> Result<()> {
        let config = self.repo.config()?;
        config
            .open_level(git2::ConfigLevel::Local)?
            .set_bool(ON_SAVE, on)?;
        Ok(())
    }

    /// What has changed in the document since its last version.
    pub fn changes(&self) -> Result<Vec<Change>> {
        let head = self.head_tree()?;
        let mut options = self.workdir_options()?;
        let diff = self
            .repo
            .diff_tree_to_workdir(head.as_ref(), Some(&mut options))?;
        Ok(self.changes_in(&diff))
    }

    /// Saves everything in the document as a new version. Answers nothing
    /// when nothing has changed. With an empty `note`, the version says
    /// which files changed. `author` is used when git has no name set.
    pub fn save(&self, note: &str, author: &str) -> Result<Option<Version>> {
        self.ready()?;
        let changes = self.changes()?;
        if changes.is_empty() {
            return Ok(None);
        }
        self.refuse_filters(&changes)?;

        // The new tree is worked out in memory from the last version plus
        // this folder, so work staged elsewhere stays out of it.
        let work = Repository::open(self.repo.path())?;
        let mut index = Index::new()?;
        if let Some(tree) = self.head_tree()? {
            index.read_tree(&tree)?;
        }
        work.set_index(&mut index)?;
        self.take_in(&mut index, &changes)?;
        let tree = index.write_tree_to(&self.repo)?;

        let note = note.trim();
        let note = if note.is_empty() {
            describe(&changes)
        } else {
            note.to_string()
        };
        let version = self.commit(tree, &note, author)?;

        // The person's own index takes in the same files, so git shows the
        // folder as unchanged.
        let mut real = self.repo.index()?;
        let mut options = self.workdir_options()?;
        let diff = self
            .repo
            .diff_index_to_workdir(Some(&real), Some(&mut options))?;
        self.take_in(&mut real, &self.changes_in(&diff))?;
        real.write()?;
        Ok(Some(version))
    }

    /// Versions of this document, newest first, from after `after` (a
    /// version's id) or from the newest.
    pub fn list(&self, after: Option<&str>, limit: usize) -> Result<VersionList> {
        let mut out = VersionList {
            versions: Vec::new(),
            more: false,
        };
        let Some(head) = self.head()? else {
            return Ok(out);
        };
        let mut walk = self.repo.revwalk()?;
        walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
        walk.push(head)?;
        let after = after.map(parse_id).transpose()?;
        let mut started = after.is_none();
        for id in walk {
            let id = id?;
            if !started {
                started = Some(id) == after;
                continue;
            }
            let commit = self.repo.find_commit(id)?;
            if !self.touches(&commit)? {
                continue;
            }
            if out.versions.len() == limit {
                out.more = true;
                break;
            }
            out.versions.push(version_of(&commit));
        }
        Ok(out)
    }

    /// Puts the document back to how it was in version `id`, as a new
    /// version on top. Anything not yet in a version is saved as one first,
    /// so nothing is lost and going back can itself be undone.
    pub fn restore(&self, id: &str, author: &str) -> Result<Restored> {
        self.ready()?;
        let commit = self.repo.find_commit(parse_id(id)?)?;
        let Some(theirs) = self.document_tree(&commit.tree()?)? else {
            return refuse("The document is not in that version.");
        };
        let saved_first = self.save("", author)?;
        let Some(head) = self.head_tree()? else {
            return refuse("There are no versions to go back to.");
        };
        let target = self.with_document(&head, theirs)?;
        let mut options = self.diff_options()?;
        let diff = self
            .repo
            .diff_tree_to_tree(Some(&head), Some(&target), Some(&mut options))?;
        let changes = self.changes_in(&diff);
        if changes.is_empty() {
            return Ok(Restored {
                files: Vec::new(),
                saved_first,
            });
        }
        self.refuse_filters(&changes)?;
        self.keep_ignored(&changes)?;
        let note = format!("Went back to: {}", version_of(&commit).note);
        self.move_folder(&head, &target, &changes, || {
            self.commit(target.id(), &note, author).map(drop)
        })?;
        Ok(Restored {
            files: changes.into_iter().map(|c| c.path).collect(),
            saved_first,
        })
    }

    /// Makes the folder match `to`, then has `record` note it as the newest
    /// version. The folder must match `from`, which is the newest version
    /// now, and `changes` is what differs between the two. When any of it
    /// fails, the folder goes back to `from`, and the reason says so.
    pub(crate) fn move_folder(
        &self,
        from: &Tree<'_>,
        to: &Tree<'_>,
        changes: &[Change],
        record: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let mut checkout = CheckoutBuilder::new();
        // Safe, not forced: a file another program has just written is in
        // no version, so it stops here before anything is touched.
        checkout.safe().disable_pathspec_match(true);
        if !self.prefix.is_empty() {
            checkout.path(&self.prefix)?;
        }
        let why = match self.repo.checkout_tree(to.as_object(), Some(&mut checkout)) {
            Ok(()) => match record() {
                Ok(()) => return Ok(()),
                Err(why) => why,
            },
            Err(e) if e.code() == ErrorCode::Conflict => {
                return refuse(
                    "Another program changed a file here at the same moment, so nothing was done. Try again.",
                );
            }
            Err(e) => e.into(),
        };
        if self.put_back(from, changes).is_ok() && self.changes().is_ok_and(|c| c.is_empty()) {
            return Err(Error(format!("{why} The document is as it was.")));
        }
        let left: Vec<String> = self
            .changes()
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.path)
            .collect();
        Err(Error(format!(
            "{why} Some files could not be put back as they were{}{}. Your latest version holds them all: go back to it once the cause is dealt with.",
            if left.is_empty() { "" } else { ": " },
            left.join(", ")
        )))
    }

    /// Writes the files in `changes` again as they are in `from`.
    fn put_back(&self, from: &Tree<'_>, changes: &[Change]) -> Result<()> {
        let mut checkout = CheckoutBuilder::new();
        checkout.force().disable_pathspec_match(true);
        for change in changes {
            let path = self.in_repo(&change.path);
            if change.kind == ChangeKind::Added {
                // It was not in the folder before, so it only came with this.
                if let Some(work) = self.repo.workdir() {
                    let _ = fs::remove_file(work.join(&path));
                }
            }
            checkout.path(path)?;
        }
        Ok(self
            .repo
            .checkout_tree(from.as_object(), Some(&mut checkout))?)
    }

    /// The newest version's commit, or nothing before the first.
    fn head(&self) -> Result<Option<Oid>> {
        match self.repo.head() {
            Ok(head) => Ok(Some(head.peel_to_commit()?.id())),
            Err(e) if matches!(e.code(), ErrorCode::UnbornBranch | ErrorCode::NotFound) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn head_tree(&self) -> Result<Option<Tree<'_>>> {
        Ok(match self.head()? {
            Some(id) => Some(self.repo.find_commit(id)?.tree()?),
            None => None,
        })
    }

    /// Refuses to touch a repository another tool is part way through.
    fn ready(&self) -> Result<()> {
        if self.repo.state() != RepositoryState::Clean || self.repo.index()?.has_conflicts() {
            return refuse(
                "A git merge or rebase is part way through in this folder. Finish or cancel it in the program you started it with first.",
            );
        }
        if self.repo.head_detached().unwrap_or(false) {
            return refuse(
                "Another git program has this folder on an older commit, not on a branch. Switch back to a branch there first.",
            );
        }
        Ok(())
    }

    /// Git LFS and other filters need programs Quoin does not run. Saving
    /// without them would store the wrong thing, so it stops instead.
    fn refuse_filters(&self, changes: &[Change]) -> Result<()> {
        for change in changes {
            let path = self.in_repo(&change.path);
            let filter =
                self.repo
                    .get_attr(Path::new(&path), "filter", AttrCheckFlags::FILE_THEN_INDEX)?;
            if let Some(filter) = filter {
                return Err(Error(format!(
                    "{} is kept with a git add-on called {filter}, which Quoin cannot use yet. Save this version with your git program instead.",
                    change.path
                )));
            }
        }
        Ok(())
    }

    /// An ignored file is in no version, so writing over it would lose it.
    fn keep_ignored(&self, changes: &[Change]) -> Result<()> {
        for change in changes.iter().filter(|c| c.kind == ChangeKind::Added) {
            let path = PathBuf::from(self.in_repo(&change.path));
            let on_disk = self.repo.workdir().map(|w| w.join(&path));
            if on_disk.is_some_and(|p| p.symlink_metadata().is_ok())
                && self.repo.is_path_ignored(&path)?
            {
                return Err(Error(format!(
                    "That version has its own {}, and the one in the folder now is in no version. Move or rename it first, so it is not lost.",
                    change.path
                )));
            }
        }
        Ok(())
    }

    fn in_repo(&self, path: &str) -> String {
        if self.prefix.is_empty() {
            path.to_string()
        } else {
            format!("{}/{path}", self.prefix)
        }
    }

    /// Takes changed files from the folder into `index`.
    fn take_in(&self, index: &mut Index, changes: &[Change]) -> Result<()> {
        for change in changes {
            let path = self.in_repo(&change.path);
            match change.kind {
                ChangeKind::Removed => index.remove_path(Path::new(&path))?,
                _ => index.add_path(Path::new(&path))?,
            }
        }
        Ok(())
    }

    fn commit(&self, tree: Oid, note: &str, author: &str) -> Result<Version> {
        let tree = self.repo.find_tree(tree)?;
        let parent = match self.head()? {
            Some(id) => Some(self.repo.find_commit(id)?),
            None => None,
        };
        let parents: Vec<_> = parent.iter().collect();
        let who = self.signature(author)?;
        let id = self
            .repo
            .commit(Some("HEAD"), &who, &who, note, &tree, &parents)?;
        Ok(version_of(&self.repo.find_commit(id)?))
    }

    /// Git's own name and email when set; otherwise the name given, with an
    /// address that cannot be real, since git insists on one and asking for
    /// it just to keep versions is too much.
    fn signature(&self, author: &str) -> Result<Signature<'static>> {
        if let Ok(own) = self.repo.signature() {
            return Ok(own.to_owned());
        }
        let name = self.git_author().unwrap_or_else(|| author.to_string());
        let name: String = name
            .chars()
            .filter(|c| !matches!(c, '<' | '>') && !c.is_control())
            .collect();
        let name = name.trim();
        let name = if name.is_empty() { "Someone" } else { name };
        let email = self
            .repo
            .config()
            .and_then(|c| c.get_string("user.email"))
            .ok()
            .filter(|e| !e.trim().is_empty());
        Ok(Signature::now(name, email.as_deref().unwrap_or(NO_EMAIL))?)
    }

    fn diff_options(&self) -> Result<DiffOptions> {
        let mut options = DiffOptions::new();
        options.disable_pathspec_match(true);
        if !self.prefix.is_empty() {
            options.pathspec(&self.prefix)?;
        }
        Ok(options)
    }

    fn workdir_options(&self) -> Result<DiffOptions> {
        let mut options = self.diff_options()?;
        options
            .include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_typechange(true);
        Ok(options)
    }

    fn changes_in(&self, diff: &git2::Diff<'_>) -> Vec<Change> {
        let mut out: Vec<Change> = diff
            .deltas()
            .filter_map(|d| {
                let kind = match d.status() {
                    Delta::Added | Delta::Untracked => ChangeKind::Added,
                    Delta::Deleted => ChangeKind::Removed,
                    Delta::Unmodified | Delta::Ignored | Delta::Unreadable => return None,
                    _ => ChangeKind::Changed,
                };
                let path = d.new_file().path().or_else(|| d.old_file().path())?;
                let path = path.to_string_lossy().replace('\\', "/");
                let path = match self.prefix.as_str() {
                    "" => path,
                    prefix => path.strip_prefix(prefix)?.strip_prefix('/')?.to_string(),
                };
                // Not a save in progress, nor another repository inside this
                // one, which git lists as a folder.
                (!path.ends_with(".quoin-tmp") && !path.ends_with('/'))
                    .then_some(Change { path, kind })
            })
            .collect();
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out
    }

    /// The document's own folder in a version's tree.
    fn document_tree(&self, tree: &Tree<'_>) -> Result<Option<Oid>> {
        if self.prefix.is_empty() {
            return Ok(Some(tree.id()));
        }
        match tree.get_path(Path::new(&self.prefix)) {
            Ok(entry) if entry.kind() == Some(ObjectType::Tree) => Ok(Some(entry.id())),
            Ok(_) => Ok(None),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// `tree` with the document's folder replaced by the tree `document`.
    fn with_document(&self, tree: &Tree<'_>, document: Oid) -> Result<Tree<'_>> {
        let mut id = document;
        let parts: Vec<&str> = self.prefix.split('/').filter(|p| !p.is_empty()).collect();
        for depth in (0..parts.len()).rev() {
            let above = if depth == 0 {
                Some(self.repo.find_tree(tree.id())?)
            } else {
                match tree.get_path(Path::new(&parts[..depth].join("/"))) {
                    Ok(entry) => Some(self.repo.find_tree(entry.id())?),
                    Err(e) if e.code() == ErrorCode::NotFound => None,
                    Err(e) => return Err(e.into()),
                }
            };
            let mut builder = self.repo.treebuilder(above.as_ref())?;
            builder.insert(parts[depth], id, 0o040000)?;
            id = builder.write()?;
        }
        Ok(self.repo.find_tree(id)?)
    }

    /// Whether a commit changed this document. In a repository of its own
    /// every commit counts; in a larger one, those that left the folder as
    /// one of their parents had it do not.
    fn touches(&self, commit: &git2::Commit<'_>) -> Result<bool> {
        if self.prefix.is_empty() {
            return Ok(true);
        }
        let Some(own) = self.document_tree(&commit.tree()?)? else {
            return Ok(false);
        };
        for parent in commit.parents() {
            if self.document_tree(&parent.tree()?)? == Some(own) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn parse_id(id: &str) -> Result<Oid> {
    let format = match id.len() {
        40 => Some(ObjectFormat::Sha1),
        64 => Some(ObjectFormat::Sha256),
        _ => None,
    };
    if let Some(Ok(oid)) = format.map(|f| Oid::from_str_ext(id, f)) {
        return Ok(oid);
    }
    refuse("That is not one of this document's versions.")
}

fn version_of(commit: &git2::Commit<'_>) -> Version {
    let message = String::from_utf8_lossy(commit.message_bytes());
    let author = commit.author();
    Version {
        id: commit.id().to_string(),
        note: message
            .trim_start()
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
        author: String::from_utf8_lossy(author.name_bytes()).into_owned(),
        at: author.when().seconds(),
    }
}

/// What to call a version nobody described.
fn describe(changes: &[Change]) -> String {
    let word = |k: ChangeKind| match k {
        ChangeKind::Added => "Added",
        ChangeKind::Changed => "Changed",
        ChangeKind::Removed => "Removed",
    };
    match changes {
        [only] => format!("{} {}", word(only.kind), only.path),
        [first, second] if first.kind == second.kind => {
            format!("{} {} and {}", word(first.kind), first.path, second.path)
        }
        [first, rest @ ..] => {
            let kind = if rest.iter().all(|c| c.kind == first.kind) {
                word(first.kind)
            } else {
                "Changed"
            };
            format!("{kind} {} files", changes.len())
        }
        [] => "No changes".into(),
    }
}
