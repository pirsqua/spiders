# Design

A physics brawler for 1 to 4 players: spiders that swing on webs, crawl on any surface and fight with blades and guns, against each other or together against waves. The mechanics are heavily inspired by SpiderHeck. Every name, drawing, map and sound is our own.

This is a project for three friends, on PC and Steam Deck. The goal of the first six milestones is versus with one spider type, one blade and one map that feel good and stay in sync online. More modes and content come after that.

Status: milestones 1, 2 and 2b are done. The rest of the movement (2c) is built and tuned toward measured footage (section 5), and waits for the owner to try it. Online play (3) is built, with codes that lead into other homes, and waits for the first match between two of them. Replays (4) and the harness (5) are built. Numbers marked "measured" come from throwaway tests run on 26 December 2026, unless a line says otherwise.

## 1. Decisions

### Where the brief needed an addition or an exception

The rest of this document already follows each of these six.

1. **Turning on `enhanced-determinism` is not enough.** Rapier 0.36.1 still calls the operating system's sine and cosine when a hinge has angle limits that aren't centered on zero. I reproduced a desync from it (section 3). The sim turns the hinge first, so that Rapier never sees such a range, and CI watches for it.
2. **Replays need the data files too.** Seed, inputs, build version and hashes aren't enough, because changing one number in the feel file changes the match. Each replay stores a copy of the data it was played with.
3. **Hot reload works offline only.** If one player's values change during an online match, the machines disagree at once. Online, everyone's data is compared before the start and then locked.
4. **The harness draws its own screenshots.** CI machines have no graphics card, so the harness paints a plain picture of the match itself. The same command gives a real screenshot in the game.
5. **"One spider" means one spider type.** Milestone 2 still runs two of them, because a blade needs something to hit.
6. **Bevy's GGRS plugin is out.** The newest `bevy_ggrs` (0.22.0) supports Bevy 0.19, not 0.20. We don't need it: `net` drives GGRS directly and Bevy only draws.

### Settled with the owner on 26 and 27 December 2026

| Question | Answer |
|---|---|
| How many players, and which modes? | 1 to 4 players. There will be several modes for 1 to 4, like waves of enemies, plus versus for 2 to 4. **Versus comes first**, and nothing else gets built before it's good. |
| Which features do we take from SpiderHeck? | Most of them. Section 13 lists what's in, when it comes, and what stays out. |
| How do you aim? | The left stick moves and aims webs, the right stick aims the weapon, so your weapon stays on an enemy while you web away. There's no switch for another layout. |
| More weapons and maps | Only once netplay works, so that each one is tested online from its first day. Until then it's blades on one map. |
| Modifiers | Right after the first version. The first five are built, all off by default (section 6). |
| Hats and colors | All open from the start, with nothing to earn. Colors and heads are in, hats come later (section 10, Who looks like what). |
| How should it look? | Neon on black: glowing colors, strong light, big explosions and lots of particles. Section 10 has the details. |
| What are "mods"? | Match modifiers like SpiderHeck's, added by the owner as data files. Players don't write their own. Section 6 is built on this. |
| Maps | Easy to add, but very low priority. One file per map is enough for now, with no editor. |
| When can we feel the swing? | A rough playable client comes right after milestone 2, before netplay. Whether swinging is fun is the biggest risk, and it's cheaper to change early. |
| How do three friends connect? | With a code, from three homes, with no other app and nothing to set up in a router (1 January 2027). The library iroh finds the way, so there's no server of ours. Typed addresses still work, for one network without internet. Section 7 says how. |
| Branches | Everything goes straight to `main` until there's a big change to a big project. |
| Public or private repo? | Public since 27 December 2026. Test minutes are free for public repos, so Windows, Linux and Mac are all checked on every push. If it's ever private again, the workflow notices by itself and leaves the Mac out, because its minutes are limited then. |

## 2. How the code is split

```
        data files (TOML)
               |
   +-----------v-----------+
   |          sim          |   all game rules, no graphics, no clock, no files
   +-----------^-----------+
               |
        +------+------+
        |     net     |        rollback, transports, lobby
        +------^------+
               |
       +-------+--------+
       |                |
  +----+-----+    +-----+----+
  | harness  |    |  client  |
  | bots, CI |    |  Bevy    |
  +----------+    +----------+
```

The client also uses the harness, but only for the commands that a script can give it (section 9). And it uses `sound`, a crate beside these that only turns events and views into sound.

| Crate | Owns | Must not use |
|---|---|---|
| `sim` | Physics, spiders, weapons, rules, random numbers, state hash, data types, replay format | Bevy, GGRS, files, clock, threads, `std` |
| `net` | Rollback session, transports, lobby, and tests on bad connections | Bevy, game rules, files, the clock (except in `iroh.rs`) |
| `harness` | Checking and recording replays, bots, commands for scripts, plain pictures | Bevy, game rules, any network |
| `sound` | Making every sound, deciding which one plays when, mixing them | Bevy, loudspeakers, any decision that affects the match |
| `client` | Window, drawing, the loudspeaker, gamepads, watching the feel file | Any decision that affects the match |

If a value can change who wins, it lives in `sim`. The client can be deleted and the game still runs in the harness.

`sim` turns text into data types and matches into replay bytes, but never opens a file. The harness and the client read and write the files. That also keeps the way open for consoles, where file access works differently.

### Versions

Pinned exactly in `Cargo.toml` and `Cargo.lock`. Read on 26 December 2026.

| What | Version | Note |
|---|---|---|
| Rust | 1.100.1 | Pinned in `rust-toolchain.toml`. Rapier promises identical results only for the same compiler version. |
| rapier2d | 0.36.1 | With `enhanced-determinism` and `serde-serialize`. Never `simd8`. |
| ggrs | 0.13.0 | Same version as the netspike test. |
| bevy | 0.20.1 | Client only. Needs Rust 1.97.1 or newer. |
| iroh | 1.7.0 | `net` only, for codes. Read on 1 January 2027. Its makers keep their public relays working for the latest version, and may drop old ones, so this one needs a look now and then. |
| serde_json | 1.0.157 | Harness only, for commands and answers. |

A version bump of Rust or Rapier is its own change, never mixed with other work, because it can change every match and retire old replays.

## 3. Same result on every machine

Rollback netplay sends only button presses. Each machine works out the rest for itself, so the results have to match to the last bit. This is the rule that the whole project stands on.

### What I measured

A small test sim with swinging, 16 wall rays per spider, hinged blades and 20 crates, 1,800 frames with random inputs, state hashed on every frame:

| Build | Result |
|---|---|
| Linux x86-64, release and debug | Reference |
| Linux x86-64 with a different C library (musl) | Identical |
| WebAssembly | Identical |
| Linux ARM64, in an emulator | Identical |
| Windows and macOS | Not tested with this small sim. The real one is below. |

Then I gave the blade hinge an angle limit that isn't centered on zero. The two Linux x86-64 builds, same code and same processor, **ended in different states**.

The cause is one line in Rapier, in `joint_constraint_helper.rs`: `center.sin_cos()`. It uses the operating system's version even with `enhanced-determinism` on. On this Linux machine that version differs from the portable one for about 1.25% of angles. Two related spots, in multibody joints and soft bodies, do the same. The bug is worth reporting to Rapier.

**The way around it costs us nothing.** The hinge itself gets turned to the middle of the range, with our own sine, and Rapier only sees a range centered on zero, whose sine is zero on every system. Any two angles work, up to a full turn apart. `limited_hinge` in `sim/src/joints.rs` does this. Of 1,499 ranges tried, 37 made two Linux builds drift apart with Rapier's own limits, and none did this way. A test with six of those 37 runs on every system.

The real sim, checked on GitHub's machines on 27 December 2026: matches with 1, 2, 4 and 8 spiders, 1,800 frames each with random inputs, end with **the same numbers on Linux (x86-64), Windows (x86-64) and macOS (ARM)**. The test is `sim/tests/same_result.rs`.

### Rules for `sim`

1. **`#![no_std]` at the top of the crate.** Rust then has no `f32::sin`, no `Instant`, no `HashMap` and no file access to offer, so breaking those rules is a compile error rather than a review comment. I checked each of these. Maths goes through the `libm` crate.
2. **Hinge limits go through `limited_hinge`**, which allows any range. Rapier's own limit calls are banned everywhere else. No multibody joints and no soft bodies, because the way around doesn't cover those. All joints are created in one module, so there's one place to check.
3. **A fixed frame of 1/60 second**, made of two equal physics steps. Time is a frame counter.
4. **One random generator, written by us, stored in the state** and seeded from the match. Library generators can change between versions.
5. **Fixed order everywhere.** Lists, or `BTreeMap` when a map is needed. Players are always handled in slot order.
6. **Everything that affects the future is in the state.** If it isn't saved, hashed and restored, it can't influence a match.
7. **No panics on bad data.** Loading returns an error that names the file, the line where possible, and the field.
8. **Loading a snapshot throws away Rapier's scratch memory.** Rapier keeps work from the last step and decides whether it's still good by comparing counters. After going back in time, those counters can match by accident.
9. **Between two frames, Rapier owes nothing.** It keeps a few notes about a removed joint until its next step, and those notes aren't saved when a snapshot goes through bytes. A copy that went through bytes then went another way than the match, within 1.5 to 26 seconds. So a joint is only switched off where the rules let it go (`World::take_apart`), and taken out right before the next step, which uses the notes at once. Matches move exactly as before, but the hash of a frame between the two differs, and so did the known numbers. `sim/tests/snapshot_bytes.rs` writes and reads a snapshot on every frame of six matches on both maps.

`clippy.toml` bans the known traps, such as raw hinge limits, and a test reads the source for the ones a lint can't see, such as `extern crate std`.

## 4. The sim

### The interface

```rust
GameData::from_files(&[(path, text)]) -> Result<GameData, DataError>
Sim::new(&MatchConfig, &GameData) -> Result<Sim, SetupError>
sim.step(&[Input])            // one frame, one input per player
sim.save() -> Snapshot        // cheap copy, used by rollback
sim.load(&Snapshot)
sim.hash() -> u64             // covers the complete state
sim.view() -> View            // positions, webs, scores: plain numbers to draw
sim.room(), sim.solids()      // the size and the boxes of the map
sim.events() -> &[Event]      // web stuck, blade clash, lava touched, knockout
sim.reload(&GameData)         // new feel values, offline only
sim.standing() -> Option<Standing>                 // all that a match hands over between two rounds
Sim::resume(&MatchConfig, &GameData, &Standing)    // goes on from there, for who comes back online

Recorder, Replay, Playback    // section 8
```

`MatchConfig` is everything the players agree on before a match: the seed, the **mode**, the maps, how many rounds win, which weapons appear, the modifiers and one entry per player. A mode decides when a round is over and who won it. Each one is a file in `sim/src/modes`, and versus is the only one so far. A match with a single player works too: in versus there's nobody to beat, so it's practice. When everybody else has left, nobody wins the round, because a lost connection isn't a knockout.

**Maps take turns** when there's more than one in the setup (`sim/src/map_order.rs`). Each round is on another one, and none comes again before all of them had their turn. The state holds the order, and its own random numbers shuffle it, so rollback, replays and every computer agree. Nobody knows the next map before the round begins, also not the client: it asks for `sim.map()`, `room()` and `solids()` again in every picture. A match on one map doesn't touch the random numbers for this, and plays and hashes as before.

A round begins with an untouched map, new spiders and new weapons. So what a match hands over to its next round is tiny: the frame, the number of rounds, the score, which maps are next and the random numbers, in `sim/src/standing.rs`. `sim/tests/coming_back.rs` lets somebody in between any two rounds and compares every frame after that.

Internally there are three parts. **State** is copied and hashed. **Scratch** is Rapier's memory, which can be thrown away at any time. **Rules** are the data files, which don't change during a round.

### Input

Eight bytes per player per frame:

| Field | Size | Meaning |
|---|---|---|
| `move_x`, `move_y` | 1 byte each | Left stick |
| `aim` | 2 bytes | Where the weapon points, in 1,024 steps |
| `web` | 2 bytes | Where the next web goes, in the same steps |
| `buttons` | 2 bytes | Jump, web, use, throw, grab, spare bits, and one bit for "player has left" |

`aim` and `web` are separate on purpose: shooting, getting pulled and letting go of a web never moves the weapon. A test holds the weapon on an enemy while the spider webs away, and the blade stays within 4 degrees. How a device fills in the two directions is up to the client (section 10).

The client rounds the sticks before the sim sees them. Coarser aim also means fewer wrong guesses during rollback.

The "has left" bit travels as an input, so a replay reproduces a disconnect exactly.

### The spider

- **Body:** one round collider that doesn't spin. The legs are drawn by the client and have no physics. That keeps the state small and rollback cheap. Gravity is part of each spider's own values, not of the world.
- **Crawling:** the sim finds the nearest point of every solid within reach. A spring holds the body at leg height from it, and the stick moves the spider along it. Floors, walls, ceilings and corners all work the same way. In a corner, the legs take the surface that lets the spider go where the stick points.
- **Jumping:** away from the surface, tilted by the stick. A jump still counts a moment after leaving an edge, or a moment before landing.
- **In the air:** the stick pushes to the side, and pushing down makes the fall faster. Falling isn't even: at the top the spider hangs for a moment, and the faster it falls, the harder it's pulled down, up to 1.7 times (`plunge`). Jumps rise as before.
- **Web:** press to shoot, in its own direction and not where the weapon points. If it hits a solid within range, it pulls the spider in while the button is held. The pull is the same for a short and a long web, but it winds up: within 0.4 seconds it gets five times as strong (`whip`), up to a top speed. The web is also a rope that never gets longer, so a fast spider swings around the anchor instead of flying off. When it gets tight on a spider that flies away from the anchor, half of that energy goes into the swing (`catch`), so it whips the spider around instead of only stopping it. Releasing it keeps the momentum. The legs let go while a web is out, and take over by themselves once the spider arrives at the anchor and isn't just passing by. The rope is our own few lines of math rather than a Rapier joint, so every part of it can be tuned. A short tap lasts a quarter of a second, so it gives a real pull, unless the next web goes out before that.
- **A web at any time:** every press gives one, whether the spider stands, crawls, jumps, charges, leaps or still hangs on another web. The only limit is a short wait, 0.15 seconds from one shot to the next, always the same. The owner wants it that way, for quick movement. A press that comes too soon isn't lost: that web goes as soon as it can, to where the stick was. A new web doesn't add its first tug to speed that the spider already has, so hammering the button isn't faster than holding it.
- **Blade:** a separate body on a free hinge, turned towards the aim with limited strength. Because it's a real object, blades clash, block each other and get knocked aside. When a wall is closer than the blade is long, it leans over, and it swings around the free side instead of through the floor. Whatever changes the spider's speed carries the blade along, so that a web or a jump doesn't twist it.
- **Leap:** holding attack pulls the blade in. Letting go snaps it out, which stabs, and throws the spider where the blade points. The longer the charge, the faster, until the blade is all the way in. It comes on top of the speed the spider had, so a leap right after a jump goes much further.
- **Knockout:** a blade that moves towards a body faster than a set speed knocks that spider out in one hit, but never through a wall. The number of hits is a value in the feel file.

### Weapons are things of their own

Since 31 December 2026 a weapon is an item in the state (`sim/src/weapons/mod.rs`), and a spider only says which one it holds. Every spider starts a round with its own sword in hand.

- **It keeps its values.** A sword is short, regular or long because of the `[blade]` values it got from the spider that began the round with it, modifiers included. Whoever picks it up gets those, and the drawing gives it that sword's color.
- **Throw** (Q, or the left trigger) sends it where the right stick aims, at `throw_speed` on top of the spider's own speed, spinning at `throw_spin`. For `throw_time` it knocks out whoever it touches fast enough, except the one who threw it. A held blade that meets it bats it away, and then it's harmless.
- **Grab** (F, or X) picks up the nearest weapon within `grab_reach` that nobody holds. With nothing in reach it calls back the last one the spider had, which flies home at `recall_speed`, straight through the map, and is grabbed on arrival.
- **On the ground** a weapon falls with its own `fall`, collides with the map only, and passes through spiders.
- **None gets lost in the rock.** A held weapon goes through rock, so it can be in the middle of it when somebody throws or drops it, and so can one that was called back and isn't wanted anymore. Rapier then pushed some of them out on the wrong side of the outer walls, about once in 20 rounds, where they still counted as lying around. Now one whose middle is in the rock comes out at the nearest open place and lies there (`sim/src/weapons/lost.rs`).
- **A knocked out spider drops** what it holds, and anybody can pick it up.
- **Wear:** each clash takes `wear_clash` of a sword's length and each knockout `wear_hit`, and below `breaks` it's gone. Both are 0 in `data/feel.toml` until weapons appear around the map, because a round with no weapon left would never end.
- **Joints only come apart through `World::take_apart`** (section 3, rule 9), and grabbing makes its hinge before the physics, so a snapshot that goes through bytes stays in step. `sim/tests/snapshot_bytes.rs` throws and grabs on purpose.

### The pistol, and weapons that appear

- **Weapons appear around the map** during a fight: the first after `[spawns] first` seconds, then one every `every` seconds, 2.5 m above a random place where spiders start, while fewer than `most` lie around. `pistols`, `shotguns`, `grenades`, `spears` and `swords` say how often each kind comes. A sword that appears is a copy of one that somebody in the match began with.
- **People can pick that** for a match (`sim/src/appearing.rs`): every kind can be off, and there can be none, few, as usual, or many. What few and many mean is in `[spawns.few]` and `[spawns.many]`. Without any weapons it's a fight with swords only, and then those don't wear out, or a round might never end.
- **The pistol** (`[pistol]` in the feel file, the same for everybody) is held, turned, thrown and grabbed like a sword, but never cuts and touches nothing but the map. The attack button shoots where it points, at most every `wait` seconds, `shots` times, and then it's gone. Each shot throws the shooter back at `kick`.
- **A shot** (`sim/src/weapons/gun.rs`) is a point that flies straight at `speed` for up to `range` meters. It knocks out everybody in its way, bounces off walls `bounces` times, and off a held sword always. From then on it belongs to that sword's spider, so it can hit whoever shot it. It never hurts the spider it belongs to.
- **Not measured:** no clip showed a SpiderHeck pistol firing. Its speed, kick and wait are guesses from the shotgun's numbers and from a guide that calls its shot slow (`spiders/notes/weapons` in the project files).
- **How it looks** is in `client/src/gun.rs`, and its line to aim with is in `client/src/aim.rs` (section 10, "Where a weapon points").

### The shotgun

- **The shotgun** (`[shotgun]`, the same for everybody) has the pistol's rules and values, with two more that the pistol has too: `pellets` shots fly out at once, spread evenly over `spread` degrees, the middle ones a little faster, so that a blast flies as a blob that widens. The pistol has 1 pellet and no spread.
- **From SpiderHeck's clips:** a cone of 28 to 30 degrees (29 here), pellets at about 50 body widths a second (30 m/s), a shove of about 18 body widths a second on the shooter (11 m/s), and one blast that took out two spiders side by side (`sim/tests/shotgun.rs` does the same). Not seen: how many pellets (7 here), how far they fly (14 m), how many blasts (a guide says 3) and the wait between them (0.8 s).
- **Bots, 300 rounds each on the bridge:** the shotgun wins 56% against a regular sword, 53% against a short one and 58% against a long one, about as strong as a short sword (which wins 63% against a regular one). About one blast in three knocks somebody out, and one in four has a pellet sent back. The first bots fired it once or twice a round and won 21 to 29%; that was the bots, so nothing was tuned on it (`harness/examples/shotgun.rs`). The shove measured 8 to 9 m/s, a little under the 11 set, because webs and the floor take some of it.
- **Not seen:** the client draws a blue gun with a stock and a yellow pump, a bigger flash and longer sparks for a blast (`client/src/gun.rs`, `client/src/draw.rs`), but nobody has looked at it on a screen yet.

### The grenade

- **The grenade** (`[grenade]`, the same for everybody, `sim/src/weapons/grenade.rs`) is a ball held in front of the spider like a gun, and never cuts. The attack button arms it, and throwing it arms it too. Armed, it blows up `fuse` seconds later wherever it is: in the air, on the ground, still in the hand, or stuck to a blade.
- **Armed, it sticks to a held blade it touches**, a sword's or a spear's, and rides along with it until it blows up. If that blade breaks it falls off. Nobody can grab one that's stuck, so one that isn't armed never sticks: a blade goes through it, and it lies around and gets grabbed or called back like every other weapon.
- **A blast** knocks out every spider within `reach` that no wall shields, whatever its hits, and the knockout counts for whoever armed it (for nobody if it was themselves). Further out, up to `push`, it throws spiders and loose things away, harder the closer they are. **It sets off other grenades** within `reach`, `chain` seconds later, so a chain can be seen. A grenade that falls into lava is gone without a blast.
- **From SpiderHeck's clips:** a white ball about 2 body widths across with three dark dots and a pink glow, a blast core about 15 body widths across (`reach` 4.5 m) with debris out to about 33 (`push` 10 m), and blasts that push loose things. Not seen: the fuse (a guide says 3 seconds and 3 beeps), how it bounces, and how far it knocks out compared with how far it pushes.
- **Light:** a blast uses a knockout's explosion, as big as its reach, so the flash and shake settings turn it down the same way (`Effects::grenade_blast`).
- **Bots, 150 rounds each:** somebody who starts with only a grenade wins 5 to 9% against a sword. It has nothing after its one throw, and half the time the grenade sticks to the sword, whose owner then brings it back to the thrower: blasts knock out the thrower about as often as the sword (`harness/examples/grenade.rs`). That's a bad start, not a fairness number.
- **Not seen:** the client draws the ball, its glow blinking once a second and faster in the last one, and the blast (`client/src/grenade.rs`), but nobody has looked at it on a screen yet. No beeps yet.

### Bots with weapons

- **Bots go for weapons:** with empty hands, for anything lying within 15 m; with a blade, for a gun that's closer than whoever they fight. They run from an armed grenade that isn't theirs.
- **They keep the distance a weapon is good at:** 9 to 16 m with a pistol, 3.5 to 8 with a shotgun, 6 to 12 with a grenade.
- **They lead their shots** to where the other one will be, and fire only when the shot would hit: close enough to the other one's body (a pistol) or inside most of the cone and in range (a shotgun), with no wall in between and the other one's blade not in the way. A grenade goes a little high, since it falls, and higher when the other one's blade would bat it away.
- **With them, 150 rounds each:** a pistol wins 53% against a regular sword, 41% against a short one and 51% against a long one. That's a regular sword's strength. Nothing is lopsided enough to tune.
- **Long matches** (`harness/examples/long_matches.rs`, four bots, every weapon appearing, both maps): a copy that goes through bytes stays in step all the way, and nobody standing was ever without a weapon for more than 1.7 s. Half of all rounds take as long as without weapons that appear, but now and then one drags on, up to 2.5 minutes on the bridge, when spiders with guns keep their distance from each other. Switchback's matches take long with or without them.
- **Called back, a weapon flies through the map**, since one that got caught on a wall kept a spider empty-handed for 26 seconds.
- **Online:** `net/tests/all_weapons.rs` plays every frame again for a minute with every weapon appearing every second, and nothing comes out differently.

### The spear

- **The spear** (`[spear]` in the feel file, the same for everybody, each value a change to `[blade]`) is a sword in every rule: it cuts, clashes, charges a leap, wears, and is thrown, grabbed and called back. Its blade is short and wide and sits at the end of a long shaft (`hold`), so its tip reaches a little past a regular sword's. It turns slower and pushes harder.
- **Thrown, it flies straight:** it keeps the turn it had instead of spinning at `throw_spin`.
- **Sizes** come from SpiderHeck's trailer: a shaft as long as a whole sword's blade (8 body widths), a blade about 4 body widths long and twice as wide, held 1 or 2 body widths from the butt (`spiders/notes/weapons` in the project files).
- **Bots, 400 rounds each on the bridge:** a spear wins 46% against a regular sword, 41% against a short one and 47% against a long one. A regular sword wins 37% against a short one, so the spear holds up better there. Turning faster, pushing harder or a longer blade moved nothing past the noise, so the values stay. A bot that throws its spear at somebody 4 to 14 m away knocks them out with 12 to 18% of its throws (`harness/examples/spear.rs`).
- **Not seen:** the client draws the shaft and a pale violet blade, and puts the hand near the butt (`client/src/spear.rs`), but nobody has looked at it on a screen yet.

Replays from before this (formats 1 to 3, and 4 until now) are still read, but say that they're from another version, because their feel files have none of these values.

The first version of the blade collided with the map. A blade pointing up then jammed against the ceiling and stopped the spider from climbing there. So by default the map doesn't block blades, and leaning over does the job. `hits_walls = true` in the feel file brings the collision back.

### Speed

Measured on a cloud machine with `harness/examples/speed.rs`, on 1 January 2027. Bots play on both maps, "everything" is many weapons and every modifier on strong, and the numbers are the middle one and the worst of 12,000 frames. They come from the slowest of three runs, because such a machine isn't equally fast all the time. The fastest run was about a third quicker.

| | 2 spiders | 4 spiders | 8 spiders |
|---|---|---|---|
| One frame, swords only | 0.040 ms, worst 1.2 | 0.079 ms, worst 0.6 | 0.118 ms, worst 1.2 |
| One frame, everything | 0.072 ms, worst 1.1 | 0.112 ms, worst 0.7 | 0.141 ms, worst 0.8 |
| Going back 8 frames, swords only | 0.6 ms, worst 3.2 | 1.1 ms, worst 3.9 | 1.6 ms, worst 5.3 |
| Going back 8 frames, everything | 1.0 ms, worst 3.0 | 1.5 ms, worst 3.6 | 1.9 ms, worst 6.8 |

Saving takes about 0.01 ms and hashing 0.05 ms, and both are part of going back. 8 frames is the most that online play goes back at once.

**At 60 pictures a second** there are 16.7 ms for each. With four spiders the slowest way back takes 3.9 of them, and one in the middle takes 1.5, so about 13 ms stay for the drawing even then. A processor four times slower would need nearly the whole picture for the slowest one, and a picture would come late now and then. Nothing would go wrong in the match.

**Bots to fight against** think for 0.03 ms in all when there are three hard ones. Only when a round begins on another map they need 7 to 9 ms once, to learn the map. That's in the same picture in which the map changes.

**A long round** doesn't get slower with time. Somebody who practices alone for 30 minutes with many weapons has 14 of them lying around and a state of 32 KB in the end.

**Not known:** how fast a Steam Deck does this, and how long the drawing takes on any real graphics card. There's only a software renderer here, and its speed says nothing about that. On the Deck, `cargo run -p harness --release --example speed` answers the first question.

## 5. Data files

TOML, because it's plain text, allows comments and reads much like a Python config.

```
data/
  feel.toml            every number that affects how the game feels
  maps/bridge.toml     the big map that matches start on: shapes, floor, places to start
  maps/switchback.toml the other big one, with two tunnels
  weapons/blade.toml   name, how it's held, picture and sound names
  spiders/basic.toml   name, colors, and any differences from feel.toml
  modifiers/dust.toml  one file for each match modifier, see section 6
  bots.toml            how good the bots are that people fight, see section 10. The sim never reads it
```

A taste of `feel.toml`:

```toml
[web]
max_length = 32.0     # how far a web can shoot
pull       = 30.0     # how hard it pulls when it sticks. 0 is a plain rope
whip       = 4.0      # how much of that comes on top while it winds up
pull_speed = 42.0     # it doesn't pull faster than this
wait       = 0.15     # seconds from one web to the next, always the same

[crawl]
speed      = 6.9      # top speed on floors, walls and ceilings
reach      = 0.85     # how far the legs can grab, from the middle of the body
```

- **One feel file.** The blade's weight, length and strength live there too, under `[blade]`, so you never tune in two places.
- **Hot reload.** Save the file and the running offline game picks it up on the next frame. A typo leaves the old values in place and shows the error.
- **The camera is only for you.** Its numbers are under `[camera]` in the same file. The sim checks them for mistakes and then ignores them, and they don't count for the hash. So two friends with different cameras can play online, and old replays, whose feel file has no `[camera]`, still open. Whoever watches a replay sees it with their own camera.
- **So is the loudness.** `[sound]` says how loud each kind of sound is, and works just like `[camera]`.
- **Reloads are recorded.** A replay stores the new values and the frame they arrived on, so a tuning session replays correctly.
- **Everything has a hash.** The hash of the data travels with online matches and replays. Comments and spaces don't change it, only values do.
- **And so is the last knockout** in slow motion. `[last_knockout]` says when it comes, how long and how slow it is, how close the camera gets and how loud it is (section 10).
- **And the paint that a knockout leaves.** `[paint]` says how much of it there is, how big the splashes are, how far they fly and how bright they are (section 10). Saving the file changes what's already on the walls, too.
- **So is the look of a map.** `look` picks the scenery, and `[[tunnel]]` tells the drawing which parts of a platform are hollow. The holes themselves are simply where no box is, and that's all the sim knows. Neither of them counts for the hash. A replay keeps the whole files, so it still shows a map the way it looked.
- **Lava is part of a map.** `[[lava]]` in a map file is a pool, `[lava]` in the feel file says what it does, and both count for the hash. Files from before there was any have neither, and their hash and their matches are what they always were (see Lava below).
- **Tests use their own frozen copy** of the feel file and the map, so tuning never breaks a test.
- **The numbers can be measured.** `cargo test -p sim --test feel_numbers -- --nocapture` lets a spider jump, run, swing and fall with the current feel file and prints what comes out: how high, how fast, how long. Distances are in body widths, which makes them comparable with footage of other games.

### Where the movement numbers come from

On 28 December 2026 I measured SpiderHeck's movement in public clips, frame by frame, with the spider's body as the ruler (1 bw is one body width). Our values aim for these numbers. Only numbers were taken, nothing else.

| | SpiderHeck | Ours |
|---|---|---|
| Body, compared with the height of the picture | 2.1 to 2.6% | 2.8% |
| Falling | 27 to 37 bw/s² in three clips, 46 to 56 in a fourth | 33 at the top, up to 57 |
| Falling 20 bw from rest | 0.94 s, ends at 43 to 50 bw/s (the fourth clip) | 0.92 s, 47 bw/s |
| Crawling | 11 to 12 bw/s | 11.5 |
| A short jump | 3.7 to 4.2 bw high, 0.5 s to the top | 4.1 bw, 0.48 s |
| Pull of a web | 76 to 100 bw/s², the same at any length | 50 at first, 250 after 0.4 s, on purpose |
| Time for a web of 33 bw | 0.79 s | 0.85 s |
| Top speed on a web | 42 to 62 bw/s in the clips, 79 in a swing | 70 |
| Speed when a web catches a spider that flies away | 56 bw/s before, 48 after | 61 before, 64 after |
| Steering in the air | 15 to 23 bw/s² | 18 |
| Longest web | at least 53 bw | 53 |
| Length of the blade | 8 bw | 8 |

**Why our web and our falls aren't even.** At first both had the same steady strength as in the clips, and still looked flat next to them. Two things were behind that:

- **Our room was small** then, 60 bw wide against more than 100. In matches between bots, half of all pulls were over after 14 bw, at 34 bw/s, and half of all falls after 5 bw. In the clips, webs are 11 to 53 bw long and end at 42 to 79 bw/s. So ours only ever showed the slow beginning, and with a steady pull every tenth of a second adds the same speed. That's what looks like a machine.
- **A tight web killed the speed.** In one clip a spider flies away from its anchor at 56 bw/s, the web gets tight, and a tenth of a second later it goes down and around at 48. Ours had less than half of its speed left on some webs.

So the pull starts softer than before and ends much harder. Each tenth of a second now adds more than the last one: 6, 7, 8, 10, 13, 15 bw/s straight up, where it was 9, 7, 5, 5, 5, 5. Pulls of 8 bw or more take as long as before (0.63 s in the middle) and end at 51 bw/s instead of 38. The camera has nothing to do with it: on the screen, speed grows just as it does in the room, with or without looking ahead.

The numbers of the fourth clip may be up to a third too high, because crawling is about a sixth faster in it than in the others, so it may run too fast. Matches between bots last as long as before.

**The blade** is 4.8 m long and starts 1.3 m from the middle of the body, so it reaches 6.1 m. That's 8 bw, as long as SpiderHeck's, and possible since the big map. Bots have about 30% more close fights with it there than with one of 6.5 bw. What follows from it: whoever gets closer than about 0.9 m is too close for the blade to hit, near a wall or a platform the blade leans away from further out, and no two places to start may be closer than 8 m (`sim/tests/start.rs`). It gets as much more strength as it's harder to turn, so a quarter turn still takes 0.2 s.

The clips don't show everything. The charged leap comes from a player's guide that gives the rule but no number, so **its numbers are guesses**: how long a full charge takes and how fast it throws the spider. That a web lasts at least a quarter of a second is from the same guide. The guide also says that the wait between webs grows in the air there. Ours doesn't, on purpose.

### The big map

Level and feel hang together: a web needs 14 bw to get fast, a fall needs 5, and in a room of 60 by 33 bw half of them ended before that. So on 30 December 2026 the map and the values were changed together.

**What SpiderHeck does**, measured in pictures of its levels: 120 to 160 bw wide and 70 to 90 high, 5 to 12 thick islands of 17 to 34 bw, 15 to 30 bw of air between them, mirrored, and nearly never a floor.

**How ours was chosen.** Ten plain layouts, thousands of rounds between bots that see late and aim badly, and a list of what counts as fun that was written down before: speed, big swings, curves, long falls, chases, close fights, near misses, and whether the whole level gets used. The winner has a long island in the middle with a gap on both sides, islands above and below, and a floor. Then it got its own shape: The Broken Bridge, 130 by 74 bw.

| Bots, per minute, with 2, 3 and 4 players | The small map, blade of 6.5 bw | The Broken Bridge, blade of 8 bw |
|---|---|---|
| Close fights: two clashes within 2 seconds | 10.5, 13.8, 17.7 | 8.0, 10.0, 12.4 |
| Chases: one after the other for 0.8 s, both faster than 15 bw/s | 0.7, 1.5, 2.2 | 1.4, 3.0, 4.1 |
| Falls of 12 bw or more, per spider | 1.0 on average | 2.6 on average |
| Half of the time faster than | 21 bw/s | 29 bw/s |

- **What it costs:** about a quarter of the close fights. The longer blade and gaps that are 7% smaller won back nearly half of what the bigger room took.
- **It works with other blades, too.** With one that's 25% shorter and three times as fast, or one that's 25% longer, all places to start stay about as fair, and bots meet as often as before or more.
- **An uneven island** is a few boxes that overlap. Where two go on into each other, their upper corners meet. The sim only knows boxes, so nothing in it had to change.
- **The floor is a setting of the map.** `floor = "open"` takes it away, and whoever falls out is knocked out, like in SpiderHeck. For bots that added nothing, and 15% of the rounds of two ended by accident, so it's `"solid"` for now.
- **The small map is gone** since 30 December 2026: The Attic, one room of 60 by 33 bw with a crossbeam, two shelves and two ramps. The owner may want its theme for a bigger map one day. Its last version is `git show 09af2c6:data/maps/first.toml`. It had no look of its own: it stood in the same valley as the bridge (`VALLEY` in `scenery.rs`). Old replays carry their own map, so they still play and look the same. A menu that remembers it, or `--map first`, begins with the bridge. The tests keep a small room of their own (`sim/tests/fixtures/map.toml`).

### Switchback

The second big map has the same size, 130 by 74 bw, and another idea: three long decks, each open at the other end, so the way through goes back and forth like a mountain road. That's good for chases, and it leaves two corners at the far right that nobody visits. So two tunnels lead there, out of the corner at the top through the upper deck, and through the lower deck into the corner at the bottom. Their two ends in between face each other, so one can drop straight from the first tunnel into the second.

**How the tunnels were chosen.** Bots played 27 variants of seven kinds: straight, bent, steep, short, long, one, two. Every shortcut costs some chases, because whoever runs has another way out. This one keeps nine chases out of ten, has the fairest places to start and gives nobody a win for hiding in it. By the numbers alone a few others are as good, so the two ends that face each other decided it. Each tunnel is 5 bw wide. A long sword fits lengthwise, but nobody can swing all the way around in there.

| Bots, average over 2, 3 and 4 players | |
|---|---|
| Chases a minute | 4.3 |
| Close fights a minute | 7.2 |
| Trips through a tunnel, per spider and minute | 2.1 |
| Half of the time faster than | 32 bw/s |
| Wins from each place to start, with 2 and 4 players | 48 to 54%, 20 to 30% |
| Wins of someone who sits in a tunnel and waits, with 2 and 4 players | 51% (top) and 41% (bottom), 28% and 30% |

**Nothing in them is hidden.** For a few hours the tunnels looked like solid rock until a spider came near. The owner doesn't want anything hidden, so now they're open for everybody to see, always, and the small map in the menu shows them, too. Inside there's old concrete instead of the view, darker than the air outside, and lamps under the ceiling throw the same cones of light as everywhere else (`tunnel.rs`).

`client --map switchback` starts with it picked.

### Lava

Asked for on 30 December, in place of walls that creep in. In short: **a touch is survivable, staying isn't.**

**What SpiderHeck does**, from one clip of an early version: lava doesn't kill at once. A fast spider touched it, slid on for about 0.3 seconds with sparks around it, hit a wall and climbed off. Webs go through lava and hold on to what's behind it. What happens to somebody who stays longer wasn't on film, so the rest is our own.

**The rules** (`sim/src/lava.rs`), with their numbers under `[lava]` in the feel file:

- A pool is a box in the map file. Its top is the surface, and its other sides have to end inside rock (`sim/tests/start.rs` checks that, and that nobody starts beside one).
- **A spider floats on it.** What falls in dips under a little and comes up again. Nothing slows it along the surface, so a fast one skims across.
- **Legs find no hold**, so there's no crawling and no jumping in there. The ways out are a web, speed, or the shore, where legs reach 0.15 m below the surface. Without that, a slope would be a trap.
- **It gets hotter**, and after 0.4 seconds in lava it's out. Out of the lava it takes 2 seconds to get cold again, so a second touch right after the first is more dangerous. Nobody burns after the round is decided, and two who burn out in the same frame are a draw.
- **Webs and blades pass through.** A web sticks to the rock below, and pulls its spider right in.
- Pools never move, so there's nothing to save about them. How hot everybody is gets saved, hashed and rolled back, but only on a map with lava. That's why old replays still match.

**Why 0.4 seconds:** bots that see lava coming, but need 0.25 to 0.65 seconds to do something about it, get away from about two touches in three. With 0.6 seconds nearly nobody ever burned, and with 0.3 about every twelfth knockout was the lava's.

**Where it is.** Bots played six layouts for each map, 800 rounds with two players and 400 each with three and four, with all three swords. Both picks have the most lava. Fights and fairness stayed the same, and so did chases, as far as bots can tell: the Bridge had between 3.0 and 3.4 a minute in three runs with this layout.

| Bots, average over 2, 3 and 4 players | Bridge before | Bridge with lava | Switchback before | Switchback with lava |
|---|---|---|---|---|
| Chases a minute | 3.4 | 3.0 | 4.3 | 4.5 |
| Close fights a minute | 9.0 | 9.0 | 7.3 | 7.5 |
| Touches of lava, per spider and minute | | 5.5 | | 3.2 |
| Touches that somebody gets away from | | 70% | | 69% |
| Knockouts by lava, of all knockouts | | 3% | | 4% |
| Wins from each place to start, with 2 and 4 players | 41 to 54%, 20 to 31% | 45 to 55%, 22 to 28% | 43 to 59%, 20 to 30% | 44 to 58%, 18 to 31% |

- **The Broken Bridge** has two lakes on the floor, below its two gaps, with the hill between them as a dry place. Two flat puddles lie in the dips of the bridge itself, so whoever holds the middle has lava on both sides. The two places to start on the bridge moved out to its ends.
- **Switchback** has a pit in each deck, for whoever is in a hurry on the road, and a lake on the floor at the left. The corner where the lower tunnel ends has none, because lava there would make it a trap.
- More than a third of all touches on the Bridge, and a third on Switchback, come within a second after a clash. So knocking somebody in is a real move.

Bots, in tests and behind the menu, see lava coming and web away from it (`harness/src/bots.rs`). They never web to a rock that's under it.

### Three swords

Asked for on 29 December: one a quarter shorter and three times as fast in blue, the regular one in green, and one a quarter longer in red. They are in `data/feel.toml` under `[sword.short]` and `[sword.long]`, as changes to `[blade]`, so all feel values stay in one file. A spider file says which one it holds (`sword = "long"`), and `spiders/short.toml` and `spiders/long.toml` are the basic spider with those. The sim only sees the values. `Sim::swords` names each player's sword for the drawing.

- **Who gets which:** everybody picks one where they join (section 10). The first time, seats begin with regular, long, short, long, so two players get the pair that bots find fair. `client --swords short,regular` picks for the players on that computer, and online everybody changes theirs in the lobby. `{"do":"start","swords":["short","long"]}` does it for a script; there, seats without a name get the regular one.
- **The long one costs weight, not speed.** Bots tested it on the big map (`spiders/notes/swords` in the project files). At full speed it wins 67% against the regular one, and slower turning alone hardly helps: a third of the speed still wins 55%. A thinner blade, a weaker leap, a slower charge or softer hits each leave it at 62 to 67%. Three times as heavy and with `strength` 60 instead of 105, it wins 48 to 52%: the weight makes a half turn take 0.58 s, it pulls its spider around, and it gives way in a clash. Bots mostly point a sword and close in, so reach counts for more than speed.
- **The short one is fast on purpose.** At three times the speed it wins 63% for bots, because their thumbs keep up with it. People's don't, so it starts there. Turning that fast takes `strength` 647, which also bats other blades away.
- **Colors:** the blade, its light and the ends of the legs are the sword's color, and the body is the player's.
- **Every sword works on every map**, so there's no rule about it to learn. The long sword reaches 7.6 m, so places to start are at least 9.5 m apart. `sim/tests/start.rs` checks every mix on every map. The long one isn't stronger in a small room: against the regular one, the game's own bots won 45% with it in one that was half as wide, and 47% on the bridge (about 380 rounds each).
- **Old replays** still play: their files have no swords, and every spider in them holds the regular one.

### Where the camera's numbers come from

On 29 December 2026 I measured SpiderHeck's camera, too: 5.5 seconds of a duel, picture by picture, and a few moments of a match between four. Its picture is as high as the two fighters are apart, plus about 18 bw above and below, and it's never more than a tenth of a second behind that. That's why it seems to breathe with the fight.

| | SpiderHeck | Ours |
|---|---|---|
| Width of the picture in a duel | 61 to 97 bw | 46 to 136 bw, and 65 to 117 most of the time |
| Width with four | 110 to 190 bw | 45 to 136 bw, and 74 to 131 most of the time |
| Fastest zoom in, in a duel | 94% per second | 103% |
| Fastest zoom out, in a duel | 103% per second | 131% |
| Somebody partly outside of the picture | seen once | never |

Ours are from fights between bots on the big map: `cargo test --release -p client camera_numbers -- --ignored --nocapture`.

Where ours is different, that's on purpose. Theirs let somebody hang half over the edge once, and ours never may, so it has to be quicker on its way out. To make up for that it looks ahead, moves only the edge where something happens, and is calmer on its way in. It also comes closer than theirs when two fight close together. It never shows less than 24 m, or nobody would see what there is to web to.

## 6. Extensions we design for now

None of these were built in the first six milestones, and most still aren't. The last column is what milestone 2 does so that they fit later.

| Later | How it fits | What we do now |
|---|---|---|
| More than 4 players | Player count is a value in the match setup. GGRS takes any number. Traffic grows with every pair of players, so I expect 8 to work and 16 to struggle. | No fixed-size arrays and no "4" in the code. CI runs matches with 1, 2, 4 and 8 spiders. |
| Modifiers with new behaviour, like a shield that takes one hit | The file also switches on a named rule in `sim`. Ones that only change numbers are built, see below. | Every feel value has a name that a file can point to. |
| More levels | One file per map. Moving parts follow a path driven by the frame counter. | The map loader knows nothing about any specific map. |
| Saved players | A profile file holds a name, a spider and colors. The parts that affect play go into the match setup, which everyone receives. | `MatchConfig` holds one `PlayerSetup` per slot from the start. It has a `Look` in it, with names for the color and the head, which the sim only hands on. |
| Characters with trade-offs | A spider file changes feel values: heavier body, shorter web, stronger blade. | Each spider has **its own copy of the feel values** in the state. No rule reads the shared file directly. |
| More weapons and guns | Each weapon type is one variant of `Weapon` in `sim/src/weapons` plus a data file. Weapons are things of their own since 31 December 2026: they lie around, get grabbed, thrown, called back and worn out (section 4). | Guns plug into the same `Item`. |
| Things that move, like hanging platforms | A web that sticks to one remembers the object and the spot on it, and lets go when the object breaks. | A web remembers a point on the map. |
| Freezes and slow motion in a match | Online, time has to slow down for everyone in the same frame, so the rules get a clock of their own that can run slower. | Slow motion is only for tuning, on one machine. |
| Modes for 1 to 4 players, like waves of enemies | Each mode is one file in `sim/src/modes` that decides when a round ends and, later, what appears in it. Enemies are sim objects with their own logic. | The mode is part of the match setup. The state separates "spider" from "player", so an enemy can use the same body. |
| Consoles | A new client and new file and network layers around the same `sim`. | `sim` has no operating system calls at all. |

For one player's values, the order is: feel file, then spider type, then the player's own setup, then match modifiers. The result is worked out at the start of a round and is part of the hashed state, so a mismatch shows up at once.

### Match modifiers

Built on 30 December 2026: things to switch on before a match that make it a different one, for everybody. **Everything is off until somebody turns it on**, and a match without any plays and hashes exactly as before.

| File in `data/modifiers` | Name | What it changes: normal, strong |
|---|---|---|
| `dust.toml` | Light as Dust | gravity times 0.5, 0.25 |
| `overgrown.toml` | Overgrown | swords 1.35, 1.6 times as long and 1.8, 2.8 times as wide, with the strength to turn them |
| `shockwave.toml` | Shockwave | a clash throws both 3, 5.5 times as fast |
| `grasshopper.toml` | Grasshopper | a leap charges in 0.6, 0.35 of the time and goes 1.5, 2.1 times as fast |
| `live_wire.toml` | Live Wire | webs pull 1.6, 2.4 times as hard, and the top speeds are higher |

- **A new one is a new file.** Copy `dust.toml`, which explains the format. `[times]` multiplies a value from the feel file, `[set]` replaces it, and both have a number for normal and one for strong. It shows up in the menu by itself. Only values that every spider has a copy of can change (`[body]` to `[blade]`), not the rounds, the lava or the camera.
- **They come last**, after the sword and whatever else a spider has of its own, so all three swords get longer together. Several can be on at once and count one after the other, in the order of their file names. The code is `sim/src/modifiers.rs`, and it doesn't know any single one of them.
- **Mistakes show up early.** Every file is tried with every sword on both levels when it's read. Two that work alone could still be too much together, so `cargo test -p sim --test modifiers` tries every mix.
- **They're part of the match setup**, so everybody online has the same ones. Whoever opened the match picks them in the lobby, and the others see them. A replay has them too, since format 2. Replays in format 1 are from before, and still play.
- **Nobody has to guess.** Their names stand under the number of the round for the first two seconds of a match, one of those while people already fight, and for the second before every other round. The pause and the lobby say them as well. They stay on for a rematch, but the game doesn't remember them after it's closed.
- **For scripts:** `{"do":"start","modifiers":{"dust":"strong"}}`, and `client --modifiers dust,overgrown=strong`.

Bots tried them: 36 matches on both maps with 2, 3 and 4 spiders and all three swords, for each line (`cargo run -p harness --release --example modifiers -- matches=12`).

| | Rounds | A round, in the middle | The longest | Clashes, knockouts by a blade, a minute | Out in the first second |
|---|---|---|---|---|---|
| Nothing on | 702 | 13.1 s | 282 s | 13.1, 5.7 | 12% |
| Light as Dust, strong | 704 | 11.8 s | 139 s | 18.1, 7.5 | 13% |
| Overgrown, strong | 690 | 11.7 s | 187 s | 27.1, 6.2 | 15% |
| Shockwave, strong | 718 | 18.1 s | 360 s | 12.6, 4.5 | 9% |
| Grasshopper, strong | 698 | 11.5 s | 197 s | 12.2, 6.7 | 13% |
| Live Wire, strong | 710 | 11.4 s | 140 s | 14.4, 7.6 | 20% |
| All five, strong | 684 | 15.1 s | 157 s | 27.3, 6.5 | 20% |

Every match ended. No blade came apart from its spider, and for 100 knockouts, a fast blade went through somebody without a hit less than once, giant ones too. Whether they're fun is up to people.

## 7. Netplay

Every machine runs the full game. Each sends only its own inputs to the others. When a remote input is late, the game guesses that the player kept doing the same thing. If the guess was wrong, it goes back, applies the real input and plays up to 7 frames again.

Nobody is the host during play, so nobody has a better connection than the rest.

The crate `net` does all of this, and the client uses it (section 10). Three copies of the game on one computer have played whole matches with the same hashes, and so have bots in four pretend homes with routers between them. **Nobody has played between two real homes yet.**

### Starting a match

One player opens the match, the others type only the code or the address that it has. Several players on one machine count as one, so a couch and friends online go together. The opener hands out the seats, the seed, the mode, the maps, how many rounds win, the weapons, the modifiers, the spiders and everyone's address. From then on every machine talks to every other one, and nobody passes anything on. The guests learn each other's address in the lobby already, and look for the way while everybody is still choosing a sword.

Until the start, everybody can still pick another sword, color or head, and the opener another map or all of them, other weapons, other modifiers and another number of rounds. A guest says five times a second what they have, and at once when it changes, and the opener sends everyone the whole picture just as often. Both are numbered, because packets overtake each other and an old pick must not come back. The start signal holds what the opener knew at that moment. Whatever arrives later changes nothing, on no machine.

Before the first frame, everyone sends everyone these five things: build version, data hash, match setup, the result of a short trial match, and who they've heard so far. That finds:

- **A difference.** The match doesn't start, and the message says what differs and between whom. The trial match is there because two builds can have the same version number and still differ in the rules.
- **A missing connection.** Two guests may both reach the opener but not each other. After 8 seconds everyone sees the names of those two.

### Settings

They're in `net/src/settings.rs`.

| Setting | Start value | Why |
|---|---|---|
| Input delay | 2 frames (33 ms) | Hides most small delays. Everyone can change their own during a match. |
| Prediction window | 8 frames (133 ms) | GGRS's default, and what netspike used. |
| Hash comparison | Every 10 frames | Cheap, and finds a desync within a sixth of a second. |
| Disconnect after | 2 seconds of silence | GGRS's default. |

A machine that's more than a frame ahead plays up to 10% slower until the others have caught up. When it has to wait, that time is gone. It never skips ahead, because skipping is visible.

### What we leave to GGRS

GGRS decides when to guess, how far to go back and which inputs to play again. It can also send the inputs itself, but we do that, and GGRS only sees messages that `net/src/rollback.rs` writes from checked numbers. I tried these things with version 0.13.0:

| GGRS on its own | What we do |
|---|---|
| The code that unpacks its input packets crashes on a broken one, even on a single wrong byte. | Our packets are read by one careful function, and every number in them is checked. |
| When someone drops out and the others got a different number of their last inputs, it crashes. | The others agree on the frame first, see below. |
| From about 270 ms of ping on it throws away packets it could use: 92% speed at 290 ms, 88% at 320 ms. | 100% in the same test. |
| It looks at the real clock. | The caller says how much time has passed, so a test plays 20 seconds in less than two. |

Every packet repeats all inputs that haven't been confirmed, so a lost one doesn't matter. One goes to every other machine in every frame.

### Measured

28 December 2026, four machines on the pretend network, 20 seconds each, with inputs that change in every frame. All machines had the same hash in every final frame.

| Ping, lost packets | Speed | Longest rollback | Each one sends |
|---|---|---|---|
| 100 ms, 3% | 100% | 5 frames | 23 KB per second |
| 175 ms, 8% | 100% | 7 frames | 32 KB per second |
| 270 ms, 10% | 89% | 7 frames | 34 KB per second |
| 270 ms, 10%, input delay 4 instead of 2 | 99% | 7 frames | 38 KB per second |

Two, three and eight machines and a couch with two friends online stay in sync as well. `cargo test -p net --test connections -- --nocapture` prints the numbers again.

### When things go wrong

- **Someone drops:** their last packets may have reached some of us and not others. So everyone stops listening to them, says how many frames of their inputs they have, and passes on what someone else lacks. Once all agree, that player's input is the "has left" bit from the same frame on for everyone. Their spider goes limp and the others keep playing. The frame is always the latest one that anybody has, so nothing that was final ever changes.
- **Two machines lose each other** while the rest still reaches both: the rest agrees on one of them to go, and that one is told. In a match with four or more it can hit both.
- **A desync is found:** the match stops with a clear message that names the frames, and `net` hands over a report as bytes: build, setup, both hashes, the state at the last good and the first bad frame, and all inputs in between. That's enough to play the piece again. The client writes it into the folder `reports`, next to `data`, with the replay of the whole match beside it, and says so.
- **Bad connection:** the client shows the ping under a name in yellow when it's above 180 ms, and the name gets a red box when nothing has come for 0.35 seconds. Whoever is gone keeps their name there, with "dropped out", "next round" or "left" under it.
- **Only one player is left:** the round ends and counts for nobody, and the match stands still. It waits up to 2 minutes (`wait_limit`) for somebody to come back. If everybody else has left for good, it ends at once. Somebody who only closes the window hasn't.

### Coming back

Whoever dropped out is in the same match again when the next round begins, with their seat, their look and their wins. That works after a lost connection and after the game was closed, for several at once and as often as it takes. Joining in the middle of a round isn't something GGRS does.

**Almost nothing has to be handed over.** A round begins with an untouched map, new spiders and new weapons, so `Standing` (section 4) is all there is, in one packet. It also says which map is next, so somebody can come back in the same moment in which the map changes. All tests for coming back play on three maps that take turns. Nobody sends a snapshot.

**A match has legs.** GGRS can't let anybody in, so a new session begins whenever somebody is back. It starts in the frame before the round, and the others play the few frames since then again, like after any wrong guess. Our own logs of inputs go on with the same frame numbers. Players who are missing keep pressing "has left" in the new session. Every packet says which leg it's from, so late news about somebody who was gone doesn't throw them out again.

**Nobody decides who's back.** If one machine did, it could drop out after telling only one of the others. So each machine that hears the returning one well, and is heard by it, says so in its own inputs, in four bits that the game ignores. Everybody has the same inputs for every final frame, whoever drops out and whenever. So everybody counts the same votes from the last half second before the round: somebody is back if every machine that's still there wants them.

How it goes, in `net/src/returning.rs`, `door.rs` and `session/comeback.rs`:

1. The returning one **knocks** ten times a second at every address it knows, with its build, the hash of its data files and, once it knows the setup, the result of the trial match. Any difference is refused with a sentence that names it.
2. Everybody in the match **answers** with the setup and with who's there. Whoever hears somebody at the door tells the others the address, so that all of them can open the way through their routers.
3. At the next round they're **let in**. Everybody who stayed sends the same message with the standing. The returning one begins once it has that from all of them, because one alone may have dropped out in that moment with something that the others don't know.

**To find the way back**, a game needs a ticket: the secret number of the match, its seat, and the addresses. It's one line of text. The client writes it into `online.txt` when a match begins and once a minute after that, so a crash or a power cut can't take it away, and deletes it when the match is over or somebody leaves for good. For half an hour the menu then begins with "Back to the match". It stays there when nobody answers, because the network may only be down on this side.

Whoever opened the match comes back on the same port if it's free, since the others and the router know that one. When the match has ended meanwhile, a game that wants back in joins the same lobby as everybody else. How it looks on the screen is in section 10.

**Two ways to stay locked out** turned up in `net/tests/chaos.rs` and are closed. Somebody who was let in but never heard of it, because too many packets got lost, still knocks with the same number, and that one counts again once the others have given up on them. And when everybody else has moved to other addresses meanwhile, "We lost you" says who sends it, so whoever was away learns where they are now.

**When everybody has closed their game**, nobody has the match anymore. All of them knock, and are told that it's over.

**Two groups that lose each other** both play on. When they meet again, the one with more players keeps the match. Between two equal ones it's the one with the first machine, so usually the opener's. The others come back into it one by one, and what they played alone is gone.

**Replays:** whoever stayed has the whole match, and it verifies. Whoever was away has it up to where they dropped out, because nobody can write down what they've missed, and nothing after that.

| 6 times each, 2 to 4 machines | The picture stands still for at most | Frames lost in the 2 seconds after it |
|---|---|---|
| 100 ms, 3% | 0.08 seconds | 5 |
| 175 ms, 8% | 0.22 seconds | 9 |
| 270 ms, 10% | 0.35 seconds | 25 |

That's in the second before the fight, when nobody can move yet. `net/tests/chaos.rs` plays whole matches in which everything goes wrong at random, with every weapon, modifier and map, and can play hundreds of them (`CHAOS=0..500`). `net/tests/comeback.rs` lets machines drop out at the worst moments: two at once, right before, while and after somebody else comes back, and the returning one itself in the moment when it's let in.

### Connecting

The transport is a small interface: send, receive, and how packets get to somebody at the moment. There are three:

1. **A pretend network** with delay, jitter, loss, repeated and overtaking packets, for tests. Its clock only moves when a test says so.
2. **Plain UDP** to typed addresses, also tested between separate programs.
3. **The way into other homes**, for codes, through the library iroh (`net/src/iroh.rs`).

Whoever opens a match listens on the second and the third at once (`Ways`), and everybody who joins uses one of them. Everybody has to reach everybody, so in one match they should all take the same one.

**Why it takes a library.** A router throws away every packet that nobody behind it has asked for. So two homes have to knock at the same moment, and somebody has to tell both of them when and where. iroh does that with two kinds of computers on the internet, which its makers run for everybody and for free: a list where keys are looked up, and relays. The first words go through a relay, and after a fraction of a second nearly everybody talks directly. Some routers allow no direct way at all, and then the relay carries the whole match. iroh says that's about 1 in 10. It's encrypted from one end to the other, so nobody in between can read along. iroh asks the router to open a port as well, where that's allowed, and it runs in a thread of its own, so the game never waits for it.

**The code is the key.** iroh finds a computer by its public key, and that's 64 letters long. Nobody types that with a gamepad. So whoever opens a match works out the secret key from a code of 6 letters, like `K7M-2QX`, and everybody who has the code works out the same and knows whom to look for. No list of codes exists anywhere, so there's nothing for us to run. It means that whoever has the code can join, and could open a match under it, which is fine between friends. There are a billion codes, and each takes a few hundredths of a second to try, on purpose. Letters that look like another one (I, L, O and U) never appear in a code, and count as the other one when somebody types them. Guests have a new random key each time.

**Where the library's own way doesn't fit a game**, `iroh.rs` changes it:

- **Lost packets don't slow it down.** The library sends less when packets get lost, to be fair to other downloads. That made packets wait for up to 0.08 seconds on a bad line. A match is as small as a phone call, and a packet that waits is worse than one that's lost.
- **When the direct way dies**, for example because a router has started again, the library notices after 4 seconds and not after 15. Then the relay takes over, and the direct way is tried again once a minute.
- **Our packets have at most 1,150 bytes.** The library adds something to each, and 1,162 is the most that fits through everywhere.

**Coming back** works the same as with addresses. The opener's key belongs to the code, so it's the same again after a crash, in another network too. A guest has a new one, and the others learn it when that guest knocks.

**The public relays** are meant for trying things out and for small projects like this one. Nobody promises that they always work, and the limit for one connection isn't published: above it, packets wait. If they ever go away or turn out too slow, `Helpers` in `iroh.rs` leads to others, and iroh's own programs for both are free.

I built a small internet on one Linux computer to measure it, with a router for each home and with delay and lost packets in between. 1 January 2027, two homes, speed of the match:

| Ping, lost packets | Typed address | Code, direct | Code, all through the relay |
|---|---|---|---|
| 100 ms, 3% | 100% | 100% | 99% |
| 175 ms, 8% | 100% | 100% | 75% |
| 270 ms, 10% | 96% | 96% | 39 to 51% |

So the direct way costs nothing. The relay goes over a kind of connection that repeats everything that got lost, and everybody waits for that. Only bad lines show it.

- **Finding each other** takes about 0.2 seconds, and the direct way 0.1 to 0.3 more.
- **All kinds of routers at once:** four homes, one normal, two with the strict kind that gives each connection another port, and one that blocks games altogether. Everybody reached everybody, and all had the same hash.
- **A line that's dead for 1, 5 and 6 seconds**, and a router that suddenly blocks the direct way in the middle of a match: it goes on or they come back, with the same hash.
- **How much it sends:** 14 KB per second for two and 37 for four, from each. Through the relay it's 25 and 65, because every packet gets a wrapping.

`net/tests/codes.rs` has a relay and a list of its own, so that every system checks this on every push without the internet.

### What only real homes can show

- **Real routers.** The pretend ones follow the rules of Linux, and most real ones do, too.
- **The public relays.** Nothing here has talked to them yet. What a match needs is above, and only trying shows whether they let that through.
- **Real Wi-Fi**, which drops several packets in a row and pauses for a moment. The pretend network loses each packet by itself.
- **Different computers and systems in one live match.** CI shows that each system gets the same numbers, but only one at a time.

Bots can try a connection without graphics. Both sides have to print the same last line:

```
cargo run -p net --release --bin bot_match -- open code machines=2
cargo run -p net --release --bin bot_match -- join K7M-2QX
```

The first one prints the code. An address works as well, like `open 0.0.0.0:7777` and `join 192.168.1.20:7777`. They also say when they're online, and whether they reach each other directly.

### Sounds and sparks during rollback

The client may see a hit that turns out not to have happened. A sound is reported once, even if its frame is played again and it moves by a frame or two. Knockouts, round results and match results are only reported when their frame is final, so they're never wrong. That's why a knockout that turns out not to have happened leaves no paint on the platforms either.

## 8. Replays

The setup, the data files and everyone's inputs decide a match, so a replay holds exactly that, and hashes to check it. The format, writing, reading and playing are in `sim/src/replay`, bytes only. The client and the harness read and write the files.

```
mark       "SPREPLAY" and the number of the format
start      build, compiler, target, date, names, match setup, a copy of every data file
play       up to 60 frames of inputs, and the hash after the last one      again and again
reload     new data files, used from this frame on
end        number of frames, and who won
```

- **It grows part by part.** A part is complete after every second, before a live reload and at the end. Each one has its length and two hashes in front. If the game crashes, the end is missing, and everything before it still plays.
- **A changed byte is caught**, wherever it is, because the hashes of its part don't fit anymore. An input that was changed together with these hashes is caught when it's played, by the hash of the state.
- **Files get sent around**, so a broken one, or one that was made to do harm, has to give a sentence and never a crash. At most 64 MB, 4 hours and 256 players get read, and nothing is reserved because a file claims to be big. Tests change every byte, cut off the file everywhere, and put nonsense into parts with the right hashes.
- **Inputs are small.** For each frame there's one byte per player that says which of their eight input bytes are new, and then those. Frames in which nobody changes anything are only counted. Five minutes with four bots take about 200 KB. If all four turn both sticks in every frame, it's 480 KB.
- **Older formats** still open, as long as their rules still work. Format 5 is today's, format 4 is from before maps took turns and anybody could pick the weapons, format 3 from before anybody could pick how many rounds win, format 2 from before there were colors and heads to pick, and format 1 from before there were modifiers. `parts.rs` knows how their match setup looked.
- **What isn't in it:** network addresses. What is: the players' names and the data files. The menu says so where people pick the files.

### Playing it

- **Two copies of the match run.** One is what you see. The other one runs ahead once, leaves a snapshot every 5 seconds, compares the hashes and notes the knockouts. The client gives it 4 ms per picture, so it needs a second or two for a whole match.
- **A jump** loads the nearest snapshot and plays the rest. In a match of five minutes with four players that takes 3 ms on average and 8 ms at most on the test machine. Jumping to the end before the second copy has got there takes a third of a second.
- **Verify** plays all of it and names the last frame that was the same and the first one that wasn't. There's a hash every 60 frames, so the mistake is in between.
- **Other builds:** a replay is only exact with the rules that made it. A short trial match, the same as before an online match, shows whether they're different now. Then it says so first, and shows from where on it's another match.

### Recording

- **Every match is recorded**, on one computer and online, from every computer. Not the fight behind the menu, and nothing that's over within 3 seconds.
- **Online, only final frames count.** Guesses never get in. The recording ends one second after somebody has won, because every computer has that much for sure. So all replays of a match hold the same inputs and hashes, and end in the same frame.
- **Files** are in the folder `replays`, next to `data`, and the last 30 stay. The name is date and time in UTC, because Rust can't tell the time zone. The menu says "5 minutes ago" instead. A renamed file is never deleted.
- **A thread does the writing**, every 3 seconds. When the disk is full or can't be written, there's a message and the match goes on.

## 9. Harness

The harness is how agents and CI play the game without a screen. Three commands, each in its own file:

```
cargo run -p harness --release -- control                takes commands from a script, see below
cargo run -p harness --release -- verify FILE...         plays replays again, fails if one goes differently
cargo run -p harness --release -- record FILE seed=7 players=4 seconds=60        lets bots play and writes a replay
```

`verify` also takes a folder. CI records a match on Linux and verifies it on every other system.

- **Bots** press buttons from a seeded generator and go for the nearest other spider. From a few meters away they charge the blade, wait until it points at the other one, and leap. They're input sources, so the sim can't tell them from people. The same bots play the fight behind the menu and everything with `--demo`.
- **Bad-network tests** and the **hashes that CI compares** came before the harness, so they're in `net/tests` and `sim/tests/same_result.rs`.

### Debug control

One command in JSON per line goes in, and one line with the answer comes out. The real game understands the same commands when it's started with `--control`, so a script for one also runs with the other, and gets the same hashes.

| Command | Does |
|---|---|
| `{"do":"start","players":4,"seed":7,"bots":[0,1],"map":"switchback","swords":["short","long"],"colors":["violet","mint"],"heads":["skull"],"modifiers":{"dust":"strong"},"weapons":{"often":"few","off":["pistol"]},"wins_needed":3,"feel":{"web":{"pull":60}}}` | Begins a match. Everything but `do` can be left out: 2 players, seed 1, no bots, the bridge, the regular sword, the colors and heads of the seats, no modifiers, and the rounds to win, the weapons and all other values from the files. `"map":["bridge","switchback"]` changes the map each round, and `often` is never, few, normal or many |
| `{"do":"step","frames":10}` | Plays exactly that many frames, 1 if it doesn't say |
| `{"do":"step","until":"knocked_out","frames":3600}` | Plays until something happens, but not longer than this. With `"player":2` it has to happen to that player. `event` in the answer says what it was, or `null` |
| `{"do":"input","player":0,"input":{"move":[1,0],"aim":[0,1],"web":[1,1],"hold":["jump","web","use"]}}` | Holds this until the next one. What's left out is at rest |
| `{"do":"bot","player":0}` | Lets a bot play this seat, until the next `input` |
| `{"do":"pause"}`, `{"do":"resume"}` | Stops time, or lets it run like in a real match |
| `{"do":"state"}` | Everyone's color, head, place, speed, web, blade and wins, and what the match is doing |
| `{"do":"events"}` | What happened since the last time this was asked |
| `{"do":"screenshot","path":"a.png"}` | Saves a picture. The file is complete when the answer comes |
| `{"do":"save","slot":"a"}`, `{"do":"load","slot":"a"}` | Goes back to a moment of this match, bots and held inputs included |
| `{"do":"replay","path":"x.replay","frame":900}` | Opens a replay at a frame. `step` goes on from there |
| `{"do":"save_replay","path":"x.replay"}` | Writes down the match so far |
| `{"do":"pad","pad":0,"hold":["a","rt"],"left":[1,0],"right":[0,1]}` | Only the real game: holds a pretend gamepad like this until the next one, and plugs it in if it isn't. What's left out is at rest |
| `{"do":"pad","pad":0,"plugged_in":false}` | Pulls it out. With `true` it comes back, as the same one |
| `{"do":"quit"}` | Ends the program |

`until` knows `round_started`, `jumped`, `leapt`, `landed`, `web_stuck`, `web_missed`, `web_released`, `touched_lava`, `clash`, `hit`, `knocked_out`, `round_over` and `match_over`.

A pretend gamepad has the buttons `a`, `b`, `x`, `y`, `lb`, `rb`, `lt`, `rt`, `start`, `select`, `up`, `down`, `left` and `right`. It sends the same raw messages as the driver of a real one, so all of the menu, joining, pausing and playing is the real code. After each of these commands the game gets one picture to do something about it. In a match that a script began with `start` it plays nothing, because there `input` does.

- **Every answer** says if it worked, in which frame the match is and the hash of its state: `{"ok":true,"frame":312,"hash":"9a01..."}`. A mistake is an answer too: `{"ok":false,"error":"..."}`. It never ends the program.
- **Time stands still** after `start`, `replay` and every `step`, so a script never has to hurry.
- **Directions** are `[x, y]`, up is positive. Only the direction of `aim` and `web` counts, not the length. Players count from 0.
- **A script's match belongs to the script.** Its bots are the same as in `record`, so the same seed gives the same match in both. Changed feel values are only for that match, and its replay has them too.
- **Pictures:** the harness draws a plain one with circles and lines (`harness/src/picture.rs`). The lines in the background are 5 meters apart, to compare it with the numbers in `state`. The game saves what's on the screen.
- **Bad input:** a line may have 64 KB. Broken JSON, fields that don't exist and numbers that make no sense are refused with a sentence.
- **Names never show up in an answer.** They come from other people, through a replay or the network, and an agent might take them for instructions.

A script that shows all of it: `harness/examples/knockout.py` finds the first knockout of a match, goes back, takes a picture right before and right after it, and saves the replay.

```
python3 harness/examples/knockout.py
python3 harness/examples/knockout.py target/release/spiders --control
```

### Who may give commands

**Only the person who started the program**, because it only reads standard input and writes standard output. There's no socket and no port, also not for the same computer. These rules don't have exceptions:

- **In the game it's off**, unless it was started with `--control`. Nothing in the menu, a file, a replay or the network can turn it on.
- **During an online match a script can only look**: `state`, `events` and `screenshot`. Everything else is refused, from the lobby on, because others play in it too. That's a list of what's allowed, so a new command is refused until somebody decides otherwise. Pretend gamepads are pulled out at that moment, so none can go on playing there.
- **Paths are used as they are given**, since whoever starts the program could write these files anyway. Nothing from a replay or the network is ever used as a path.

The tests for that are in `harness/tests/control.rs`, `harness/tests/source_rules.rs` and `client/src/script.rs`.

The code is in `harness/src/control`, and both programs share it. What's different between them is behind one trait, `Table`: `harness/src/headless.rs` for the harness, `client/src/script.rs` for the game.

## 10. Client

Bevy, 2D, and only a viewer. It reads gamepads, passes inputs on, asks for the view and draws it, blended between the last two frames so that 90 Hz and 144 Hz screens look smooth. Legs, web wobble, sparks and screen shake are its own invention and never flow back.

### Around one screen

Before a match, everyone who plays presses A, or Space on the keyboard, and gets a seat and a color, which they can change. Alone, there's a bot to fight, or up to three, and beside friends there are only the bots that somebody adds ("Bots to fight" below). Without bots there's a second spider that stands still, to practice on, and whoever comes next can take it at any time. The rules for everything that can happen during a match are in `couch.rs`, and who sits where is in `controls.rs`:

- **A pause** comes with Start, Esc or P, and also when another window comes to the front. Go on, start over, or back to the menu.
- **A lost gamepad** pauses the match, and the screen says whose it is. The seat stays taken: when the gamepad is back, it's the same player. Any device without a seat can take over with A or Space. Some systems think that a gamepad is a new one when it comes back through another cable, so one of the same make that has just been plugged in gets the seat too. If nobody comes, the match can go on and that spider stands still.
- **Someone who comes late** can't grow a running match, because its players are part of the setup. Start offers a new match with one more. A stray press on a gamepad that lies around only shows a hint and never ends anything. After the end of a match, joining is enough.
- **One press counts once.** A button that's still down when a match begins, or when a pause ends, counts after it was let go. Except if the match knew about it before the pause: a charged leap stays charged. Right after somebody joined, and when a screen came up by itself, presses that say "go on" don't count for a moment, because people press twice, or still play.
- **Who is who:** when a round starts, everyone's gamepad or name stands under their spider for a moment. It's under it because there's the floor, and nothing to hide.
- **What to press** is at the bottom of every screen, for whatever was used last, as drawn buttons that look like the ones on that gamepad or keyboard (`hints.rs` picks them, `look.rs` draws them). All controls of a fight, with A or Space for the jump among the first, stand where people join and during a pause. If all of them have the same kind, small words below each one say more: that the right stick aims every weapon, or that holding Fire gives a leap. In a match they stand in a strip at the bottom, until everyone has had a round to learn them. The camera leaves room for the strip, so nothing of the fight is ever behind it (`strip.rs`).
- **All sizes** are made for a window of 1280 to 720 and grow with it, because on a television people sit far away.
- **Few words, and big ones.** What you have to read has capitals 20 steps high (30 dots on a television with 1080 lines), and nothing is lower than 14 (20 dots there, and 15 on a Steam Deck). When something doesn't fit, a word goes, not the size. A test lays out every screen with four players, the longest and widest names and every kind of gamepad, for four shapes of windows, and looks whether anything sticks out, covers something else or is too small (`fits.rs`).

### Bots to fight

On one screen, bots can have any seat that no person has, up to four spiders in all. But they never take one beside other people by themselves: the owner wants three friends to be three spiders, unless somebody adds a fourth.

- **They sit down where people do.** On the screen that asks who plays, X says how many and Y how good they are, for everybody, and the two buttons in the middle do the same for a mouse. So everybody's own stick stays for their own picks. Whoever is alone finds one bot there already, and two or more people find none. A number that somebody picked stays for the next matches, but only until one more person sits down: it was for fewer people, so the seats that are left are empty until somebody adds a bot from then on (`BotPicks::sit_down`). How good they are is remembered for the next evening.
- **Nobody takes them for a person.** They have a head that nobody can pick (`BOT_HEAD`), a box with an antenna, in the color that whoever sits down there would have. Their sword is another one in every match.
- **A late friend takes a bot's seat** with Start or Enter, in the middle of the fight, and gets their own head in the same color. The other bots fight on until that match is over, and the next one is without bots, unless somebody adds one. The same goes for somebody who begins a new match with one player more. A or Space only shows a hint, because a stray press mustn't end a bot's fight.
- **To the sim they're people.** A bot gives the same eight bytes of input in every frame, so the match, its hash and its replay don't know the difference. `Game::one_frame` asks them, once for every frame of the match and not for every picture, so a match goes the same way on every screen.
- **They don't cheat.** They press the same buttons with the same limits, see the others as they were a moment ago, and aim with a thumb that's a bit off. How much of that is in `data/bots.toml`, and saving the file changes the bots in the running match. The code is in `harness/src/rivals`.
- **Every map is new to them** when a round begins on another one, so they look at it again (`Ground::is_of`).
- **How they move** comes from clips of SpiderHeck: a web is held for about half a second, then they run or fly on for a moment and look for the next one. `legs.rs` goes around to where the other sword isn't, above, or away for a moment, and finds the way through walls and tunnels (`ground.rs`).
- **How they fight** is about where the swords point, because whoever flies into a blade is out, also when it stands still. Somebody who points at a bot is guarded: it stays out of reach and bats the sword aside. Once that points elsewhere it's an opening, and the bot goes straight in (`sword.rs`). A careful one also reckons half a second ahead what each web, jump and step would lead to, and who would hit whom first (`ahead.rs`).
- **Reaction, aim and hesitating** decide how strong one is. The other numbers in the file are more about its style, and changing them moved the result by less than 3 rounds in 100.
- **No round drags on.** After its patience is gone, a bot dares more and more, comes closer with a gun too and gets out of the way less. Once it has won, it only hops around and keeps out of the lava. Out of 800 rounds between two of the same strength the longest took 39 seconds, and a hard one got to somebody who only stands there with the sword up within 42.
- **How good they are** is measured with `--example rivals`, 500 rounds a pair on The Broken Bridge, with the three swords taking turns. A match goes to 7 rounds, so 62 out of 100 rounds are about 8 out of 10 matches. The beginner is a stand-in and no person: it sees everything 0.4 seconds late, aims 30 degrees off, walks a lot and runs right at the other one.

  | rounds won | against Easy | against Normal | against Hard |
  |---|---|---|---|
  | Beginner | 59% | 42% | 27% |
  | Easy | | 38% | 23% |
  | Normal | 61% | | 35% |
  | Hard | 76% | 62% | |

- **To watch them**, `--example rivals -- only=Beginner,Hard seed=7 replay=fight.replay` writes down one match and says who knocked out whom when. The game shows it with `--replay fight.replay`, and `--film` makes pictures and sound of it.
- **Not online.** The bots of `--demo`, of scripts and of the fight behind the menu are the older ones in `harness/src/bots.rs`.

### Menu and online play

The menu has seven entries: play here, open, join, watch a replay, the volume, shake and flashes, quit. Above them is the way back into an online match that may still be running. Two spiders fight behind it on their own. The files, all in `client/src`:

- `menu.rs` knows the screens and how a press leads from one to the next. It has no graphics, so tests can walk through it.
- `hands.rs` turns keys, gamepads and the mouse into such presses. Holding an arrow or the stick goes on after a moment. `menu_screen.rs` draws the result.
- `flow.rs` does what someone picked, and follows what happens online.
- `couch.rs` has the rules around one screen, from above. `tags.rs` writes the names under the spiders.
- `hints.rs` says what to press.
- `look.rs` has what all screens share: their colors, the sizes of letters and the drawn buttons. What's chosen is a slab as pale as moonlight, because every strong color belongs to a player.
- `lettering.rs` writes with the same alphabet as the big words in a fight (`sign.rs`). A title gets the rim, the two colors and the glow of those. Everything smaller is plain, because effects make small letters hard to read. Slabs lean like the letters and have their cut corners. Every word, slab and head gets painted into a picture once, with exactly as many dots as it has on the screen, so it's sharp in every size, and as long as nothing changes it costs nothing. Small letters are always a multiple of 5 dots high: their flat strokes are a fifth of that, so they fill whole dots. Bevy's own typeface is only left for sentences about something that went wrong, for the folder of the replays, for addresses while somebody types them (small letters matter there, and nobody may take a 0 for an O), for the frame number under a replay and for the details behind F1. It also steps in for any word with a sign that our alphabet doesn't have.
- `online.rs` holds the online match: it opens or joins, and turns every way it can end into a sentence.
- `shown.rs` is what the drawing code asks for the match on the screen. It doesn't know whether that one is local, online or a replay.
- `again.rs` has the last knockout in slow motion, from the moment somebody wins until the end screen counts.
- `recording.rs` writes replays, and `replays.rs` reads them for the list.
- `watch.rs` plays a replay: speed, pause, single frames and jumps, without graphics. `watch_screen.rs` has the buttons and the time bar under it.
- `script.rs` lets a script play, after `--control` (section 9). `pretend.rs` has its gamepads.
- `evening.rs` is a test: pretend gamepads go through whole evenings without a window, on one screen and between two computers.
- `monkey.rs` is a test, too: somebody presses anything at random for a whole evening, while gamepads come and go, the window loses the focus, and data files break, disappear and come back. It looks for crashes, for screens that nobody gets out of, and for matches with more people than spiders (`MONKEY=0..200` for more of them). A sword or a map that's gone since somebody picked it gives way to one that exists, and if a match can't begin, the menu stays open and says why.
- `banner.rs` says which modifiers are on when a round begins, under the big words. Once the fight is on, it goes as soon as a sword could reach it.
- `score.rs` puts names under the score, online and in a replay, and what's wrong with a connection. The names leave while people fight, because spiders like to hang right there, and only those with something under their name stay: a bad connection, or that they dropped out, are in the next round, or are back. That has an edge in the player's color for 5 seconds. A good ping is no news, so it's only in the details (F1). `address.rs` reads what someone typed and finds this computer's own addresses. `remembered.rs` keeps the last name, the last address, the volume, how much the screen shakes and flashes, the map, how many rounds win, the weapons, the swords and what everybody looked like in `online.txt`, next to `data`. `way_back.rs` has the line in there that leads back into a match.
- `picks.rs` knows what there is to pick from. It asks the data files, so a new sword or map shows up in the menu by itself.

How it behaves, and why:

- **Whoever joins gets a place with a big head** in their color, and all four places stand side by side. A free one says what to press. In the lobby it's the same picture with everyone's name.
- **Everybody picks at the same time**, each with their own stick or arrows, on their own place: a head, a color or a sword with left and right, and up and down go from one to the next. The light begins on the sword, because that one changes the fight. It's drawn in its color and as long as it is next to the others. So on this screen no stick moves the light, and A always means "go on".
- **It's the same before an online match**, so nobody has to do all of it in the lobby.
- **The map is a screen of its own** after that, because it's for all of them, and anybody may pick it. The drawings all have the same scale, so a small map looks small. The last one is "All maps", and with that every round is on another one. It's remembered as `all`, so a map that's added later takes part by itself. `client --map all` picks it too. For 0.4 seconds nothing there begins a match, because two people often say "go on" at once.
- **How long a match takes** is right below the maps: 1 to 10 won rounds, 7 if nobody says anything else. Left and right change it, for everybody, and whoever opened an online match does it in the same place. The game remembers it for the next evening, like the map. Ten is the most because the marks that count wins still fit next to each other then, for four players on any screen.
- **Weapons have a screen of their own** too, below the maps and in the lobby of whoever opened the match: how many appear, which is none, few, normal or many, and each kind off or on. **Everything is on and normal until somebody changes it**, so nobody has to go there to play. The button says how it is, like "Weapons: many, 3 of 5". With "none" the kinds turn pale, because they don't count then, and they're still there when somebody wants weapons again. The game remembers it, and a pause and the guests in the lobby say it in words as soon as it isn't the usual (`weapons_in_words` in `picks.rs`). `client --weapons many,-pistol` picks it as well.
- **Modifiers have a screen of their own**, one button below the maps and one in the lobby of whoever opened the match. Each has its name, what it does, and off, on and strong next to each other, which left and right change. Whoever plays here may turn them, and that counts at once.
- **Shake and flashes** are one button below the volume, in the menu, in a pause and while an online match goes on. Each can be full, less or off, and that's only for this screen (see "Less shaking, less flashes" below). The game remembers it.
- **A rematch keeps everything.** Other swords or another map are one step away, from the pause and after a match, and nobody has to join again.
- **Typing an address:** numbers or a name, with an optional port. The usual one is 7777. Names like the ones Tailscale gives out are looked up on the side, because that can take seconds. IPv6 isn't supported.
- **Without a keyboard**, a gamepad gets keys on the screen, digits for the address and letters for the name.
- **Own addresses:** Rust can't list network cards. Instead the system is asked which address it would use to reach the internet, and which one to reach Tailscale. Nothing is sent for that.
- **After a match** the result stays for 8 seconds, and at least 2.5 more after the last knockout in slow motion. Then the opener opens again and the others join again, all on their own, so they meet in the same lobby. Nobody can skip the first 1.5 seconds, because the others may still need our last inputs to see the same result.
- **Files that change on disk** don't count until the match is over, or the computers would drift apart.
- **No pause, slow motion or single frames online.** Start or Esc asks before it leaves, and the match goes on meanwhile. A spider whose gamepad is gone stands still, and a note says so.
- **In the lobby everybody sees every sword, color and head, and the map.** Left and right change your own, for each player at each computer. Up and down are for the buttons there, so X, on a gamepad and on the keyboard, says whether it's the head, the color or the sword. Whoever opened the match has the map among the buttons. Your own screen shows your pick at once, without waiting for an answer. When the match starts, what the opener's computer knew at that moment counts for everyone, so somebody who changes their mind in the very last tenth of a second may get the sword or the color from before. But never do two computers begin with different ones (section 7).
- **When somebody drops out**, the fight goes on, and it only says so at their name. If there's nobody left to fight, the big words are "Nobody wins", with the reason below. Then "Waiting" fills the screen, with who's missing, the two minutes running down and one button, "End the match". Whoever wants back in sees "Getting back in" instead: that nobody answers yet and how long the game still tries, or that they play again next round. On both, nothing is lit at first, because people were just in the middle of a fight, and a jump mustn't end a match. B or Esc only lights the button.
- **Whoever played on a couch with others** and has closed the game gets the first place with the press that picks "Back to the match". The other places are like those of a gamepad that's gone: the next press on another device takes one.
- **Guests in the lobby only wait** apart from that, and people press buttons while they do. So nothing is lit there, and A doesn't leave by accident. B does.
- **A winner is named only once that's certain.** The spiders on the screen may be a guess for a few frames, a result never is.

### Who looks like what

Everybody picks a color and a head. All of them are open from the start. There are nine colors, Orange, Cyan, Pink, Lime, Blue, Red, Violet, Gold and Mint, and three heads, Alien, Angry and Skull. It's only for show: a match with picked colors has the same hash as one without.

- **No two players can be mistaken for each other.** Two colors that are too close can't be in the same match: red with orange or pink, gold with orange or lime, mint with lime or cyan, and blue with violet. Being the same is only the worst case of that. The limit is a distance of 0.19 in the OKLab color space, where the closest two of the four seat colors, orange and pink, are 0.23 apart (`CLEAR` in `harness/src/looks.rs`). Whatever three people pick, there's always at least one color left for the fourth.
- **You see what's taken.** All nine stand in a row on everybody's place. Yours is bigger, with a white edge, and the ones you can't have right now are only an outline. Left and right jump over those.
- **Two can have the same head**, because the color says who somebody is.
- **Everybody has a wish, and one function decides** (`looks::colors`). Whoever sits further in front goes first, and somebody whose wish is taken gets the color of their seat, or the first one that's free. As soon as their wish is free again, it's theirs. That only matters online, where two can come with the same favorite. On one couch, nobody can pick what's taken.
- **Whoever never picked has no wish**: orange, cyan, pink and lime by seat, and Alien, Angry, Skull, Alien. They make room for people with one.
- **The wishes are names in the match setup** (`Look` in `sim`), not colors. So every computer online and every replay works out the same, and a color can still change its shade. Replays from before have no wishes, so everybody in them looks as they always did.
- **It's remembered** for the next evening, seat by seat like the swords. `client --colors violet,mint --heads skull` picks for the players on that computer, for a script it's `"colors"` and `"heads"` in `start`.
- **A new color** is a line in `harness/src/looks.rs`, and one each in `PLAYERS` and `BLADES` in `client/src/draw.rs`. Tests check that it goes with enough others, and that nobody looks like somebody else in any light. **A new head** is a shape in `heads.rs` and a name in `looks.rs`.

### The last knockout, once more

Three seconds after somebody has won the match, the knockout that decided it comes once more, in slow motion and from close by. Only the last one of a match, never the ones that decide a round.

- **The win comes first**, exactly as before. The slow motion lies over it for about four seconds. After that everything goes on from where it was: the words still stand there, and the rest of the fireworks goes off.
- **Any button skips it.** One that was down already doesn't, and the ones that people fight with (jump, web, leap, arrows) don't in the first 0.4 seconds, because a winner is often still jumping around. The press does nothing else, and for 0.3 seconds neither does the next one, so that nobody begins a match by accident. Before it comes, Start begins the next match right away, as always.
- **The paint comes again, too.** When the slow motion begins, the last knockout's splashes are gone from the platforms, and after the blow they land in exactly the same places.
- **It's really played again**, not filmed. `game.rs` keeps a copy of the match for every second and the inputs since then (`Tail`), and `net` has the same for final frames anyway. When somebody has won, a second match starts from such a copy and plays the last 0.8 seconds before the blow and 0.4 after it. That gives every frame with everything that happened in it, exactly as it was. The real match never notices, so nothing changes in its hash, its recording or what others see.
- **Online it's only made of final frames**, and everybody has it for themselves. Nothing is sent. Whoever skips it and goes ahead to the lobby cuts nobody else off.
- **Time is slowest at the blow**, at an eighth of the normal speed, and gets there and back softly. Between two frames, blades turn instead of going straight on, or a fast one would look like a fan with corners.
- **You can tell that it isn't the match going on.** The colors split for a fifth of a second when it begins and when it ends, and the strip at the bottom says "last knockout" and what skips it.
- **The camera knows what's coming.** It begins where the fight would have shown it and moves in on whoever went down, whoever did that, and the blade it was. Everybody else may leave the picture, because nobody has to fight in it.
- **The sound is seven half steps lower** and 8 dB softer, like a tape that runs slowly, so the boom doesn't come a second time with full force.
- **When there's little to see:** a knockout right at the start begins with the round, because before that everybody was somewhere else. Whoever falls out of a map gets the camera alone. When the match ends because somebody leaves, there's nothing to show, and nothing comes. A match can't end in a draw. And it's never longer than 8 seconds, whatever the feel file says.

**After a jump in a replay**, the drawing forgets everything that was flying around, and only shows who's down, and the paint of every knockout until then. Sparks and sounds come from frames that get played, never from ones that are skipped.

For tests there are options, described at `Options` in `main.rs`. `--open` or `--join` with `--demo` play whole matches without anybody at the keyboard. After every 600 frames each copy prints a number, and all copies have to print the same ones.

### Controls

| | Gamepad | Keyboard and mouse |
|---|---|---|
| Move | Left stick | W A S D |
| Aim every weapon: it points, shoots and gets thrown there | Right stick | Mouse |
| Jump | Left bumper or A | Space |
| Web | Right bumper, goes where the left stick points | Left button goes where the keys point, right button goes to the mouse |
| Fire. Sword or spear: hold to charge, let go to leap. Pistol or shotgun: shoot. Grenade: arm it | Right trigger | E or the middle mouse button |
| Throw what it holds | Left trigger | Q |
| Grab, or call the last one back | X | F |
| Pause, or leave an online match | Start, or Back (Select) | Esc, or P here |

The left mouse button keeps the weapon on the mouse, so you can fight one way and swing the other. The keys only have eight directions, and that's what the right button is for: a precise shot, at the price of pointing the weapon there too. Pressing one while the other is still down gives a new web as well. When the stick or the keys point nowhere, the web goes straight up. A small ring shows where the next one would stick. **Fire** is one button for everything that a weapon does, and the screens, the README and this page call it that. The leap is what a sword does with it.

### The look

Dark, sharp and neon. One rule stands above all others: **you can always see who you're fighting.** An effect that hides a living spider or its blade gets cut back, however good it looks. The other rules follow from it:

- **Fighters lie on top.** Everything that's only for show is painted behind them: sparks, blasts, smoke, paint, flying legs, even the big words. A soft shade behind each spider and blade keeps them easy to see in front of an explosion.
- **The background stays back.** A few huge flat shapes, darker than anything that fights, and no small detail where spiders are. The sky goes from deep blue over violet and magenta down to embers, and everything that stands in front of it is cool and dark. A black background would be harder on the eyes, because every flash would jump from nothing to full brightness.
- **Black belongs to the ground.** Platforms are solid black with a thin, rough, pale edge that takes on the color of the light near it, so you see at a glance where you can stand. The edge is drawn exactly where the platform ends in the sim.
- **Spiders are lit from inside** (`glow.rs`). It's a small round skull, just as big as the circle that can be hit, with two big dark eyes cut out of it, in one strong color without outlines. The middle of the head is the hottest place: there the color goes over into its neighbor, so orange gets to amber and green to yellow, but never so far that somebody looks like another player. Red stays a bit cooler for that reason, or its middle would be gold. The rim has the pure color. From there it gets deeper and darker down the legs, to a bit more than half at the ankles. It should look dangerous and a bit eerie, never cute.
- **Light from outside does nothing to a spider**, with one exception: whoever sees a flash gets up to 40% paler for a moment, body and blade. Softly coloring the legs in the light of swords, explosions and lava was built and taken out again, because the owner saw no difference. That light belongs on the background and on the platforms.
- **The background glows from everything that shines**: spiders, webs along their whole length, swords, sparks, clashes, explosions and lava, each in its own color. The owner asked for that. A web glows softly along its whole length, and the owner likes that one just as it is. The loud moments are loud: **a fresh clash floods the air with gold, and an explosion with the color of whoever blew up**, up to the next wall and gone in a quarter to four tenths of a second. A blade always colors the air next to it, and more than twice as much in a full swing. Locked blades clash seven times a second, and that floods nothing, or it would flicker. Whether an effect is strong enough is for somebody to say who doesn't know what changed: two pictures at the size of a normal fight, no labels, and the question what's different. Numbers alone were wrong twice. And it may never hide anybody: a spider lights the air in a deeper color than its own, the shade behind it takes most of that away again right around it and grows while the air near it is flooded, and strong light gets tamed in the air, or a clash would stand in white fog.
- **The legs carry the pose.** A thigh flows out of the body and gets thin, thigh and shin swell to a knee that's a sharp corner on its outer side, and the last piece is a needle. A needle burns: nearly white at the ankle, in the color of the blade at its point, with a soft light around it that reaches 40 cm. No two legs have the same lengths, one is folded under the body, and every player's spider stands a little differently. One of the eight is the arm: long, with a high elbow, and it holds the weapon away from the body. Every piece of a leg is flat: the color only changes along it, never across.
- **The blade is the biggest thing on a spider, and it lights the room**: long, thin and white-hot. Its color fills the air for about half its own length to each side, and it lands on every platform nearby. A fast swing makes it almost twice as bright. Only a fast swing leaves a trail, one solid fan of light behind all spiders that's gone in a twentieth of a second.
- **White is rare.** Only the core of a blade, the middle of a blast and the first bit of a needle are white or close to it.
- **The body says who it is, and the blade says which sword it is.** The body has the color that its player picked. The blade, its swing and the needles at the ends of the legs have the color of the sword. For the big words and the fireworks, every player's color has a second one that's far from it: orange has blue, cyan yellow, pink mint and lime red.
- **What you need to know is where you look anyway** (`ready.rs`), not in a corner of the screen. A thin line shows where the next web goes, with a ring where it would stick. While a leap charges, the blade gets shorter, fatter and hotter, and arrowheads show up where it was: they point where the leap goes, and flash once when it's full. Everybody sees them, so you also know when somebody else is about to leap.
- **A weapon shows where it points**, a gun and a grenade with a straight line that fades away, a blade with a white dot. "Where a weapon points" below says how.
- **A hit is a light and a shower of sparks, never a ring.** For a quarter of a second, two blades that meet light up the spiders, the edges of the platforms and the air around them, with real shadows. 60 to 86 sparks fly off, more for a harder blow: short dashes, 4 to 7 cm wide and at most half a meter long, in one hot gold for everybody: it stands out from the violet air, and one color stays readable where four would be confetti. They fly around both fighters and not at them, fall, bounce off the platforms and go out within a second or so by getting shorter and dimmer. Most of them leave in three jets, because an even spray grows into a ring. Blades that stay locked clash 7 times a second, so each of those throws only about 30 sparks and half the light, or the picture would flicker.
- **Rings mean something.** One shows where everybody starts a round, and one where a web sticks. Nothing that a blade does draws one.
- **A knockout is the one loud moment**: rays in the color of whoever goes down, and the brightest lamp in the room for a blink. It clears in less than half a second. What stays behind, like paint, is dimmer than anything that can hurt you.
- **Paint shows where it happened** (`splatter.rs`). Whoever is knocked out sprays their color onto the platforms around them, and it stays there until the match is over. SpiderHeck does that, and the owner asked for it. There it's one flat, strong color that swallows the pale edge of the platform, two to five bodies long and about one and a half deep, torn and full of holes on the inside, and newer paint lies on top of older paint. Ours is the same: seven big splashes and seven small ones for each knockout, and the biggest one right where somebody went down. Half of the big ones are thrown at the closest platforms all around, up to 12 meters away. Left to gravity alone, a knockout in the middle of the air only painted some floor far below, seconds after everybody had looked away.
  - **It's only on platforms**, never in the air, on a spider or on a blade. A drop that falls into lava burns up. Whoever goes down over the middle of a lake can leave nothing at all.
  - **The edge stays an edge.** The outside of a painted platform is exactly where it was, in a stronger color than before, and it still shines a little in the light of a blade next to it.
  - **Every map keeps its own.** When each round is on another map, a new one begins clean, and one that comes back still has its paint.
  - **It always looks the same.** Where a splash lands only depends on the frame, the place and the player of the knockout. So the match, the slow motion, a replay and a jump to any place in it show the same splashes, without anybody saving them. The sim knows nothing of it. Whoever drops out online and comes back sees only what gets painted from then on.
  - **It's darker than the spider.** A spider on its own color is the hard case, and worst with colors that are bright by themselves: on lime paint, a lime spider was nearly gone. So the brighter a color is, the more its paint gets dimmed (`color` in `splatter.rs`). Measured in a fight on the bridge with every platform painted from end to end in one color, which no match gets close to: 93% of all bodies are easy to see and none gets lost, just as many as without any paint. Against the paint right beside it, 71 to 97% of a body stands out clearly, depending on the color, and still about a quarter in the very worst picture. Somebody who didn't know what had changed saw the paint at once and found every spider. The closest call was orange paint right beside lava, but lava is brighter, and it glows and moves.
  - **How much:** after the longest matches between four bots, with 10 round wins and up to 103 knockouts, 32 to 53 percent of the edges are painted. In 867 knockouts, not one left fewer than three big splashes.
- **It's only for show.** Effects read the view and the events, and never flow back into the sim. Nobody's game may depend on what a spark does.
- **The drawing is ours.** The style is the one we like in SpiderHeck, but no shape, map or effect is copied from it.

**Where a weapon points** (`aim.rs`, numbers under `[aim]` in the feel file). Everybody sees everybody's line, in the color of the weapon. The dots are only for the players on that screen:

| | What it has | How far |
|---|---|---|
| Pistol | One thin orange line that fades evenly, and a spot of light where it meets a wall | 12.6 m |
| Shotgun | Two blue lines side by side, one for each side of the barrel. They stay bright for longer | 12 m |
| Grenade | Two thinner pink lines beside the ball. Once it's armed, they blink with the fuse | 7.2 m |
| Sword, spear | A white dot | 2.7 m past the tip, or where the mouse is |

- **All lines are straight**, also for a throw that falls and a blast that spreads. The owner wants it that way: the player has to figure out the trajectory.
- **A shot goes where the barrel points, and a throw goes where the stick points.** So a gun's line follows the gun. A grenade's line points where the stick does and comes up once the grenade is there too.
- **The dot** is where the stick points, so the blade chases it. It stands past the tip of the whole blade: a longer sword has it further out, a worn one closer, and it stays there while a leap charges. So it also says how far the weapon reaches. Where it would leave the picture, it waits at the edge.
- **It's white for everybody, also with four on one screen.** A dot is easy to tell from the others by the blade that points at it: in 95% of 2,600 dots from fights between four bots, no other blade came as close to pointing at it as its own, and only 1% had another dot within a meter. In one still picture, that is. Your own one also goes where you push the stick.
- **With the mouse the dot is the mouse.** It takes the place of the arrow for as long as the fight goes on, with any weapon, and lies on top of everything. In a menu it's an arrow again.
- **A line ends at the first wall.** Lines and dots lie behind all spiders and blades. A line never gets thinner than 0.12% of the screen's width, and a dot never smaller than 0.5%, or nobody would see them when the camera is far away.
- **Measured in SpiderHeck** on 1 January 2027, in body widths: a crossbow's line goes 21 and fades evenly, two barrels have two lines 0.75 apart that are still three quarters as bright halfway, a shotgun's goes 15, and a held grenade has two thin straight ones, 0.87 apart and 12 long. All are a tenth of a body width thick.
- **The dot is SpiderHeck's with a gamepad**, as the owner remembers it: white, and about three times as far past the tip as the 0.9 m it had here first. That's by eye, because no footage surely showed a gamepad's dot. In the clips from PCs the white dot goes wherever the mouse is, 2 to 21 body widths away from the spider, and it's a plain disc about an eighth of a body width across.

How far light should reach comes from pictures of the game we like, measured in lengths of a blade: a twelfth of a length away from a blade the air is a bit less than half as bright as white, at a quarter it's a soft tint, and after a half it's dark again.

The light in a spider was measured in the same pictures. There the middle of a body is `#ffa465` where its rim is `#f7774a`, or `#f1fd18` where the rim is `#acfa1b`, and a shin ends at 0.56 to 0.88 of that brightness. Needles begin nearly white, and their light reaches one and a half to two radii of a body. A knee is about twice as wide as the thinnest place of its shin.

What to aim for, in brightness from 0 to 255: half of the picture under 60, platforms under 8, their edges 130 to 200, bodies far above the air, and less than half a percent of the picture pure white in a quiet moment.

**Checking it.** `clarity.rs` measures the first rule. Film the same fight twice, once without the spiders, and compare the two:

```
mkdir with without
cargo run -p client --release -- --demo --players 4 --seed 7 --film with 0 8
cargo run -p client --release -- --demo --players 4 --seed 7 --film without 0 8 --hide-spiders
cargo run -p client --release -- --judge with without
```

Where both films look the same, something covers a spider or it has the color of what's behind it. The answer lists every picture where that happens to more than half of a body or blade. A new effect shouldn't make that list longer.

The fight takes place in a valley full of dead machines at dusk: a giant radio dish that still leans over to listen, a mast that has snapped, smaller dishes on the hills, and one that lies half buried in the ground. All of it grows with the room. The islands hang on old girders (`girders.rs`). They're only a picture: nobody can stand on them, no web sticks to them, and they stay darker than any edge that counts.

Switchback has a mountain pass at night behind it instead: northern lights over the peaks, a cable car, a fir forest, and an old road that goes back and forth up the mountain with tiny lamps along it. Its platforms hang on ropes, not on girders. Teal and lamplight there, dusk and machines on the bridge, so nobody mixes them up. `scenery.rs` says which map gets which.

How a picture comes together, all in `client/src`:

1. `draw.rs` holds everything that's only there to look at, and decides what each event sets off. `screen.rs` hands the result to Bevy.
2. **Light.** Every blade, body, web, clash, explosion and the small lamps under the platforms paint the area they can see into a small picture of their own (`light.rs`, `shaders/light.wgsl`). Walls stop light, so they throw real shadows, and large lights have soft ones. A blade is five small lights in a row. A web has one every 1.6 meters. Sparks shine too, but less than two meters far and without shadows, which keeps them cheap. How bright a body and a web shine is at the top of `draw.rs`, and for sparks it's in `sparks.rs`.
3. **Things that need light.** The edges of the walls look up in that picture how bright it is in front of them, and which way they face (`shaders/neon.wgsl`). The more light falls on an edge, the more it hides the pale shine that the edge has by itself, and the strongest color wins. So a green blade puts a green edge on the shelf behind it, without anyone telling the shelf.
4. **Things that shine** are painted in colors brighter than white. Bevy's bloom turns the extra brightness into glow.
5. **Air.** `haze.rs` is a small simulation of smoke. Blades and bodies drag it along, explosions push it away, and it glows in the light that falls on it. That's how light gets onto the background. The air shows a weak light well and a strong one hardly more (`shaders/haze.wgsl`), and `strength` in `screen.rs` turns all of it up and down. What has to be noticed at once doesn't go that way, because all lights mix in the light picture and turn white: clashes, explosions and blades fill the air right on the screen, each in its own color and with the same shadows (`Light::fill`). How much is `CLASH_FILLS` and `BLADE_FILLS` in `draw.rs` and `BLAST_FILLS` in `effects.rs`. The flash setting turns the first and the last of them down with everything else that flashes.
6. **The whole picture** gets colors that split for a moment on a hard hit, darker corners, and a grain of half a step of brightness, without which soft light in the dark shows stripes (`shaders/finish.wgsl`). The same pass also tames bright light so that it fits on a screen. That turns strong colors pale, so `Ink::pure` in `paint.rs` gives the light that ends up as exactly the color you ask for. Use it for anything that has to look like neon.

The other files:

- `paint.rs` turns circles, lines and bands into lists of colored triangles. There are no picture files at all.
- `heads.rs` has the heads to pick from, for the fight and for the menus: Alien, Angry and Skull. The shape of a head and its eyes are short lists of corners, which get rounded, so a new head only needs new corners. `looks.rs` knows who has which one. On the menus they're lit like in a fight.
- `glow.rs` says which color a spider has where, from the middle of its head to the points of its needles.
- `spider.rs` has the legs that step, brace and trail behind in the air, and the arm. At its top are the lengths of the legs, where they stand and how thick they are. Every foot walks along the surface from right below the body (`foothold` in `walls.rs`): up the wall in a corner, and around the end of a shelf. Where a wall is close, the legs on that side turn away in depth and look shorter, so they don't tangle.
- `blade.rs` has the blade: a white-hot bar, its glow, its grip, and the fan behind a fast swing. The edge is the outline of a heap of flakes that stream towards the tip: big ones with sharp notches between them, small teeth on top, and both sides different. Each flake gets torn anew 9 to 15 times a second at a moment of its own, so the edge crackles and never jumps as a whole. There's no line around the white: it goes straight into its color, which is strongest right there and gone after a quarter of a meter. That color lies on top of other blades, so two of them close together never become one. **The white is wider than what hits**: 0.29 m against 0.13 m (`[blade] width` in `feel.toml`), so 8 cm more on each side (`WIDER`), for a giant sword too. The fan starts to show at 5 radians per second, and its old end fades away and frays a little.
- `sparks.rs` has the sparks: how they fly, bounce, cool down and shine. There are never more than 480 at once, and the oldest ones go first.
- `effects.rs` has flashes, explosions, legs that fly off, and fireworks for whoever wins the match.
- `splatter.rs` has the paint. Each splash is a flat piece of the boxes that it's on, and its torn edge gets worked out for every dot of the screen (`shaders/neon.wgsl`), so it's sharp from near and from far. After a second and a half it's dry. Then it goes into a mesh of its own, which only changes with the next knockout, so a hundred knockouts cost no more per picture than none.
- `walls.rs`, `lamps.rs`, `valley.rs` and `pass.rs` are the map, the lamps under its platforms and what's behind it. All of it is painted once, not for every picture.
- `tunnel.rs` is what a tunnel looks like from the inside, and where its lamps hang.
- `lava.rs` is the lava: a white-hot line where the danger is, darker below it, plates that float along, bubbles, and a little light in the air above. It lights up the rock around it, and nothing else in a map is as bright, so it can't be mistaken for the red sky behind the bridge. All of it is behind the spiders. Whoever touches it throws sparks and glows until they're cold again, so you can see that somebody is one touch from being out.
- `lens.rs` is the camera. It breathes with the fight: about 15 meters wide when two spiders fight close together near a wall, and the whole room when they fly apart. **Everybody who stands is in the picture with their whole blade, always**, with 1 to 4 players and on any screen. Only the walls of the room may cut one off. Each edge of the picture follows the fight for itself, so when one spider flies off, the other sides stay calm. It looks half a second ahead of fast spiders, but not through walls, so that it opens before they get there. It keeps most of a blade's reach free on every side, because a picture that follows every swing would never rest. Every edge follows in two steps, so it starts and ends softly and never shoots past. After a knockout it stands still for half a second and then moves in on whoever is left. A round begins with a look at the whole room. Hard hits shake it, but never so far that a blade leaves the picture. All its numbers are under `[camera]` in the feel file.
- `sign.rs` is the lettering, with every letter drawn as a shape in code, and the marks that count wins. Those marks fade while a spider hangs right behind them. The words are wide capitals like on an old screen, a bit out of register, with a soft light around them. Every upright stroke is 4 steps of the grid wide, every flat one 4 high, and slanted ones come as close to that as the grid allows. The letters lean, but the line is level like the platforms. The words come and go in a quarter of a second of static. When somebody wins, the letters slam in one after the other instead, give way a little, and a gleam runs along the line. The words before a round come where nobody's sword reaches, whichever way it points, as close to their usual place a bit below the middle as they can. `draw.rs` works that out before the first letter shows up, for all the time they stand and with the camera moving in, and the note about the modifiers under them counts too. In 180 starts between bots, a spider or a blade was in front of them in 97 when they always stood in one place, and now it's in 3, just when they leave. With all five modifiers at once it went from 154 to 15: giant swords and four players don't always leave a free place. All letters of a win are down two thirds of a second after the first one shows up, and then they stand still, because they have to be easy to read. They have the two colors of whoever they're about. The big words stand behind the spiders, so they never hide one. And a spider shouldn't hide them either: right before the first letter falls, `draw.rs` looks where the winner and the blade will be during the next two seconds, once the camera has moved in and whoever was falling has landed. The words stand near the top, or in the lower part if that's where the winner is, and they stay there. Only after a match, when a winner can jump around for a long time, they may glide over once more, softly and not before two seconds of rest. Between bots, that brought the pictures where a winner stands in the words from 17 percent down to 3.

Painting one picture takes about 1 ms on average in a small room, 2 on the bridge and 3 on Switchback, with four spiders fighting on a small test machine, and one in a hundred takes up to 3.5 ms. In the busiest moments, with hundreds of sparks, it's a list of about 17,000 corners. Handing it to Bevy adds 0.3 ms or a bit more. That's before the graphics card does its part, which I could only run in software so far, so the Steam Deck still has to prove that it keeps up.

Two rules keep it honest online. A knocked-out spider first only goes limp, and it bursts when the knockout is final, because until then it can still turn out not to have happened. And nothing in this list may be read by the sim.

Single frames, slow motion and live feel values are there from the first version, because tuning the feel is the point of it. Their keys only work together with F1: R and T are right next to E, and a leap that goes wrong shouldn't end the match.

### Less shaking, less flashes

Some people don't like a picture that shakes and flashes, and some get a headache from it. So everybody can turn both down for their own screen (`comfort.rs`), to less, which is 40%, or off. Full is how the game is meant to look, and the default. A match never knows about it: it isn't in the setup, not in a replay, and online nobody else notices.

- **Shake** is how far a hit pushes and turns the camera, and how far the colors slide apart then, also when the last knockout comes in slow motion. The camera still follows the fight.
- **Flashes** are the lights that go on for a blink and light up the room: clashes, hits, leaps, knockouts, lava, the start of a round and fireworks. With them go the bright glows in the middle of a blow and an explosion.
- **Off still shows what happened.** Sparks, a small dim star where two blades met, the rays, flying legs and paint of a knockout, and the splash in lava all stay. A new effect that lights up the room has to go through `Effects::flash`, so that this counts for it as well.
- **It's no promise for people with epilepsy.** Nobody has checked the game for that, blades and sparks stay bright, and they move fast.

### The sound

The swords are made of real recordings, and everything else in code, from tones, noise and filters. The recordings are in `sound/recordings`, all of them given to the public domain (CC0) by whoever made them, and `SOURCES.md` there says where each one is from. No sound comes from another game or a film. The rule of the drawing holds here too: **clear first.** A sound that covers a more important one gets cut back.

- **A knockout is the loudest thing**, and for a third of a second everything else steps back for it. What happens all the time, like landing, is quiet, and **webs make no sound at all**.
- **Every blade hums** for as long as it's out, low and quietly: a refrigerator and a microwave oven, with the buzz of a room's electricity over them. The faster the tip goes around, the louder the hum, and the higher and brighter by a little. When a swing begins or turns back, and then again and again for as long as it goes on, a woosh goes by, which is a kitchen thing or a cable that somebody swung around, slowed down to about half. So a swing goes *woom*, and there and back goes *woom woom*. The owner asked for that. It all stays below about 1500 Hz in the fastest swing, too: a hiss that rose with every swing sounded high and fake to them. A leap that charges winds the hum up, and when its owner is knocked out it sinks and goes silent.
- **The same clip never comes twice.** The owner wanted recordings, but not that. A hum isn't a loop: every one to four seconds it wanders to another place in its recording, and each blade has its own mixture. A woosh is drawn from 24, none of the last eight again, up to 2.5 half steps higher or lower, and the blade's real speed changes its loudness, tone and pitch while it plays. A blow is put together from two to four recordings, in seven mixtures for each strength, and never the same one twice in a row.
- **Four hums don't make a drone.** Still blades share one loudness, so four of them are about as loud as one. They get softer when the camera is far away, and they step aside for every clash and every hit.
- **Softer than you'd think.** `all` in the feel file turns everything down together, because the owner found the first humming version too loud.
- **Weight, not ringing.** A blow is something heavy that lands, the hum torn open and a short crackle on top, with little between about 500 and 1500 Hz, where a tin can has its voice. Tests look for that, and for what's left on a small loudspeaker that plays nothing below 180 Hz.
- **Harder is louder and brighter**: blows, landings and leaps by their speed or charge, and the air that rushes past a spider by how fast it flies.
- **You can hear who it was.** The longer a sword, the deeper it hums and rings. Things on the left come from the left, but never only from there.
- **Everything with a note is in one key**, A minor, so many sounds at once are still in tune.
- **Blades that stay locked** only grind. A full clash 7 times a second would be a wall of noise.
- **Lava** bubbles now and then, and you only hear it well when a spider is near it. A touch hisses, and a knockout in it is a breath of fire in place of the usual crack.
- **The wind** fills the quiet moments, far below everything else. There's no music.
- **The fight behind the menu** is a lot softer than a real one.
- **Weapons are recordings too**, made the same way, from parts in seven mixtures each: a shot, the shotgun's blast, the grenade's boom (the loudest thing after a knockout, which it also makes everything step back for), the fuse, which beeps once a second after the arming, three in all as in SpiderHeck, arming, throwing, grabbing, calling back, a bullet off a wall and a weapon appearing. Only a held sword or spear hums. A shot sits about 5 dB below a clash, and the small sounds 12 to 18 below. Nothing has much above 3,000 Hz, and the tests ask that every mixture still has its body on a small loudspeaker.

How it works, in `sound/src`: `bank.rs` makes the sounds, from the parts in `synth.rs` and from the recordings, which `recordings.rs` reads. They're in the program itself, so there are no files to lose. All of them are equally loud there, measured with the filter from broadcasting (`loudness.rs`), so the numbers under `[sound]` in the feel file mean what they say. `director.rs` turns events and the last view into orders like "play this" and "that blade swings so hard". `hum.rs` is what a blade sounds like all the time, and `[sound.hum]` in the feel file says how. `mixer.rs` plays all of it, and a limiter at the end keeps the sum from ever crackling. `speed.rs` fits the result to loudspeakers that don't take 48,000 numbers per second.

In the client, `speaker.rs` passes the orders to a thread of its own, which looks for the loudspeaker. Without one the game is silent and otherwise the same, and one that's plugged in later is found within a few seconds. Online, every event is reported once (section 7), and what the director hears from the view, like a leap that's full, counts once too. During a pause and after a jump in a replay, nobody swings.

**The volume** has steps from 0, which is off, to 10. It's in the menu, during a pause, and behind Start or Esc online. A film (`--film`) gets its sound as `sound.wav` next to the pictures, always at 10.

**Checking it.** `cargo run -p sound --release --bin listen` writes files to listen to, and the parts of a fight to measure. `listen -- hum` plays one blade by itself, and `listen -- replay` any replay with today's sounds, so two settings can be compared in the same fight.

The owner found the first version thin and tinny, and measuring showed why: a clash was over in 0.07 seconds and had nothing below 200 Hz, its ring was a clean tone at 1000 Hz, and a swing was only air. So the second version was held against good recordings of such sounds that anybody may use (measured only, nothing in the game comes from those). In those, a hum lies mostly below 100 Hz. A swing gets 9 to 11 dB louder within 0.05 to 0.1 seconds and takes 0.15 to 0.3 to come back, its strongest tones move to between 150 and 500 Hz, and its pitch hardly moves, by a half step or one and a half. The owner turned down the first four hums that came out of it, so good numbers aren't enough here. Then they heard the same fight with recordings and chose those. The trial's own recordings aren't in the game, because nobody can say whether they're from a film.

## 11. Milestones and their tests

| # | Delivers | Done when |
|---|---|---|
| 1 | This file and `CLAUDE.md` | Approved, 26 December 2026 |
| 2 | `sim` with crawling, swinging, one blade, one map | Tests show a spider circling a room by floor, wall and ceiling, a swing that keeps its speed, a blade knockout, and a save and load that changes nothing. Hashes match for 1, 2, 4 and 8 spiders. |
| 2b | A rough playable client: two players on one screen, a first neon look, the feel file reloading live | The owner can start it, swing, and say what feels wrong |
| 2c | The rest of the movement, after the owner's first notes on the swing: a short wait between webs, and a charged leap | Both have their numbers in the feel file and a test, and the owner likes them. They come before netplay because they change how moving feels. |
| 3 | `net` with netspike ported, CI, and a client with a menu and a lobby. **Built. What's missing is the match between two homes.** | Four machines stay in sync at 100, 175 and 270 ms ping with 3, 8 and 10% loss (section 7 has the numbers). Windows, macOS (ARM) and Linux (x86-64 and ARM) get the same hashes, or CI fails. A single wrong bit on one machine is caught, and the test fails if the comparison is switched off. Then the first match between two homes. |
| 4 | Replays. **Built.** | A recorded match verifies on all three systems. Seeking to a frame gives the same hash as playing to it. A changed byte is caught. |
| 5 | Harness. **Built**, in the game as well. | Every command in section 9 has a test, and a script plays a match, finds a knockout and takes its picture. |
| 6 | The finished first client. **Built. Real gamepads and a Steam Deck still have to show it.** | You can fight with two gamepads and tune the feel file while playing. A lost gamepad ends nothing, and tests play whole evenings with pretend ones. |
| 7 | The first full versus version (section 13) | Gets split into smaller steps when it starts, one feature at a time. |

From milestone 2 on, every change runs a "roll back every frame" test: save, step, load, step again, compare. It catches most mistakes on one machine, before any network is involved. GGRS has its own version, the sync test, and that runs too (`net/tests/sync_test.rs`).

## 12. What could still go wrong

- **Feel is the biggest risk, and tests can't judge it.** I can't tell you whether swinging is fun. That's why the rough client comes before netplay.
- **Windows, Mac and Linux agree today**, but only for what the test matches do. Anything new, like a second weapon, has to join those matches.
- **Real home connections are unproven.** All results so far come from one computer, also the ones with pretend homes. Section 7 says what's left to find out.
- **Codes need iroh's public helpers.** They're free and meant for small projects, and nobody promises that they stay. Section 7 says what to do then.
- **Rapier may hide more traps like the hinge limit.** That's why CI compares systems on every push, and why new physics features get a hash run before we build on them.
- **Playing more than 270 ms apart** slows the game down, or needs more input delay. At 270 ms it runs at 89%, or at 99% with 4 frames of delay.

## 13. What goes into the game, and when

Settled with the owner on 27 December 2026, after going through SpiderHeck feature by feature. This is a plan, not permission to start: the scope rules in `CLAUDE.md` still hold. Every creature, weapon, map and modifier gets a name and a look of its own.

### The first full versus version

- **Players:** 2 to 4, on one couch, online, or both at once. A match with one player is practice.
- **Rules:** one hit knocks you out, the last one standing wins the round, and 7 rounds win the match, or as many as people pick (section 10). Deadly walls that creep in were planned as well, but the owner isn't sold on them. Lava in some places of the maps came instead (section 5).
- **Movement:** crawling, jumping and swinging as they are, plus the charged leap. For the leap you hold attack and the blade shrinks, then let go and it snaps out and launches you.
- **Weapons:** the blade, a spear, a piercing pistol, a shotgun and a grenade. Everyone starts with a blade.
- **What all weapons do:** they appear around the map, and there's always at least one. They can be thrown and pulled back, and they wear out. Guns push you back. Blades bounce shots back. An armed grenade sticks to a blade, and blasts set off other explosives.
- **Maps:** the one we have, a pit with bounce pads, a room of loose crates, platforms hanging on chains, and one without gravity. Each round picks another one, with no repeats until all were played: that's built, as "All maps". Webs stick to things that move.
- **Colors:** you choose yours. That's in, and heads as well (section 10).

### Right after it

- **Modifiers**, each with a normal and a strong level. The first five are built (section 6). They only change numbers that are already in the feel file. A few more need a small rule, like a shield that takes one hit.
- **Versus settings and presets:** score to win, one map or all of them, which weapons and how many (all in, section 10). Presets, and only some of the maps, aren't.
- **Waves for 1 to 4 players:** three lives, three waves per map, an upgrade to pick in between. The first enemies are a flyer that charges with a blade, an armored ball that chases you, and a darting shooter. Hurting your friends can be switched off.
- **More weapons and maps:** a bigger and a double blade, a mine, a rocket launcher, bouncing saws and a laser. Platforms that move, spin and break.
- **Around the match:** a plain menu (that one is in), a practice room while you wait, a replay of the last knockout in slow motion (in, section 10), and settings for screen shake and flashes (in as well).

### Later

Themed fights and obstacle courses for 1 to 4 players, more variants of guns, a gravity grenade, homing orbs, portals, turrets and wind, more and tougher enemies, difficulty levels that are all open, hats, saved spiders with stats and trade-offs, and room codes.

### Not at all

Teams, public lobbies, chat votes, leaderboards, a map editor, playing across consoles, unlocking things, webs that stick to thin air, and beams that go through every wall.

## Sources

- Rapier determinism guide: https://rapier.rs/docs/user_guides/templates/determinism/
- Rapier 0.36.1 source: `src/dynamics/solver/joint_constraint/joint_constraint_helper.rs` line 62, and `generic_joint_constraint_builder.rs` lines 766 to 769
- GGRS 0.13.0 source, changelog and guides, as shipped in the crate
- Crate versions: https://index.crates.io
- Bevy 0.20 announcement: https://bevy.org/news/bevy-0-20/
- iroh, how it finds the way, and how often: https://docs.iroh.computer/concepts/holepunching
- iroh's public relays and their limits: https://docs.iroh.computer/iroh-services/relays/public and https://docs.iroh.computer/relays/rate-limiting
- GitHub Actions prices: https://docs.github.com/en/billing/reference/actions-runner-pricing
- netspike: the test from the planning chat, which reported the ping and loss results quoted here
