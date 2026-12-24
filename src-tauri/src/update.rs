// SPDX-License-Identifier: AGPL-3.0-or-later
//! Signed updates (issue #35).
//!
//! Quoin checks GitHub Releases for a signed update manifest. The check is
//! the only network call Quoin makes without being asked, so it can be
//! switched off two ways:
//!
//! - by the user, with `checkForUpdates: false` in `settings.json` in the
//!   app's config folder (the interface sets it through `set_update_checks`);
//! - by an organisation, which wins over the user:
//!   - Windows: `DisableUpdateCheck` = 1 (DWORD) under
//!     `HKEY_LOCAL_MACHINE\SOFTWARE\Policies\The Pixel Scientists\Quoin`;
//!   - macOS: `DisableUpdateCheck` = true in a configuration profile for
//!     `org.thepixelscientists.quoin` (read from `/Library/Managed Preferences`);
//!   - Linux: `{"disableUpdateCheck": true}` in `/etc/quoin/policy.json`;
//!   - anywhere: the environment variable `QUOIN_DISABLE_UPDATE_CHECK=1`.
//!
//! A build carries the updater only when `QUOIN_UPDATER_PUBKEY` (the
//! minisign public key from `cargo tauri signer generate`) is set at compile
//! time. Builds without it report updates as unavailable and never call out.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::guard::Guard;

/// Where the signed manifest lives. `latest` follows the newest release
/// that is not a draft or pre-release.
pub const ENDPOINT: &str =
    "https://github.com/The-Pixel-Scientists/Quoin/releases/latest/download/latest.json";

/// The public key the updater checks signatures against, set at build time.
pub const PUBKEY: Option<&str> = option_env!("QUOIN_UPDATER_PUBKEY");

/// Emitted to the front window with an [`UpdateInfo`] when the check after
/// launch finds one.
pub const AVAILABLE_EVENT: &str = "update://available";

/// How long after launch the automatic check waits, so it never slows the
/// first window.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// `None` means the user never chose, which counts as on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_for_updates: Option<bool>,
}

impl Settings {
    pub fn load(file: &Path) -> Self {
        fs::read(file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, file)
    }
}

/// Who, if anyone, has switched the check off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Decided {
    /// Checks run.
    On,
    /// The user switched them off.
    User,
    /// An organisation policy switched them off; the user cannot change it.
    Policy,
    /// This build has no updater (no public key compiled in).
    Unavailable,
}

/// What the interface shows in its settings.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub enabled: bool,
    pub decided: Decided,
    pub current_version: String,
    /// Whether Quoin can put an update in itself. A .deb or .rpm belongs to
    /// the system's package manager.
    pub installs: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// Puts the rules together: no updater beats everything, then policy, then
/// the user's choice, which defaults to on.
pub fn decide(has_updater: bool, policy_off: bool, user: Option<bool>) -> Decided {
    if !has_updater {
        Decided::Unavailable
    } else if policy_off {
        Decided::Policy
    } else if user == Some(false) {
        Decided::User
    } else {
        Decided::On
    }
}

/// True when an organisation policy, or the environment, switches checks off.
pub fn policy_disables() -> bool {
    if std::env::var_os("QUOIN_DISABLE_UPDATE_CHECK").is_some_and(|v| v != "0" && !v.is_empty()) {
        return true;
    }
    system_policy_disables()
}

#[cfg(windows)]
fn system_policy_disables() -> bool {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Policies\The Pixel Scientists\Quoin")
        .and_then(|key| key.get_value::<u32, _>("DisableUpdateCheck"))
        .is_ok_and(|v| v != 0)
}

#[cfg(target_os = "macos")]
fn system_policy_disables() -> bool {
    let file = Path::new("/Library/Managed Preferences/org.thepixelscientists.quoin.plist");
    plist::Value::from_file(file)
        .ok()
        .and_then(|v| v.as_dictionary()?.get("DisableUpdateCheck")?.as_boolean())
        .unwrap_or(false)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_policy_disables() -> bool {
    linux_policy_disables(Path::new("/etc/quoin/policy.json"))
}

#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
fn linux_policy_disables(file: &Path) -> bool {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Policy {
        #[serde(default)]
        disable_update_check: bool,
    }
    fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Policy>(&b).ok())
        .is_some_and(|p| p.disable_update_check)
}

fn installs() -> bool {
    use tauri::utils::config::BundleType::{Deb, Pacman, Rpm};
    !matches!(
        tauri::utils::platform::bundle_type(),
        Some(Deb | Rpm | Pacman)
    )
}

/// What to tell the person when a check or an install does not work. The
/// detail goes to the log.
fn words(error: &tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error;
    eprintln!("quoin: update: {error}");
    match error {
        Error::ReleaseNotFound
        | Error::Network(_)
        | Error::Reqwest(_)
        | Error::Serialization(_) => {
            "Quoin could not reach the place its updates come from. Check the internet connection, then try again."
        }
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => {
            "The download does not carry Quoin’s signature, so it was not installed."
        }
        _ => {
            "The update could not be installed. You can download it from github.com/The-Pixel-Scientists/Quoin/releases instead."
        }
    }
    .into()
}

/// The shell's update state, managed by Tauri.
pub struct Updates {
    settings: Mutex<Settings>,
    file: Option<PathBuf>,
    policy_off: bool,
}

impl Updates {
    pub fn load<R: Runtime>(app: &AppHandle<R>) -> Self {
        let file = app
            .path()
            .app_config_dir()
            .ok()
            .map(|d| d.join("settings.json"));
        let settings = file.as_deref().map(Settings::load).unwrap_or_default();
        Self {
            settings: Mutex::new(settings),
            file,
            policy_off: policy_disables(),
        }
    }

    fn decided(&self) -> Decided {
        let user = self.settings.lock().ok().and_then(|s| s.check_for_updates);
        decide(PUBKEY.is_some(), self.policy_off, user)
    }

    fn status<R: Runtime>(&self, app: &AppHandle<R>) -> UpdateStatus {
        let decided = self.decided();
        UpdateStatus {
            enabled: decided == Decided::On,
            decided,
            current_version: app.package_info().version.to_string(),
            installs: installs(),
        }
    }
}

/// Adds the updater plugin to a build that carries a public key.
pub fn plugin<R: Runtime>() -> Option<tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config>> {
    Some(tauri_plugin_updater::Builder::new().pubkey(PUBKEY?).build())
}

fn updater<R: Runtime>(
    app: &AppHandle<R>,
) -> tauri_plugin_updater::Result<tauri_plugin_updater::Updater> {
    use tauri_plugin_updater::UpdaterExt;
    app.updater_builder()
        .endpoints(vec![ENDPOINT.parse()?])?
        .build()
}

/// Checks once, a little after launch, if checks are on.
pub fn check_after_launch<R: Runtime>(app: &AppHandle<R>) {
    if app.state::<Updates>().decided() != Decided::On {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK_DELAY);
            // `check` has logged a failure. Nobody asked, so nobody is told.
            if let Ok(Some(info)) = tauri::async_runtime::block_on(check(&app))
                && let Some(window) = crate::menu::front_window(&app)
            {
                let _ = window.emit_to(window.label(), AVAILABLE_EVENT, info);
            }
        });
}

async fn check<R: Runtime>(app: &AppHandle<R>) -> Result<Option<UpdateInfo>, String> {
    let update = async { updater(app)?.check().await }
        .await
        .map_err(|e| words(&e))?;
    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
        date: u.date.map(|d| d.to_string()),
    }))
}

/// Whether checks are on, who decided, and the running version.
#[tauri::command]
pub fn update_status<R: Runtime>(
    app: AppHandle<R>,
    updates: tauri::State<'_, Updates>,
) -> UpdateStatus {
    updates.status(&app)
}

/// The user's switch. Refused while a policy decides or the build has no
/// updater.
#[tauri::command]
pub fn set_update_checks<R: Runtime>(
    app: AppHandle<R>,
    updates: tauri::State<'_, Updates>,
    enabled: bool,
) -> Result<UpdateStatus, String> {
    match updates.decided() {
        Decided::Policy => return Err("Your organisation manages update checks.".into()),
        Decided::Unavailable => return Err("This build of Quoin cannot update itself.".into()),
        _ => {}
    }
    let mut settings = updates.settings.lock().map_err(|e| e.to_string())?;
    settings.check_for_updates = Some(enabled);
    if let Some(file) = &updates.file {
        settings.save(file).map_err(|e| e.to_string())?;
    }
    drop(settings);
    Ok(updates.status(&app))
}

/// Whether the person may check or install by hand. Switching off the check
/// at launch leaves them this; a policy does not.
fn by_hand(decided: Decided) -> Result<(), String> {
    match decided {
        Decided::On | Decided::User => Ok(()),
        Decided::Policy => Err("Your organisation manages updates to Quoin.".into()),
        Decided::Unavailable => Err("This build of Quoin cannot update itself.".into()),
    }
}

/// Checks now, because the person asked. Returns the update found, or
/// nothing when Quoin is up to date.
#[tauri::command]
pub async fn check_for_updates<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<UpdateInfo>, String> {
    by_hand(app.state::<Updates>().decided())?;
    check(&app).await
}

/// Refuses while any window has writing that is not saved, since installing
/// closes them all.
fn all_saved(guard: &Guard) -> Result<(), String> {
    if guard.held(None).is_empty() {
        return Ok(());
    }
    Err(
        "Some of your writing is not saved yet. Save it in every window, then install the update."
            .into(),
    )
}

/// Downloads, verifies and installs the update, then restarts Quoin. An
/// answer without an error means that the new version is in but Quoin did not
/// restart, because someone went back to writing in another window. It opens
/// the next time.
#[tauri::command]
pub async fn install_update<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    by_hand(app.state::<Updates>().decided())?;
    if !installs() {
        return Err("This copy of Quoin is updated by your system’s package manager.".into());
    }
    let guard = app.state::<Guard>();
    all_saved(&guard)?;
    let update = async { updater(&app)?.check().await }
        .await
        .map_err(|e| words(&e))?
        .ok_or("Quoin is up to date.")?;
    // The signature is checked against the compiled-in key here.
    let file = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| words(&e))?;
    // A download takes a while, and someone may have gone back to writing.
    all_saved(&guard)?;
    // Windows closes Quoin here. Elsewhere it runs on, on a Mac for as long
    // as it takes to type a password.
    update.install(file).map_err(|e| words(&e))?;
    if all_saved(&guard).is_err() {
        return Ok(());
    }
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_in_order() {
        assert_eq!(decide(false, false, Some(true)), Decided::Unavailable);
        assert_eq!(decide(true, true, Some(true)), Decided::Policy);
        assert_eq!(decide(true, false, Some(false)), Decided::User);
        assert_eq!(decide(true, false, None), Decided::On);
        assert_eq!(decide(true, false, Some(true)), Decided::On);
    }

    #[test]
    fn settings_round_trip_and_default_to_unset() {
        let dir = std::env::temp_dir().join(format!("quoin-settings-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let file = dir.join("settings.json");
        assert_eq!(Settings::load(&file), Settings::default());
        let s = Settings {
            check_for_updates: Some(false),
        };
        s.save(&file).unwrap();
        assert_eq!(Settings::load(&file), s);
        assert!(
            fs::read_to_string(&file)
                .unwrap()
                .contains("checkForUpdates")
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn linux_policy_file() {
        let dir = std::env::temp_dir().join(format!("quoin-policy-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("policy.json");
        assert!(!linux_policy_disables(&file));
        fs::write(&file, br#"{"disableUpdateCheck": true}"#).unwrap();
        assert!(linux_policy_disables(&file));
        fs::write(&file, br#"{"disableUpdateCheck": false}"#).unwrap();
        assert!(!linux_policy_disables(&file));
        fs::write(&file, b"nonsense").unwrap();
        assert!(!linux_policy_disables(&file));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_check_by_hand_is_the_persons_to_make_unless_a_policy_says() {
        assert!(by_hand(Decided::On).is_ok());
        assert!(by_hand(Decided::User).is_ok());
        assert!(by_hand(Decided::Policy).is_err());
        assert!(by_hand(Decided::Unavailable).is_err());
    }

    #[test]
    fn an_update_waits_for_every_window_to_be_saved() {
        let guard = Guard::default();
        assert!(all_saved(&guard).is_ok());
        guard.set("main", false);
        guard.set("main-2", true);
        assert!(all_saved(&guard).unwrap_err().contains("not saved"));
        guard.set("main-2", false);
        assert!(all_saved(&guard).is_ok());
    }

    #[test]
    fn a_fault_is_told_in_plain_words() {
        use tauri_plugin_updater::Error;
        assert!(words(&Error::ReleaseNotFound).contains("Check the internet connection"));
        assert!(words(&Error::UnsupportedOs).contains("releases"));
    }

    #[test]
    fn endpoint_is_https_on_this_repository() {
        assert!(ENDPOINT.starts_with("https://github.com/The-Pixel-Scientists/Quoin/"));
    }
}
