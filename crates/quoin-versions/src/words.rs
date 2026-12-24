// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the system says when a file cannot be read or written, in words for
//! the person at the keyboard. Each is a clause to go after a colon, with no
//! full stop.

use std::io::{Error, ErrorKind};
use std::path::Path;

/// `e` in plain words. One Quoin made itself says what it said.
pub fn words(e: Error) -> String {
    said(&e)
}

/// The same, for an error still needed.
pub fn said(e: &Error) -> String {
    if e.get_ref().is_some() {
        return e.to_string();
    }
    if cfg!(windows) {
        match e.raw_os_error() {
            // Sharing and lock violations: a sync client, a virus checker or Word.
            Some(32 | 33) => return "another program is using the file".into(),
            Some(21) => return "the drive is not ready".into(),
            _ => {}
        }
    }
    let plain = match e.kind() {
        ErrorKind::StorageFull => "the disk is full",
        ErrorKind::QuotaExceeded => "there is no room left for your files on this disk",
        ErrorKind::FileTooLarge => "the disk does not take files this big",
        ErrorKind::ReadOnlyFilesystem => "the disk can be read but not written to",
        ErrorKind::PermissionDenied => "this computer does not let you use that file or folder",
        ErrorKind::NotFound => "the file or its folder is not there",
        ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => {
            "another program is using the file"
        }
        ErrorKind::InvalidData => "it is not plain text saved as UTF-8",
        ErrorKind::InvalidFilename => "the disk does not take that file name",
        ErrorKind::NetworkDown
        | ErrorKind::NetworkUnreachable
        | ErrorKind::HostUnreachable
        | ErrorKind::StaleNetworkFileHandle
        | ErrorKind::TimedOut => "the shared folder cannot be reached",
        _ => {
            let all = e.to_string();
            let end = all.find(" (os error").unwrap_or(all.len());
            return all[..end].trim_end_matches('.').to_owned();
        }
    };
    plain.into()
}

/// The same for a message from git, which has the system's own words in it.
/// Nothing when it is about something else.
pub(crate) fn in_git(message: &str) -> Option<&'static str> {
    let has = |words: &[&str]| words.iter().any(|w| message.contains(w));
    if has(&["No space left", "not enough space"]) {
        Some("the disk is full")
    } else if has(&["Read-only file system", "write protected"]) {
        Some("the disk can be read but not written to")
    } else if has(&["Permission denied", "Access is denied"]) {
        Some("this computer does not let you use that file or folder")
    } else {
        None
    }
}

/// An error unless the document's folder at `root` is where it was. Asked
/// before anything is written in it: making the folder again would leave a
/// second, nearly empty document behind when the first has only been moved.
pub fn there(root: &Path) -> std::io::Result<()> {
    if root.is_dir() {
        return Ok(());
    }
    Err(Error::new(
        ErrorKind::NotFound,
        format!(
            "the document’s folder, {}, is not there. It may have been moved or renamed, or be on a drive that is not connected",
            root.display()
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_one_is_shown_an_error_number() {
        for kind in [
            ErrorKind::StorageFull,
            ErrorKind::PermissionDenied,
            ErrorKind::NotFound,
            ErrorKind::ReadOnlyFilesystem,
        ] {
            let plain = words(kind.into());
            assert!(
                !plain.contains("os error") && !plain.ends_with('.'),
                "{plain}"
            );
        }
        // Whatever this system calls them.
        for code in 1..200 {
            let plain = words(Error::from_raw_os_error(code));
            assert!(!plain.contains("os error"), "{code}: {plain}");
            assert!(!plain.is_empty());
        }
        #[cfg(unix)]
        assert_eq!(words(Error::from_raw_os_error(28)), "the disk is full");
    }

    #[test]
    fn a_folder_that_has_gone_is_named() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(there(here).is_ok());
        let gone = here.join("thesis");
        let why = words(there(&gone).unwrap_err());
        assert!(why.contains("thesis") && why.contains("moved"), "{why}");
    }
}
