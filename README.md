# Spiders

A physics brawler for 1 to 4 players: swing on webs, crawl on every surface, and
knock each other out with a blade. The name is a placeholder.

- [DESIGN.md](DESIGN.md) explains how the game is built and why.
- [CLAUDE.md](CLAUDE.md) has the rules for anyone, person or agent, who changes it.

## Play

**Without installing anything (Windows):** on GitHub, open Actions, then the newest
"check" run that has a `spiders-windows` file at the bottom. Download it, unzip it and start
`spiders.exe`. Keep the `data` folder next to it. To get a newer one, choose
Run workflow and tick "Build the game for Windows instead". It takes about 20
minutes and uses about 40 of the month's free minutes.

**From this folder:**

1. Install Rust from <https://rustup.rs>. On Windows, say yes when it offers to
   install the Visual Studio build tools too.
2. Open a terminal in this folder and run:

   ```
   cargo run -p client --release
   ```

The first time takes several minutes, because it builds the graphics engine.
After that it starts in a few seconds.

| | Keyboard and mouse | Gamepad |
|---|---|---|
| Join | Space | A |
| Move and crawl | W A S D | Left stick |
| Aim the blade | Mouse | Right stick |
| Jump | Space | Left bumper, left trigger or A |
| Web: hold to swing and reel in, let go to fly | Left button: where the keys point. Right button: to the mouse | Right bumper or trigger, goes where the left stick points |

The blade stays where you aim it while you web around. With no direction held,
the web goes straight up. A small ring shows where it would stick.

P pauses, `.` plays one frame while paused, T is slow motion, R restarts, F1
shows details, F11 is full screen and Esc quits.

A second player joins the same way, with another device. Until then the second
spider stands still, as something to practice on.

## Change how it feels

Open `data/feel.toml` in any text editor while the game is running. Change a
number, save, and the game uses it at once. A typo shows up in red, and the old
values stay until it's fixed.

`data/maps/first.toml` works too. A changed map shows up in the next round, or
right away with R.

## Test

```
cargo test --workspace
```
