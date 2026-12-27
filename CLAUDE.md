# CLAUDE.md

Rules for any agent working in this repo. `DESIGN.md` explains why; this file says what to do. If the two disagree, stop and ask.

## The project in four lines

- A physics brawler for 1 to 4 players with web swinging, blades and guns. Several modes later, versus first. Inspired by SpiderHeck, with our own names, art, maps and audio only.
- For three friends, on PC and Steam Deck. Online play must stay in sync.
- Rust workspace: `sim` (rules), `net` (rollback), `harness` (bots, tests, debug control), `client` (Bevy, drawing only).
- Work goes milestone by milestone, as listed in `DESIGN.md` section 11. Current milestone: **2b, the rough client.** It works, and the owner's notes on how it feels come next. After that 2c, then 3, netplay.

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

- Don't add weapons, enemies, maps, modes or modifiers until the owner asks for them. Versus is the only mode for now, and a new one is a new file in `sim/src/modes`.
- `DESIGN.md` section 13 says which features come when. More weapons and maps wait until netplay works.
- The left stick aims webs and the right stick aims the weapon. A web never moves the weapon, and there's no switch for another layout.
- Build only the current milestone. Leave room for later features the way `DESIGN.md` section 6 describes, and no further.
- Don't use names, sprites, sounds, level layouts or text from SpiderHeck or any other game.
- After a milestone, report what works and what to look at. Whether the game feels good is the owner's call, so give them something to play before changing the feel in a big way.
- Commit to `main`. The owner doesn't want branches until there's a big change to a big project.
- Commits use the owner's name and the email already in this repo's history, for author and committer. The message says what changed and has no trailers or links.

## Commands

These arrive with the milestone in brackets. Until then they don't exist.

```
cargo test --workspace                        all tests [2]
cargo clippy --workspace -- -D warnings       lints, including the banned calls [2]
cargo run -p harness --release -- hashes      print state hashes for CI to compare [3]
cargo run -p harness --release -- netbench    four peers on a bad network [3]
cargo run -p harness --release -- verify X    check a replay against its hashes [4]
cargo run -p harness --release -- debug       JSON commands on stdin, answers on stdout [5]
cargo run -p client --release                 the game, rough version [2b], finished [6]
```

## Before you say something is done

1. `cargo test --workspace` and clippy pass. Paste the result, don't summarize from memory.
2. The "roll back every frame" test passes.
3. The check on GitHub is green on Windows and Linux for every push. macOS joins on every push once the repo is public. Until then its minutes are limited, so start it by hand once per milestone. A pass on your own machine isn't enough.
4. New behaviour in `sim` has a test that fails without it.
5. `DESIGN.md` still matches the code. Update it in the same change when it doesn't.

If a test is flaky, treat it as a real desync until you've proved otherwise.

## When something goes wrong

- **Hashes differ between systems:** find the first differing frame, then the first differing body or field. Look for new maths calls, a new Rapier feature, unordered loops or state that isn't saved.
- **A bug needs reproducing:** ask for the replay, or record one with the harness. Attach it to the fix as a test.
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
