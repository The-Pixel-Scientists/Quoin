//! What the test files share.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Tests run as on a computer where nobody has set git up.
pub fn no_git_settings() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        use git2::ConfigLevel::{Global, System, XDG};
        for level in [Global, XDG, System] {
            // SAFETY: runs once, before any test in this process uses git.
            unsafe { git2::opts::set_search_path(level, "/nowhere") }.unwrap(); // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage (see SAFETY above)
        }
    });
}

/// A folder of the test's own, removed at the end.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        no_git_settings();
        // Never one used before: Windows cannot clear a folder that an
        // earlier part of the same test still has open.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let (id, n) = (std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(format!("quoin-versions-{name}-{id}-{n}")); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[allow(dead_code)] // not every test file reads
    pub fn read(&self, path: &str) -> String {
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
