// SPDX-License-Identifier: AGPL-3.0-or-later
//! Citations in a Word document. Each is a field as Zotero writes them, which
//! shows the same words and holds what the work is. Someone with Zotero can
//! add to them, change the style and have the list made again; Word alone
//! takes them for words. Mendeley Desktop and Quoin's own import read them too.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::LazyLock;

use hayagriva::citationberg::StyleClass;
use hayagriva::types::{Date, EntryType, FormatString, Person};
use hayagriva::{Entry, Library as Works};
use serde_json::{Map, Value, json};
use typst::comemo::Track;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Packed,
    Recipe, Scope, Selector, Smart, StyleChain, TargetElem, Transformation,
};
use typst::introspection::Introspector;
use typst::loading::{Load, LoadSource, Loaded};
use typst::model::{BibliographyElem, CitationForm, CiteElem, CiteGroup};
use typst::syntax::{Span, Spanned};
use typst::{Library, World};
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement};

use crate::docx_contents::field_start;
use crate::dom::{attr, escape, words_of};

/// Holds what a citation is of, on a span round it.
const CITES: &str = "data-cites";

/// Adds the rule that keeps what each citation is of to `library`.
pub(crate) fn keep(library: &mut Library) {
    library.styles.push(Recipe::new(
        Some(Selector::Elem(CiteGroup::ELEM, None)),
        Transformation::Func(Func::from(&KEEP)),
        Span::detached(),
    ));
}

static KEEP: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        // A drawing that goes in as a picture has no fields.
        let of = it.to_packed::<CiteGroup>().and_then(|g| cited(&g.children));
        let Some(of) = of.filter(|_| styles.get(TargetElem::target).is_html()) else {
            return Ok(it.into_value());
        };
        Ok(HtmlElem::new(typst_html::tag::span)
            .with_attr(HtmlAttr::constant(CITES), of)
            .with_body(Some(it))
            .pack()
            .into_value())
    }),
    name: "citations",
    title: "Citations",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

/// The works that the citations among `children` are of, or `None` when one
/// of them says something that no other program would.
fn cited(children: &[Content]) -> Option<String> {
    let plain = StyleChain::default();
    let mut out = Vec::new();
    for cite in children.iter().filter_map(|c| c.to_packed::<CiteElem>()) {
        let form = match cite.form.get(plain) {
            Some(CitationForm::Normal) => "",
            Some(CitationForm::Prose) => "prose",
            Some(CitationForm::Full) => "full",
            Some(CitationForm::Author) => "author",
            Some(CitationForm::Year) => "year",
            None => return None,
        };
        if matches!(cite.style.get_ref(plain), Smart::Custom(_)) {
            return None;
        }
        let at = cite.supplement.get_ref(plain).as_ref();
        out.push(json!({
            "key": cite.key.resolve().as_str(),
            "at": at.map(|s| s.plain_text().to_string()).unwrap_or_default(),
            "form": form,
        }));
    }
    (!out.is_empty()).then(|| Value::Array(out).to_string())
}

/// What the document's list of works says of them.
#[derive(Default)]
pub(crate) struct Cites {
    /// Each work as CSL has it, by its key.
    works: HashMap<String, Value>,
    /// The style's address, by which Zotero knows it.
    style: String,
    /// How many citations there are so far.
    written: usize,
}

impl Cites {
    /// Reads the works. There are none when Zotero could not make the same
    /// list: it has one to a document, of what is cited and no more, so
    /// every citation has to be one it can count. In a style that cites in
    /// notes, the note is Typst's own.
    pub(crate) fn of(document: &HtmlDocument, world: &dyn World) -> Self {
        let plain = StyleChain::default();
        let Some(list) = only_list(document).filter(|list| !list.full.get(plain)) else {
            return Self::default();
        };
        let style = list.style.get_ref(plain).derived.get();
        let loaded = files(&list, world);
        let works = loaded.iter().filter_map(read);
        Self {
            works: works
                .flat_map(|w| w.into_iter())
                .map(|e| (e.key().to_string(), csl(&e)))
                .collect(),
            style: style.info.id.clone(),
            written: 0,
        }
    }

    /// The start of the field for the citation `el`.
    pub(crate) fn field(&mut self, el: &HtmlElement) -> Option<String> {
        let of = said(el)?;
        let part = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
        let mut items = Vec::new();
        for cite in &of {
            let key = part(cite, "key");
            let work = self.works.get(&key)?;
            let mut item = Map::new();
            item.insert("id".into(), work["id"].clone());
            item.insert("uris".into(), json!([address(&key)]));
            item.insert("itemData".into(), work.clone());
            item.extend(place(&part(cite, "at")));
            let form = part(cite, "form");
            if !form.is_empty() {
                item.insert("quoinForm".into(), form.into());
            }
            items.push(Value::Object(item));
        }
        let shown = words_of(el);
        let shown = shown.trim();
        if shown.is_empty() {
            return None;
        }
        self.written += 1;
        let mut said = json!({
            "formattedCitation": shown,
            "plainCitation": shown,
            "noteIndex": 0,
        });
        // Zotero has no such form, so it leaves the words as they are.
        if of.iter().any(|c| !part(c, "form").is_empty()) {
            said["dontUpdate"] = true.into();
        }
        let citation = json!({
            "citationID": letters(&(self.written, shown)),
            "properties": said,
            "citationItems": items,
            "schema": "https://github.com/citation-style-language/schema/raw/master/csl-citation.json",
        });
        let what = format!("ADDIN ZOTERO_ITEM CSL_CITATION {citation}");
        Some(field_start(&escape(&what)))
    }

    /// The start of the field for the list of works.
    pub(crate) fn list(&self) -> Option<String> {
        let what =
            "ADDIN ZOTERO_BIBL {\"uncited\":[],\"omitted\":[],\"custom\":[]} CSL_BIBLIOGRAPHY";
        (self.written > 0).then(|| field_start(&escape(what)))
    }

    /// The part of the file that says which style they are in, or `None`
    /// for a document that cites nothing.
    pub(crate) fn properties(&self) -> Option<String> {
        if self.written == 0 {
            return None;
        }
        let said = format!(
            "<data data-version=\"3\" zotero-version=\"6.0.0\"><session id=\"{}\"/><style id=\"{}\" hasBibliography=\"1\" bibliographyStyleHasBeenSet=\"1\"/><prefs><pref name=\"fieldType\" value=\"Field\"/></prefs></data>",
            letters(&self.style),
            escape(&self.style)
        );
        // Word keeps 255 letters in one of these.
        let said: Vec<char> = said.chars().collect();
        let parts = said.chunks(255).enumerate().map(|(n, part)| {
            format!(
                "<property fmtid=\"{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}\" pid=\"{}\" name=\"ZOTERO_PREF_{}\"><vt:lpwstr>{}</vt:lpwstr></property>",
                n + 2,
                n + 1,
                escape(&part.iter().collect::<String>())
            )
        });
        Some(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">{}</Properties>",
            parts.collect::<String>()
        ))
    }
}

/// The document's list of works, when it has one that another program could
/// make from what the citations hold.
pub(crate) fn only_list(document: &HtmlDocument) -> Option<Packed<BibliographyElem>> {
    let plain = StyleChain::default();
    let found = document
        .introspector()
        .query(&BibliographyElem::ELEM.select());
    let [list] = &found[..] else {
        return None;
    };
    let list = list.to_packed::<BibliographyElem>()?;
    if list.style.get_ref(plain).derived.get().settings.class == StyleClass::Note {
        return None;
    }
    let all = document.introspector().query(&CiteElem::ELEM.select());
    let every = all.iter().all(|c| cited(std::slice::from_ref(c)).is_some());
    every.then(|| list.clone())
}

/// The files that `list` reads its works from.
pub(crate) fn files(list: &Packed<BibliographyElem>, world: &dyn World) -> Vec<Loaded> {
    let from = Spanned::new(list.sources.source.clone(), list.span());
    from.load(world.track()).unwrap_or_default()
}

/// What the citations in `el` are of: for each, its `key`, `at` for where in
/// the work, and `form` where that is not the usual one.
pub(crate) fn said(el: &HtmlElement) -> Option<Vec<Value>> {
    serde_json::from_str(attr(el, CITES)?).ok()
}

/// Eight letters for `of`, the same each time, as Zotero names things.
fn letters(of: &impl Hash) -> String {
    const LETTERS: &[u8] = b"23456789ABCDEFGHIJKLMNPQRSTUVWXYZ";
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    let mut left = hasher.finish() as usize;
    let mut out = String::new();
    for _ in 0..8 {
        out.push(char::from(LETTERS[left % LETTERS.len()]));
        left /= LETTERS.len();
    }
    out
}

/// What the work with this key is called in every citation of it. It is in
/// nobody's library, so Zotero uses what the citation says of it.
fn address(key: &str) -> String {
    format!(
        "http://zotero.org/users/local/quoin/items/{}",
        letters(&key)
    )
}

/// Where in a work, as CSL has it.
fn place(at: &str) -> Vec<(String, Value)> {
    let at = at.trim();
    if at.is_empty() {
        return Vec::new();
    }
    let labels = [
        ("pages", "page"),
        ("page", "page"),
        ("pp.", "page"),
        ("p.", "page"),
        ("chapter", "chapter"),
        ("chap.", "chapter"),
        ("ch.", "chapter"),
        ("volume", "volume"),
        ("vol.", "volume"),
        ("section", "section"),
        ("sec.", "section"),
        ("§", "section"),
        ("para.", "paragraph"),
        ("figure", "figure"),
        ("fig.", "figure"),
    ];
    let lower = at.to_lowercase();
    let found = labels.iter().find_map(|(sign, label)| {
        let rest = lower.starts_with(sign).then(|| at.get(sign.len()..))??;
        let rest = rest.trim_start();
        // "Page after page" is words.
        let place = rest.starts_with(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase());
        place.then_some((*label, rest))
    });
    // "2nd edition" is no page.
    let bare = at.starts_with(|c: char| c.is_ascii_digit())
        && (at.chars()).all(|c| c.is_ascii_digit() || " ,-\u{2013}\u{2014}".contains(c));
    match found.or(bare.then_some(("page", at))) {
        Some((label, place)) => vec![
            ("label".into(), label.into()),
            ("locator".into(), place.into()),
        ],
        None => vec![("suffix".into(), format!(", {at}").into())],
    }
}

pub(crate) fn is_biblatex(loaded: &Loaded) -> bool {
    match loaded.source.v {
        LoadSource::Path(file) => {
            (file.vpath().extension()).is_some_and(|e| e.eq_ignore_ascii_case("bib"))
        }
        _ => false,
    }
}

pub(crate) fn read(loaded: &Loaded) -> Option<Works> {
    let text = std::str::from_utf8(&loaded.data).ok()?;
    let yaml = || hayagriva::io::from_yaml_str(text).ok();
    let biblatex = || hayagriva::io::from_biblatex_str(text).ok();
    if is_biblatex(loaded) {
        biblatex()
    } else {
        yaml().or_else(biblatex)
    }
}

/// `entry` as CSL JSON.
pub(crate) fn csl(entry: &Entry) -> Value {
    let mut out = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value.filter(|v| v.as_str() != Some("")) {
            out.insert(key.into(), value);
        }
    };
    let words = |s: Option<&FormatString>| s.map(|s| Value::String(s.to_string()));
    let people = |all: Option<&[Person]>| {
        let names: Vec<Value> = all?.iter().map(person).collect();
        (!names.is_empty()).then_some(Value::Array(names))
    };
    let parent = entry.parents().first();
    let kind = kind(entry, parent.map(|p| p.entry_type()));
    put("id", Some(letters(&entry.key()).into()));
    put("type", Some(kind.into()));
    put("citation-key", Some(entry.key().into()));
    put("title", words(entry.title()));
    put("container-title", words(parent.and_then(|p| p.title())));
    let series = parent.and_then(|p| p.parents().first());
    put("collection-title", words(series.and_then(|s| s.title())));
    put("author", people(entry.authors()));
    let editors = entry.map(|e| e.editors().filter(|e| !e.is_empty()));
    put("editor", people(editors));
    put("issued", entry.date_any().map(date));
    let publisher = entry.map(|e| e.publisher());
    let name = publisher.and_then(|p| p.name());
    put("publisher", words(name.or(entry.map(|e| e.organization()))));
    put(
        "publisher-place",
        words(publisher.and_then(|p| p.location())),
    );
    let said = |v: std::borrow::Cow<str>| Value::String(v.into_owned());
    put(
        "volume",
        entry.map(|e| e.volume()).map(|v| said(v.to_str())),
    );
    put("issue", entry.map(|e| e.issue()).map(|v| said(v.to_str())));
    let number = entry.map(|e| e.keyed_serial_number("serial"));
    put("number", number.map(Value::from));
    put(
        "edition",
        entry.map(|e| e.edition()).map(|v| said(v.to_str())),
    );
    put("page", entry.page_range().map(|v| said(v.to_str())));
    put("genre", words(entry.genre()));
    put("note", words(entry.note()));
    put("DOI", entry.map(|e| e.doi()).map(Value::from));
    put("ISBN", entry.map(|e| e.isbn()).map(Value::from));
    put("ISSN", entry.map(|e| e.issn()).map(Value::from));
    if let Some(url) = entry.map(|e| e.url()) {
        put("URL", Some(url.value.as_str().into()));
        put("accessed", url.visit_date.as_ref().map(date));
    }
    Value::Object(out)
}

fn kind(entry: &Entry, within: Option<&EntryType>) -> &'static str {
    use EntryType as T;
    match (entry.entry_type(), within) {
        (T::Article, Some(T::Newspaper)) => "article-newspaper",
        (T::Article, Some(T::Proceedings | T::Conference)) => "paper-conference",
        (T::Article, Some(T::Blog)) | (T::Post, _) => "post-weblog",
        (T::Article, Some(T::Web)) => "webpage",
        (T::Article, _) => "article-journal",
        (T::Chapter | T::Anthos, _) => "chapter",
        (T::Entry, _) => "entry-encyclopedia",
        (T::Book | T::Anthology | T::Proceedings | T::Reference, _) => "book",
        (T::Report, _) => "report",
        (T::Thesis, _) => "thesis",
        (T::Web | T::Blog | T::Thread, _) => "webpage",
        (T::Patent, _) => "patent",
        (T::Case, _) => "legal_case",
        (T::Legislation, _) => "legislation",
        (T::Manuscript, _) => "manuscript",
        (T::Artwork, _) => "graphic",
        (T::Video, _) => "motion_picture",
        (T::Audio, _) => "song",
        (T::Repository, _) => "software",
        _ => "document",
    }
}

fn person(p: &Person) -> Value {
    let Some(given) = &p.given_name else {
        return json!({ "literal": p.name });
    };
    let mut out = json!({ "family": p.name, "given": given });
    if let Some(prefix) = &p.prefix {
        out["non-dropping-particle"] = prefix.as_str().into();
    }
    if let Some(suffix) = &p.suffix {
        out["suffix"] = suffix.as_str().into();
    }
    out
}

fn date(date: &Date) -> Value {
    let mut parts = vec![i64::from(date.year)];
    if let Some(month) = date.month {
        parts.push(i64::from(month) + 1);
        parts.extend(date.day.map(|d| i64::from(d) + 1));
    }
    json!({ "date-parts": [parts] })
}
