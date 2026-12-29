// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures whose names end as another kind's do (issue #580).

use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use quoin_compile::{Compiler, ExportFormat, Location};

fn picture(wide: u32, high: u32, format: ImageFormat) -> Vec<u8> {
    let dots = RgbImage::from_fn(wide, high, |x, y| {
        Rgb([(x * 7 + y * y) as u8, (x * y) as u8, (x ^ y) as u8])
    });
    let mut out = Cursor::new(Vec::new());
    DynamicImage::from(dots).write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn open(root: &Path, text: &str) -> Compiler {
    fs::write(root.join("main.typ"), text).unwrap();
    Compiler::open(&Location::find(root).unwrap()).unwrap()
}

/// Documents made before pictures were named for what is in them have these,
/// and had no pages.
#[test]
fn a_document_with_wrongly_named_pictures_has_its_pages_and_exports() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let files = [
        ("a.png", picture(330, 180, ImageFormat::Jpeg)),
        ("b.jpg", picture(200, 100, ImageFormat::Png)),
        ("c.jpeg", picture(120, 80, ImageFormat::WebP)),
        ("d.webp", picture(120, 80, ImageFormat::Gif)),
        // Large enough to have fewer dots on screen.
        ("wall.png", picture(2700, 500, ImageFormat::Jpeg)),
    ];
    let mut text = String::from("= Words\n\n");
    for (name, bytes) in &files {
        fs::write(root.join(name), bytes).unwrap();
        text += &format!("#image(\"{name}\", width: 3cm, alt: \"A picture\")\n\n");
    }
    let mut compiler = open(root, &text);
    let shown = compiler.compile(&HashSet::new());
    let pages = shown.pages.expect("the pages are set");
    assert_eq!(pages[0].svg.as_ref().unwrap().matches("<image").count(), 5);

    for format in [
        ExportFormat::Pdf { standard: None },
        ExportFormat::Svg,
        ExportFormat::Epub,
        ExportFormat::Html,
        ExportFormat::Latex,
    ] {
        assert!(compiler.export(&format).is_ok(), "{format:?}");
        assert!(
            compiler.export_smaller(&format, &[]).is_ok(),
            "{format:?} for an email"
        );
    }
    let docx = compiler.export(&ExportFormat::Docx).unwrap().remove(0);
    let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut found = 0;
    for n in 0..zip.len() {
        let mut file = zip.by_index(n).unwrap();
        let name = file.name().unwrap().into_owned();
        if let Some((_, ending)) = name.rsplit_once('.')
            && name.starts_with("word/media/")
        {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            let is = quoin_compile::ending(&bytes).unwrap();
            assert_eq!(is, ending.replace("jpeg", "jpg"), "{name}");
            found += 1;
        }
    }
    assert_eq!(found, 5);
    // What is in the folder is left as it was.
    for (name, bytes) in &files {
        assert_eq!(&fs::read(root.join(name)).unwrap(), bytes);
        assert_eq!(compiler.file_beside("main.typ", name).as_ref(), Some(bytes));
    }
}
