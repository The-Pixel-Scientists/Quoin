//! Publishing and bringing in versions: to a folder on every system, and
//! on Unix to a small web server and a stand-in for `ssh`, both answering
//! with the real `git`.

mod common;

use std::path::Path;

use common::Folder;
use git2::Repository;
use quoin_versions::{Kind, Versions, Why};

/// A document with one version, in a folder of its own.
fn document(name: &str) -> (Folder, Versions) {
    let dir = Folder::new(name);
    dir.write("main.typ", "= Report\n\nOne.\n\nTwo.\n\nThree.\n");
    let v = Versions::start(&dir).unwrap();
    v.save("First", "Ada").unwrap().unwrap();
    (dir, v)
}

fn tip(at: &Path, branch: &str) -> Option<String> {
    let repo = Repository::open(at).unwrap();
    let commit = repo
        .find_reference(&format!("refs/heads/{branch}"))
        .ok()?
        .peel_to_commit()
        .unwrap();
    Some(commit.summary().unwrap().unwrap().to_string())
}

/// A second copy of what is published at `from`, as a colleague has it.
fn colleague(name: &str, from: &Path) -> (Folder, Versions) {
    let dir = Folder::new(name);
    let v = Versions::start(&dir).unwrap();
    let repo = Repository::open(&*dir).unwrap();
    let mut remote = repo.remote("origin", from.to_str().unwrap()).unwrap();
    remote.fetch(&["main"], None, None).unwrap();
    let theirs = repo
        .find_reference("refs/remotes/origin/main")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    repo.branch("main", &theirs, false).unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    (dir, v)
}

#[test]
fn an_empty_folder_becomes_somewhere_to_publish() {
    let (dir, v) = document("folder-doc");
    let shared = Folder::new("folder-shared");
    assert_eq!(v.destination().unwrap(), None);
    let address = v.set_destination(shared.to_str().unwrap()).unwrap();
    assert_eq!(address.kind, Kind::Folder);
    assert_eq!(v.destination().unwrap().unwrap().waiting, None);

    assert!(v.publish(None).unwrap().sent);
    assert_eq!(tip(&shared, "main").as_deref(), Some("First"));
    assert_eq!(v.destination().unwrap().unwrap().waiting, Some(0));
    assert!(!v.publish(None).unwrap().sent, "there was nothing new");

    dir.write("main.typ", "= Report\n");
    v.save("Shorter", "Ada").unwrap();
    assert_eq!(v.destination().unwrap().unwrap().waiting, Some(1));
    v.publish(None).unwrap();
    assert_eq!(tip(&shared, "main").as_deref(), Some("Shorter"));
}

#[test]
fn folders_in_use_are_not_published_to() {
    let (dir, v) = document("in-use-doc");
    let full = Folder::new("in-use");
    full.write("holiday.jpg", "x");
    for bad in [&*full, &*dir, &full.join("missing")] {
        assert!(
            v.set_destination(bad.to_str().unwrap()).is_err(),
            "{bad:?} was taken"
        );
    }
    assert_eq!(v.destination().unwrap(), None);
    let why = v.publish(None).unwrap_err();
    assert!(why.message.contains("where to publish"), "{why}");
}

#[test]
fn a_new_address_starts_from_nothing_published() {
    let (_dir, v) = document("move-doc");
    let (one, two) = (Folder::new("move-one"), Folder::new("move-two"));
    v.set_destination(one.to_str().unwrap()).unwrap();
    v.publish(None).unwrap();
    v.set_destination(two.to_str().unwrap()).unwrap();
    assert_eq!(v.destination().unwrap().unwrap().waiting, None);
    v.publish(None).unwrap();
    assert_eq!(tip(&two, "main").as_deref(), Some("First"));
}

#[test]
fn two_people_can_publish_to_one_place() {
    let (ada, a) = document("two-ada");
    let shared = Folder::new("two-shared");
    a.set_destination(shared.to_str().unwrap()).unwrap();
    a.publish(None).unwrap();
    let (ben, b) = colleague("two-ben", &shared);
    ben.write("main.typ", "= Report\n\nOne.\n\nTwo.\n\nThree, by Ben.\n");
    ben.write("refs.bib", "@book{x}");
    b.save("Ben's", "Ben").unwrap();
    b.publish(None).unwrap();

    // Ada has changed another paragraph, not yet in a version.
    ada.write("main.typ", "= Report by Ada\n\nOne.\n\nTwo.\n\nThree.\n");
    a.save("Ada's", "Ada").unwrap();
    let why = a.publish(None).unwrap_err();
    assert_eq!(why.why, Why::Behind);
    ada.write("notes.typ", "Unsaved as a version");

    let came = a.bring_in(None, "Ada").unwrap();
    assert_eq!(came.versions, 1);
    assert_eq!(came.files, ["main.typ", "refs.bib"]);
    assert_eq!(
        ada.read("main.typ"),
        "= Report by Ada\n\nOne.\n\nTwo.\n\nThree, by Ben.\n"
    );
    assert_eq!(ada.read("notes.typ"), "Unsaved as a version");
    assert!(a.changes().unwrap().is_empty());
    a.publish(None).unwrap();

    // Ben has nothing of his own, so he simply moves up to Ada's.
    assert_eq!(b.bring_in(None, "Ben").unwrap().versions, 3);
    assert_eq!(ben.read("notes.typ"), "Unsaved as a version");
    assert!(b.changes().unwrap().is_empty());
    assert_eq!(b.bring_in(None, "Ben").unwrap().versions, 0);
    assert_eq!(b.destination().unwrap().unwrap().waiting, Some(0));
}

#[test]
fn versions_come_in_from_the_address_that_is_shown() {
    let (ada, a) = document("fork-ada");
    let (mine, other) = (Folder::new("fork-mine"), Folder::new("fork-other"));
    a.set_destination(other.to_str().unwrap()).unwrap();
    a.publish(None).unwrap();
    a.set_destination(mine.to_str().unwrap()).unwrap();
    a.publish(None).unwrap();
    // Set by hand to fetch from one place and send to another.
    let repo = Repository::open(&*ada).unwrap();
    repo.remote_set_url("origin", other.to_str().unwrap())
        .unwrap();
    repo.remote_set_pushurl("origin", mine.to_str()).unwrap();
    let there = a.destination().unwrap().unwrap();
    assert_eq!(there.address, mine.to_str().unwrap());

    for (place, words) in [(&mine, "Mine"), (&other, "Other")] {
        let (dir, v) = colleague(&format!("fork-{words}-copy"), place);
        dir.write("main.typ", words);
        v.save(words, "Ben").unwrap();
        v.publish(None).unwrap();
    }
    assert_eq!(a.bring_in(None, "Ada").unwrap().versions, 1);
    assert_eq!(ada.read("main.typ"), "Mine");
}

#[test]
fn clashing_words_leave_the_document_alone() {
    let (ada, a) = document("clash-ada");
    let shared = Folder::new("clash-shared");
    a.set_destination(shared.to_str().unwrap()).unwrap();
    a.publish(None).unwrap();
    let (ben, b) = colleague("clash-ben", &shared);
    ben.write("main.typ", "= Ben's title\n");
    b.save("Ben's", "Ben").unwrap();
    b.publish(None).unwrap();
    ada.write("main.typ", "= Ada's title\n");
    a.save("Ada's", "Ada").unwrap();
    let why = a.bring_in(None, "Ada").unwrap_err();
    assert!(why.message.contains("main.typ"), "{why}");
    assert_eq!(ada.read("main.typ"), "= Ada's title\n");
    assert!(a.changes().unwrap().is_empty());
}

#[test]
fn a_different_document_is_not_joined() {
    let (_a, a) = document("other-a");
    let other = Folder::new("other-b");
    other.write("main.typ", "Quite another document");
    let b = Versions::start(&other).unwrap();
    b.save("First", "Ben").unwrap();
    let shared = Folder::new("other-shared");
    a.set_destination(shared.to_str().unwrap()).unwrap();
    a.publish(None).unwrap();
    b.set_destination(shared.to_str().unwrap()).unwrap();
    assert_eq!(b.publish(None).unwrap_err().why, Why::Behind);
    let why = b.bring_in(None, "Ben").unwrap_err();
    assert!(why.message.contains("different document"), "{why}");
}

#[cfg(unix)]
mod servers {
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};

    use super::*;
    use quoin_versions::Login;

    /// Each request's path and sign-in.
    type Seen = Vec<(String, Option<String>)>;

    /// Serves the bare repository `repo` at `/ada/report.git` to anyone who
    /// signs in as `ada` with `token`. Notes each request and its sign-in.
    struct Server {
        address: String,
        seen: Arc<Mutex<Seen>>,
    }

    /// `ada:good` and the like, as a browser would send it.
    const GOOD: &str = "Basic YWRhOmdvb2Q=";

    fn serve(repo: &Path) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (repo, notes) = (repo.to_path_buf(), seen.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &repo, &notes);
            }
        });
        Server { address, seen }
    }

    fn answer(stream: TcpStream, repo: &Path, seen: &Mutex<Seen>) {
        let mut from = BufReader::new(stream.try_clone().unwrap());
        let mut first = String::new();
        from.read_line(&mut first).unwrap();
        let (mut length, mut auth) = (0, None);
        loop {
            let mut line = String::new();
            from.read_line(&mut line).unwrap();
            let Some((name, value)) = line.trim_end().split_once(": ") else {
                break;
            };
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.parse().unwrap(),
                "authorization" => {
                    assert!(auth.is_none(), "two sign-ins in one request");
                    auth = Some(value.to_string());
                }
                _ => {}
            }
        }
        let mut body = vec![0; length];
        from.read_exact(&mut body).unwrap();
        let path = first.split(' ').nth(1).unwrap_or("").to_string();
        seen.lock().unwrap().push((path.clone(), auth.clone()));
        let mut to = stream;
        let mut reply = |status: &str, headers: &str, body: &[u8]| {
            let head = format!(
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n",
                body.len()
            );
            to.write_all(head.as_bytes()).unwrap();
            let _ = to.write_all(body);
        };
        if let Some(rest) = path.strip_prefix("/old/") {
            return reply("301 Moved", &format!("Location: /ada/{rest}\r\n"), b"");
        }
        if path.starts_with("/away/") {
            let there = "Location: https://elsewhere.invalid/ada/report.git\r\n";
            return reply("301 Moved", there, b"");
        }
        if path.starts_with("/page") {
            return reply("200 OK", "Content-Type: text/html\r\n", b"<h1>Hello</h1>");
        }
        if auth.as_deref() != Some(GOOD) {
            return reply("401 No", "WWW-Authenticate: Basic realm=\"x\"\r\n", b"");
        }
        let git = |args: &[&str], input: &[u8]| {
            let mut child = Command::new("git")
                .args(args)
                .arg(repo)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(input).unwrap();
            child.wait_with_output().unwrap().stdout
        };
        for service in ["receive-pack", "upload-pack"] {
            if path == format!("/ada/report.git/info/refs?service=git-{service}") {
                let line = format!("# service=git-{service}\n");
                let mut out = format!("{:04x}{line}0000", line.len() + 4).into_bytes();
                out.extend(git(&[service, "--stateless-rpc", "--advertise-refs"], b""));
                let kind = format!("Content-Type: application/x-git-{service}-advertisement\r\n");
                return reply("200 OK", &kind, &out);
            }
            if path == format!("/ada/report.git/git-{service}") {
                let out = git(&[service, "--stateless-rpc"], &body);
                let kind = format!("Content-Type: application/x-git-{service}-result\r\n");
                return reply("200 OK", &kind, &out);
            }
        }
        reply("404 Missing", "", b"");
    }

    fn login(token: &str) -> Login {
        Login {
            user: "ada".into(),
            token: token.into(),
        }
    }

    fn bare(name: &str) -> Folder {
        let dir = Folder::new(name);
        let mut options = git2::RepositoryInitOptions::new();
        Repository::init_opts(&*dir, options.bare(true).initial_head("main").unwrap()).unwrap();
        dir
    }

    #[test]
    fn a_website_takes_versions_with_a_token() {
        let (dir, v) = document("web-doc");
        let there = bare("web-there");
        let server = serve(&there);
        v.set_destination(&format!("{}/ada/report.git", server.address))
            .unwrap();
        assert_eq!(v.destination().unwrap().unwrap().kind, Kind::Web);

        let why = v.publish(None).unwrap_err();
        assert_eq!(why.why, Why::Token);
        let why = v.publish(Some(&login("bad"))).unwrap_err();
        assert_eq!(why.why, Why::Token);
        assert!(why.message.contains("did not accept"), "{why}");
        assert!(!format!("{why:?} {:?}", login("bad")).contains("bad\""));

        v.publish(Some(&login("good"))).unwrap();
        assert_eq!(tip(&there, "main").as_deref(), Some("First"));
        dir.write("figure.svg", &"<path/>".repeat(20_000));
        v.save("With a figure", "Ada").unwrap();
        v.publish(Some(&login("good"))).unwrap();
        assert_eq!(tip(&there, "main").as_deref(), Some("With a figure"));

        // And back again, into another copy.
        let copy = Folder::new("web-copy");
        copy.write("main.typ", "x");
        let c = Versions::start(&copy).unwrap();
        c.set_destination(&format!("{}/ada/report.git", server.address))
            .unwrap();
        c.save("Other", "Ben").unwrap();
        let why = c.bring_in(Some(&login("good")), "Ben").unwrap_err();
        assert!(why.message.contains("different document"), "{why}");
        assert_eq!(copy.read("main.typ"), "x");
    }

    #[test]
    fn a_name_in_the_address_does_not_sign_in_twice() {
        let (_dir, v) = document("named-doc");
        let there = bare("named-there");
        let server = serve(&there);
        let named = server.address.replace("http://", "http://ada@");
        v.set_destination(&format!("{named}/ada/report.git"))
            .unwrap();
        assert_eq!(v.publish(None).unwrap_err().why, Why::Token);
        v.publish(Some(&login("good"))).unwrap();
        assert_eq!(tip(&there, "main").as_deref(), Some("First"));
        let seen = server.seen.lock().unwrap();
        assert_eq!(seen[0].1, None, "a name alone was sent as a sign-in");
        assert!(
            seen[1..]
                .iter()
                .all(|(_, auth)| auth.as_deref() == Some(GOOD))
        );
    }

    #[test]
    fn a_token_goes_only_to_its_own_site() {
        let (dir, v) = document("scope-doc");
        let there = bare("scope-there");
        let (mine, other) = (serve(&there), serve(&there));
        let good = login("good");

        // Renamed on the same site: followed, still signed in.
        v.set_destination(&format!("{}/old/report.git", mine.address))
            .unwrap();
        v.publish(Some(&good)).unwrap();
        assert_eq!(tip(&there, "main").as_deref(), Some("First"));

        // Sent on to another site: stopped before anything goes there.
        v.set_destination(&format!("{}/away/report.git", mine.address))
            .unwrap();
        let why = v.publish(Some(&good)).unwrap_err();
        assert!(why.message.contains("elsewhere.invalid"), "{why}");

        // A folder's settings can point one address at another site. What
        // is shown, and what the token is for, is where it really goes.
        v.set_destination(&format!("{}/ada/report.git", mine.address))
            .unwrap();
        let repo = Repository::open(&*dir).unwrap();
        repo.config()
            .unwrap()
            .set_str(
                &format!("url.{}/.insteadof", other.address),
                &format!("{}/", mine.address),
            )
            .unwrap();
        let v = Versions::open(&dir).unwrap().unwrap();
        let shown = v.destination().unwrap().unwrap().address;
        assert!(shown.starts_with(&other.address), "{shown}");
        assert!(other.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn a_web_page_is_not_a_repository() {
        let (_dir, v) = document("page-doc");
        let server = serve(&bare("page-there"));
        v.set_destination(&format!("{}/page", server.address))
            .unwrap();
        let why = v.publish(Some(&login("good"))).unwrap_err();
        assert!(why.message.contains("web page"), "{why}");
        v.set_destination("http://127.0.0.1:1/ada/r.git").unwrap();
        let why = v.publish(Some(&login("good"))).unwrap_err();
        assert!(why.message.contains("could not be reached"), "{why}");
    }

    /// One test, since it changes which `ssh` this process finds.
    #[test]
    fn an_ssh_server_is_reached_with_the_computers_own_ssh() {
        use std::os::unix::fs::PermissionsExt;
        let bin = Folder::new("ssh-bin");
        bin.write(
            "ssh",
            "#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/calls\"\ncase \"$*\" in\n*stranger*) echo 'Host key verification failed.' >&2; exit 255;;\n*locked*) echo 'git@locked: Permission denied (publickey).' >&2; exit 255;;\nesac\nfor last; do :; done\nexec sh -c \"$last\"\n",
        );
        fs::set_permissions(bin.join("ssh"), fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        // SAFETY: only this test changes the environment, and what else runs
        // in this process reads PATH through Rust, which takes a lock.
        unsafe { std::env::set_var("PATH", path) }; // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage (see SAFETY above)

        let (_dir, v) = document("ssh-doc");
        let there = bare("ssh it's there");
        v.set_destination(&format!("ssh://git@example.org:2222{}", there.display()))
            .unwrap();
        v.publish(None).unwrap();
        assert_eq!(tip(&there, "main").as_deref(), Some("First"));
        let calls = bin.read("calls");
        assert!(
            calls.contains("BatchMode=yes") && calls.contains("-p 2222 -- git@example.org"),
            "{calls}"
        );
        assert_eq!(v.bring_in(None, "Ada").unwrap().versions, 0);

        v.set_destination("git@stranger:ada/r.git").unwrap();
        let why = v.publish(None).unwrap_err();
        assert!(why.message.contains("not met that server"), "{why}");
        v.set_destination("git@locked:ada/r.git").unwrap();
        let why = v.publish(None).unwrap_err();
        assert!(why.message.contains("SSH key"), "{why}");
    }
}
