//! Where versions are published to: an address the person gives, checked
//! before anything is sent there.

use std::path::Path;

use serde::Serialize;
use url::{Host, Url};

use crate::{Error, Result, refuse};

/// How an address is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A website, signed in to with an access token.
    Web,
    /// A server reached with the person's own SSH key.
    Ssh,
    /// A folder on this computer or a shared drive.
    Folder,
}

/// An address Quoin can publish to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub kind: Kind,
    /// As given, without spaces around it. Never holds a password.
    pub text: String,
}

const HELP: &str = "Paste the address your git website gives for the repository, such as https://example.org/you/report.git";

impl Address {
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim();
        let ok = |kind| {
            Ok(Self {
                kind,
                text: text.to_string(),
            })
        };
        if text.is_empty() || text.chars().any(char::is_control) {
            return refuse(&format!("{HELP}."));
        }
        if Path::new(text).is_absolute() {
            return ok(Kind::Folder);
        }
        if !text.contains("://") {
            return match ssh_parts(text) {
                Some(_) => ok(Kind::Ssh),
                None => refuse(&format!("That is not a full address. {HELP}.")),
            };
        }
        let Ok(url) = Url::parse(text) else {
            return refuse(&format!("That address cannot be read. {HELP}."));
        };
        match url.scheme() {
            "https" | "http" => {
                if url.password().is_some() {
                    return refuse(
                        "Take the password out of the address and put it in the access token box, so it is kept safely.",
                    );
                }
                if url.scheme() == "http" && !is_this_computer(&url) {
                    return refuse(
                        "That address starts with http, so your token and your document could be read on the way. Use the one that starts with https.",
                    );
                }
                ok(Kind::Web)
            }
            "ssh" => match ssh_parts(text) {
                Some(_) => ok(Kind::Ssh),
                None => refuse(&format!("That address cannot be read. {HELP}.")),
            },
            "file" => ok(Kind::Folder),
            other => Err(Error(format!(
                "Quoin cannot publish to an address that starts with {other}. {HELP}."
            ))),
        }
    }

    /// The name in the address, such as `you` in `https://you@example.org`.
    pub fn user(&self) -> Option<String> {
        let url = Url::parse(&self.text).ok()?;
        (self.kind == Kind::Web && !url.username().is_empty()).then(|| url.username().to_string())
    }

    /// The scheme, host and port: a token goes nowhere else.
    pub fn origin(&self) -> Option<url::Origin> {
        (self.kind == Kind::Web)
            .then(|| Url::parse(&self.text).ok().map(|u| u.origin()))
            .flatten()
    }
}

fn is_this_computer(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// An SSH address taken apart: who and where, the port, and the path there.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ssh {
    pub target: String,
    pub port: Option<u16>,
    pub path: String,
}

/// Reads `ssh://you@host:22/path` and `you@host:path`. Parts that `ssh`
/// could take for an option are refused, since the address may come from a
/// folder someone else made.
pub(crate) fn ssh_parts(text: &str) -> Option<Ssh> {
    let (target, port, path) = if let Some(rest) = text.strip_prefix("ssh://") {
        let (place, path) = rest.split_once('/')?;
        let (target, port) = match place.rsplit_once(':') {
            Some((target, port)) if !port.contains(']') => (target, Some(port.parse().ok()?)),
            _ => (place, None),
        };
        // `/~you/report` starts from a home folder, as git reads it.
        let path = if path.starts_with('~') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        (target, port, path)
    } else {
        let (target, path) = text.split_once(':')?;
        (target, None, path.to_string())
    };
    let (user, host) = match target.rsplit_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, target),
    };
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let word = |s: &str, more: &[char]| {
        !s.is_empty()
            && !s.starts_with('-')
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c) || more.contains(&c))
    };
    if !word(host, &[':']) || user.is_some_and(|u| !word(u, &['+'])) {
        return None;
    }
    if path.is_empty() || path == "/" || path.starts_with(['-', ':']) || path.contains(['\n', '\0'])
    {
        return None;
    }
    Some(Ssh {
        target: match user {
            Some(user) => format!("{user}@{host}"),
            None => host.to_string(),
        },
        port,
        path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(text: &str) -> Option<Kind> {
        Address::parse(text).ok().map(|a| a.kind)
    }

    #[test]
    fn addresses_people_paste_are_understood() {
        assert_eq!(
            kind(" https://example.org/ada/report.git "),
            Some(Kind::Web)
        );
        assert_eq!(kind("https://ada@example.org:8443/r"), Some(Kind::Web));
        assert_eq!(kind("http://localhost:3000/ada/r"), Some(Kind::Web));
        assert_eq!(kind("http://[::1]:3000/r"), Some(Kind::Web));
        assert_eq!(kind("git@example.org:ada/report.git"), Some(Kind::Ssh));
        assert_eq!(kind("ssh://git@example.org:2222/srv/r"), Some(Kind::Ssh));
        #[cfg(unix)]
        assert_eq!(kind("/media/usb/report.git"), Some(Kind::Folder));
        #[cfg(windows)]
        assert_eq!(kind(r"S:\Shared\report.git"), Some(Kind::Folder));
    }

    #[test]
    fn unsafe_or_unreadable_addresses_are_refused() {
        for bad in [
            "",
            "report",
            "http://example.org/ada/r",
            "https://ada:secret@example.org/r",
            "git://example.org/r",
            "ext::sh -c touch% /tmp/x",
            "ssh://-oProxyCommand=touch/x",
            "-oProxyCommand=touch:x",
            "git@example.org:-x",
            "a b@example.org:x",
        ] {
            assert_eq!(kind(bad), None, "{bad} was allowed");
        }
        let why = Address::parse("https://ada:secret@example.org/r")
            .unwrap_err()
            .to_string();
        assert!(!why.contains("secret"));
    }

    #[test]
    fn ssh_addresses_come_apart_as_git_reads_them() {
        let read = |text: &str| ssh_parts(text).map(|s| (s.target, s.port, s.path));
        let some = |t: &str, p, path: &str| Some((t.to_string(), p, path.to_string()));
        assert_eq!(
            read("git@example.org:ada/r.git"),
            some("git@example.org", None, "ada/r.git")
        );
        assert_eq!(
            read("ssh://git@example.org:2222/srv/r"),
            some("git@example.org", Some(2222), "/srv/r")
        );
        assert_eq!(
            read("ssh://example.org/~ada/r"),
            some("example.org", None, "~ada/r")
        );
        assert_eq!(
            read("ssh://git@[::1]:22/r"),
            some("git@::1", Some(22), "/r")
        );
    }
}
