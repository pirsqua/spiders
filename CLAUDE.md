# CLAUDE.md

Rules for any agent working in this repo. `DESIGN.md` explains why; this file says what to do. If the two disagree, stop and ask.

## The project in four lines

- A physics brawler for 1 to 4 players with web swinging, blades and guns. Several modes later, versus first. Inspired by SpiderHeck, with our own names, art, maps and audio only.
- For three friends, on PC and Steam Deck. Online play must stay in sync.
- Rust workspace: `sim` (rules), `net` (rollback), `harness` (bots, tests, debug control), `sound` (makes and mixes every sound), `client` (Bevy, drawing only).
- Work goes milestone by milestone, as listed in `DESIGN.md` section 11. Built so far: 1 to 6. The owner still has to try the movement (2c), a match between two homes (3), and real gamepads and a Steam Deck (6). Next comes **section 13, the first full versus version**, one feature at a time, and only when the owner asks for it.

## Rules that are never broken

1. **`sim` is deterministic.** Same data, same setup and same inputs give the same bits on every machine.
2. **`sim` is `#![no_std]`** and doesn't depend on Bevy, GGRS, files, threads, the clock or the operating system. Don't add `extern crate std`.
3. **Maths in `sim` goes through `libm`.** Never `f32::sin`, `cos`, `powf` or `mul_add` from `std`.
4. **Create joints only in `sim/src/joints.rs`.** A hinge can have any range, through `limited_hinge` there. Never call Rapier's `limits` or `set_limits` yourself, and use no multibody joints, no soft bodies and no `simd8`. Rapier calls the system's sine in those and machines drift apart (`DESIGN.md` section 3).
5. **All state that affects the future is saved, hashed and restored.** No statics, no caches that change results.
6. **Randomness comes from the generator in the state.** Never the `rand` crate, never the time.
7. **No fixed number of players.** The game is for 1 to 4, but `sim` never says so: don't write `4` or `[T; 4]` for players. A match with one player has to work.
8. **Numbers that affect feel live in `data/feel.toml`**, not in code. Rules read a spider's own copy of the values, never the file.
9. **The client never decides anything that affects a match.** If it could change who wins, it belongs in `sim`.
10. **Never make a failing hash test pass by changing the expected value**, unless the change to the game was intended. Say so in the commit when it was. The known numbers are in `sim/tests/same_result.rs`, and they belong to the frozen data in `sim/tests/fixtures`, not to `data/`.

## Scope

- Don't add weapons, enemies, maps or modes until the owner asks for them. The two big maps, `bridge` and `switchback`, were asked for, and so were the short and the extra long sword. Versus is the only mode for now, and a new one is a new file in `sim/src/modes`.
- `DESIGN.md` section 13 says which features come when. More weapons and maps wait until netplay works.
- The left stick aims webs and the right stick aims the weapon. A web never moves the weapon, and there's no switch for another layout.
- Build only the current milestone. Leave room for later features the way `DESIGN.md` section 6 describes, and no further.
- A match modifier is one file in `data/modifiers` and needs no code (`DESIGN.md` section 6). Everything stays off by default. One that needs a rule of its own in `sim` waits until the owner asks for it. After a new one, run the bots with it (`--example modifiers`), and `cargo test -p sim --test modifiers`.
- Lava is a pool in a map file (`[[lava]]`), and what it does is under `[lava]` in the feel file. Its sides and its bottom have to end in rock, and nobody may start beside it. Tests look for both.
- Colors and heads are for looking at only. Who gets which is decided in `harness/src/looks.rs`, for every computer the same way, and two colors that are too close never meet in a match (`DESIGN.md` section 10). Hats come later.
- How many round wins a match takes is in the match setup (`wins_needed`), and only what the opener picked counts online. Screen shake and flashes are the opposite: they're for one screen only (`client/src/comfort.rs`), so they never go into the setup, a replay or a packet. A new effect that lights up the room goes through `Effects::flash`, and one that shakes it through `Lens::hit`, so that both settings count for it (`DESIGN.md` section 10).
- Nothing in a map hides a spider, a web or a blade, not even for a moment. The owner asked for that.
- Don't use names, sprites, sounds, level layouts or text from SpiderHeck or any other game.
- A new recording has to be CC0 from its own author, and goes into the list in `sound/recordings/SOURCES.md`.
- After a milestone, report what works and what to look at. Whether the game feels good is the owner's call, so give them something to play before changing the feel in a big way.
- Commit to `main`. The owner doesn't want branches until there's a big change to a big project.
- Commits use the owner's name and the email already in this repo's history, for author and committer. The message says what changed and has no trailers or links.

## Commands

These arrive with the milestone in brackets. Until then they don't exist.

```
cargo test --workspace                        all tests [2]
cargo clippy --workspace -- -D warnings       lints, including the banned calls [2]
cargo test -p net --test connections -- --nocapture      several machines on bad networks, with numbers [3]
cargo run -p net --release --bin bot_match -- open ...    bots on a real network, see DESIGN.md section 7 [3]
cargo run -p harness --release -- verify X    check replays against their hashes, X is a file or a folder [4]
cargo run -p harness --release -- record X seed=7 players=4 seconds=60    a replay of a match between bots [4]
cargo run -p client --release -- --replay X   watch a replay [4]
cargo run -p harness --release -- control     JSON commands on stdin, answers on stdout, no screen [5]
cargo run -p client --release -- --control    the same commands for the real game [5]
python3 harness/examples/knockout.py          finds a knockout and takes its picture, a script to copy from [5]
cargo run -p harness --release --example modifiers     bots try every match modifier
cargo run -p harness --release --example rivals        who wins how often, of the bots that people fight (data/bots.toml)
cargo run -p harness --release --example mixed_matches -- seeds=100     random matches with everything mixed, looks for what must never happen
cargo run -p harness --release --example speed         how long a frame and the worst rollback take
CHAOS=0..200 cargo test -p net --release --test chaos  online matches in which everything goes wrong at random
MONKEY=0..40 cargo test -p client monkey            random presses, lost gamepads and broken files, for whole evenings
cargo run -p client --release                 the game [6]
cargo run -p sound --release --bin listen -- tour tour.wav     every sound, one after another
cargo test -p client evening                  whole evenings with pretend gamepads, without a window [6]
```

## Look at the game yourself

You can play and see the game without the owner. Do that after every change that somebody could see or feel. `DESIGN.md` section 9 lists all commands.

- **Write a short script** like `harness/examples/knockout.py`: start a match with a seed and bots, step until something happens, read `state` and `events`, take a picture and look at it. Or pipe a few lines:

```
printf '%s\n' '{"do":"start","players":4,"seed":7,"bots":[0,1,2,3]}' \
  '{"do":"step","until":"clash"}' '{"do":"screenshot","path":"/tmp/clash.png"}' \
  | cargo run -q -p harness --release -- control
```

- **Begin with the harness.** It's quick, needs no screen, and its plain picture shows where everything is. Use the game (`--control`) for how it looks. On a machine without a screen, put `xvfb-run -a` in front of the script, not in front of the game, because it mixes messages into the answers.
- **A step is exact.** The same commands give the same hash every time, in both programs. If they don't, that's a desync, so treat it as one.
- **Menus, joining and pausing need a gamepad**, and `pad` plugs in a pretend one, only in the real game. Give the game a moment between two presses, because here time runs. `client/src/evening.rs` does the same as a test, so put a bug that you find there.

```
(printf '%s\n' '{"do":"pad","pad":0,"hold":["a"]}' '{"do":"pad","pad":0}'; sleep 3; \
  printf '%s\n' '{"do":"screenshot","path":"/tmp/join.png"}' '{"do":"quit"}') \
  | target/release/spiders --control
```

- **To test an idea for the feel**, pass other values with `start` instead of changing `data/feel.toml`.
- **To look at a bug from a replay**, open it with `replay` a few frames before the place, and step.
- **Never give this another way in** than standard input and output, and never let a script change an online match. The rules are in section 9, and tests look for both.

## Before you say something is done

1. `cargo test --workspace` and clippy pass. Paste the result, don't summarize from memory.
2. The "roll back every frame" test passes.
3. The check on GitHub is green on Windows, Linux and macOS for every push. A pass on your own machine isn't enough.
4. New behaviour in `sim` has a test that fails without it.
5. `DESIGN.md` still matches the code. Update it in the same change when it doesn't.

If a test is flaky, treat it as a real desync until you've proved otherwise.

## When something goes wrong

- **Hashes differ between systems:** find the first differing frame, then the first differing body or field. Look for new maths calls, a new Rapier feature, unordered loops or state that isn't saved.
- **A bug needs reproducing:** ask for the replay, or record one with the harness. Every match is in the folder `replays`. Attach it to the fix as a test. Its names and data files get public with it, so ask before you commit one from a real match.
- **You change the match setup, the inputs or anything else that's stored in a replay:** raise `FORMAT` in `sim/src/replay/mod.rs`, so that older files get a clear answer.
- **You need a newer Rust, Rapier or GGRS:** make it a separate change. It can alter every match and retire old replays.

## Style

- Plain, small functions. The owner writes Python and SQL and is learning Rust, so prefer clear code to clever code, and say why in a comment when a line isn't obvious.
- No `unsafe`. No `unwrap` on anything that came from a file or the network.
- One subject per commit. The first line says what changed for the game.
- Units are meters, seconds and radians. Up is positive y.
- The look is neon on black (`DESIGN.md` section 10). Effects live in the client and never flow back into `sim`.

## Working in parallel

- One agent owns `sim` at a time. Feel tuning doesn't split up well.
- `net`, `harness` and `client` can move at the same time. Pull before you push, and keep commits small, because everyone shares `main`.
- Changes to `sim`'s public interface land first and alone.
