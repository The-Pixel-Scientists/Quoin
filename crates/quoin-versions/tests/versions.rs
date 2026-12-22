//! Keeping, listing and going back to versions, in a folder of its own and
//! inside a larger repository.

use std::fs;
use std::path::{Path, PathBuf};

use git2::{Repository, Signature};
use quoin_versions::{ChangeKind, Versions, folder_size};

/// Tests run as on a computer where nobody has set git up.
fn no_git_settings() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        use git2::ConfigLevel::{Global, ProgramData, System, XDG};
        for level in [Global, XDG, System, ProgramData] {
            // SAFETY: runs once, before any test in this process uses git.
            unsafe { git2::opts::set_search_path(level, "/nowhere") }.unwrap(); // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage (see SAFETY above)
        }
    });
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        no_git_settings();
        let dir =
            std::env::temp_dir().join(format!("quoin-versions-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }
}

impl std::ops::Deref for Folder {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn notes(v: &Versions) -> Vec<String> {
    let list = v.list(None, 50).unwrap();
    list.versions.into_iter().map(|v| v.note).collect()
}

/// A repository with a report in `papers/[draft] report` and other work.
fn larger(name: &str) -> (Folder, PathBuf) {
    let outer = Folder::new(name);
    let doc = outer.join("papers/[draft] report");
    outer.write("papers/[draft] report/main.typ", "= One");
    outer.write("code/lib.rs", "fn a() {}");
    let repo = Repository::init(&*outer).unwrap();
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let who = Signature::now("Sam", "sam@example.org").unwrap();
    repo.commit(Some("HEAD"), &who, &who, "Everything so far", &tree, &[])
        .unwrap();
    (outer, doc)
}

#[test]
fn a_folder_without_git_has_no_versions_until_asked() {
    let dir = Folder::new("start");
    dir.write("main.typ", "Hello");
    dir.write("figures/a.svg", "<svg/>");
    assert!(Versions::open(&dir).unwrap().is_none());
    assert_eq!(folder_size(&dir).files, 2);
    assert_eq!(folder_size(&dir).bytes, 11);

    let v = Versions::start(&dir).unwrap();
    assert_eq!(v.list(None, 50).unwrap().versions, []);
    let first = v.save("First version", "Ada").unwrap().unwrap();
    assert_eq!(first.note, "First version");
    assert!(v.changes().unwrap().is_empty());
    assert_eq!(v.save("Again", "Ada").unwrap(), None, "nothing changed");
    assert!(v.larger_folder().is_none());
    // Git's own folder is not part of the document.
    assert_eq!(folder_size(&dir).files, 2);
}

#[test]
fn versions_are_listed_newest_first_a_page_at_a_time() {
    let dir = Folder::new("list");
    let v = Versions::start(&dir).unwrap();
    for n in 1..=5 {
        dir.write("main.typ", &format!("Draft {n}"));
        v.save(&format!("Draft {n}\n\nMore words"), "Ada").unwrap();
    }
    let page = v.list(None, 2).unwrap();
    assert!(page.more);
    assert_eq!(page.versions[0].note, "Draft 5");
    let next = v.list(Some(&page.versions[1].id), 3).unwrap();
    assert!(!next.more);
    let names: Vec<_> = next.versions.iter().map(|v| v.note.as_str()).collect();
    assert_eq!(names, ["Draft 3", "Draft 2", "Draft 1"]);
}

#[test]
fn a_version_nobody_described_says_what_changed() {
    let dir = Folder::new("describe");
    let v = Versions::start(&dir).unwrap();
    dir.write("main.typ", "a");
    v.save("", "Ada").unwrap();
    dir.write("main.typ", "b");
    dir.write("notes.typ", "n");
    dir.write("refs.bib", "r");
    v.save(" ", "Ada").unwrap();
    fs::remove_file(dir.join("notes.typ")).unwrap();
    let changes = v.changes().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Removed);
    v.save("", "Ada").unwrap();
    assert_eq!(
        notes(&v),
        ["Removed notes.typ", "Changed 3 files", "Added main.typ"]
    );
}

#[test]
fn going_back_keeps_everything_and_can_be_undone() {
    let dir = Folder::new("restore");
    let v = Versions::start(&dir).unwrap();
    dir.write("main.typ", "Good");
    dir.write("chapters/one.typ", "One");
    let good = v.save("Good", "Ada").unwrap().unwrap();
    dir.write("main.typ", "Worse");
    fs::remove_file(dir.join("chapters/one.typ")).unwrap();
    v.save("Worse", "Ada").unwrap();
    dir.write("main.typ", "Not in any version yet");
    dir.write("extra.typ", "Extra");

    let done = v.restore(&good.id, "Ada").unwrap();
    assert_eq!(done.files, ["chapters/one.typ", "extra.typ", "main.typ"]);
    assert_eq!(dir.read("main.typ"), "Good");
    assert_eq!(dir.read("chapters/one.typ"), "One");
    assert!(!dir.join("extra.typ").exists());
    assert!(v.changes().unwrap().is_empty());

    let kept = done.saved_first.unwrap();
    assert_eq!(kept.note, "Changed 2 files");
    v.restore(&kept.id, "Ada").unwrap();
    assert_eq!(dir.read("main.typ"), "Not in any version yet");
    assert_eq!(dir.read("extra.typ"), "Extra");
    assert_eq!(
        notes(&v),
        [
            "Went back to: Changed 2 files",
            "Went back to: Good",
            "Changed 2 files",
            "Worse",
            "Good"
        ]
    );

    // Going back to how things already are changes nothing.
    let again = v.restore(&kept.id, "Ada").unwrap();
    assert!(again.files.is_empty() && again.saved_first.is_none());
    assert_eq!(notes(&v).len(), 5);
}

#[test]
fn ignored_files_are_neither_saved_nor_touched() {
    let dir = Folder::new("ignored");
    dir.write(".gitignore", "*.pdf\n");
    dir.write("main.typ", "a");
    dir.write("out.pdf", "pdf");
    dir.write("Thumbs.db", "junk");
    dir.write("main.typ.quoin-tmp", "half a save");
    let v = Versions::start(&dir).unwrap();
    let seen: Vec<_> = v.changes().unwrap().into_iter().map(|c| c.path).collect();
    assert_eq!(seen, [".gitignore", "main.typ"]);
    let first = v.save("One", "Ada").unwrap().unwrap();
    dir.write("main.typ", "b");
    v.save("Two", "Ada").unwrap();
    v.restore(&first.id, "Ada").unwrap();
    assert_eq!(dir.read("out.pdf"), "pdf");
    assert_eq!(dir.read("Thumbs.db"), "junk");
}

#[test]
fn a_document_in_a_larger_repository_keeps_to_its_own_folder() {
    let (outer, doc) = larger("larger");
    let repo = Repository::open(&*outer).unwrap();
    // Someone is part way through other work: one change staged, one not.
    outer.write("code/lib.rs", "fn staged() {}");
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("code/lib.rs")).unwrap();
    index.write().unwrap();
    outer.write("code/new.rs", "fn untracked() {}");
    // A folder whose name would match the document's if taken as a pattern.
    outer.write("papers/d report/main.typ", "Not ours");

    let v = Versions::open(&doc).unwrap().unwrap();
    assert!(v.larger_folder().is_some());
    assert!(v.changes().unwrap().is_empty());
    outer.write("papers/[draft] report/main.typ", "= Two");
    outer.write("papers/[draft] report/new.typ", "New");
    let changed: Vec<_> = v.changes().unwrap().into_iter().map(|c| c.path).collect();
    assert_eq!(changed, ["main.typ", "new.typ"]);
    v.save("Second draft", "Ada").unwrap().unwrap();

    // The commit holds the document only; the staged work is still staged.
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    let tree = head.tree().unwrap();
    let lib = tree.get_path(Path::new("code/lib.rs")).unwrap();
    assert_eq!(repo.find_blob(lib.id()).unwrap().content(), b"fn a() {}");
    assert!(tree.get_path(Path::new("papers/d report")).is_err());
    let status = |p: &str| repo.status_file(Path::new(p)).unwrap();
    assert_eq!(status("code/lib.rs"), git2::Status::INDEX_MODIFIED);
    assert_eq!(status("code/new.rs"), git2::Status::WT_NEW);
    assert_eq!(
        status("papers/[draft] report/new.typ"),
        git2::Status::CURRENT
    );

    // A commit elsewhere in the repository is not a version of this document.
    let who = Signature::now("Sam", "sam@example.org").unwrap();
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    repo.commit(Some("HEAD"), &who, &who, "Code only", &tree, &[&head])
        .unwrap();
    assert_eq!(notes(&v), ["Second draft", "Everything so far"]);

    let first = v.list(None, 50).unwrap().versions[1].id.clone();
    let done = v.restore(&first, "Ada").unwrap();
    assert_eq!(done.files, ["main.typ", "new.typ"]);
    assert_eq!(fs::read_to_string(doc.join("main.typ")).unwrap(), "= One");
    assert_eq!(outer.read("code/lib.rs"), "fn staged() {}");
    assert_eq!(outer.read("code/new.rs"), "fn untracked() {}");
    assert_eq!(status("code/lib.rs"), git2::Status::CURRENT);
}

#[test]
fn a_folder_the_larger_repository_ignores_starts_its_own() {
    let (outer, _) = larger("ignored-outer");
    outer.write(".gitignore", "private/\n");
    outer.write("private/letter/main.typ", "Dear");
    let doc = outer.join("private/letter");
    assert!(Versions::open(&doc).unwrap().is_none());
    let v = Versions::start(&doc).unwrap();
    v.save("First", "Ada").unwrap().unwrap();
    assert!(doc.join(".git").is_dir());
    assert_eq!(notes(&v), ["First"]);
}

#[test]
fn hooks_never_run() {
    let dir = Folder::new("hooks");
    let v = Versions::start(&dir).unwrap();
    for hook in ["pre-commit", "post-commit", "post-checkout"] {
        dir.write(&format!(".git/hooks/{hook}"), "#!/bin/sh\ntouch ran\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(format!(".git/hooks/{hook}"));
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    dir.write("main.typ", "a");
    let first = v.save("One", "Ada").unwrap().unwrap();
    dir.write("main.typ", "b");
    v.restore(&first.id, "Ada").unwrap();
    assert!(!dir.join("ran").exists());
}

#[test]
fn files_kept_with_a_git_add_on_are_refused() {
    let dir = Folder::new("lfs");
    dir.write(".gitattributes", "*.tif filter=lfs diff=lfs\n");
    dir.write("main.typ", "a");
    let v = Versions::start(&dir).unwrap();
    v.save("Text only", "Ada").unwrap().unwrap();
    dir.write("photo.tif", "big");
    let why = v.save("With a photo", "Ada").unwrap_err().to_string();
    assert!(why.contains("photo.tif") && why.contains("lfs"), "{why}");
}

#[test]
fn a_repository_part_way_through_something_is_left_alone() {
    let (outer, doc) = larger("busy");
    let repo = Repository::open(&*outer).unwrap();
    outer.write("papers/[draft] report/main.typ", "= Two");
    let v = Versions::open(&doc).unwrap().unwrap();
    let head = repo.head().unwrap().target().unwrap();
    outer.write(".git/MERGE_HEAD", &format!("{head}\n"));
    assert!(v.save("x", "Ada").is_err());
    fs::remove_file(outer.join(".git/MERGE_HEAD")).unwrap();
    repo.set_head_detached(head).unwrap();
    let why = v.save("x", "Ada").unwrap_err().to_string();
    assert!(why.contains("branch"), "{why}");
}

#[test]
fn ids_that_are_not_versions_are_refused() {
    let dir = Folder::new("ids");
    dir.write("main.typ", "a");
    let v = Versions::start(&dir).unwrap();
    v.save("One", "Ada").unwrap();
    for bad in ["", "HEAD", "main", "abc123", &"0".repeat(40)] {
        assert!(v.restore(bad, "Ada").is_err(), "{bad} was allowed");
    }
}

#[test]
fn the_choice_to_save_a_version_with_each_save_is_kept() {
    let dir = Folder::new("on-save");
    let v = Versions::start(&dir).unwrap();
    assert!(!v.on_save());
    v.set_on_save(true).unwrap();
    assert!(Versions::open(&dir).unwrap().unwrap().on_save());
}

#[test]
fn going_back_never_writes_over_a_file_no_version_holds() {
    let dir = Folder::new("ignored-later");
    let v = Versions::start(&dir).unwrap();
    dir.write("main.typ", "a");
    dir.write("plan.pdf", "old plan");
    let first = v.save("With the plan", "Ada").unwrap().unwrap();
    fs::remove_file(dir.join("plan.pdf")).unwrap();
    dir.write(".gitignore", "*.pdf\n");
    v.save("Without it", "Ada").unwrap();
    dir.write("plan.pdf", "new plan");
    let why = v.restore(&first.id, "Ada").unwrap_err().to_string();
    assert!(why.contains("plan.pdf"), "{why}");
    assert_eq!(dir.read("plan.pdf"), "new plan");
}

#[test]
fn files_come_back_byte_for_byte() {
    let dir = Folder::new("bytes");
    let v = Versions::start(&dir).unwrap();
    let mixed = "One\r\nTwo\nThree\r\n";
    dir.write("main.typ", mixed);
    let first = v.save("Mixed line ends", "Ada").unwrap().unwrap();
    dir.write("main.typ", "Other");
    v.restore(&first.id, "Ada").unwrap();
    assert_eq!(dir.read("main.typ"), mixed);
}

#[test]
fn versions_carry_the_name_given_unless_git_has_one() {
    let dir = Folder::new("author");
    let v = Versions::start(&dir).unwrap();
    dir.write("main.typ", "a");
    assert_eq!(v.git_author(), None);
    let first = v.save("One", " Ada <ada> Lovelace ").unwrap().unwrap();
    assert_eq!(first.author, "Ada ada Lovelace");
    dir.write("main.typ", "b");
    assert_eq!(v.save("Two", "").unwrap().unwrap().author, "Someone");

    let repo = Repository::open(&*dir).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Grace Hopper").unwrap();
    assert_eq!(v.git_author().as_deref(), Some("Grace Hopper"));
    dir.write("main.typ", "c");
    assert_eq!(
        v.save("Three", "Ada").unwrap().unwrap().author,
        "Grace Hopper"
    );
    config.set_str("user.email", "grace@example.org").unwrap();
    dir.write("main.typ", "d");
    v.save("Four", "Ada").unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.author().email().unwrap(), "grace@example.org");
}
