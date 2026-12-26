// SPDX-License-Identifier: AGPL-3.0-or-later
//! Adding to a PDF that Typst made, by an update at its end: Typst's own bytes
//! stay as they are. Comments (#287) and crop marks (#310) use it.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The file Typst made, and what is to go after it.
pub(crate) struct Update {
    file: Vec<u8>,
    /// Where each object of the file starts.
    offsets: Vec<usize>,
    /// What follows the word `trailer`, as it was written.
    trailer: String,
    /// Where the file's own list of objects starts.
    list: usize,
    /// The objects to add, or to put in the place of one that is there.
    objects: BTreeMap<usize, Vec<u8>>,
    next: usize,
}

impl Update {
    /// Reads the plain list of objects at the end of a PDF. `None` for one
    /// that is not written the way Typst writes it.
    pub(crate) fn read(file: Vec<u8>) -> Option<Self> {
        let find = |what: &[u8]| file.windows(what.len()).rposition(|w| w == what);
        let end = find(b"startxref")?;
        let number = std::str::from_utf8(&file[end + 9..]).ok()?;
        let list: usize = number.split_whitespace().next()?.parse().ok()?;
        let trailer_at = find(b"trailer")?;
        let entries = std::str::from_utf8(file.get(list..trailer_at)?).ok()?;
        let mut lines = entries.strip_prefix("xref")?.trim_start().lines();
        let count: usize = lines.next()?.strip_prefix("0 ")?.trim().parse().ok()?;
        let offsets: Option<Vec<usize>> = lines
            .take(count)
            .map(|l| l.split_whitespace().next()?.parse().ok())
            .collect();
        let offsets = offsets.filter(|o| o.len() == count)?;
        let trailer = String::from_utf8_lossy(&file[trailer_at + 7..end]).into_owned();
        Some(Self {
            next: count,
            trailer,
            list,
            offsets,
            objects: BTreeMap::new(),
            file,
        })
    }

    /// What the object `id` holds, for one that is no stream.
    pub(crate) fn object(&self, id: usize) -> Option<&str> {
        let at = *self.offsets.get(id)?;
        let rest = self.file.get(at..)?;
        let end = rest.windows(6).position(|w| w == b"endobj")?;
        let whole = std::str::from_utf8(&rest[..end]).ok()?;
        Some(whole.strip_prefix(&format!("{id} 0 obj"))?.trim())
    }

    /// The object that all others hang from.
    pub(crate) fn root(&self) -> Option<usize> {
        reference(&self.trailer, "/Root")
    }

    /// The objects of the pages in order.
    pub(crate) fn pages(&self) -> Option<Vec<usize>> {
        let mut out = Vec::new();
        let mut waiting = vec![reference(self.object(self.root()?)?, "/Pages")?];
        while let Some(id) = waiting.pop() {
            let object = self.object(id)?;
            let Some(at) = object.find("/Kids[") else {
                out.push(id);
                continue;
            };
            let kids = &object[at + 6..];
            let kids: Option<Vec<usize>> = kids[..kids.find(']')?]
                .split('R')
                .filter(|k| !k.trim().is_empty())
                .map(|k| k.split_whitespace().next()?.parse().ok())
                .collect();
            waiting.extend(kids?.into_iter().rev());
        }
        Some(out)
    }

    /// Puts `object` in the place of the one that is `id`.
    pub(crate) fn put(&mut self, id: usize, object: impl Into<Vec<u8>>) {
        self.objects.insert(id, object.into());
    }

    /// The stream `id`: what its dictionary holds, and its bytes as they are.
    pub(crate) fn stream(&self, id: usize) -> Option<(&str, &[u8])> {
        let rest = self.file.get(*self.offsets.get(id)?..)?;
        let start = rest.windows(6).position(|w| w == b"stream")?;
        let head = std::str::from_utf8(&rest[..start]).ok()?;
        let head = head.strip_prefix(&format!("{id} 0 obj"))?.trim();
        let head = head.strip_prefix("<<")?.strip_suffix(">>")?;
        let bytes = &rest[start + 6..];
        let bytes = bytes.strip_prefix(b"\r\n").or(bytes.strip_prefix(b"\n"))?;
        let length = &head[head.find("/Length")? + 7..];
        let digits: String = length
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        Some((head, bytes.get(..digits.parse().ok()?)?))
    }

    pub(crate) fn add(&mut self, object: impl Into<Vec<u8>>) -> usize {
        let id = self.next;
        self.next += 1;
        self.objects.insert(id, object.into());
        id
    }

    /// The file with what was added at its end.
    pub(crate) fn finish(mut self) -> Option<Vec<u8>> {
        let (root, info) = (
            reference(&self.trailer, "/Root")?,
            reference(&self.trailer, "/Info"),
        );
        if !self.file.ends_with(b"\n") {
            self.file.push(b'\n');
        }
        let mut list = String::from("xref\n0 1\n0000000000 65535 f\r\n");
        for (id, object) in &self.objects {
            let _ = write!(list, "{id} 1\n{:010} 00000 n\r\n", self.file.len());
            self.file.extend(format!("{id} 0 obj\n").as_bytes());
            self.file.extend(object);
            self.file.extend(b"\nendobj\n");
        }
        let at = self.file.len();
        let info = info.map_or(String::new(), |id| format!("/Info {id} 0 R"));
        let own = self.trailer.find("/ID[").and_then(|from| {
            let end = from + self.trailer[from..].find(']')?;
            self.trailer.get(from..=end)
        });
        let own = own.unwrap_or_default();
        let _ = write!(
            list,
            "trailer\n<</Size {}/Root {root} 0 R{info}{own}/Prev {}>>\nstartxref\n{at}\n%%EOF\n",
            self.next, self.list
        );
        self.file.extend(list.as_bytes());
        Some(self.file)
    }
}

/// The object that `key` points at.
pub(crate) fn reference(object: &str, key: &str) -> Option<usize> {
    let rest = &object[object.find(key)? + key.len()..];
    let mut parts = rest.split_whitespace();
    let id = parts.next()?.parse().ok()?;
    (parts.next()? == "0" && parts.next()?.starts_with('R')).then_some(id)
}
