// SPDX-License-Identifier: AGPL-3.0-or-later
//! Publishing the open document's versions to a git remote (issue #29).
//!
//! An access token goes into the computer's own keychain, under the exact
//! address it was given for. It is never written to the document's folder,
//! to Quoin's settings or to a log, and the page can hand one over but
//! never read one back. A computer with no keychain keeps it in memory
//! until Quoin closes, and the interface says so.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use quoin_compile::Location;
use quoin_versions::{
    Address, BroughtIn, Clashes, Destination, Kind, Login, PublishError, Published, Settled,
    copy_published,
};
use serde::Serialize;
use tauri::{Manager, Runtime, WebviewWindow};

use crate::versions::{
    holds_everything, kept, kept_to_change, on_folder, one_at_a_time, read_changed, shared_folders,
};

/// What the keychain lists the tokens under.
const SERVICE: &str = "org.thepixelscientists.quoin.publish";

/// Where a token is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum KeptIn {
    Keychain,
    /// Only until Quoin closes.
    Memory,
}

/// Somewhere to keep a secret under a name.
trait Safe {
    /// Whether it was kept.
    fn put(&self, name: &str, secret: &str) -> bool;
    fn get(&self, name: &str) -> Option<String>;
    fn remove(&self, name: &str) -> Removed;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Removed {
    /// Nothing is kept under the name any more.
    Gone,
    /// There is nowhere on this computer to have kept it.
    NoSafe,
    /// It may be there still.
    Refused,
}

/// Keychain Access on a Mac, Credential Manager on Windows, and the Secret
/// Service (GNOME Keyring, KWallet) on Linux.
struct Keychain;

impl Safe for Keychain {
    fn put(&self, name: &str, secret: &str) -> bool {
        keyring::Entry::new(SERVICE, name).is_ok_and(|e| e.set_password(secret).is_ok())
    }
    fn get(&self, name: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, name).ok()?.get_password().ok()
    }
    fn remove(&self, name: &str) -> Removed {
        use keyring::Error::{NoDefaultStore, NoEntry, PlatformFailure};
        match keyring::Entry::new(SERVICE, name).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(NoEntry) => Removed::Gone,
            // Only Linux can be without a keychain. A locked one says so with
            // an error of its own.
            Err(NoDefaultStore | PlatformFailure(_)) if cfg!(target_os = "linux") => {
                Removed::NoSafe
            }
            Err(_) => Removed::Refused,
        }
    }
}

/// Tokens by address: in `safe` where it works, or in memory.
struct Tokens<S> {
    safe: S,
    memory: Mutex<Option<HashMap<String, String>>>,
}

static TOKENS: Tokens<Keychain> = Tokens {
    safe: Keychain,
    memory: Mutex::new(None),
};

impl<S: Safe> Tokens<S> {
    fn held<T>(&self, work: impl FnOnce(&mut HashMap<String, String>) -> T) -> T {
        let mut memory = self.memory.lock().unwrap_or_else(|p| p.into_inner());
        work(memory.get_or_insert_default())
    }

    fn keep(&self, address: &Address, token: &str) -> KeptIn {
        if self.safe.put(&address.text, token) {
            self.held(|m| m.remove(&address.text));
            return KeptIn::Keychain;
        }
        self.held(|m| m.insert(address.text.clone(), token.to_string()));
        KeptIn::Memory
    }

    /// Answers whether the token is gone. The keychain can hold an older one
    /// than the one in memory, from before it was locked.
    fn forget(&self, address: &str) -> bool {
        self.held(|m| m.remove(address));
        self.safe.remove(address) != Removed::Refused
    }

    fn login(&self, address: &str) -> Option<Login> {
        let address = Address::parse(address).ok()?;
        if address.kind != Kind::Web {
            return None;
        }
        let token = self
            .held(|m| m.get(&address.text).cloned())
            .or_else(|| self.safe.get(&address.text))?;
        Some(login_with(&address, token))
    }
}

/// Git websites that sign in with a token take any name with it. One that
/// wants a certain name has it in the address.
fn login_with(address: &Address, token: String) -> Login {
    let user = address.user().unwrap_or_else(|| "git".into());
    Login { user, token }
}

/// A token as pasted, without the spaces that come along with it.
fn tidy(token: &str) -> Result<Option<&str>, String> {
    let token = token.trim();
    if token.is_empty() {
        return Ok(None);
    }
    if token.len() > 2000 || !token.chars().all(|c| c.is_ascii_graphic()) {
        return Err("That does not look like an access token. A token has no spaces or accents in it. Copy it again from your git website.".into());
    }
    Ok(Some(token))
}

/// Where the document is published, or nothing when that is not set or no
/// versions are kept.
#[tauri::command]
pub async fn publish_destination<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Option<Destination>, String> {
    on_folder(&window, |root| {
        match quoin_versions::Versions::open(root).map_err(|e| e.to_string())? {
            Some(v) => v.destination().map_err(|e| e.to_string()),
            None => Ok(None),
        }
    })
    .await
}

/// Sets where to publish, and keeps `token` for that address if one is
/// given. Answers where the token went.
#[tauri::command]
pub async fn publish_set_destination<R: Runtime>(
    window: WebviewWindow<R>,
    address: String,
    token: String,
) -> Result<Option<KeptIn>, String> {
    let shared = shared_folders(window.app_handle());
    on_folder(&window, move |root| {
        let token = tidy(&token)?;
        let versions = kept_to_change(root, &shared)?;
        let _turn = one_at_a_time();
        let before = versions.destination().map_err(|e| e.to_string())?;
        let address = versions
            .set_destination(&address)
            .map_err(|e| e.to_string())?;
        if let Some(before) = before
            && before.kind == Kind::Web
            && before.address != address.text
        {
            // Best effort: it is of no use here now, and nothing says it went.
            TOKENS.forget(&before.address);
        }
        Ok(token
            .filter(|_| address.kind == Kind::Web)
            .map(|t| TOKENS.keep(&address, t)))
    })
    .await
}

/// Removes the token for the document's address from this computer.
#[tauri::command]
pub async fn publish_forget_token<R: Runtime>(window: WebviewWindow<R>) -> Result<(), String> {
    on_folder(&window, |root| {
        match kept(root)?.destination().map_err(|e| e.to_string())? {
            Some(there) if !TOKENS.forget(&there.address) => Err(
                "This computer’s keychain would not remove it. Unlock the keychain and try again, or remove it there yourself.".into(),
            ),
            _ => Ok(()),
        }
    })
    .await
}

fn login(versions: &quoin_versions::Versions) -> Result<Option<Login>, PublishError> {
    Ok(versions
        .destination()?
        .and_then(|there| TOKENS.login(&there.address)))
}

/// Sends the versions not yet published. Saving goes on meanwhile.
#[tauri::command]
pub async fn publish_versions<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Published, PublishError> {
    let shared = shared_folders(window.app_handle());
    on_folder(&window, move |root| {
        let versions = kept_to_change(root, &shared).map_err(PublishError::from)?;
        versions.publish(login(&versions)?.as_ref())
    })
    .await
}

/// Fetches what other people have published. The document is not touched, so
/// the person can go on writing meanwhile.
#[tauri::command]
pub async fn publish_fetch<R: Runtime>(window: WebviewWindow<R>) -> Result<(), PublishError> {
    let shared = shared_folders(window.app_handle());
    on_folder(&window, move |root| {
        let versions = kept_to_change(root, &shared).map_err(PublishError::from)?;
        versions.fetch(login(&versions)?.as_ref())
    })
    .await
}

const ANOTHER_DOCUMENT: &str =
    "Another document was opened meanwhile, so nothing was brought in to either.";

/// Adds the versions fetched last to the document at `root`. The interface
/// has saved its text and holds the writing still before it asks. Another
/// document may have been opened while they were fetched, and that one is
/// left alone.
#[tauri::command]
pub async fn publish_join<R: Runtime>(
    window: WebviewWindow<R>,
    root: PathBuf,
    author: String,
) -> Result<BroughtIn, PublishError> {
    let shared = shared_folders(window.app_handle());
    let done = on_folder(&window, move |now| {
        if now != root {
            return Err(PublishError::from(ANOTHER_DOCUMENT.to_string()));
        }
        let root = now;
        let _turn = one_at_a_time();
        kept_to_change(root, &shared)
            .map_err(PublishError::from)?
            .join_published(&author)
    })
    .await;
    read_changed(&window, done, |d| &d.files)
}

/// What both sides have changed, for the person to choose from.
#[tauri::command]
pub async fn publish_clashes<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Clashes, PublishError> {
    on_folder(&window, |root| {
        kept(root).map_err(PublishError::from)?.clashes()
    })
    .await
}

/// Adds the versions fetched last, keeping what the person chose where the
/// two clash. Like [`publish_join`], it is asked for with the writing still.
#[tauri::command]
pub async fn publish_settle<R: Runtime>(
    window: WebviewWindow<R>,
    yours: String,
    theirs: String,
    settled: Vec<Settled>,
    author: String,
) -> Result<BroughtIn, PublishError> {
    let shared = shared_folders(window.app_handle());
    let done = on_folder(&window, move |root| {
        let _turn = one_at_a_time();
        kept_to_change(root, &shared)
            .map_err(PublishError::from)?
            .settle(&yours, &theirs, &settled, &author)
    })
    .await;
    read_changed(&window, done, |d| &d.files)
}

/// Copies the document published at `address`, with all its versions, to
/// `folder`, for the interface to open from there. `token` is kept for the
/// address once it has worked. Answers where it went, if one was given.
#[tauri::command]
pub async fn publish_copy<R: Runtime>(
    window: WebviewWindow<R>,
    address: String,
    token: String,
    folder: PathBuf,
) -> Result<Option<KeptIn>, PublishError> {
    let shared = shared_folders(window.app_handle());
    tauri::async_runtime::spawn_blocking(move || {
        let address = Address::parse(&address)?;
        let token = tidy(&token)?.filter(|_| address.kind == Kind::Web);
        if holds_everything(&folder, &shared) {
            return Err(PublishError::from(String::from(
                "Give the document a folder of its own, not one that holds your other files.",
            )));
        }
        let login = match token {
            Some(token) => Some(login_with(&address, token.to_string())),
            None => TOKENS.login(&address.text),
        };
        copy_published(&address, &folder, login.as_ref(), |copy| {
            Location::find(copy).map(drop).map_err(|_| {
                "There is no Typst document there, so nothing was kept. Check the address.".into()
            })
        })?;
        Ok(token.map(|t| TOKENS.keep(&address, t)))
    })
    .await
    .map_err(|e| PublishError::from(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Drawer {
        /// What it answers instead of doing as asked.
        broken: Option<Removed>,
        held: Mutex<HashMap<String, String>>,
    }

    impl Safe for Drawer {
        fn put(&self, name: &str, secret: &str) -> bool {
            if self.broken.is_none() {
                self.held.lock().unwrap().insert(name.into(), secret.into());
            }
            self.broken.is_none()
        }
        fn get(&self, name: &str) -> Option<String> {
            let held = self.held.lock().unwrap().get(name).cloned();
            held.filter(|_| self.broken.is_none())
        }
        fn remove(&self, name: &str) -> Removed {
            self.broken.unwrap_or_else(|| {
                self.held.lock().unwrap().remove(name);
                Removed::Gone
            })
        }
    }

    fn tokens(broken: Option<Removed>) -> Tokens<Drawer> {
        Tokens {
            safe: Drawer {
                broken,
                ..Drawer::default()
            },
            memory: Mutex::new(None),
        }
    }

    const HERE: &str = "https://example.org/ada/report.git";

    #[test]
    fn a_token_is_kept_for_one_address() {
        for (broken, place) in [
            (None, KeptIn::Keychain),
            (Some(Removed::NoSafe), KeptIn::Memory),
        ] {
            let t = tokens(broken);
            assert!(t.login(HERE).is_none());
            assert_eq!(t.keep(&Address::parse(HERE).unwrap(), "abc"), place);
            let login = t.login(HERE).unwrap();
            assert_eq!((&*login.user, &*login.token), ("git", "abc"));
            // Same site, another repository: asked for again.
            assert!(t.login("https://example.org/eve/report.git").is_none());
            assert!(t.login("git@example.org:ada/report.git").is_none());
            assert!(t.forget(HERE));
            assert!(t.login(HERE).is_none());
        }
    }

    #[test]
    fn a_token_the_keychain_will_not_give_up_is_not_called_gone() {
        let mut t = tokens(None);
        t.keep(&Address::parse(HERE).unwrap(), "abc");
        t.safe.broken = Some(Removed::Refused);
        assert!(!t.forget(HERE));
        // Asked for again while it was locked: the old one is still there.
        assert_eq!(
            t.keep(&Address::parse(HERE).unwrap(), "new"),
            KeptIn::Memory
        );
        assert!(!t.forget(HERE));
        t.safe.broken = None;
        assert_eq!(t.login(HERE).unwrap().token, "abc");
        assert!(t.forget(HERE));
        assert!(t.forget(HERE), "forgetting twice is not a failure");
    }

    #[test]
    fn a_name_in_the_address_signs_in() {
        let t = tokens(None);
        let named = "https://ada@example.org/report.git";
        t.keep(&Address::parse(named).unwrap(), "abc");
        assert_eq!(t.login(named).unwrap().user, "ada");
    }

    #[test]
    fn a_pasted_token_is_tidied() {
        assert_eq!(tidy("  abc_123\n"), Ok(Some("abc_123")));
        assert_eq!(tidy("  "), Ok(None));
        assert!(tidy("my pass phrase").is_err());
    }
}
