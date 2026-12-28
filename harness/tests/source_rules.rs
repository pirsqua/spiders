//! Reads the source and looks for ways in that debug control must never have.
//! It obeys whoever started the program, through standard input, and nobody
//! else.

use std::path::{Path, PathBuf};

const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// All Rust files in a folder, without the part with their tests.
fn sources(folder: &str) -> Vec<(PathBuf, String)> {
    let mut folders = vec![Path::new(REPO).join(folder)];
    let mut sources = Vec::new();
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|it| it == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let code = text.split("#[cfg(test)]").next().unwrap().to_string();
                sources.push((path, code));
            }
        }
    }
    sources
}

#[test]
fn commands_only_come_through_standard_input() {
    let mut sources = sources("harness/src");
    assert!(sources.len() > 10, "only found {} files", sources.len());
    let game = Path::new(REPO).join("client/src/script.rs");
    sources.push((game.clone(), std::fs::read_to_string(game).unwrap()));
    let banned = [
        "std::net",
        "TcpListener",
        "TcpStream",
        "UdpSocket",
        "os::unix",
        "os::windows",
        "env::var",
    ];
    for (path, code) in &sources {
        for word in banned {
            assert!(!code.contains(word), "{} uses {word}", path.display());
        }
    }
}

/// The game makes its `Script` in one place, and one option leads there.
#[test]
fn only_the_option_turns_it_on_in_the_game() {
    let sources = sources("client/src");
    let places = |words: &str| -> Vec<String> {
        let lines = sources.iter().flat_map(|(path, code)| {
            let name = path.file_name().unwrap().to_str().unwrap();
            code.lines().map(move |line| (name, line.trim()))
        });
        let found = lines.filter(|(_, line)| line.contains(words));
        found.map(|(name, line)| format!("{name}: {line}")).collect()
    };
    assert_eq!(
        places("Script::new"),
        ["main.rs: script: options.control.then(|| Script::new(std::io::stdin())),"]
    );
    assert_eq!(places("options.control = "), ["main.rs: \"--control\" => options.control = true,"]);
    assert!(places("control: true").is_empty());
    // Pretend gamepads belong to the script, and to a test that isn't in the game.
    let owners = places("PretendPads::default()");
    assert!(
        owners
            .iter()
            .all(|place| place.starts_with("script.rs") || place.starts_with("evening.rs"))
    );
    assert_eq!(owners.len(), 2, "{owners:?}");
}
