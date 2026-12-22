//! Making a first copy of a published document on this computer.
//!
//! The copy is put together in a folder of its own beside the one asked
//! for, and only takes that name once it is whole. When anything fails,
//! the folder asked for is as it was.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use git2::build::CheckoutBuilder;
use git2::{AutotagOption, Direction, ErrorCode, FetchOptions, Remote, Repository};

use crate::net::{Job, Login, with_job};
use crate::publish::{PublishError, folder_at};
use crate::{Address, Error, Kind, Result, Versions, refuse};

type Published<T> = std::result::Result<T, PublishError>;

/// Copies the document published at `address`, with all its versions, to
/// `folder`, which must be empty or not there yet. `check` sees the copy
/// before it takes its place, and can turn it down.
pub fn copy_published(
    address: &Address,
    folder: &Path,
    login: Option<&Login>,
    check: impl FnOnce(&Path) -> std::result::Result<(), String>,
) -> Published<()> {
    must_be_empty(folder)?;
    if address.kind == Kind::Folder && Repository::open(folder_at(address)?).is_err() {
        return Err(Error("Nothing has been published to that folder.".into()).into());
    }
    let beside = Beside::new(folder)?;
    fetch_into(&beside.0, address, login)?;
    check(&beside.0)?;
    // Looked at again: a big document can take minutes to arrive.
    must_be_empty(folder)?;
    if folder.exists() {
        // Only ever takes away an empty folder, whatever has changed.
        fs::remove_dir(folder).map_err(Error::from)?;
    }
    fs::rename(&beside.0, folder).map_err(Error::from)?;
    Ok(())
}

fn must_be_empty(folder: &Path) -> Result<()> {
    match fs::read_dir(folder) {
        Ok(mut inside) => match inside.next() {
            None => Ok(()),
            Some(_) => refuse(
                "That folder already has files in it. Choose an empty one, or a new name for one.",
            ),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // A link that leads nowhere is still something in the way.
            if folder.symlink_metadata().is_ok() {
                return refuse("Something with that name is already there. Choose another name.");
            }
            Ok(())
        }
        Err(_) => refuse("There is a file with that name already. Choose another name."),
    }
}

/// The folder a copy is put together in, taken away again unless it has
/// been moved to its place.
struct Beside(PathBuf);

impl Beside {
    fn new(folder: &Path) -> Result<Self> {
        let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
            return refuse("Choose a folder to keep the document in.");
        };
        fs::create_dir_all(parent)?;
        // `create_dir` never takes over a folder that is already there.
        for n in 0..100 {
            let mut temporary = OsString::from(".");
            temporary.push(name);
            temporary.push(format!("-{}-{n}.quoin-tmp", std::process::id()));
            let path = parent.join(temporary);
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        refuse("The folder to keep the document in could not be made.")
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Fills the empty folder `root` with what is published at `address`.
fn fetch_into(root: &Path, address: &Address, login: Option<&Login>) -> Published<()> {
    let versions = Versions::begin(root)?;
    let repo = &versions.repo;
    // A link in someone else's document could lead anywhere on this
    // computer. Here it arrives as a small text file instead.
    repo.config()?
        .open_level(git2::ConfigLevel::Local)?
        .set_bool("core.symlinks", false)?;
    let mut remote = repo.remote("origin", &address.text)?;
    let job = Job::new(address.origin().zip(login.cloned()));
    let branch = with_job(&job, || -> Published<String> {
        remote.connect(Direction::Fetch)?;
        let branch = newest_branch(&remote)?;
        let mut options = FetchOptions::new();
        options.download_tags(AutotagOption::None);
        let spec = format!("+refs/heads/{branch}:refs/remotes/origin/{branch}");
        remote.fetch(&[spec.as_str()], Some(&mut options), None)?;
        let _ = remote.disconnect();
        Ok(branch)
    })
    .map_err(|e| job.failure().unwrap_or(e))?;

    let theirs = repo
        .find_reference(&format!("refs/remotes/origin/{branch}"))?
        .peel_to_commit()?;
    let local = format!("refs/heads/{branch}");
    repo.reference(&local, theirs.id(), true, "quoin: open published document")?;
    repo.set_head(&local)?;
    // The folder is new and empty, so there is nothing here to write over.
    let mut checkout = CheckoutBuilder::new();
    checkout.force();
    repo.checkout_head(Some(&mut checkout))?;
    let empty = repo.find_tree(repo.treebuilder(None)?.write()?)?;
    let diff = repo.diff_tree_to_tree(Some(&empty), Some(&theirs.tree()?), None)?;
    versions.refuse_filters(&versions.changes_in(&diff))?;
    versions.follow("origin", &branch, &branch);
    Ok(())
}

/// The branch to open: the one the server says is its main one, or the only
/// one there is.
fn newest_branch(remote: &Remote<'_>) -> Published<String> {
    let there: Vec<String> = remote
        .list()?
        .iter()
        .filter_map(|head| head.name().strip_prefix("refs/heads/"))
        .map(str::to_string)
        .collect();
    let main = match remote.default_branch() {
        Ok(name) => String::from_utf8_lossy(&name)
            .strip_prefix("refs/heads/")
            .map(str::to_string),
        Err(e) if e.code() == ErrorCode::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    match (main.filter(|m| there.contains(m)), &there[..]) {
        (Some(main), _) => Ok(main),
        (None, [only]) => Ok(only.clone()),
        (None, []) => Err(Error("Nothing has been published there yet.".into()).into()),
        (None, _) => Err(Error(
            "There are several branches there, and the server does not say which is the main one. Set its default branch first.".into(),
        )
        .into()),
    }
}
