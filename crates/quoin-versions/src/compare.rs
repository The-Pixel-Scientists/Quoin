//! Reading older versions without going back to them (issue #40).

use std::path::Path;

use git2::{ErrorCode, ObjectType, Tree};

use crate::{Change, Result, Versions, parse_id, refuse};

/// Folders in folders, at most. Deeper than this is not a document.
const DEEPEST: usize = 64;

impl Versions {
    /// The files that differ from version `from` to version `to`, or to the
    /// folder as it is now.
    pub fn difference(&self, from: &str, to: Option<&str>) -> Result<Vec<Change>> {
        let from = self.tree(from)?;
        let diff = match to {
            Some(to) => {
                let to = self.tree(to)?;
                let mut options = self.diff_options()?;
                self.repo
                    .diff_tree_to_tree(Some(&from), Some(&to), Some(&mut options))?
            }
            None => {
                let mut options = self.workdir_options()?;
                self.repo
                    .diff_tree_to_workdir(Some(&from), Some(&mut options))?
            }
        };
        Ok(self.changes_in(&diff))
    }

    /// One file of a version, or nothing when it was not there.
    pub fn file(&self, id: &str, path: &str) -> Result<Option<Vec<u8>>> {
        let Some(own) = self.document_tree(&self.tree(id)?)? else {
            return Ok(None);
        };
        match self.repo.find_tree(own)?.get_path(Path::new(path)) {
            Ok(entry) if entry.kind() == Some(ObjectType::Blob) => {
                Ok(Some(self.repo.find_blob(entry.id())?.content().to_vec()))
            }
            Ok(_) => Ok(None),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Writes a version's files into the folder `into`, which is empty.
    /// Links are left out, since they could lead outside it.
    pub fn take_out(&self, id: &str, into: &Path) -> Result<()> {
        match self.document_tree(&self.tree(id)?)? {
            Some(own) => self.write_out(&self.repo.find_tree(own)?, into, 0),
            None => refuse("The document is not in that version."),
        }
    }

    fn write_out(&self, tree: &Tree<'_>, into: &Path, depth: usize) -> Result<()> {
        if depth > DEEPEST {
            return refuse("That version has too many folders inside folders to open.");
        }
        for entry in tree {
            // A name that is not plainly one file or folder here could be
            // written somewhere else, so it is left out.
            let Ok(name) = entry.name() else { continue };
            let mut parts = Path::new(name).components();
            let plain = matches!(
                (parts.next(), parts.next()),
                (Some(std::path::Component::Normal(_)), None)
            );
            if !plain || name.contains(['/', '\\', ':']) {
                continue;
            }
            let path = into.join(name);
            match (entry.kind(), entry.filemode()) {
                (Some(ObjectType::Tree), _) => {
                    std::fs::create_dir(&path)?;
                    self.write_out(&self.repo.find_tree(entry.id())?, &path, depth + 1)?;
                }
                (Some(ObjectType::Blob), mode) if mode & 0o170_000 == 0o100_000 => {
                    std::fs::write(&path, self.repo.find_blob(entry.id())?.content())?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn tree(&self, id: &str) -> Result<Tree<'_>> {
        Ok(self.repo.find_commit(parse_id(id)?)?.tree()?)
    }
}
