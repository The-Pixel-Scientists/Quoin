// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smaller file to send by email (issue #411).

use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::{DynamicImage, GenericImageView, ImageFormat, Rgb, RgbImage};
use quoin_compile::{Compiler, ExportFormat, Location};

/// Something with enough in it to weigh what a photo does.
fn photo(wide: u32, high: u32) -> DynamicImage {
    let mut n = 7_u32;
    let mut dot = || {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (n >> 25) as u8
    };
    RgbImage::from_fn(wide, high, |x, y| {
        Rgb([(x / 8) as u8 ^ dot(), (y / 8) as u8, dot()])
    })
    .into()
}

fn jpeg(picture: &DynamicImage, dpi: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let mut to = JpegEncoder::new_with_quality(&mut out, 92);
    to.set_pixel_density(PixelDensity::dpi(dpi));
    to.encode_image(picture).unwrap();
    out
}

fn png(picture: &DynamicImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn open(root: &Path, text: &str) -> Compiler {
    fs::write(root.join("main.typ"), text).unwrap();
    Compiler::open(&Location::find(root).unwrap()).unwrap()
}

/// The pictures in a Word file, by name.
fn pictures(docx: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut out = Vec::new();
    for n in 0..zip.len() {
        let mut file = zip.by_index(n).unwrap();
        let name = file.name().unwrap().into_owned();
        if name.starts_with("word/media/") {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            out.push((name, bytes));
        }
    }
    out.sort();
    out
}

#[test]
fn pictures_keep_the_dots_they_need_and_the_pages_stay_as_they_are() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::write(root.join("wall.jpg"), jpeg(&photo(2000, 1500), 72)).unwrap();
    // At 300 dots to the inch this is as wide as it is drawn.
    fs::write(root.join("own.jpg"), jpeg(&photo(900, 600), 300)).unwrap();
    fs::write(root.join("screen.png"), png(&photo(1600, 900))).unwrap();
    fs::write(root.join("dot.png"), png(&photo(60, 60))).unwrap();
    let text = "#set page(width: 14cm, height: 40cm, margin: 2cm)\n\
        #image(\"wall.jpg\", width: 50%)\n\n#image(\"own.jpg\")\n\n\
        #image(\"screen.png\")\n\n#image(\"dot.png\", width: 4pt)\n\nWords.\n";
    let mut compiler = open(root, text);
    let svg = |c: &mut Compiler| c.export(&ExportFormat::Svg).unwrap();
    let before = svg(&mut compiler);

    let heavy: u64 = ["wall.jpg", "own.jpg", "screen.png"]
        .iter()
        .map(|f| fs::metadata(root.join(f)).unwrap().len())
        .sum();
    assert_eq!(compiler.heavy_pictures() as u64, 0, "nothing is drawn yet");
    let docx = compiler.export_smaller(&ExportFormat::Docx, &[]).unwrap();
    assert_eq!(compiler.heavy_pictures() as u64, heavy);

    let sizes: Vec<_> = pictures(&docx[0])
        .iter()
        .map(|(_, bytes)| image::load_from_memory(bytes).unwrap().dimensions())
        .collect();
    // 5 cm, 3 inches and 10 cm wide, at 200 dots to the inch. A photo says how
    // many it has in a whole number, so it may have a few more.
    let near = |wide: u32| {
        let is = |(w, _): &(u32, u32)| (wide..wide + 28).contains(w);
        assert!(sizes.iter().any(is), "{wide} in {sizes:?}");
    };
    near(394);
    near(600);
    near(788);
    assert!(sizes.contains(&(60, 60)), "{sizes:?}");

    let pdf = |c: &mut Compiler, small: bool| {
        let format = ExportFormat::Pdf { standard: None };
        let made = if small {
            c.export_smaller(&format, &[])
        } else {
            c.export(&format)
        };
        made.unwrap().remove(0).len()
    };
    let (whole, small) = (pdf(&mut compiler, false), pdf(&mut compiler, true));
    assert!(small * 3 < whole, "{small} of {whole}");
    // What comes after has the pictures whole again.
    assert_eq!(svg(&mut compiler), before);
}

#[test]
fn a_picture_at_its_own_size_is_as_large_as_before() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::write(root.join("own.jpg"), jpeg(&photo(900, 600), 300)).unwrap();
    let mut compiler = open(root, "#image(\"own.jpg\")\n\nWords.\n");
    // The page without what is in the picture: where all of it stands.
    let page = |svg: Vec<Vec<u8>>| {
        let svg = String::from_utf8(svg.concat()).unwrap();
        let (before, rest) = svg.split_once("data:image").unwrap();
        let (data, after) = rest.split_once('"').unwrap();
        (format!("{before}{after}"), data.len())
    };
    let (whole, heavy) = page(compiler.export(&ExportFormat::Svg).unwrap());
    let (small, light) = page(compiler.export_smaller(&ExportFormat::Svg, &[]).unwrap());
    assert_eq!(whole, small);
    assert!(light < heavy);
}

/// On screen a photo has the dots that a screen can show (issue #412), and an
/// export still has it whole.
#[test]
fn the_pages_on_screen_have_lighter_photos_and_look_the_same() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let whole = jpeg(&photo(2600, 1950), 72);
    fs::write(root.join("wall.jpg"), &whole).unwrap();
    fs::write(root.join("scan.jpg"), jpeg(&photo(2700, 1800), 600)).unwrap();
    let text = "#image(\"wall.jpg\")\n\n#image(\"/scan.jpg\")\n\n= Words\n";
    let mut compiler = open(root, text);
    let shown = compiler.compile(&HashSet::new());
    let named = |page: &str| -> String {
        let parts = page.split("xlink:href=\"");
        parts
            .map(|part| part.split_once('"').map_or(part, |(_, rest)| rest))
            .collect()
    };
    let exported = compiler.export(&ExportFormat::Svg).unwrap();
    let exported = String::from_utf8(exported.into_iter().next().unwrap()).unwrap();
    assert!(exported.len() > whole.len());
    let page = shown.pages.unwrap().remove(0);
    let on_screen = page.svg.unwrap();
    assert_eq!(named(&on_screen), named(&exported));
    assert!(
        on_screen.len() * 3 < exported.len() * 2,
        "{}",
        on_screen.len()
    );

    let light = compiler.picture_beside("main.typ", "wall.jpg").unwrap();
    let light = image::load_from_memory(&light).unwrap();
    assert_eq!(light.dimensions(), (1800, 1350));
    assert_eq!(compiler.file_beside("main.typ", "wall.jpg").unwrap(), whole);
    // An email gets what it needs of the whole one, not of the light one.
    let weighs = compiler.heavy_pictures();
    assert!(weighs > whole.len(), "{weighs}");
}

/// A poster is looked at more closely than it is far away.
#[test]
fn photos_on_a_larger_page_have_more_dots() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::write(root.join("wall.jpg"), jpeg(&photo(5200, 400), 72)).unwrap();
    let text = "#set page(width: 1190pt, height: 1684pt)\n#image(\"wall.jpg\")\n";
    let mut compiler = open(root, text);
    compiler.compile(&HashSet::new());
    let shown = compiler.picture_beside("main.typ", "wall.jpg").unwrap();
    let (wide, _) = image::load_from_memory(&shown).unwrap().dimensions();
    assert!((3600..4000).contains(&wide), "{wide}");
}
