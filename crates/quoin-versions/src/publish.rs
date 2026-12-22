//! Publishing versions to a git remote, and bringing in the versions
//! other people have published there.
//!
//! Nothing is ever forced: when the published copy has versions this one
//! does not, publishing stops and says so. Bringing them in joins the two
//! when no words clash, and otherwise leaves the document as it was.

use std::fmt;
use std::path::PathBuf;

use git2::{
    BranchType, Commit, ErrorCode, FetchOptions, Oid, PushOptions, RemoteCallbacks, Repository,
    RepositoryInitOptions, Tree,
};
use serde::Serialize;

use crate::net::{Job, Login, with_job};
use crate::{Address, Error, Kind, Result, Versions, refuse};

/// What would let publishing go ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// An access token, or a better one.
    Token,
    /// Bringing in what others have published first.
    Behind,
    /// Settling what both have changed: see [`Versions::clashes`].
    Clash,
    /// Whatever the message says.
    Other,
}

/// Why publishing did not happen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishError {
    pub why: Why,
    pub message: String,
}

impl fmt::Display for PublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PublishError {}

impl From<Error> for PublishError {
    fn from(e: Error) -> Self {
        Self {
            why: Why::Other,
            message: e.0,
        }
    }
}

impl From<String> for PublishError {
    fn from(message: String) -> Self {
        Error(message).into()
    }
}

impl From<git2::Error> for PublishError {
    fn from(e: git2::Error) -> Self {
        Error::from(e).into()
    }
}

/// Where this document is published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Destination {
    pub address: String,
    pub kind: Kind,
    /// Versions saved since the last time it was published, or nothing if
    /// it never has been from here.
    pub waiting: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Published {
    /// Whether there was anything new to send.
    pub sent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BroughtIn {
    /// How many versions came in.
    pub versions: usize,
    /// Files that changed in the folder.
    pub files: Vec<String>,
}

impl Versions {
    /// Where the document is published, or nothing when that is not set.
    pub fn destination(&self) -> Result<Option<Destination>> {
        let Some(name) = self.remote_name()? else {
            return Ok(None);
        };
        let text = self.remote_address(&name)?;
        // An address Quoin would not use is still shown, without any
        // password in it, so the person can put it right.
        let (address, kind) = match Address::parse(&text) {
            Ok(a) => (a.text, a.kind),
            Err(_) => (without_password(&text), Kind::Web),
        };
        let waiting = match (self.head()?, self.published_tip(&name)?) {
            (Some(ours), Some(theirs)) => Some(self.repo.graph_ahead_behind(ours, theirs)?.0),
            _ => None,
        };
        Ok(Some(Destination {
            address,
            kind,
            waiting,
        }))
    }

    /// Sets where the document is published. An empty folder becomes a
    /// repository to publish to.
    pub fn set_destination(&self, text: &str) -> Result<Address> {
        let address = Address::parse(text)?;
        if address.kind == Kind::Folder {
            self.ready_folder(&address)?;
        }
        match self.remote_name()? {
            Some(name) => {
                if self.remote_address(&name)? == address.text {
                    return Ok(address);
                }
                self.repo.remote_set_url(&name, &address.text)?;
                if self.repo.find_remote(&name)?.pushurl_bytes().is_some() {
                    self.repo.remote_set_pushurl(&name, None)?;
                }
                // What the old place had says nothing about the new one.
                if let Some(mut old) = self.published_reference(&name)? {
                    old.delete()?;
                }
            }
            None => {
                self.repo.remote("origin", &address.text)?;
            }
        }
        Ok(address)
    }

    /// Sends every version not yet there to the remote.
    pub fn publish(&self, login: Option<&Login>) -> std::result::Result<Published, PublishError> {
        let (name, branch, job) = self.prepare(login)?;
        let Some(ours) = self.head()? else {
            return Err(Error("Save a version first, then publish it.".into()).into());
        };
        let target = self.published_branch(&name, &branch);
        let before = self.published_tip(&name)?;
        let refusal = std::cell::RefCell::new(None::<String>);
        let mut callbacks = RemoteCallbacks::new();
        callbacks.push_update_reference(|_, status| {
            if let Some(status) = status {
                refusal.replace(Some(status.to_string()));
            }
            Ok(())
        });
        let mut options = PushOptions::new();
        options.remote_callbacks(callbacks);
        let mut remote = self.repo.find_remote(&name)?;
        let spec = format!("refs/heads/{branch}:refs/heads/{target}");
        let done = with_job(&job, || {
            let done = remote.push(&[spec.as_str()], Some(&mut options));
            let _ = remote.disconnect();
            done
        });
        drop(options);
        let behind = || {
            PublishError {
            why: Why::Behind,
            message: "The published copy has versions this one does not. Bring them in first, then publish.".into(),
        }
        };
        if let Err(e) = done {
            return Err(match job.failure() {
                Some(failure) => failure,
                None if e.code() == ErrorCode::NotFastForward => behind(),
                None => e.into(),
            });
        }
        if let Some(status) = refusal.into_inner() {
            let same = |s: &str| status.to_lowercase().contains(s);
            if same("non-fast-forward") || same("fetch first") || same("stale info") {
                return Err(behind());
            }
            return Err(Error(format!(
                "The server would not take these versions. It said: {status}"
            ))
            .into());
        }
        self.follow(&name, &branch, &target);
        Ok(Published {
            sent: before != Some(ours),
        })
    }

    /// Fetches what other people have published, and then does
    /// [`Self::join_published`].
    pub fn bring_in(
        &self,
        login: Option<&Login>,
        author: &str,
    ) -> std::result::Result<BroughtIn, PublishError> {
        self.fetch(login)?;
        self.join_published(author)
    }

    /// Fetches what other people have published, changing nothing in the
    /// folder.
    pub fn fetch(&self, login: Option<&Login>) -> std::result::Result<(), PublishError> {
        if self.larger_folder().is_some() {
            return Err(Error(
                "This document is part of a larger git repository, so bringing in versions would change files outside it. Use your git program for that.".into(),
            )
            .into());
        }
        let (name, branch, job) = self.prepare(login)?;
        let mut options = FetchOptions::new();
        options.download_tags(git2::AutotagOption::None);
        // A remote can have one address to send to and another to fetch from.
        // The one that was shown and checked is the one to use, and the
        // access token was given for no other.
        let mut remote = self.repo.remote_anonymous(&self.remote_address(&name)?)?;
        let target = self.published_branch(&name, &branch);
        let spec = format!("+refs/heads/{target}:refs/remotes/{name}/{target}");
        with_job(&job, || {
            let done = remote.fetch(&[spec.as_str()], Some(&mut options), None);
            let _ = remote.disconnect();
            done
        })
        .map_err(|e| job.failure().unwrap_or_else(|| e.into()))
    }

    /// Adds the versions fetched last to this copy. Changes not yet in a
    /// version are saved as one first. When the two copies change the same
    /// lines, nothing is changed and the message names the files.
    pub fn join_published(&self, author: &str) -> std::result::Result<BroughtIn, PublishError> {
        self.ready()?;
        let Some(name) = self.remote_name()? else {
            return Err(Error("Say where to publish first.".into()).into());
        };
        let nothing = BroughtIn {
            versions: 0,
            files: Vec::new(),
        };
        let Some(theirs) = self.published_tip(&name)? else {
            return Ok(nothing);
        };
        self.save("", author)?;
        let Some(ours) = self.head()? else {
            return Err(Error("Save a version first.".into()).into());
        };
        let (_, versions) = self.repo.graph_ahead_behind(ours, theirs)?;
        if versions == 0 {
            return Ok(nothing);
        }
        self.join(ours, theirs, author)
    }

    /// Makes the document hold both `ours` and `theirs`.
    fn join(
        &self,
        ours: Oid,
        theirs: Oid,
        author: &str,
    ) -> std::result::Result<BroughtIn, PublishError> {
        let mine = self.repo.find_commit(ours)?;
        let other = self.repo.find_commit(theirs)?;
        let tree = match self.repo.merge_base(ours, theirs) {
            Ok(base) if base == ours => other.tree()?,
            Ok(_) => match self.join_trees(&mine, &other)? {
                Ok(tree) => tree,
                Err(files) => {
                    return Err(PublishError {
                        why: Why::Clash,
                        message: format!(
                            "You and someone else have both changed the same words in {}. Your document is as you left it.",
                            files.join(", ")
                        ),
                    });
                }
            },
            Err(e) if e.code() == ErrorCode::NotFound => {
                return Err(Error(
                    "The published copy began as a different document, so the two cannot be joined. Publish to an address of its own instead.".into(),
                )
                .into());
            }
            Err(e) => return Err(e.into()),
        };
        self.bring(&mine, &other, &tree, author)
    }

    /// Moves the document on to `tree`, which holds both `mine`, its newest
    /// version, and `other`.
    pub(crate) fn bring(
        &self,
        mine: &Commit<'_>,
        other: &Commit<'_>,
        tree: &Tree<'_>,
        author: &str,
    ) -> std::result::Result<BroughtIn, PublishError> {
        let branch = self.branch()?;
        let (_, versions) = self.repo.graph_ahead_behind(mine.id(), other.id())?;
        let only_theirs = self.repo.merge_base(mine.id(), other.id())? == mine.id();
        let before = mine.tree()?;
        let diff = self
            .repo
            .diff_tree_to_tree(Some(&before), Some(tree), None)?;
        let changes = self.changes_in(&diff);
        self.refuse_filters(&changes)?;
        self.keep_ignored(&changes)?;
        self.move_folder(&before, tree, &changes, || {
            if only_theirs {
                self.repo
                    .find_reference(&format!("refs/heads/{branch}"))?
                    .set_target(other.id(), "quoin: bring in published versions")?;
            } else {
                let who = self.signature(author)?;
                self.repo.commit(
                    Some("HEAD"),
                    &who,
                    &who,
                    "Brought in published versions",
                    tree,
                    &[mine, other],
                )?;
            }
            Ok(())
        })?;
        if let Some(name) = self.remote_name()? {
            self.follow(&name, &branch, &self.published_branch(&name, &branch));
        }
        Ok(BroughtIn {
            versions,
            files: changes.into_iter().map(|c| c.path).collect(),
        })
    }

    /// The newest version here and the newest known to be published.
    pub(crate) fn both_tips(&self) -> Result<(Oid, Oid)> {
        let theirs = match self.remote_name()? {
            Some(name) => self.published_tip(&name)?,
            None => None,
        };
        match (self.head()?, theirs) {
            (Some(ours), Some(theirs)) => Ok((ours, theirs)),
            _ => refuse("There are no published versions to bring in."),
        }
    }

    /// The remote, the branch, and a job that may use `login` on the
    /// remote's own site only.
    fn prepare(
        &self,
        login: Option<&Login>,
    ) -> std::result::Result<(String, String, std::sync::Arc<Job>), PublishError> {
        let Some(name) = self.remote_name()? else {
            return Err(Error("Say where to publish first.".into()).into());
        };
        let address = Address::parse(&self.remote_address(&name)?)?;
        let branch = self.branch()?;
        let login = address.origin().zip(login.cloned());
        Ok((name, branch, Job::new(login)))
    }

    /// The branch versions are saved on.
    fn branch(&self) -> Result<String> {
        if self.repo.head_detached().unwrap_or(false) {
            return refuse(
                "Another git program has this folder on an older commit, not on a branch. Switch back to a branch there first.",
            );
        }
        let head = self.repo.find_reference("HEAD")?;
        let target = head.symbolic_target()?.unwrap_or("refs/heads/main");
        Ok(target
            .strip_prefix("refs/heads/")
            .unwrap_or(target)
            .to_string())
    }

    /// The remote the branch follows, or `origin`, or the only one.
    fn remote_name(&self) -> Result<Option<String>> {
        let branch = self.branch()?;
        let config = self.repo.config()?;
        let names = self.repo.remotes()?;
        let names: Vec<&str> = names.iter().flatten().collect();
        let followed = config
            .get_string(&format!("branch.{branch}.remote"))
            .ok()
            .filter(|n| names.contains(&n.as_str()));
        Ok(followed
            .or_else(|| names.contains(&"origin").then(|| "origin".to_string()))
            .or_else(|| match names[..] {
                [only] => Some(only.to_string()),
                _ => None,
            }))
    }

    fn remote_address(&self, name: &str) -> Result<String> {
        let remote = self.repo.find_remote(name)?;
        let bytes = remote.pushurl_bytes().unwrap_or(remote.url_bytes());
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    /// The branch over there, usually of the same name.
    fn published_branch(&self, remote: &str, branch: &str) -> String {
        let read = |key: &str| {
            self.repo
                .config()
                .and_then(|c| c.get_string(&format!("branch.{branch}.{key}")))
                .ok()
        };
        read("merge")
            .filter(|_| read("remote").as_deref() == Some(remote))
            .and_then(|m| m.strip_prefix("refs/heads/").map(str::to_string))
            .unwrap_or_else(|| branch.to_string())
    }

    fn published_reference(&self, remote: &str) -> Result<Option<git2::Reference<'_>>> {
        let target = self.published_branch(remote, &self.branch()?);
        match self
            .repo
            .find_reference(&format!("refs/remotes/{remote}/{target}"))
        {
            Ok(r) => Ok(Some(r)),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The newest version known to be published.
    fn published_tip(&self, remote: &str) -> Result<Option<Oid>> {
        Ok(self
            .published_reference(remote)?
            .and_then(|r| r.peel_to_commit().ok())
            .map(|c| c.id()))
    }

    /// Notes that the branch goes with the one over there, as `git push -u`
    /// does. Only a convenience, so a failure does not matter.
    pub(crate) fn follow(&self, remote: &str, branch: &str, target: &str) {
        if let Ok(mut local) = self.repo.find_branch(branch, BranchType::Local)
            && local.upstream().is_err()
        {
            let _ = local.set_upstream(Some(&format!("{remote}/{target}")));
        }
    }

    /// Checks a folder to publish to, making a repository in an empty one.
    fn ready_folder(&self, address: &Address) -> Result<()> {
        let path = folder_at(address)?;
        if !path.is_dir() {
            return refuse(
                "There is no folder there. Make an empty one first, then publish to it.",
            );
        }
        if let Ok(there) = Repository::open(&path) {
            if there.is_bare() {
                return Ok(());
            }
            return refuse(
                "Someone works in that folder. Choose an empty folder to publish to instead.",
            );
        }
        if std::fs::read_dir(&path)?.next().is_some() {
            return refuse("That folder already has files in it. Choose an empty one.");
        }
        let mut options = RepositoryInitOptions::new();
        options
            .bare(true)
            .initial_head(&self.branch()?)?
            .external_template(false);
        Repository::init_opts(&path, &options)?;
        Ok(())
    }
}

/// The folder an address of that kind names.
pub(crate) fn folder_at(address: &Address) -> Result<PathBuf> {
    match url::Url::parse(&address.text) {
        Ok(url) if url.scheme() == "file" => url
            .to_file_path()
            .map_err(|()| Error("That folder's address cannot be read.".into())),
        _ => Ok(PathBuf::from(&address.text)),
    }
}

/// An address with any password taken out, for showing.
fn without_password(text: &str) -> String {
    match url::Url::parse(text) {
        Ok(mut url) if url.password().is_some() => {
            let _ = url.set_password(None);
            url.to_string()
        }
        _ => text.to_string(),
    }
}
