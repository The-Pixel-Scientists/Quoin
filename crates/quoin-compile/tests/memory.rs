// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is kept from one compile to the next stays the same size, however
//! long a document is written in. The only test in this file, since it
//! measures the whole program.

#![cfg(target_os = "linux")]

use std::fs;

use quoin_compile::{Compiler, Location};

/// What this program has in memory, in megabytes.
fn held() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmRSS")).unwrap();
    let kilobytes: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kilobytes / 1024
}

#[test]
fn typing_for_a_long_time_takes_no_more_memory() {
    let dir = tempfile::tempdir().unwrap();
    let body = "= A heading\n\nSome words of a report, with *more* of them.\n\n\
        #figure(table(columns: 3, ..range(30).map(str)), caption: [Numbers])\n\n"
        .repeat(12);
    fs::write(dir.path().join("main.typ"), "").unwrap();
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let mut typed = String::new();
    let mut type_letters = |count: usize| {
        for _ in 0..count {
            typed.push(if typed.len() % 6 == 5 { ' ' } else { 'a' });
            let text = format!("{body}{typed}\n\n{body}");
            compiler.set_source("main.typ", &text).unwrap();
            assert!(compiler.compile(&Default::default()).pages.is_some());
        }
    };
    type_letters(30);
    let before = held();
    type_letters(120);
    let after = held();
    println!("{before} MB, then {after} MB");
    assert!(after < before + 15, "{before} MB grew to {after} MB");
}
