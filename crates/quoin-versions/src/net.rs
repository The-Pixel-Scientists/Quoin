//! How libgit2 reaches a website or an SSH server.
//!
//! libgit2's own network code is left out of the build. A website is
//! reached with the HTTP client Quoin already has, which trusts what the
//! computer trusts and uses its proxy settings. An SSH server is reached
//! with the computer's own `ssh`, so the person's keys, agent and settings
//! work as they do everywhere else.
//!
//! The repository's settings may come from someone else, so none of them
//! choose a program, a proxy, or where a token goes: a [`Login`] is sent
//! only to the scheme, host and port it was given for.

use std::cell::RefCell;
use std::fmt;
use std::io::{self, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use git2::transport::{Service, SmartSubtransport, SmartSubtransportStream, Transport, register};
use git2::{ErrorClass, ErrorCode};
use reqwest::StatusCode;
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use reqwest::redirect::Policy;
use url::Url;

use crate::address::ssh_parts;
use crate::publish::{PublishError, Why};

/// A name and access token for one website.
#[derive(Clone)]
pub struct Login {
    pub user: String,
    pub token: String,
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Login(kept private)")
    }
}

/// One publish or fetch: what it may sign in with, and what went wrong in
/// words the person can use, which libgit2's own error would lose.
pub(crate) struct Job {
    login: Option<(url::Origin, Login)>,
    failure: Mutex<Option<PublishError>>,
}

impl Job {
    pub fn new(login: Option<(url::Origin, Login)>) -> Arc<Self> {
        Arc::new(Self {
            login,
            failure: Mutex::new(None),
        })
    }

    fn fail(&self, why: Why, message: impl Into<String>) -> git2::Error {
        let message = message.into();
        let mut failure = self.failure.lock().unwrap_or_else(|p| p.into_inner());
        failure.get_or_insert(PublishError {
            why,
            message: message.clone(),
        });
        git2::Error::new(ErrorCode::GenericError, ErrorClass::Net, message)
    }

    pub fn failure(&self) -> Option<PublishError> {
        self.failure
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
    }

    fn sign(&self, url: &str, request: RequestBuilder) -> RequestBuilder {
        match (&self.login, Url::parse(url)) {
            (Some((origin, login)), Ok(url)) if url.origin() == *origin => {
                request.basic_auth(&login.user, Some(&login.token))
            }
            _ => request,
        }
    }
}

thread_local! {
    /// The job libgit2 is doing on this thread. It asks for a transport on
    /// the thread that publishes, with no way to pass this along.
    static JOB: RefCell<Option<Arc<Job>>> = const { RefCell::new(None) };
}

/// Does `work`, whose connections belong to `job`.
pub(crate) fn with_job<T>(job: &Arc<Job>, work: impl FnOnce() -> T) -> T {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        fn current() -> Result<Arc<Job>, git2::Error> {
            JOB.with_borrow(Clone::clone)
                .ok_or_else(|| git2::Error::from_str("nothing is being published"))
        }
        fn web<'r>(remote: &'r git2::Remote<'_>) -> Result<Transport<'r>, git2::Error> {
            let web = Web {
                job: current()?,
                moved: Mutex::default(),
            };
            Transport::smart(remote, true, web)
        }
        fn ssh<'r>(remote: &'r git2::Remote<'_>) -> Result<Transport<'r>, git2::Error> {
            Transport::smart(remote, false, Ssh { job: current()? })
        }
        // SAFETY: every connection is made inside `with_job`, which waits
        // here until all three are registered.
        // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage (see SAFETY above)
        unsafe {
            let _ = register("https", web);
            let _ = register("http", web);
            let _ = register("ssh", ssh);
        }
    });
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            JOB.set(None);
        }
    }
    JOB.set(Some(job.clone()));
    let _clear = Clear;
    work()
}

fn service_name(action: Service) -> &'static str {
    match action {
        Service::UploadPackLs | Service::UploadPack => "git-upload-pack",
        Service::ReceivePackLs | Service::ReceivePack => "git-receive-pack",
    }
}

fn client() -> Result<&'static Client, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            // The updater may have chosen it already; either way it is ring.
            #[allow(deprecated)] // The updater's choice; a second one would double the crypto code.
            let _ = rustls::crypto::ring::default_provider().install_default();
            Client::builder()
                // Some servers speak git only to a client that says it is git.
                .user_agent(concat!("git/2.0 (quoin ", env!("CARGO_PKG_VERSION"), ")"))
                .connect_timeout(Duration::from_secs(20))
                // Long enough for a document full of pictures on a slow line.
                .timeout(Duration::from_secs(20 * 60))
                // A repository that has been renamed is followed on the same
                // site. Another site is never sent anything.
                .redirect(Policy::custom(|attempt| {
                    let same = attempt
                        .previous()
                        .first()
                        .is_some_and(|first| first.origin() == attempt.url().origin());
                    if same && attempt.previous().len() < 5 {
                        attempt.follow()
                    } else {
                        attempt.stop()
                    }
                }))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// `url` without the name it may hold. The HTTP client would turn the name
/// into a sign-in of its own, next to the one from the [`Login`].
fn without_name(url: &str) -> String {
    match Url::parse(url) {
        Ok(mut url) if !url.username().is_empty() => {
            let _ = url.set_username("");
            url.into()
        }
        _ => url.to_string(),
    }
}

struct Web {
    job: Arc<Job>,
    /// Where the repository turned out to be, if it has been renamed. A
    /// redirect would turn what is sent there into a plain question, so what
    /// follows the first question goes straight to the new address.
    moved: Mutex<Option<String>>,
}

impl SmartSubtransport for Web {
    fn action(
        &self,
        url: &str,
        action: Service,
    ) -> Result<Box<dyn SmartSubtransportStream>, git2::Error> {
        let service = service_name(action);
        let url = without_name(url.trim_end_matches('/'));
        if matches!(action, Service::UploadPackLs | Service::ReceivePackLs) {
            let question = format!("/info/refs?service={service}");
            let url = format!("{url}{question}");
            let client = client().map_err(|e| self.job.fail(Why::Other, e))?;
            let request = self.job.sign(&url, client.get(&url));
            let response = send(&self.job, request, &format!("{service}-advertisement"))?;
            *self.moved.lock().unwrap_or_else(|p| p.into_inner()) = response
                .url()
                .as_str()
                .strip_suffix(&question)
                .map(str::to_string);
            return Ok(Box::new(Reading(response)));
        }
        let moved = self.moved.lock().unwrap_or_else(|p| p.into_inner());
        let url = moved.clone().unwrap_or(url);
        Ok(Box::new(Sending {
            job: self.job.clone(),
            url: format!("{url}/{service}"),
            service,
            body: Vec::new(),
            response: None,
        }))
    }

    fn close(&self) -> Result<(), git2::Error> {
        Ok(())
    }
}

/// Sends a request and checks that git answered it.
fn send(job: &Job, request: RequestBuilder, expect: &str) -> Result<Response, git2::Error> {
    let response = request.send().map_err(|e| {
        let what = if e.is_timeout() {
            "The server took too long to answer. Try again in a moment."
        } else {
            "The server could not be reached. Check the address and that this computer is online."
        };
        job.fail(Why::Other, what)
    })?;
    let signed_in = job.login.is_some();
    let status = response.status();
    let refused = |why, message: &str| Err(job.fail(why, message));
    match status {
        s if s.is_success() => {}
        StatusCode::UNAUTHORIZED if !signed_in => {
            return refused(Why::Token, "The server needs an access token.");
        }
        StatusCode::UNAUTHORIZED => {
            return refused(
                Why::Token,
                "The server did not accept the access token. It may have run out, or belong to another site.",
            );
        }
        StatusCode::FORBIDDEN => {
            return refused(
                Why::Token,
                "The server knows the access token, but does not let it do this here. Give the token permission to read and write this repository, or use another.",
            );
        }
        StatusCode::NOT_FOUND => {
            return refused(
                if signed_in { Why::Other } else { Why::Token },
                "The server has no repository at that address, or keeps it private from this access token.",
            );
        }
        StatusCode::PAYLOAD_TOO_LARGE => {
            return refused(
                Why::Other,
                "The server says that is too much at once. A large picture or data file is the likely cause.",
            );
        }
        s if s.is_redirection() => {
            let to = response
                .headers()
                .get(LOCATION)
                .and_then(|l| l.to_str().ok())
                .and_then(|l| response.url().join(l).ok())
                .and_then(|u| u.host_str().map(str::to_string));
            return refused(
                Why::Other,
                &match to {
                    Some(host) => format!(
                        "That address now leads to {host}. Nothing was sent there. If you trust it, use its address instead."
                    ),
                    None => "That address leads somewhere else, so nothing was sent.".into(),
                },
            );
        }
        s => {
            return refused(
                Why::Other,
                &format!("The server could not do that (it answered {}).", s.as_u16()),
            );
        }
    }
    let kind = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !kind.starts_with(&format!("application/x-{expect}")) {
        return refused(
            Why::Other,
            "There is a web page at that address, not a git repository. Look on the page for the address to clone it.",
        );
    }
    Ok(response)
}

struct Reading(Response);

impl Read for Reading {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for Reading {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Gathers what libgit2 writes, and sends it when libgit2 starts to read.
struct Sending {
    job: Arc<Job>,
    url: String,
    service: &'static str,
    body: Vec<u8>,
    response: Option<Response>,
}

impl Write for Sending {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.body.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for Sending {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let response = match &mut self.response {
            Some(response) => response,
            None => {
                let client = client().map_err(io::Error::other)?;
                let request = client
                    .post(&self.url)
                    .header(
                        CONTENT_TYPE,
                        format!("application/x-{}-request", self.service),
                    )
                    .header(ACCEPT, format!("application/x-{}-result", self.service))
                    .body(std::mem::take(&mut self.body));
                let request = self.job.sign(&self.url, request);
                let response = send(&self.job, request, &format!("{}-result", self.service))
                    .map_err(|e| io::Error::other(e.message().to_string()))?;
                self.response.insert(response)
            }
        };
        response.read(buf)
    }
}

struct Ssh {
    job: Arc<Job>,
}

impl SmartSubtransport for Ssh {
    fn action(
        &self,
        url: &str,
        action: Service,
    ) -> Result<Box<dyn SmartSubtransportStream>, git2::Error> {
        let Some(to) = ssh_parts(url) else {
            return Err(self
                .job
                .fail(Why::Other, "That SSH address cannot be read."));
        };
        // The server's shell reads this, so the path is quoted for it. A
        // leading ~ is left out of the quotes, so it means a home folder.
        let (home, path) = match to.path.strip_prefix('~') {
            Some(rest) => match rest.split_once('/') {
                Some((user, rest)) if user.chars().all(|c| c.is_ascii_alphanumeric()) => {
                    (format!("~{user}/"), rest.to_string())
                }
                _ => (String::new(), to.path.clone()),
            },
            None => (String::new(), to.path.clone()),
        };
        let there = format!(
            "{} {home}'{}'",
            service_name(action),
            path.replace('\'', r"'\''")
        );
        let mut command = Command::new("ssh");
        // Quoin has no terminal to answer questions in.
        command.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=20"]);
        // A server that goes quiet is given up on after a minute.
        command.args([
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=4",
        ]);
        if let Some(port) = to.port {
            command.args(["-p", &port.to_string()]);
        }
        command
            .args(["--", &to.target, &there])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|_| {
            self.job.fail(
                Why::Other,
                "This address needs the ssh program, which is not on this computer. Use the address that starts with https instead.",
            )
        })?;
        let said = child.stderr.take().map(|mut err| {
            std::thread::spawn(move || {
                let mut text = Vec::new();
                let _ = err.by_ref().take(8 * 1024).read_to_end(&mut text);
                // Keep reading, so a talkative server is never blocked.
                let _ = io::copy(&mut err, &mut io::sink());
                String::from_utf8_lossy(&text).into_owned()
            })
        });
        Ok(Box::new(Talking {
            job: self.job.clone(),
            to: child.stdin.take(),
            from: child.stdout.take(),
            said,
            child,
            heard: false,
        }))
    }

    fn close(&self) -> Result<(), git2::Error> {
        Ok(())
    }
}

/// A running `ssh`.
struct Talking {
    job: Arc<Job>,
    child: Child,
    to: Option<ChildStdin>,
    from: Option<ChildStdout>,
    said: Option<JoinHandle<String>>,
    /// Whether the server has said anything git can use.
    heard: bool,
}

impl Read for Talking {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let from = self.from.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        let n = from.read(buf)?;
        if n > 0 {
            self.heard = true;
        } else if !self.heard && !buf.is_empty() {
            self.to.take();
            let said = self
                .said
                .take()
                .and_then(|s| s.join().ok())
                .unwrap_or_default();
            let message = explain_ssh(&said);
            self.job.fail(Why::Other, message.clone());
            return Err(io::Error::other(message));
        }
        Ok(n)
    }
}

impl Write for Talking {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.to
            .as_mut()
            .ok_or(io::ErrorKind::BrokenPipe)?
            .write(data)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.to.as_mut().map_or(Ok(()), Write::flush)
    }
}

impl Drop for Talking {
    fn drop(&mut self) {
        // Closing both ends lets ssh finish; if it does not, stop it.
        self.to.take();
        self.from.take();
        for _ in 0..20 {
            if matches!(self.child.try_wait(), Ok(Some(_)) | Err(_)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What ssh's own words mean for the person.
fn explain_ssh(said: &str) -> String {
    let has = |s: &str| said.contains(s);
    if has("Host key verification failed") {
        "This computer has not met that server before, so ssh will not trust it yet. Connect to it once with ssh in a terminal, check that it is the right one, then publish again.".into()
    } else if has("Permission denied") {
        "The server did not accept your SSH key. Check that your key is added there and, if it has a passphrase, that it is unlocked on this computer. An address that starts with https works with an access token instead.".into()
    } else if has("Could not resolve") || has("timed out") || has("refused") || has("unreachable") {
        "The server could not be reached. Check the address and that this computer is online."
            .into()
    } else {
        match said.lines().map(str::trim).rfind(|l| !l.is_empty()) {
            Some(last) => format!("The server said: {last}"),
            None => "The server closed the connection without saying why.".into(),
        }
    }
}
