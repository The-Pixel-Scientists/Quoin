//! What a document has that was made by hand, such as bold lines that stand
//! for headings, for the window that makes real ones of them (issue #528).

use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

use quoin_source::{Config, Document, Meant};

use crate::document::Documents;

/// One of them.
#[derive(Debug, PartialEq, Serialize)]
pub struct Found {
    /// Its place among all of them, by which it is chosen.
    n: usize,
    what: &'static str,
    /// Of a heading.
    level: Option<u8>,
    /// How it starts.
    words: String,
    /// How many paragraphs a list has, or headings a number.
    count: usize,
}

/// Those in `source`. A chapter has no title, and the numbers of its headings,
/// clauses and figures are the whole document's. `config` is the editor's, so that both
/// see the same ones, also in boxes of the document's own.
fn found(source: &str, config: Config, chapter: bool) -> Vec<Found> {
    let all = Document::open(source, config).by_hand();
    let made = all.into_iter().enumerate().map(|(n, one)| {
        let (what, level) = match one.what {
            Meant::Title => ("title", None),
            Meant::Heading(level) => ("heading", Some(level)),
            Meant::HeadingNumbers => ("numbers", None),
            Meant::Bullets => ("bullets", None),
            Meant::Boxes => ("boxes", None),
            Meant::Numbers => ("list", None),
            Meant::Clauses => ("clauses", None),
            Meant::Mentions => ("mentions", None),
            Meant::Caption => ("caption", None),
            Meant::FigureMentions => ("figures", None),
            Meant::Contents => ("contents", None),
        };
        Found {
            n,
            what,
            level,
            words: one.words,
            count: one.count,
        }
    });
    let whole = ["title", "numbers", "clauses", "mentions", "figures"];
    made.filter(|f| !(chapter && whole.contains(&f.what)))
        .collect()
}

/// What `path` has that was made by hand.
#[tauri::command]
pub async fn made_by_hand<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
) -> Result<Vec<Found>, String> {
    let open = documents.get(window.label())?;
    let (source, config, chapter) = {
        let open = open.lock().map_err(|e| e.to_string())?;
        let source = open.compiler.source(&path);
        (source, open.config(), path != open.location.main)
    };
    let source = source.ok_or("That file could not be read.")?;
    tauri::async_runtime::spawn_blocking(move || found(&source, config, chapter))
        .await
        .map_err(|e| e.to_string())
}

/// An equation, with its dollar signs, in words (issue #570).
#[tauri::command]
pub fn equation_in_words(math: String) -> Option<String> {
    quoin_source::spoken(&math)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chapter_has_no_title_and_no_say_over_numbers() {
        let source = "#align(center)[#text(size: 1.8em)[*Harbour*]]\n\n*1\\. Boats*\n\n1.1 A.\n\n1.2 A.\n\n*2\\. Nets*\n\nB.\n\n• rope\n\n• lamp\n";
        let whats = |chapter| {
            let found = found(source, Config::default(), chapter);
            found.iter().map(|f| (f.n, f.what)).collect::<Vec<_>>()
        };
        assert_eq!(
            whats(false),
            [
                (0, "title"),
                (1, "numbers"),
                (2, "heading"),
                (3, "clauses"),
                (4, "heading"),
                (5, "bullets")
            ]
        );
        assert_eq!(
            whats(true),
            [(2, "heading"), (4, "heading"), (5, "bullets")]
        );
    }
}
