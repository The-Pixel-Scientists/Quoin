// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line between the assistant's app and the running Quoin.
//!
//! An assistant app starts `quoin --mcp` and talks to it over standard
//! input and output. That small process passes each tool call to the Quoin
//! the person has open, over a port only this computer can reach. The port
//! and a fresh secret are in a file only the person's account can read,
//! and are made anew each time the connection is switched on. Switched
//! off, nothing listens.
//!
//! A call is one line of JSON and so is its answer. The secret comes in
//! that line, so a web page that finds the port cannot use it: what a
//! browser sends is not a call.

use std::fs;
use std::io::{BufReader, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::protocol::read_line;

/// The most bytes a call may hold.
const MAX_CALL: usize = 4 * 1024 * 1024;
/// The most bytes an answer may hold: pictures of pages, or a PDF.
const MAX_ANSWER: usize = 64 * 1024 * 1024;
/// How long a connection may take to send its call.
const CALL_WAIT: Duration = Duration::from_secs(5);
/// How long a tool may take.
const ANSWER_WAIT: Duration = Duration::from_secs(120);
/// The most calls answered at once.
const MOST_AT_ONCE: usize = 8;

/// Where the running Quoin listens, as its file says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub port: u16,
    pub secret: String,
}

#[derive(Serialize, Deserialize)]
struct Call {
    secret: String,
    tool: String,
    arguments: Value,
}

/// Runs a tool and gives its MCP result.
pub type Answerer = Arc<dyn Fn(&str, Value) -> Value + Send + Sync>;

/// Quoin listening for calls. It stops when dropped.
pub struct Listening {
    pub link: Link,
    stop: Arc<AtomicBool>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The listener waits for a connection; this one lets it see the stop.
        let _ = TcpStream::connect(address(self.link.port));
    }
}

fn address(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

fn new_secret() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares without telling, by how long it takes, where they first differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// Starts listening on a free port of this computer.
pub fn listen(answer: Answerer) -> std::io::Result<Listening> {
    let listener = TcpListener::bind(address(0))?;
    let link = Link {
        port: listener.local_addr()?.port(),
        secret: new_secret()?,
    };
    let stop = Arc::new(AtomicBool::new(false));
    let (stopped, secret) = (stop.clone(), link.secret.clone());
    let busy = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new()
        .name("assistant".into())
        .spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                if busy.fetch_add(1, Ordering::SeqCst) >= MOST_AT_ONCE {
                    busy.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let (answer, secret, done) = (answer.clone(), secret.clone(), busy.clone());
                let started = std::thread::Builder::new()
                    .name("assistant-call".into())
                    .spawn(move || {
                        let _done = Done(done);
                        let _ = reply(stream, &secret, &answer);
                    });
                if started.is_err() {
                    busy.fetch_sub(1, Ordering::SeqCst);
                }
            }
        })?;
    Ok(Listening { link, stop })
}

/// Counts a call as over even when answering it panics.
struct Done(Arc<AtomicUsize>);

impl Drop for Done {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn reply(mut stream: TcpStream, secret: &str, answer: &Answerer) -> std::io::Result<()> {
    stream.set_read_timeout(Some(CALL_WAIT))?;
    stream.set_write_timeout(Some(ANSWER_WAIT))?;
    let Some(line) = read_line(&mut BufReader::new(&stream), MAX_CALL)? else {
        return Ok(());
    };
    // Anything but a call with the secret gets no answer at all.
    let Ok(call) = serde_json::from_slice::<Call>(&line) else {
        return Ok(());
    };
    if !same(&call.secret, secret) {
        return Ok(());
    }
    let result = answer(&call.tool, call.arguments);
    writeln!(stream, "{result}")
}

/// Calls a tool of the running Quoin.
pub fn call(link: &Link, tool: &str, arguments: Value) -> std::io::Result<Value> {
    let mut stream = TcpStream::connect(address(link.port))?;
    stream.set_write_timeout(Some(CALL_WAIT))?;
    stream.set_read_timeout(Some(ANSWER_WAIT))?;
    let call = Call {
        secret: link.secret.clone(),
        tool: tool.to_string(),
        arguments,
    };
    writeln!(stream, "{}", serde_json::to_string(&call)?)?;
    let line = read_line(&mut BufReader::new(&stream), MAX_ANSWER)?
        .ok_or_else(|| std::io::Error::other("no answer"))?;
    Ok(serde_json::from_slice(&line)?)
}

impl Link {
    /// Writes the link where `quoin --mcp` looks, readable by this account only.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.tmp");
        let _ = fs::remove_file(&tmp);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&tmp)?.write_all(&serde_json::to_vec(self)?)?;
        fs::rename(tmp, file)
    }

    pub fn load(file: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use serde_json::json;

    use super::*;

    #[test]
    fn a_call_needs_the_secret_and_stops_with_the_switch() {
        let heard = listen(Arc::new(|tool, args| json!({"tool": tool, "args": args}))).unwrap();
        let link = heard.link.clone();
        assert_eq!(
            call(&link, "read_text", json!({"from": 3})).unwrap(),
            json!({"tool": "read_text", "args": {"from": 3}})
        );
        let wrong = Link {
            secret: "0".repeat(64),
            ..link.clone()
        };
        assert!(call(&wrong, "read_text", json!({})).is_err());

        // A web page's request is not a call, and gets nothing back.
        let mut page = TcpStream::connect(address(link.port)).unwrap();
        page.write_all(b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n{}")
            .unwrap();
        let mut got = Vec::new();
        let _ = page.read_to_end(&mut got);
        assert!(got.is_empty());

        drop(heard);
        // The port closes as soon as the listener sees the stop.
        let closed = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            call(&link, "read_text", json!({})).is_err()
                && TcpStream::connect(address(link.port)).is_err()
        });
        assert!(closed, "still listening");
    }

    #[test]
    fn the_link_file_is_for_this_account_only() {
        let dir = std::env::temp_dir().join(format!("quoin-link-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let file = dir.join("assistant-link.json");
        let link = Link {
            port: 1234,
            secret: new_secret().unwrap(),
        };
        link.save(&file).unwrap();
        link.save(&file).unwrap();
        assert_eq!(Link::load(&file), Some(link));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let _ = fs::remove_dir_all(dir);
    }
}
