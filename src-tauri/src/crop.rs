// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crops a picture of the document (issue #410). What is left goes in a new
//! file beside the whole picture, so it is the same on the pages, in every
//! export and in any other Typst program, and the whole picture is there to
//! go back to.

use std::path::Path;

use quoin_compile::MAIN_FILE;
use quoin_compile::crop::{self, Area};
use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

use crate::document::Open;
use crate::files::{bring, keep_in};

/// What the name of a cropped picture ends in, before a number if there are
/// several.
const CROPPED: &str = "-cropped";
/// The same for a circle (issue #508).
const ROUND: &str = "-cropped-round";
/// The kinds a crop can be made of.
const KINDS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// `path` as its folder, the name in it, and what kind of file it is.
pub(crate) fn parts(path: &str) -> (&str, &str, &str) {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let (stem, kind) = name.rsplit_once('.').unwrap_or((name, ""));
    (folder, stem, kind)
}

/// What a cropped picture was called before, or `None` for a whole one.
fn uncropped(stem: &str) -> Option<&str> {
    without(stem, ROUND).or_else(|| without(stem, CROPPED))
}

/// `stem` as it was before `ending` went on it, and perhaps a number.
pub(crate) fn without<'a>(stem: &'a str, ending: &str) -> Option<&'a str> {
    let (whole, after) = stem.rsplit_once(ending)?;
    let counted = after
        .strip_prefix('-')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (!whole.is_empty() && (after.is_empty() || counted)).then_some(whole)
}

/// The whole picture that the one at `path` was cropped from, if it is still
/// beside it.
fn whole(root: &Path, path: &str) -> Option<String> {
    let (folder, stem, _) = parts(path);
    beside(root, folder, uncropped(stem)?)
}

/// The picture in `folder` with the name `stem`, whatever its kind.
pub(crate) fn beside(root: &Path, folder: &str, stem: &str) -> Option<String> {
    let there = std::fs::read_dir(root.join(folder)).ok()?;
    let mut names: Vec<String> = there
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|name| {
            let (_, its, kind) = parts(name);
            its == stem && KINDS.contains(&kind.to_lowercase().as_str())
        })
        .collect();
    names.sort();
    let name = names.into_iter().next()?;
    Some(match folder {
        "" => name,
        _ => format!("{folder}/{name}"),
    })
}

/// The folder that what is made of the picture at `path` goes in: the same one,
/// unless that is a way out of the document's own.
pub(crate) fn folder_for<'a>(root: &Path, path: &'a str) -> &'a str {
    let (folder, ..) = parts(path);
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let inside = real(&root.join(folder))
        .zip(real(root))
        .is_some_and(|(f, root)| f.starts_with(root));
    if inside { folder } else { "assets" }
}

fn crop_in(
    open: &mut Open,
    file: &str,
    path: &str,
    area: Area,
    round: bool,
) -> Result<String, String> {
    let missing = || format!("There is no picture at {path}.");
    let from = open.compiler.path_beside(file, path).ok_or_else(missing)?;
    let bytes = open.compiler.file_beside(file, path).ok_or_else(missing)?;
    let (made, kind) = match round {
        true => (crop::round(&bytes, area)?, "png"),
        false => crop::crop(&bytes, area)?,
    };
    let ending = if round { ROUND } else { CROPPED };
    bring(open, |root| {
        let (_, stem, _) = parts(&from);
        // A crop of a crop is one of the same picture.
        let stem = uncropped(stem).unwrap_or(stem);
        let name = format!("{stem}{ending}.{kind}");
        keep_in(root, folder_for(root, &from), Path::new(&name), &made)
    })
}

/// Makes a file with the `area` of the picture that `file` places from
/// `path`, or only the circle in it if it is to be `round`, and answers where in the document's folder it is.
#[tauri::command]
pub async fn crop_picture<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    file: String,
    path: String,
    area: Area,
    round: Option<bool>,
) -> Result<String, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut open = open.lock().map_err(|e| e.to_string())?;
        crop_in(&mut open, &file, &path, area, round == Some(true))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A picture that another was cropped from.
#[derive(Debug, PartialEq, Serialize)]
pub struct Whole {
    /// Where it is, from the document's folder.
    path: String,
    /// How many times as wide it is, in dots.
    wider: f64,
}

fn whole_of(open: &Open, file: &str, path: &str) -> Option<Whole> {
    let from = open.compiler.path_beside(file, path)?;
    let path = whole(&open.location.root, &from)?;
    let (_, stem, _) = parts(&from);
    if without(stem, ROUND).is_some() {
        // It may have fewer dots than were there, so they say nothing.
        return Some(Whole { path, wider: 1.0 });
    }
    let wide = |file: &str| {
        let bytes = open.compiler.file_beside(MAIN_FILE, &format!("/{file}"))?;
        crop::width(&bytes).map(f64::from)
    };
    let wider = wide(&path)? / wide(&from)?;
    Some(Whole { path, wider })
}

/// The whole picture that the one `file` places from `path` was cropped
/// from, if it is there.
#[tauri::command]
pub async fn whole_picture<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    file: String,
    path: String,
) -> Result<Option<Whole>, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(whole_of(&open, &file, &path))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT_HALF: Area = Area {
        left: 0.0,
        top: 0.0,
        right: 0.5,
        bottom: 1.0,
    };

    #[test]
    fn a_crop_goes_beside_the_picture_and_leads_back_to_it() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        std::fs::write(root.join("main.typ"), "Words.\n").unwrap();
        std::fs::create_dir(root.join("assets")).unwrap();
        let bytes = include_bytes!("../../crates/quoin-import/tests/latex/figures/quay.png");
        std::fs::write(root.join("assets/the quay.png"), bytes).unwrap();
        let mut open = Open::for_test(root);
        let mut to = |path: &str, area| crop_in(&mut open, "main.typ", path, area, false).unwrap();
        let first = to("assets/the quay.png", LEFT_HALF);
        assert_eq!(first, "assets/the quay-cropped.png");
        // Again, as before, and a crop of the crop.
        assert_eq!(to("/assets/the quay.png", LEFT_HALF), first);
        let second = to(&first, LEFT_HALF);
        assert_eq!(second, "assets/the quay-cropped-2.png");
        assert_eq!(
            std::fs::read(root.join("assets/the quay.png")).unwrap(),
            bytes
        );
        for (crop, wider) in [(&first, 2.0), (&second, 4.0)] {
            let path = "assets/the quay.png".to_string();
            let back = whole_of(&open, "main.typ", crop);
            assert_eq!(back, Some(Whole { path, wider }));
        }
        assert_eq!(whole(root, "assets/the quay.png"), None);
        assert!(crop_in(&mut open, "main.typ", "gone.png", LEFT_HALF, false).is_err());
        // A circle leads back to it too, and one can be made of a crop.
        let round = crop_in(&mut open, "main.typ", &first, LEFT_HALF, true).unwrap();
        assert_eq!(round, "assets/the quay-cropped-round.png");
        let back = whole_of(&open, "main.typ", &round).unwrap();
        assert_eq!(
            (back.path.as_str(), back.wider),
            ("assets/the quay.png", 1.0)
        );
        assert_eq!(uncropped("plan-cropped-by-ada"), None);
    }
}
