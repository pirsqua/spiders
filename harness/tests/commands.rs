//! Runs the program the way a person or CI does, and looks at how it ends.

use std::path::PathBuf;
use std::process::{Command, Output};

fn harness(words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_harness")).args(words).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into()
}

/// An empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("harness-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_recorded_match_verifies_and_a_changed_one_does_not() {
    let folder = folder("verify");
    let good = folder.join("good.replay");
    let data = concat!("data=", env!("CARGO_MANIFEST_DIR"), "/../data");
    let out =
        harness(&["record", good.to_str().unwrap(), "players=3", "seconds=5", "seed=4", data]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let all = folder.to_str().unwrap();
    let out = harness(&["verify", all]);
    assert!(out.status.success(), "{}", text(&out.stdout));
    assert!(text(&out.stdout).contains("the same in all 300 frames"), "{}", text(&out.stdout));

    let mut bytes = std::fs::read(&good).unwrap();
    let middle = bytes.len() / 2;
    // A file that's missing its end is still fine as far as it goes.
    std::fs::write(folder.join("short.replay"), &bytes[..bytes.len() - 50]).unwrap();
    let out = harness(&["verify", all]);
    assert!(out.status.success() && text(&out.stdout).contains("end of the file is missing"));
    bytes[middle] ^= 1;
    std::fs::write(folder.join("bad.replay"), bytes).unwrap();
    let out = harness(&["verify", all]);
    assert!(!out.status.success());
    assert!(text(&out.stdout).contains("WRONG"), "{}", text(&out.stdout));
    assert!(text(&out.stderr).contains("1 of 3"), "{}", text(&out.stderr));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn it_says_how_to_use_it() {
    for words in [&[][..], &["verify"], &["record"], &["dance"], &["record", "x", "players"]] {
        let out = harness(words);
        assert!(!out.status.success());
        assert!(text(&out.stderr).contains("harness verify FILE"), "{words:?}");
    }
}
