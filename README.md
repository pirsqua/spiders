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

   On Linux this needs the packages `libasound2-dev` and `libudev-dev`, or what your
   system calls them.

The first time takes several minutes, because it builds the graphics engine.
After that it starts in a few seconds.

The menu works with a gamepad, the arrow keys and Enter, or the mouse. Pick **Play
here**, then everyone who plays presses A, or Space on the keyboard, and gets a color.

Everyone picks a head, a color and a sword with their own stick or arrows: left and
right for the next one, up and down to go from one to the other. All nine colors are
there from the start. Colors that others have, or that look too much like theirs, are
only an outline, so nobody gets mistaken for somebody else.

| Sword | Color | Length | Good at |
|---|---|---|---|
| Short | blue | 3.6 m | turns three times as fast |
| Regular | green | 4.8 m | a bit of everything |
| Extra long | red | 6 m | reaches furthest, but it's heavy |

**Bots** only play if somebody wants them. X on the gamepad or the keyboard adds one, and
when every seat is taken, the next X clears them all out again. Y says how good they are:
easy, normal or hard. Whoever is alone finds one there already. But as soon as a friend
sits down, the seats beside you are empty, until somebody presses X again. Bots are the
ones with a box for a head and an antenna. A friend who comes late presses Start and gets
the seat of one, in the middle of the fight, and the match after that is for people only
again, unless you add a bot.

One more press leads to the maps, and another one starts the match. With **All maps**, every
round is on another one. Below the maps, left and right set how many won rounds it takes,
from 1 to 10. **Weapons** says how many appear during a round and which kinds. Nobody has to
go there: it's all kinds and a normal number until somebody changes it. With none, it's
swords only. Alone and without bots, you get a second spider that stands still, to practice
on. The game remembers the map, the rounds, the weapons, the swords and the looks, and **Picks and map** in the pause menu, or B after a match, leads back to
them with the same players.

| | Keyboard and mouse | Gamepad |
|---|---|---|
| Join | Space | A |
| Move and crawl | W A S D | Left stick |
| Aim, with every weapon: it points there, shoots there and gets thrown there | Mouse | Right stick |
| Jump | Space | Left bumper or A |
| Web: hold to get pulled in, let go to fly | Left button: where the keys point. Right button: to the mouse | Right bumper, goes where the left stick points |
| Fire: leap, shoot or arm, see below | E or the middle button, goes where the mouse is | Right trigger, goes where the right stick points |
| Throw what you hold | Q, goes where the mouse is | Left trigger, goes where the right stick points |
| Grab a weapon in reach, or call the last one back | F | X |
| Pause | Esc or P | Start, the small button on the right |

What **Fire** does depends on what you hold:

| With | Fire |
|---|---|
| a sword or a spear | hold to charge, let go to leap where it points |
| a pistol or a shotgun | shoots, once for every press |
| a grenade | arms it, and three seconds later it blows up, also in your hand |

Throwing a grenade arms it too. An armed one sticks to any sword or spear that touches it.
One that isn't armed only lies there, and anybody can grab it.

Your weapon stays where you aim it while you web around. With no direction held,
the web goes straight up. A small ring shows where it would stick.

Every weapon shows where it points. Guns, grenades and spears have a straight line that
fades out, each in its own way. How a grenade falls and how wide a shotgun spreads is for
you to figure out. A sword has a small dot in your color: just past its tip with a gamepad,
and with a mouse it's where the mouse is. How far all of it goes and how bright it is stands
under `[aim]` in `data/feel.toml`.

The buttons are called like on an Xbox gamepad. On a Steam Deck and a PlayStation
gamepad, LB, RB, LT and RT are L1, R1, L2 and R2. The game shows the names of the gamepad you use.

F11 is full screen.

**Volume** is in the menu and during a pause: left makes it softer and right louder,
from off to 10. The game remembers it. How loud each kind of sound is, stands under
`[sound]` in `data/feel.toml`, and changes there count while you play.

**Shake and flashes** is right below it: full, less or off for each. That's only for your
own screen, and online nobody else notices.

**Something with a gamepad?**

- When a battery is empty or a cable comes off, the match pauses and says whose it is.
  Plug it in again and go on. Or press A on another gamepad, or Space, to take its place.
- Someone who comes later presses Start. That offers a new match with one player more.
- The match also pauses when another window comes to the front.
- Online, nothing can pause. The spider stands still until its gamepad is back, or
  somebody at that computer goes on with another one.

## Play online

For 2 to 4 players. Everyone needs the same version of the game and the same
`data` folder.

1. One of you picks **Open an online match**. After the name, everyone at that
   computer presses A on a gamepad, or Space, and picks a look and a sword.
2. The lobby then shows an address. Tell it to the others.
3. The others pick **Join an online match**, type the address and press Space or A
   as well. The game remembers the address for the next time.
4. In the lobby, everyone sees everybody's look and sword, and the map. Left and right
   change your own until the match starts, and X goes from the head to the color and to
   the sword. If two want the same color, the one further in front has it. The one who
   opened the match picks the map, how many won rounds it takes, the weapons and the
   modifiers, and the others see it.
5. When everyone is in the list, the one who opened the match starts it.

After a match, everyone comes back to the same lobby. Start or Esc asks whether you
want to leave, and the match goes on meanwhile.

A gamepad gets keys on the screen for the address and the name: press A on that
line. On a Steam Deck, Steam + X also brings up a whole keyboard.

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

**Somebody dropped out?** They're back in the next round, in the same place and with
the rounds they've won.

- If only the connection was gone, the game finds the way back by itself. "Getting back
  in" says how that goes.
- If the game was closed, or the computer went off, start it again and pick **Back to the
  match**, the first thing in the menu. It's there for half an hour, or until that match
  is over.
- A round that only one of you is left in counts for nobody. Then the match waits for two
  minutes. Whoever doesn't want to wait picks **End the match**.
- Whoever leaves with Start or Esc is gone for good.

## Watch a match again

Every match is recorded by itself, here and online. Pick **Watch a replay** in the menu.
If you dropped out of an online match, yours ends there. The others have all of it.

| | Keyboard | Gamepad |
|---|---|---|
| Play or pause | Space | A |
| 5 seconds back or forward | Left, Right | Left stick or D-pad left, right |
| One frame back or forward | `,` and `.` | Triggers |
| Last or next knockout | B, N | Bumpers |
| Slower or faster | Down, Up | Left stick or D-pad down, up |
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
number, save, and the game uses it at once, in the middle of a match or while it's
paused. A typo shows up in red, and the old values stay until it's fixed.

F1 shows some numbers and turns on keys for this: P lets everything stand still, `.`
plays one frame, T is slow motion and R begins a new match. F1 turns them off again.

Online, a change counts from the next match on, and everyone needs the same file.

**How good the bots are** is in `data/bots.toml`: how late they see what you do, how far
off they aim, and more. Saving it changes the bots in the match at once.

What "few" and "many" weapons mean is in `[spawns.few]` and `[spawns.many]` in
`data/feel.toml`.

`data/maps/bridge.toml` works too. A changed map shows up in the next round, or
right away with R or **Start over** in the pause menu. Every file in that folder is a
map in the menu, with a small drawing of it. What the menu says about a sword
is `good_at` in its file in `data/spiders`.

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

In the real game, a script can also plug in pretend gamepads, to go through the menus
like a person.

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
