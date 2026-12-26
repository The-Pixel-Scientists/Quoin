//! A picture's size and side (#276).

use quoin_source::{Config, Document, PictureLook, Stands};

fn set(src: &str, look: &PictureLook) -> String {
    let mut d = Document::open(src, Config::default());
    let at = src.find("image(").unwrap();
    let mut depth = 0;
    let end = src[at..]
        .char_indices()
        .find_map(|(i, c)| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            (c == ')' && depth == 0).then_some(at + i + 1)
        })
        .unwrap();
    let patch = d.set_picture(at..end, look).unwrap();
    d.apply(&patch).unwrap();
    d.source().to_string()
}

fn wide(width: &str) -> PictureLook {
    PictureLook {
        width: Some(width.into()),
        ..PictureLook::default()
    }
}

fn stands(on: Stands) -> PictureLook {
    PictureLook {
        stands: Some(on),
        ..PictureLook::default()
    }
}

#[test]
fn a_width_goes_in_changes_and_comes_out() {
    let was = "#figure(\n  image(\"/a.png\", alt: \"A dog\"),\n  caption: [Rex],\n)\n";
    let half = "#figure(\n  image(\"/a.png\", alt: \"A dog\", width: 50%),\n  caption: [Rex],\n)\n";
    assert_eq!(set(was, &wide("50%")), half);
    assert_eq!(set(half, &wide("")), was);
    // A height would cut the picture at its new width. The rest stays.
    assert_eq!(
        set(
            "#image(\"a.png\", height: 3cm, fit: \"contain\")",
            &wide("6.5cm")
        ),
        "#image(\"a.png\", fit: \"contain\", width: 6.5cm)"
    );
    let d = Document::open(was, Config::default());
    let at = was.find("image(").unwrap();
    let call = at..was.find("),").unwrap() + 1;
    for no in ["0%", "120%", "50", "1fr", "calc.pi", "-2cm", "1e9cm"] {
        assert!(d.set_picture(call.clone(), &wide(no)).is_err(), "{no}");
    }
}

#[test]
fn a_picture_goes_to_a_side_and_back() {
    // A figure is only as wide as its picture and stands in the middle, so
    // one with no caption gives way.
    let was = "#figure(\n  image(\"/a.png\"),\n)\n";
    assert_eq!(set(was, &stands(Stands::Middle)), was);
    assert_eq!(set(was, &stands(Stands::Left)), "#image(\"/a.png\")\n");
    let right = "#align(right, image(\"/a.png\"))\n";
    assert_eq!(set(was, &stands(Stands::Right)), right);
    for named in [
        "#figure(image(\"/a.png\")) <a>\n",
        "#figure(image(\"/a.png\"), caption: [A])\n",
    ] {
        let d = Document::open(named, Config::default());
        let call = 8..named.find(')').unwrap() + 1;
        assert!(d.set_picture(call.clone(), &stands(Stands::Left)).is_err());
        assert!(d.set_picture(call, &stands(Stands::Middle)).is_ok());
    }
    // One on its own is on the left without being told.
    let alone = "Words.\n\n#image(\"a.png\") <a>\n";
    let middle = "Words.\n\n#align(center, image(\"a.png\")) <a>\n";
    assert_eq!(set(alone, &stands(Stands::Middle)), middle);
    assert_eq!(set(middle, &stands(Stands::Left)), alone);
    // Everything at once, and a size that leaves the side alone.
    let all = PictureLook {
        path: None,
        alt: Some("A \"good\" dog".into()),
        width: Some("25%".into()),
        stands: Some(Stands::Right),
        across: None,
    };
    assert_eq!(
        set(was, &all),
        "#align(right, image(\"/a.png\", width: 25%, alt: \"A \\\"good\\\" dog\"))\n"
    );
    assert_eq!(
        set(middle, &wide("50%")),
        "Words.\n\n#align(center, image(\"a.png\", width: 50%)) <a>\n"
    );
}

#[test]
fn another_file_takes_the_place_of_the_one_before() {
    let crop = PictureLook {
        path: Some("/assets/a \"b\"-cropped.jpg".into()),
        width: Some("25%".into()),
        ..PictureLook::default()
    };
    let source = "#figure(image(\"a.gif\", format: \"gif\", width: 50%, alt: \"Boats\"), caption: [Boats]) <fig:a>\n";
    assert_eq!(
        set(source, &crop),
        "#figure(image(\"/assets/a \\\"b\\\"-cropped.jpg\", alt: \"Boats\", width: 25%), caption: [Boats]) <fig:a>\n"
    );
}
