// SPDX-License-Identifier: AGPL-3.0-or-later

//! Keeps a fault in one piece of work from closing Quoin (issue #433).
//!
//! A panic in what is given to [`held`] ends that work alone, and whoever
//! asked says that it could not be done. A panic anywhere else ends the
//! program, as nobody can say what state it left things in. What was being
//! written is kept for the next start (`unsaved.rs`).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many pieces of work are being held. Typst sets pages on threads of its
/// own as well, so it is not for one thread to know.
static HELD: AtomicUsize = AtomicUsize::new(0);

/// Has a panic outside of [`held`] end the program, once it has said why.
pub fn install() {
    let say = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |why| {
        say(why);
        if HELD.load(Ordering::SeqCst) == 0 {
            std::process::abort();
        }
    }));
}

/// What `work` comes to, or nothing where a fault in Quoin stopped it. Whoever
/// calls this puts right what it may have left half done.
pub(crate) fn held<T>(work: impl FnOnce() -> T) -> Option<T> {
    HELD.fetch_add(1, Ordering::SeqCst);
    let made = catch_unwind(AssertUnwindSafe(work));
    HELD.fetch_sub(1, Ordering::SeqCst);
    made.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_ends_only_the_work_that_has_it() {
        assert_eq!(held(|| 3), Some(3));
        assert_eq!(held(|| -> u8 { panic!("as a test") }), None);
        // One inside another is told to the inner one.
        assert_eq!(held(|| held(|| -> u8 { panic!("as a test") })), Some(None));
    }
}
