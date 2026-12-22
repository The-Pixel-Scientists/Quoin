// SPDX-License-Identifier: AGPL-3.0-or-later
//! Imports a document into a folder and prints what did not come across:
//!
//! ```sh
//! cargo run -p quoin-import --example import -- report.md out/
//! ```

use std::path::PathBuf;

fn main() {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from); // nosemgrep: rust.lang.security.args-os.args-os (developer example, the files to read and write)
    let (Some(source), Some(folder)) = (args.next(), args.next()) else {
        panic!("give a document and a folder to write to");
    };
    let imported = quoin_import::import(&source).expect("the document imports");
    for (path, bytes) in imported
        .files
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .chain([("main.typ", imported.main.as_bytes())])
    {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(path, bytes).expect("the file is written");
    }
    println!(
        "styles: {:?} {:?}",
        imported.paragraph_styles, imported.character_styles
    );
    for note in imported.notes {
        println!("{note}");
    }
}
