// SPDX-License-Identifier: AGPL-3.0-or-later

//! The thread that sets a document's pages (issue #314).
//!
//! Each letter typed sets the pages again, and Typst keeps much of what it
//! worked out for the next time. Done on whichever thread was free, that was
//! spread over dozens of them, and on Linux each keeps a store of memory of
//! its own that is seldom given back: a report of 115 pages came to hold 5
//! GB. On one thread, with less of the past kept, it is 1 GB.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Sender, channel};
use std::thread;

type Job = Box<dyn FnOnce() + Send>;

/// Does what it is given one after another, on a thread of its own that ends
/// when this is dropped.
#[derive(Clone)]
pub struct Setter(Sender<Job>);

impl Setter {
    pub fn new() -> std::io::Result<Self> {
        let (jobs, given) = channel::<Job>();
        thread::Builder::new().name("pages".into()).spawn(move || {
            for job in given {
                // One that fails is told to whoever asked, by no answer
                // coming, and the next still has its turn.
                let _ = catch_unwind(AssertUnwindSafe(job));
            }
        })?;
        Ok(Self(jobs))
    }

    pub async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, String> {
        let (tell, mut told) = tauri::async_runtime::channel(1);
        self.0
            .send(Box::new(move || {
                let _ = tell.try_send(work());
            }))
            .map_err(|e| e.to_string())?;
        told.recv()
            .await
            .ok_or_else(|| "The pages could not be drawn.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_is_done_in_turn_on_one_thread_and_goes_on_after_a_failure() {
        let setter = Setter::new().unwrap();
        let on = || thread::current().id();
        tauri::async_runtime::block_on(async {
            let first = setter.run(on).await.unwrap();
            assert_ne!(first, on());
            let failed: Result<(), String> = setter.run(|| panic!("as a test")).await;
            assert!(failed.is_err());
            assert_eq!(setter.run(on).await.unwrap(), first);
        });
    }
}
