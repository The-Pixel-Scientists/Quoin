// SPDX-License-Identifier: AGPL-3.0-or-later

//! The thread that sets a document's pages (issue #314).
//!
//! Each letter typed sets the pages again, and Typst keeps much of what it
//! worked out for the next time. Done on whichever thread was free, that was
//! spread over dozens of them, and on Linux each keeps a store of memory of
//! its own that is seldom given back: a report of 115 pages came to hold 5
//! GB. On one thread, with less of the past kept, it is 1 GB.
//!
//! Typst cannot be stopped, and a loop in a document may never end. So once
//! the thread has been at one thing for long, what comes after goes to a new
//! one, and the writer who takes the loop out sees pages again.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

type Job = Box<dyn FnOnce() + Send>;

/// When a thread began what it is doing.
type Since = Arc<Mutex<Option<Instant>>>;

/// How long one thing may take before the next need not wait for it.
const LONG: Duration = Duration::from_secs(5);

/// How many threads may be left to finish by themselves. Each may keep a
/// core busy until Quoin closes.
const MOST_LEFT: usize = 2;

const STUCK: &str = "Something in the document never finishes, such as a loop with no end. Take it out and save, then close the document and open it again.";

fn began(since: &Since) -> Option<Instant> {
    *since.lock().unwrap_or_else(|p| p.into_inner())
}

/// Does what it is given one after another, on a thread of its own that ends
/// when this is dropped.
#[derive(Clone)]
pub struct Setter {
    jobs: Sender<Job>,
    since: Since,
}

impl Setter {
    pub fn new() -> std::io::Result<Self> {
        let (jobs, given) = channel::<Job>();
        let since = Since::default();
        let at = since.clone();
        let now = move |doing: Option<Instant>| {
            *at.lock().unwrap_or_else(|p| p.into_inner()) = doing;
        };
        thread::Builder::new().name("pages".into()).spawn(move || {
            for job in given {
                // One that fails is told to whoever asked, by no answer
                // coming, and the next still has its turn.
                now(Some(Instant::now()));
                let _ = catch_unwind(AssertUnwindSafe(job));
                now(None);
            }
        })?;
        Ok(Self { jobs, since })
    }

    pub async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, String> {
        let (tell, mut told) = tauri::async_runtime::channel(1);
        self.jobs
            .send(Box::new(move || {
                let _ = tell.try_send(work());
            }))
            .map_err(|e| e.to_string())?;
        told.recv()
            .await
            .ok_or_else(|| "The pages could not be drawn.".into())
    }
}

/// The thread a document's pages are set on now, and those left at something
/// that may never end.
pub struct Setters {
    now: Setter,
    left: Vec<Since>,
}

impl Setters {
    pub fn new() -> std::io::Result<Self> {
        Ok(Self {
            now: Setter::new()?,
            left: Vec::new(),
        })
    }

    /// Where to set the pages: on the same thread as last time, unless it is
    /// taking long over something. An error once as many as may be left are.
    pub fn next(&mut self) -> Result<Setter, String> {
        self.next_after(LONG)
    }

    fn next_after(&mut self, long: Duration) -> Result<Setter, String> {
        self.left.retain(|since| began(since).is_some());
        if began(&self.now.since).is_some_and(|at| at.elapsed() >= long) {
            if self.left.len() == MOST_LEFT {
                return Err(STUCK.into());
            }
            let new = Setter::new().map_err(crate::words::words)?;
            let old = std::mem::replace(&mut self.now, new);
            self.left.push(old.since);
        }
        Ok(self.now.clone())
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

    #[test]
    fn what_never_ends_holds_up_nothing_after_it() {
        let mut setters = Setters::new().unwrap();
        let (ends, waits) = channel::<()>();
        let waits = Arc::new(Mutex::new(waits));
        let stick = |setter: Setter| {
            let waits = waits.clone();
            let (tell, told) = channel();
            thread::spawn(move || {
                let _ = tauri::async_runtime::block_on(setter.run(move || {
                    tell.send(()).unwrap();
                    let _ = waits.lock().unwrap().recv();
                }));
            });
            told.recv().unwrap();
        };
        stick(setters.next_after(LONG).unwrap());
        // Not long yet, so the next waits its turn.
        let _ = setters.next_after(LONG).unwrap();
        assert!(setters.left.is_empty());
        let on = || thread::current().id();
        let run = |setter: Setter| tauri::async_runtime::block_on(setter.run(on));
        let second = setters.next_after(Duration::ZERO).unwrap();
        assert_eq!(setters.left.len(), 1);
        run(second.clone()).unwrap();
        // Only so many are left like that.
        stick(second);
        stick(setters.next_after(Duration::ZERO).unwrap());
        assert!(setters.next_after(Duration::ZERO).is_err());
        assert_eq!(setters.left.len(), MOST_LEFT);
        // One that ends after all makes room.
        drop(ends);
        while setters.left.iter().any(|since| began(since).is_some()) {
            thread::yield_now();
        }
        run(setters.next_after(LONG).unwrap()).unwrap();
        assert!(setters.left.is_empty());
    }
}
