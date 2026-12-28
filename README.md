# Spiders

A physics brawler for 1 to 4 players: swing on webs, crawl on every surface, and
knock each other out with a blade. The name is a placeholder.

- [DESIGN.md](DESIGN.md) explains how the game is built and why.
- [CLAUDE.md](CLAUDE.md) has the rules for anyone, person or agent, who changes it.

## Play

**Without installing anything (Windows):** on GitHub, open Actions, then the newest
"check" run that has a `spiders-windows` file at the bottom. Download it, unzip it and start
`spiders.exe`. Keep the `data` folder next to it. To get a newer one, choose
Run workflow and tick "Build the game for Windows instead". It takes about 15
minutes.

**From this folder:**

1. Install Rust from <https://rustup.rs>. On Windows, say yes when it offers to
   install the Visual Studio build tools too.
2. Open a terminal in this folder and run:

   ```
   cargo run -p client --release
   ```

The first time takes several minutes, because it builds the graphics engine.
After that it starts in a few seconds.

The menu works with the arrow keys and Enter, a gamepad, or the mouse.

| | Keyboard and mouse | Gamepad |
|---|---|---|
| Join | Space | A |
| Move and crawl | W A S D | Left stick |
| Aim the blade | Mouse | Right stick |
| Jump | Space | Left bumper, left trigger or A |
| Web: hold to get pulled in, let go to fly | Left button: where the keys point. Right button: to the mouse | Right bumper, goes where the left stick points |
| Leap: hold to charge the blade, let go to shoot forward with it | E or the middle button | Right trigger |
| Menu | Esc | Back, on a Steam Deck the View button |

The blade stays where you aim it while you web around. With no direction held,
the web goes straight up. A small ring shows where it would stick.

On one computer, P pauses, `.` plays one frame while paused, T is slow motion
and R restarts. F1 shows details and F11 is full screen everywhere.

A second player joins the same way, with another device. Until then the second
spider stands still, as something to practice on.

## Play online

For 2 to 4 players. Everyone needs the same version of the game and the same
`data` folder.

1. One of you picks **Open an online match**. On the next screen, everyone at that
   computer presses Space, or A on a gamepad.
2. The lobby then shows an address. Tell it to the others.
3. The others pick **Join an online match**, type the address and press Space or A
   as well. The game remembers the address for the next time.
4. When everyone is in the list, the one who opened the match starts it.

After a match, everyone comes back to the same lobby.

A gamepad gets a keypad for the address: press A on the address line. On a Steam
Deck, Steam + X also brings up a whole keyboard.

**Windows asks about the firewall** the first time. Allow the game for private
networks, on every computer. If you said no by accident, search for "Allow an app
through Windows Firewall" in the Start menu and tick the game there.

**In two different homes**, the address of the local network doesn't work. There
are two ways:

- [Tailscale](https://tailscale.com) or a similar app on every computer. It
  connects them like one local network, and the lobby shows the address for it.
  This is the easy way, and with three homes it's the one that works. If one of
  you needs that address, all of you use it, because the computers also connect
  with each other.
- Without such an app, the opener's router has to forward UDP port 7777 to that
  computer. The others then join with the public address of that home. With two
  guests in two homes this can still fail, because they need to reach each other
  as well. The game says so when that happens.

If something else already uses the port, start the game with `--open 7778`. The
lobby then shows the address with the port behind it.

A red box around a name means that nothing is coming from that player. After two
seconds of that, the match goes on without them.

## Watch a match again

Every match is recorded by itself, here and online. Pick **Watch a replay** in the menu.

| | Keyboard | Gamepad |
|---|---|---|
| Play or pause | Space | A |
| 5 seconds back or forward | Left, Right | D-pad left, right |
| One frame back or forward | `,` and `.` | Triggers |
| Last or next knockout | B, N | Bumpers |
| Slower or faster | Down, Up | D-pad down, up |
| Back to the list | Esc | B |

The mouse works too: click the buttons, or drag along the time bar. The marks on
it are knockouts, in the color of whoever went down.

The files are in the folder `replays`, next to `data`. The last 30 stay. Rename
one to keep it for good.

**Something went wrong in a match?** Send its file from `replays`. With it, the match
can be played again exactly as it was, frame by frame. A replay holds the players'
names, everything they pressed and a copy of your data files, but no network
addresses. To open one that somebody sent you, give it another name and put it into your
`replays` folder. It only plays right in the same version of the game, and it says so
if yours is another one.

To check one without the game:

```
cargo run -p harness --release -- verify replays
```

## Change how it feels

Open `data/feel.toml` in any text editor while the game is running. Change a
number, save, and the game uses it at once. A typo shows up in red, and the old
values stay until it's fixed.

Online, a change counts from the next match on, and everyone needs the same file.

`data/maps/first.toml` works too. A changed map shows up in the next round, or
right away with R.

## Let a script or an agent play

A script can start matches, play them frame by frame, press buttons, read where
everyone is and take pictures. It writes one command per line and gets one
answer per line, both in JSON. This finds the first knockout in a match between
bots, takes a picture right before and right after it, and saves the replay:

```
python3 harness/examples/knockout.py
```

It doesn't need the graphics, so it's quick, and its pictures are plain. The same
script with the real game:

```
cargo build -p client --release
python3 harness/examples/knockout.py target/release/spiders --control
```

The files go into the folder `knockout`. The script is short and has comments, so
it's a good start for your own. [DESIGN.md](DESIGN.md#9-harness) lists every command.

This is off unless you start the game with `--control`. Commands only come from
the program that started it, never from the network, and in an online match a
script can look but not touch. In a match that a script began, press R or Esc to get the game back.

## Test

```
cargo test --workspace
```

To try online play alone, start the game twice in two terminals. With `--demo` it
plays by itself, and both have to print the same number every ten seconds:

```
cargo run -p client --release -- --open --demo --name Ann
cargo run -p client --release -- --join 127.0.0.1 --demo --name Bo
```
