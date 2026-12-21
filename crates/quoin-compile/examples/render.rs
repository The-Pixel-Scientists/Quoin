//! Compiles a document folder and prints what the shell would send the
//! interface, as JSON. Used to record the sample the interface shows in a
//! browser, where there is no compiler:
//!
//! ```sh
//! cargo run --release -p quoin-compile --example render -- app/src/sample > app/src/sample/pages.json
//! ```

use std::collections::HashSet;
use std::path::PathBuf;

use quoin_compile::{Compiler, Location};

fn main() {
    let folder: PathBuf = std::env::args_os() // nosemgrep: rust.lang.security.args-os.args-os (developer example, the folder to render)
        .nth(1)
        .expect("give a document folder")
        .into();
    let location = Location::find(&folder).expect("a document folder with main.typ");
    let mut compiled = Compiler::open(&location)
        .expect("the folder opens")
        .compile(&HashSet::new());
    // Timings differ from run to run; the recording should not.
    compiled.millis = 0.0;
    println!("{}", serde_json::to_string(&compiled).expect("serialises"));
}
