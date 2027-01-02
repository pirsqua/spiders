mod common;

use common::{config, data, input, run, scene, spider};
use sim::{AIM_STEPS, Buttons, DataError, GameData, Input, Sim, Vec2};
use std::path::Path;

const MAP: &str = "name = \"T\"\nroom = [30.0, 12.0]\nspawns = [[0.0, -5.25]]";

/// The real files, as the game reads them.
fn real_files() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let mut files = Vec::new();
    for folder in ["", "maps/", "modifiers/", "spiders/", "weapons/"] {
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

    let error = with_change("maps/bridge.toml", "name =", "nam =").unwrap_err();
    assert_eq!(error.file, "maps/bridge.toml");
}

#[test]
fn values_that_would_break_the_physics_are_refused() {
    for bad in ["0.0", "-1.0", "nan", "inf"] {
        let error = with_change("feel.toml", "weight     = 1.0", &format!("weight = {bad}"));
        let error = error.unwrap_err();
        assert!(error.message.contains("[body] weight"), "{error}");
    }
    let error = with_change("maps/bridge.toml", "room = [78.00, 44.40]", "room = [5.0, 5.0]");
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
fn how_a_map_looks_never_counts() {
    let data = GameData::from_files(&real_files()).unwrap();
    let more = "look = \"pass\"\nroom = [78.00, 44.40]";
    let other = with_change("maps/bridge.toml", "room = [78.00, 44.40]", more).unwrap();
    assert_eq!((other.maps["bridge"].look.as_str(), other.hash()), ("pass", data.hash()));

    // A tunnel is open space already. Its line only tells the drawing.
    let with_tunnel = |tunnel: &str| {
        let mut files = real_files();
        let map = files.iter_mut().find(|(name, _)| name == "maps/bridge.toml").unwrap();
        map.1 += &format!("\n[[tunnel]]\n{tunnel}\n");
        GameData::from_files(&files)
    };
    let other = with_tunnel("width = 3.0\nline = [[0.0, 1.0], [4.0, 1.0]]").unwrap();
    assert_eq!((other.maps["bridge"].tunnels.len(), other.hash()), (1, data.hash()));
    for wrong in
        ["width = 0.0\nline = [[0.0, 1.0], [4.0, 1.0]]", "width = 3.0\nline = [[0.0, 1.0]]"]
    {
        assert!(with_tunnel(wrong).unwrap_err().message.contains("tunnel number 1"));
    }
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
fn everyone_may_have_their_own_loudness() {
    let data = GameData::from_files(&real_files()).unwrap();
    let other = with_change("feel.toml", "knockout    =   0.0", "knockout = -20.0").unwrap();
    assert_ne!(other.sound.knockout, data.sound.knockout);
    assert_eq!(other.hash(), data.hash());
    // The file says the same as the values for older files, which have none.
    assert_eq!(data.sound, sim::SoundFeel::default());

    let error = with_change("feel.toml", "knockout ", "knockuot ").unwrap_err();
    assert!(error.line.is_some() && error.message.contains("knockuot"), "{error}");
    assert!(with_change("feel.toml", "knockout    =   0.0", "knockout = 90.0").is_err());

    let other = with_change("feel.toml", "pulse   = ", "pulse = 0.2 #").unwrap();
    assert_ne!(other.sound.hum, data.sound.hum);
    assert_eq!(other.hash(), data.hash());
    assert!(with_change("feel.toml", "pulse   = ", "pulse = 9.0 #").is_err());
}

/// The hum was made in code once, and replays from then still have its values.
#[test]
fn feel_files_from_when_the_hum_had_no_recordings_still_work() {
    let old = "second = 7.0\nvowel = 0.0\ngrowl = 0.1\nflutter = 14.0\nbuzz   ";
    let data = with_change("feel.toml", "buzz   ", old).unwrap();
    assert_eq!(data.hash(), GameData::from_files(&real_files()).unwrap().hash());
}

/// Webs made a sound once, and replays from then still say how loud it was.
#[test]
fn feel_files_from_when_webs_made_a_sound_still_work() {
    let old = "web = -12.0\nweb_miss = -18.0\nweb_release = -21.0\njump ";
    let data = with_change("feel.toml", "jump  ", old).unwrap();
    assert_eq!(data.hash(), GameData::from_files(&real_files()).unwrap().hash());
}

#[test]
fn everyone_may_have_their_own_lines_to_aim_with() {
    let data = GameData::from_files(&real_files()).unwrap();
    let other = with_change("feel.toml", "thick      = 0.06", "thick = 0.12").unwrap();
    assert_ne!(other.aim.thick, data.aim.thick);
    assert_eq!(other.hash(), data.hash(), "a line can't change a match");
    // Older files have no `[aim]`, and get what this one says.
    let mut files = real_files();
    let text = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    let start = text.find("[aim]").unwrap();
    let end = start + text[start..].find("\n\n").unwrap();
    text.replace_range(start..end, "");
    let older = GameData::from_files(&files).unwrap();
    assert_eq!((older.hash(), older.aim), (data.hash(), data.aim));

    assert!(with_change("feel.toml", "thick      = 0.06", "thikc = 0.06").is_err());
    assert!(with_change("feel.toml", "thick      = 0.06", "thick = -1").is_err());
}

#[test]
fn everyone_may_have_their_own_last_knockout() {
    let data = GameData::from_files(&real_files()).unwrap();
    let other = with_change("feel.toml", "closeup    = ", "closeup = 2").unwrap();
    assert_ne!(other.last_knockout.closeup, data.last_knockout.closeup);
    assert_eq!(other.hash(), data.hash());
    // The file says the same as the values for older files, which have none.
    assert_eq!(data.last_knockout, sim::LastKnockoutFeel::default());
    let mut files = real_files();
    let text = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    text.truncate(text.find("[last_knockout]").unwrap());
    let older = GameData::from_files(&files).unwrap();
    assert_eq!((older.hash(), older.last_knockout), (data.hash(), data.last_knockout));

    let error = with_change("feel.toml", "closeup ", "closepu ").unwrap_err();
    assert!(error.line.is_some() && error.message.contains("closepu"), "{error}");
    assert!(with_change("feel.toml", "closeup    = ", "closeup = -").is_err());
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

#[test]
fn each_sword_is_the_blade_with_its_own_changes() {
    let data = GameData::from_files(&real_files()).unwrap();
    let blade = |spider: &str| data.spiders[spider].feel.blade.clone();
    let (regular, short, long) = (blade("basic"), blade("short"), blade("long"));
    assert_eq!(data.spiders["basic"].sword, "regular");
    assert_eq!(data.spiders["short"].sword, "short");
    assert_eq!(data.spiders["long"].sword, "long");
    assert!(short.length < regular.length && regular.length < long.length);
    assert!(short.turn_speed > regular.turn_speed && long.weight > regular.weight);
    // Everything that isn't named stays as it is.
    assert_eq!(short.leap, regular.leap);
    assert_eq!(long.turn_speed, regular.turn_speed);
    // The rest of the spider too.
    assert_eq!(data.spiders["long"].feel.web, data.spiders["basic"].feel.web);
}

#[test]
fn a_mistake_in_a_sword_is_found() {
    let error =
        with_change("feel.toml", "[sword.long]\nlength", "[sword.long]\nlenght").unwrap_err();
    assert!(error.message.contains("lenght") && error.message.contains("blade"), "{error}");
    let error = with_change("feel.toml", "weight     = 0.1 ", "weight     = 0.0 ").unwrap_err();
    assert!(error.file.contains("sword.long"), "{error}");
    let error =
        with_change("spiders/long.toml", "sword = \"long\"", "sword = \"lng\"").unwrap_err();
    assert_eq!(error.file, "spiders/long.toml");
    assert!(error.message.contains("lng"), "{error}");
}

#[test]
fn a_feel_file_without_swords_still_works() {
    let mut files = real_files();
    files.retain(|(name, _)| !matches!(name.as_str(), "spiders/short.toml" | "spiders/long.toml"));
    let feel = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    let start = feel.find("[sword.short]").unwrap();
    let end = feel.find("# The pistol").unwrap();
    feel.replace_range(start..end, "");
    let data = GameData::from_files(&files).unwrap();
    let with = GameData::from_files(&real_files()).unwrap();
    assert_eq!(data.spiders["basic"].feel, with.spiders["basic"].feel);
}

#[test]
fn everyone_may_have_their_own_paint() {
    let data = GameData::from_files(&real_files()).unwrap();
    let other = with_change("feel.toml", "patches = ", "patches = 2").unwrap();
    assert_ne!(other.paint.patches, data.paint.patches);
    assert_eq!(other.hash(), data.hash());
    // The file says the same as the values for older files, which have none.
    assert_eq!(data.paint, sim::PaintFeel::default());

    let error = with_change("feel.toml", "patches ", "pacthes ").unwrap_err();
    assert!(error.line.is_some() && error.message.contains("pacthes"), "{error}");
    assert!(with_change("feel.toml", "patches = ", "patches = 3").is_err());
}
