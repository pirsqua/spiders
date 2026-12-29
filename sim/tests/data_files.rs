mod common;

use common::{config, data, input, run, scene, spider};
use sim::{AIM_STEPS, Buttons, DataError, GameData, Input, Sim, Vec2};
use std::path::Path;

const MAP: &str = "name = \"T\"\nroom = [30.0, 12.0]\nspawns = [[0.0, -5.25]]";

/// The real files, as the game reads them.
fn real_files() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let mut files = Vec::new();
    for folder in ["", "maps/", "spiders/", "weapons/"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let name = path.file_name().unwrap().to_str().unwrap();
                let text = std::fs::read_to_string(&path).unwrap();
                files.push((format!("{folder}{name}"), text));
            }
        }
    }
    files
}

/// Reads the real files after replacing some text in one of them.
fn with_change(file: &str, from: &str, to: &str) -> Result<GameData, DataError> {
    let mut files = real_files();
    let text = &mut files.iter_mut().find(|(name, _)| name == file).unwrap().1;
    assert!(text.contains(from), "{file} doesn't contain {from:?}");
    *text = text.replacen(from, to, 1);
    GameData::from_files(&files)
}

#[test]
fn the_real_data_files_work() {
    let data = GameData::from_files(&real_files()).unwrap();
    for map in data.maps.keys() {
        for players in [1, 2, 4] {
            let mut sim = Sim::new(&config(map, players, 1), &data).unwrap();
            run(&mut sim, 120, &[]);
            assert!(sim.view().spiders.iter().all(|spider| spider.at.is_finite()));
        }
    }
}

#[test]
fn a_mistake_names_the_file_the_line_and_the_field() {
    let error = with_change("feel.toml", "pull_speed", "pull_sped").unwrap_err();
    assert_eq!(error.file, "feel.toml");
    assert!(error.line.is_some() && error.message.contains("pull_sped"), "{error}");

    let error = with_change("feel.toml", "tilt ", "# tilt ").unwrap_err();
    assert!(error.message.contains("tilt"), "{error}");

    let error = with_change("feel.toml", "gravity    = ", "gravity = \"low\" # ").unwrap_err();
    assert!(error.line.is_some(), "{error}");

    let error = with_change("maps/first.toml", "name =", "nam =").unwrap_err();
    assert_eq!(error.file, "maps/first.toml");
}

#[test]
fn values_that_would_break_the_physics_are_refused() {
    for bad in ["0.0", "-1.0", "nan", "inf"] {
        let error = with_change("feel.toml", "weight     = 1.0", &format!("weight = {bad}"));
        let error = error.unwrap_err();
        assert!(error.message.contains("[body] weight"), "{error}");
    }
    let error = with_change("maps/first.toml", "room = [36.0, 20.0]", "room = [5.0, 5.0]");
    assert!(error.unwrap_err().message.contains("spawn"));
}

#[test]
fn a_spider_can_change_values_for_itself() {
    let heavy = data(MAP, "[feel.body]\nweight = 3\n[feel.web]\nmax_length = 9.5");
    let normal = data(MAP, "");
    let (heavy, normal) = (&heavy.spiders["basic"].feel, &normal.spiders["basic"].feel);
    assert_eq!((heavy.body.weight, heavy.web.max_length), (3.0, 9.5));
    assert_eq!(heavy.body.radius, normal.body.radius);
    assert_eq!(heavy.jump, normal.jump);

    let wrong = with_change("spiders/basic.toml", "name", "[feel.web]\nlength = 9.0\n[x]\nname");
    assert!(wrong.is_err());
}

#[test]
fn a_spider_file_with_an_unknown_value_is_an_error() {
    let mut files = real_files();
    let spider = files.iter_mut().find(|(name, _)| name == "spiders/basic.toml").unwrap();
    spider.1.push_str("\n[feel.web]\nmax_lenght = 9.0\n");
    let error = GameData::from_files(&files).unwrap_err();
    assert_eq!(error.file, "spiders/basic.toml");
    assert!(error.message.contains("max_lenght"), "{error}");
}

#[test]
fn different_data_has_a_different_hash() {
    let original = GameData::from_files(&real_files()).unwrap().hash();
    assert_eq!(original, GameData::from_files(&real_files()).unwrap().hash());
    let changed = with_change("feel.toml", "tug        = ", "tug = 1").unwrap();
    assert_ne!(original, changed.hash());
    // Comments and spaces don't matter, only values do.
    let comment = with_change("feel.toml", "[web]", "# nothing new\n[web]").unwrap();
    assert_eq!(original, comment.hash());
}

#[test]
fn everyone_may_have_their_own_camera() {
    let data = GameData::from_files(&real_files()).unwrap();
    // It can't change a match, so an online match starts with any camera.
    let other = with_change("feel.toml", "closest    = ", "closest = 2");
    let other = other.unwrap();
    assert_ne!(other.camera.closest, data.camera.closest);
    assert_eq!(other.hash(), data.hash());

    // Older replays hold a feel file without one.
    let mut files = real_files();
    let text = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    text.truncate(text.find("[camera]").unwrap());
    assert_eq!(GameData::from_files(&files).unwrap().hash(), data.hash());

    // Mistakes are found like everywhere else.
    let error = with_change("feel.toml", "closest ", "closets ").unwrap_err();
    assert!(error.line.is_some() && error.message.contains("closets"), "{error}");
    assert!(with_change("feel.toml", "closest    = ", "closest = -").is_err());
}

#[test]
fn a_match_needs_a_map_spiders_and_room() {
    let data = data(MAP, "");
    let error = |config| Sim::new(&config, &data).err().expect("should be refused").0;
    assert!(error(config("nowhere", 1, 1)).contains("nowhere"));
    assert!(error(config("test", 0, 1)).contains("at least one player"));
    assert!(error(config("test", 2, 1)).contains("1 places"));
    let mut unknown = config("test", 1, 1);
    unknown.players[0].spider = "tarantula".into();
    assert!(error(unknown).contains("tarantula"));
}

#[test]
fn new_values_apply_while_the_match_runs() {
    let mut sim = scene([30.0, 12.0], &[[0.0, -5.25]], "", "");
    let up = [input([0.0, 0.0], [0.0, 1.0], 0)];
    run(&mut sim, 30, &up);
    let before = spider(&sim, 0);
    sim.reload(&data(MAP, "[feel.blade]\nlength = 3.0\n[feel.crawl]\nride = 1.0")).unwrap();
    run(&mut sim, 30, &up);
    let after = spider(&sim, 0);
    let length = |spider: &sim::SpiderView| (spider.blade.tip - spider.blade.handle).length();
    assert!((length(&before) - 1.7).abs() < 0.01 && (length(&after) - 3.0).abs() < 0.01);
    assert!((after.at.y - before.at.y - 0.25).abs() < 0.03, "it should stand taller");
}

#[test]
fn an_input_is_eight_bytes_and_survives_the_trip() {
    let mut bot = common::Bot::new(5);
    for _ in 0..500 {
        let input = bot.next();
        assert_eq!(Input::from_bytes(input.to_bytes()), input);
    }
}

#[test]
fn sticks_are_rounded_the_same_way_in_every_direction() {
    let aim = |x: f32, y: f32| Input::steps(Vec2::new(x, y), 77);
    assert_eq!(aim(1.0, 0.0), 0);
    assert_eq!(aim(0.0, 1.0), AIM_STEPS / 4);
    assert_eq!(aim(-1.0, 0.0), AIM_STEPS / 2);
    assert_eq!(aim(0.0, -1.0), AIM_STEPS / 4 * 3);
    assert_eq!(aim(1.0, -0.0001), 0, "just below right is still right");
    assert_eq!(aim(0.1, 0.1), 77, "a stick at rest keeps the old direction");
    let full = Input::new(Vec2::new(5.0, 0.0), 0, 0, Buttons::WEB);
    assert_eq!((full.move_x, full.move_y, full.buttons), (127, 0, Buttons::WEB));
}
