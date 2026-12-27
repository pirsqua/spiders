//! Reads the source of the sim and looks for things that would let machines
//! drift apart, and that the compiler and clippy.toml can't catch.

use std::path::Path;

#[test]
fn the_sim_uses_nothing_that_differs_between_machines() {
    let banned = [
        ("extern crate std", "the standard library has clocks, files and other math"),
        ("std::", "the standard library has clocks, files and other math"),
        ("HashMap", "its order is random. Use BTreeMap or Vec"),
        ("HashSet", "its order is random. Use BTreeSet or Vec"),
        (".limits(", "machines drift apart. Use limited_hinge in joints.rs"),
        ("set_limits", "machines drift apart. Use limited_hinge in joints.rs"),
        ("static mut", "state outside of State isn't saved or rolled back"),
        ("thread_local", "state outside of State isn't saved or rolled back"),
        ("Atomic", "state outside of State isn't saved or rolled back"),
        ("[Input; 4]", "the number of players isn't fixed"),
    ];
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut files = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            for (number, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap();
                for (word, why) in banned {
                    // Joints are made in one file, and it knows how to do this safely.
                    if word == ".limits(" && path.ends_with("src/joints.rs") {
                        continue;
                    }
                    let place = format!("{}:{}", path.display(), number + 1);
                    assert!(!code.contains(word), "{place} uses {word}: {why}");
                }
            }
        }
    }
    assert!(files > 10, "only found {files} files");

    let lib = include_str!("../src/lib.rs");
    assert!(lib.contains("#![no_std]"));
}
