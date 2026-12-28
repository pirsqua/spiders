//! Writes down which compiler builds the sim, and for which system. A replay
//! says so, because the same code can play differently with another compiler.

use std::env::var;
use std::process::Command;

fn main() {
    let version = |compiler| Command::new(compiler).arg("--version").output().ok();
    let answer = var("RUSTC").ok().and_then(version).map(|answer| answer.stdout);
    let answer = answer.and_then(|text| String::from_utf8(text).ok()).unwrap_or_default();
    let compiler = if answer.trim().is_empty() { "unknown compiler" } else { answer.trim() };
    println!("cargo::rustc-env=COMPILER={compiler}");
    println!("cargo::rustc-env=TARGET={}", var("TARGET").unwrap_or_default());
    println!("cargo::rerun-if-changed=build.rs");
}
