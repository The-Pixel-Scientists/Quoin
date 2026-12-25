//! Takes the pictures out of the drawings of the pages.
//!
//! Typst writes each picture out whole in the drawing of every page it is
//! on. A page with a photograph is then several megabytes, which went to the
//! window again for every letter typed on it. Here a drawing has the name of
//! the picture instead, and each picture goes to the window once.

use std::collections::HashSet;

use serde::Serialize;

use crate::PageOut;

/// Stands in a drawing for the picture, with its name after it.
const STAND_IN: &str = "quoin-picture:";

/// How a picture starts in Typst's SVG.
const START: &str = r#"xlink:href="data:image/"#;

/// Smaller ones are no trouble where they are.
const SMALL: usize = 4096;

/// A picture on the pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PagePicture {
    /// The same for as long as the picture is.
    pub name: String,
    /// All of it, as a `data:` address.
    pub data: String,
}

/// Puts names in the place of the pictures in `pages`, and gives those whose
/// name is not in `known`, each once.
pub fn lift(pages: &mut [PageOut], known: &HashSet<String>) -> Vec<PagePicture> {
    let mut found: Vec<PagePicture> = Vec::new();
    for svg in pages.iter_mut().filter_map(|p| p.svg.as_mut()) {
        let mut out = String::new();
        let mut rest = svg.as_str();
        while let Some(at) = rest.find(START) {
            let from = at + r#"xlink:href=""#.len();
            let Some(long) = rest[from..].find('"') else {
                break;
            };
            let data = &rest[from..from + long];
            if long < SMALL {
                out.push_str(&rest[..from + long]);
            } else {
                let name = format!("{:032x}", typst::utils::hash128(data));
                out.push_str(&rest[..from]);
                out.push_str(STAND_IN);
                out.push_str(&name);
                if !known.contains(&name) && found.iter().all(|p| p.name != name) {
                    let data = data.to_owned();
                    found.push(PagePicture { name, data });
                }
            }
            rest = &rest[from + long..];
        }
        if !out.is_empty() {
            out.push_str(rest);
            *svg = out;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_picture_goes_once_and_the_drawings_name_it() {
        let photo = |c: &str| format!("data:image/png;base64,{}", c.repeat(SMALL));
        let small = "data:image/png;base64,AAAA";
        let page = |hash: &str, pictures: &[&str]| PageOut {
            hash: hash.into(),
            width: 1.0,
            height: 1.0,
            svg: Some(
                pictures
                    .iter()
                    .map(|p| format!(r#"<image xlink:href="{p}" width="2"/>"#))
                    .collect(),
            ),
        };
        let (a, b) = (photo("A"), photo("B"));
        let drawn = || [page("1", &[&a, small, &b]), page("2", &[&b])];
        let mut pages = drawn();
        let found = lift(&mut pages, &HashSet::new());
        assert_eq!(
            found.iter().map(|p| &p.data).collect::<Vec<_>>(),
            [&a, &b],
            "each once"
        );
        let named = |n: usize| format!("{STAND_IN}{}", found[n].name);
        assert_eq!(
            pages.map(|p| p.svg),
            [
                page("1", &[&named(0), small, &named(1)]).svg,
                page("2", &[&named(1)]).svg
            ]
        );

        // One that the window has does not go again.
        let known = HashSet::from([found[1].name.clone()]);
        assert_eq!(lift(&mut drawn(), &known), found[..1]);
    }
}
