// SPDX-License-Identifier: AGPL-3.0-or-later
//! Packages from Typst Universe that a document needs and this computer
//! does not have (issue #190).
//!
//! Nothing is fetched until the person says yes to the packages by name.
//! What those need in turn comes with them. They go in the folder where
//! Typst keeps the ones it fetched, so other Typst programs find them too.
//!
//! An archive is somebody else's, so it is read with care: only plain files
//! and folders, only inside the package's own folder, and only so much. It is
//! unpacked beside where it will live and moved there once it is whole, so
//! one that is damaged leaves nothing behind.

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use quoin_compile::{PackageSpec, UNIVERSE, fetched_packages, package_folders};
use serde::Deserialize;
use tauri::{Runtime, WebviewWindow};

use crate::document::Documents;
use crate::zotero::made_of;

/// Where Typst Universe keeps its archives, as the Typst program has it.
const FROM: &str = "https://packages.typst.org";

/// Far more than any package on Typst Universe has.
const MOST_PACKED: usize = 64 * 1024 * 1024;
const MOST_UNPACKED: u64 = 256 * 1024 * 1024;
const MOST_FILES: usize = 20_000;
/// More than a document and all its packages' packages need.
const MOST_PACKAGES: usize = 60;

/// Whether Typst finds `spec` in one of `folders`.
fn is_here(spec: &PackageSpec, folders: &[PathBuf]) -> bool {
    folders.iter().any(|f| f.join(place(spec)).is_dir())
}

/// Where a package goes in a package folder.
fn place(spec: &PackageSpec) -> PathBuf {
    Path::new(spec.namespace.as_str())
        .join(spec.name.as_str())
        .join(spec.version.to_string())
}

/// The packages of Typst Universe that the Typst file `first`, and the files
/// it is made of, ask for.
fn asked_for(first: &str, text: impl Fn(&str) -> Option<String>) -> BTreeSet<String> {
    made_of(first, &text)
        .iter()
        .flat_map(|(_, source)| quoin_source::reads(source).modules)
        .filter_map(|m| universe(&m))
        .map(|spec| spec.to_string())
        .collect()
}

/// A package's name, when it is one that Typst Universe could have.
fn universe(name: &str) -> Option<PackageSpec> {
    let spec: PackageSpec = name.parse().ok()?;
    (spec.namespace == UNIVERSE).then_some(spec)
}

/// The packages the open document needs that are not on this computer. The
/// one Typst stopped at is `first`: it may be asked for by code that Quoin
/// does not follow.
#[tauri::command]
pub fn packages_needed<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    first: String,
) -> Result<Vec<String>, String> {
    let open = documents.get(window.label())?;
    let open = open.lock().map_err(|e| e.to_string())?;
    let mut names = asked_for(&open.location.main, |f| open.compiler.source(f));
    names.extend(universe(&first).map(|spec| spec.to_string()));
    let folders = package_folders();
    names.retain(|name| universe(name).is_some_and(|spec| !is_here(&spec, &folders)));
    Ok(names.into_iter().collect())
}

/// Fetches `packages`, which the person said yes to, and what they need in
/// turn. Answers every one that came.
#[tauri::command]
pub async fn fetch_packages<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    packages: Vec<String>,
) -> Result<Vec<String>, String> {
    let wanted = packages
        .iter()
        .map(|name| universe(name).ok_or(format!("{name} is not a package of Typst Universe.")))
        .collect::<Result<_, _>>()?;
    let into = fetched_packages().ok_or("This computer has no folder for Typst's packages.")?;
    let came = fetch(FROM, wanted, &into, &package_folders()).await;
    // Those that came before one failed are there to use.
    if let Ok(open) = documents.get(window.label())
        && let Ok(mut open) = open.lock()
    {
        open.compiler.refresh();
    }
    came
}

#[allow(deprecated)] // The updater's choice; a second one would double the crypto code.
fn client(from: &str) -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .https_only(from.starts_with("https://"))
        .user_agent(concat!("Quoin/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(5 * 60))
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch(
    from: &str,
    wanted: Vec<PackageSpec>,
    into: &Path,
    folders: &[PathBuf],
) -> Result<Vec<String>, String> {
    let client = client(from)?;
    let mut next = VecDeque::from(wanted);
    let mut came = Vec::new();
    while let Some(spec) = next.pop_front() {
        if is_here(&spec, folders) {
            continue;
        }
        if came.len() == MOST_PACKAGES {
            return Err(format!(
                "Quoin stopped after {MOST_PACKAGES} packages. Compile the document again to fetch the rest."
            ));
        }
        let packed = download(&client, from, &spec).await?;
        let (to, of) = (into.to_path_buf(), spec.clone());
        let needs = tauri::async_runtime::spawn_blocking(move || keep(&packed, &of, &to))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|why| format!("{spec} was not kept: {why}"))?;
        next.extend(needs.iter().filter_map(|name| universe(name)));
        came.push(spec.to_string());
    }
    Ok(came)
}

async fn download(
    client: &reqwest::Client,
    from: &str,
    spec: &PackageSpec,
) -> Result<Vec<u8>, String> {
    let url = format!("{from}/{UNIVERSE}/{}-{}.tar.gz", spec.name, spec.version);
    let failed = |e: reqwest::Error| {
        if e.is_connect() {
            "Typst Universe cannot be reached. Check that this computer is online, then try again."
                .to_string()
        } else {
            format!("{spec} did not arrive whole. Try again.")
        }
    };
    let mut answer = client.get(url).send().await.map_err(failed)?;
    match answer.status().as_u16() {
        200 => {}
        404 => {
            return Err(format!(
                "Typst Universe has no {spec}. Check its name and version in the Typst view."
            ));
        }
        code => return Err(format!("Typst Universe answered with error {code}.")),
    }
    let mut packed = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(failed)? {
        if packed.len() + part.len() > MOST_PACKED {
            return Err(format!("{spec} is too big to fetch."));
        }
        packed.extend_from_slice(&part);
    }
    Ok(packed)
}

/// What a package says of itself, as far as Quoin checks it.
#[derive(Deserialize)]
struct Manifest {
    package: About,
}

#[derive(Deserialize)]
struct About {
    name: String,
    version: String,
    entrypoint: String,
}

/// Unpacks `packed` as the package `spec` in the package folder `into`, and
/// answers the packages it needs.
fn keep(packed: &[u8], spec: &PackageSpec, into: &Path) -> Result<BTreeSet<String>, String> {
    let to = into.join(place(spec));
    let beside = to.parent().ok_or("it has no name")?;
    fs::create_dir_all(beside).map_err(|e| e.to_string())?;
    let kept = keep_beside(packed, spec, beside, &to);
    if kept.is_err() {
        // Only when nothing else is in it: other versions stay.
        let _ = fs::remove_dir(beside);
    }
    kept
}

fn keep_beside(
    packed: &[u8],
    spec: &PackageSpec,
    beside: &Path,
    to: &Path,
) -> Result<BTreeSet<String>, String> {
    // Removed when this ends, unless it was moved.
    let half = tempfile::Builder::new()
        .prefix(".tmp-")
        .tempdir_in(beside)
        .map_err(|e| e.to_string())?;
    let whole = half.path().join("package");
    unpack(packed, &whole, MOST_UNPACKED).map_err(|e| e.to_string())?;
    let read = |file: &str| fs::read_to_string(whole.join(file)).ok();
    let about = read("typst.toml")
        .and_then(|text| toml::from_str::<Manifest>(&text).ok())
        .ok_or("it does not say what it is")?
        .package;
    if about.name != spec.name.as_str() || about.version != spec.version.to_string() {
        return Err(format!("it is {} {}", about.name, about.version));
    }
    let needs = asked_for(&about.entrypoint, read);
    match fs::rename(&whole, to) {
        // Another Typst program fetched it meanwhile.
        Err(_) if to.is_dir() => Ok(needs),
        Err(e) => Err(e.to_string()),
        Ok(()) => Ok(needs),
    }
}

/// Unpacks a `.tar.gz` into the new folder `to`, and at most `most` bytes
/// of files.
fn unpack(packed: &[u8], to: &Path, most: u64) -> io::Result<()> {
    let refuse = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    fs::create_dir(to)?;
    let mut left = most;
    // The archive's own headers count too, so that one of nothing but
    // headers ends as well.
    let plain = flate2::read::GzDecoder::new(packed).take(most * 2);
    let mut archive = tar::Archive::new(plain);
    for (n, entry) in archive.entries()?.enumerate() {
        if n == MOST_FILES {
            return Err(refuse("it has too many files"));
        }
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        // Notes about the archive itself.
        if kind.is_pax_global_extensions() {
            continue;
        }
        let path = entry.path()?.into_owned();
        let place = inside(&path).ok_or_else(|| refuse("it has a file with an unsafe name"))?;
        let place = to.join(place);
        if kind.is_dir() {
            fs::create_dir_all(place)?;
        } else if kind.is_file() {
            if let Some(folder) = place.parent() {
                fs::create_dir_all(folder)?;
            }
            // Never over one that is there.
            let mut file = fs::File::create_new(place)?;
            let written = io::copy(&mut (&mut entry).take(left + 1), &mut file)?;
            left = left
                .checked_sub(written)
                .ok_or_else(|| refuse("it is too big"))?;
        } else {
            return Err(refuse("it has something other than files and folders"));
        }
    }
    Ok(())
}

/// `path` as it is inside a package. Nothing for a way out of it, or a name
/// that means something else on Windows.
fn inside(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => {
                let name = name.to_str()?;
                if name.contains(['\\', ':']) || name.chars().any(char::is_control) {
                    return None;
                }
                out.push(name);
            }
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use tar::{Builder, EntryType, Header};

    use super::*;

    fn spec(name: &str) -> PackageSpec {
        universe(&format!("@preview/{name}")).unwrap()
    }

    /// An archive of `files`, written byte for byte, so that names a tool
    /// would refuse to write are in it as they are.
    fn pack(files: &[(&str, EntryType, &str)]) -> Vec<u8> {
        let mut archive = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, kind, words) in files {
            let mut header = Header::new_gnu();
            header.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
            header.set_entry_type(*kind);
            header.set_mode(0o777);
            let size = if kind.is_file() { words.len() } else { 0 };
            header.set_size(size as u64);
            if !kind.is_file() {
                header.set_link_name_literal(words).unwrap();
            }
            header.set_cksum();
            archive.append(&header, &words.as_bytes()[..size]).unwrap();
        }
        archive.into_inner().unwrap().finish().unwrap()
    }

    fn manifest(name: &str, version: &str) -> String {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"{version}\"\nentrypoint = \"src/lib.typ\"\n"
        )
    }

    fn package(name: &str, version: &str, lib: &str) -> Vec<u8> {
        pack(&[
            ("typst.toml", EntryType::Regular, &manifest(name, version)),
            ("./src/", EntryType::Directory, ""),
            ("./src/lib.typ", EntryType::Regular, lib),
            // Only what the package itself reads counts.
            (
                "examples/a.typ",
                EntryType::Regular,
                "#import \"@preview/unused:1.0.0\"",
            ),
        ])
    }

    /// Everything in a folder, hidden or not.
    fn all(folder: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            out.push(entry.path());
            out.extend(all(&entry.path()));
        }
        out
    }

    /// A stand-in for Typst Universe that has `files`, and the paths it was
    /// asked for.
    fn stand_in(files: HashMap<String, Vec<u8>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
                let path = first.split(' ').nth(1).unwrap();
                let (code, body, size) = match files.get(path) {
                    // One that ends too soon.
                    Some(body) if path.contains("/cut-") => (200, &body[..20], body.len()),
                    Some(body) => (200, &body[..], body.len()),
                    None => (404, &b""[..], 0),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {code} X\r\nConnection: close\r\nContent-Length: {size}\r\n\r\n"
                );
                let _ = stream.write_all(body);
            }
        });
        base
    }

    #[test]
    fn a_package_comes_with_what_it_needs_and_typst_finds_it() {
        let universe = HashMap::from([
            (
                "/preview/shapes-0.2.1.tar.gz".to_string(),
                package(
                    "shapes",
                    "0.2.1",
                    "#import \"more.typ\"\n#import \"@preview/base:1.0.0\": *\n#import \"@local/own:1.0.0\"",
                ),
            ),
            (
                "/preview/base-1.0.0.tar.gz".to_string(),
                // Two packages may ask for each other.
                package("base", "1.0.0", "#import \"@preview/shapes:0.2.1\""),
            ),
            (
                "/preview/cut-1.0.0.tar.gz".to_string(),
                package("cut", "1.0.0", ""),
            ),
        ]);
        let base = stand_in(universe);
        let folder = tempfile::tempdir().unwrap();
        let into = folder.path().join("cache");
        let folders = [folder.path().join("data"), into.clone()];
        let get = |name: &str| {
            tauri::async_runtime::block_on(fetch(&base, vec![spec(name)], &into, &folders))
        };
        assert_eq!(
            get("shapes:0.2.1").unwrap(),
            ["@preview/shapes:0.2.1", "@preview/base:1.0.0"]
        );
        let lib = into.join("preview/shapes/0.2.1/src/lib.typ");
        assert!(lib.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&lib).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0, "nothing in a package is a program");
        }
        // It is here now, so nothing is asked of anyone.
        assert!(get("shapes:0.2.1").unwrap().is_empty());

        let before = all(folder.path());
        let why = get("none:1.0.0").unwrap_err();
        assert!(why.contains("has no @preview/none:1.0.0"), "{why}");
        let why = get("cut:1.0.0").unwrap_err();
        assert!(why.contains("did not arrive whole"), "{why}");
        assert_eq!(all(folder.path()), before);
    }

    #[test]
    fn a_hostile_archive_writes_nothing() {
        let about = manifest("bad", "1.0.0");
        let toml = ("typst.toml", EntryType::Regular, about.as_str());
        let lib = ("src/lib.typ", EntryType::Regular, "");
        let file = |name| pack(&[toml, lib, (name, EntryType::Regular, "x")]);
        let other = |name, kind, to| pack(&[toml, lib, (name, kind, to)]);
        let archives = [
            ("a way out", file("../../../out.typ")),
            ("a way out later on", file("src/../../../out.typ")),
            ("a path from the top", file("/tmp/quoin-out.typ")),
            ("a drive", file("C:out.typ")),
            ("a stream", file("lib.typ:hidden")),
            ("a Windows path", file("..\\out.typ")),
            ("the same file twice", file("src/lib.typ")),
            ("a link", other("a", EntryType::Symlink, "/etc/passwd")),
            ("a hard link", other("a", EntryType::Link, "/etc/passwd")),
            ("a device", other("a", EntryType::Char, "")),
            ("another package", package("good", "1.0.0", "")),
            ("another version", package("bad", "1.0.1", "")),
            ("no manifest", pack(&[lib])),
            (
                "not an archive",
                b"<html>Sign in to the network</html>".to_vec(),
            ),
            ("cut short", package("bad", "1.0.0", "")[..60].to_vec()),
        ];
        for (what, packed) in archives {
            let folder = tempfile::tempdir().unwrap();
            let into = folder.path().join("a/b/c");
            fs::create_dir_all(into.join("preview")).unwrap();
            let before = all(folder.path());
            assert!(keep(&packed, &spec("bad:1.0.0"), &into).is_err(), "{what}");
            assert_eq!(all(folder.path()), before, "{what}");
        }
        assert!(!Path::new("/tmp/quoin-out.typ").exists());
    }

    #[test]
    fn an_archive_that_never_ends_is_stopped() {
        // Nothing but zeros packs a thousand times smaller.
        let most = 1 << 20;
        let mut header = Header::new_gnu();
        header.set_path("big").unwrap();
        header.set_entry_type(EntryType::Regular);
        header.set_size(most + 1024);
        header.set_cksum();
        let mut archive = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        let zeros = io::repeat(0).take(most + 1024);
        archive.append(&header, zeros).unwrap();
        let packed = archive.into_inner().unwrap().finish().unwrap();
        assert!(packed.len() < 50_000);
        let folder = tempfile::tempdir().unwrap();
        let why = unpack(&packed, &folder.path().join("x"), most).unwrap_err();
        assert!(why.to_string().contains("too big"), "{why}");
    }

    #[test]
    fn what_a_document_needs_is_read_from_all_its_files() {
        let files = HashMap::from([
            (
                "main.typ",
                "#import \"@preview/one:1.0.0\": a\n#import \"@local/own:1.0.0\"\n#include \"parts/a.typ\"\n",
            ),
            (
                "parts/a.typ",
                "#import \"@preview/two:0.1.0\"\n#import \"@preview/not a name\"\n",
            ),
            ("unused.typ", "#import \"@preview/three:1.0.0\"\n"),
        ]);
        let found = asked_for("main.typ", |f| files.get(f).map(|s| s.to_string()));
        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            ["@preview/one:1.0.0", "@preview/two:0.1.0"]
        );
    }
}
