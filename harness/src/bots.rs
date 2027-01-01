//! Players that press buttons on their own. They only see what a person sees,
//! and the sim can't tell them from one. They also play the fight behind the
//! menu, so they shouldn't look too stupid.

use sim::{AIM_STEPS, Buttons, Input, ItemKind, Phase, Pool, SolidView, SpiderView, Vec2, View};

/// How far away somebody is who's worth a leap, in meters.
/// About how fast a pistol's shot flies, for aiming ahead of somebody who moves.
const SHOT_SPEED: f32 = 42.0;
/// How fast a shotgun's pellets fly, and how far.
const PELLET_SPEED: f32 = 30.0;
const PELLET_RANGE: f32 = 14.0;
/// How fast a thrown grenade flies, and how fast it falls.
const GRENADE_SPEED: f32 = 20.0;
const GRENADE_FALL: f32 = 20.0;

const LEAP_FROM: f32 = 2.5;
const LEAP_TO: f32 = 9.0;
/// Lower than this above lava, it only thinks about getting away, in meters.
const TOO_LOW: f32 = 0.8;

/// Goes for the nearest other spider, with some randomness. The same seed and
/// the same match always give the same inputs.
#[derive(Clone)]
pub struct Bot {
    random: u64,
    /// What it does until it thinks again, in this frame.
    plan: Input,
    until: u32,
    attack: Attack,
    /// It's in lava, or will be in a moment.
    flees: bool,
}

/// A leap takes three steps. All numbers are frames of the match.
#[derive(Clone, Copy)]
enum Attack {
    /// The next one isn't due before that.
    Later { from: u32 },
    /// Holds the button. It lets go once the blade is charged that far and
    /// points at the other one, or when it takes too long.
    Charging { wanted: f32, give_up: u32 },
    /// In the air, with the blade ahead.
    Leaping { until: u32 },
}

impl Bot {
    pub fn new(seed: u64) -> Self {
        let random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let (plan, attack) = (Input::default(), Attack::Later { from: 0 });
        Bot { random, plan, until: 0, attack, flees: false }
    }

    /// A random number below `end`.
    fn below(&mut self, end: u32) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 32) as u32 % end
    }

    /// `solids` is what the map is made of.
    pub fn next(&mut self, view: &View, solids: &[SolidView], player: usize) -> Input {
        let me = view.players[player].spider.map(|spider| &view.spiders[spider]);
        let other = nearest(view, player);
        let fight = me.zip(other).map_or(Vec2::X, |(me, other)| other.at - me.at);
        // Where it wants to go: away from a grenade about to blow, to a weapon worth
        // having, to a good distance for the one it holds, or at the other one.
        let wanted = me.and_then(|me| wanted_item(view, me, fight.length()));
        let way = match (me, other) {
            (Some(me), _) if let Some(away) = blast_near(view, me) => away,
            (Some(me), _) if let Some(item) = wanted => view.items[item].blade.handle - me.at,
            (Some(me), Some(_)) => keep_distance(me, fight),
            _ => fight,
        };
        let escape = me.and_then(|me| escape(me, &view.lava));
        let fled = std::mem::replace(&mut self.flees, escape.is_some());
        if self.flees && !fled {
            // Whatever it was up to can wait. It lets go of its web first, because a
            // new one needs a new press.
            self.plan.buttons &= !Buttons::WEB;
            self.until = view.frame + 1;
        } else if view.frame >= self.until {
            self.think(me, escape.unwrap_or(way), solids, view);
        }
        let mut input = self.plan;
        // Empty hands: grab what's in reach, or call the last weapon back.
        if me.is_some_and(|me| !me.blade.armed && !me.limp) && view.frame.is_multiple_of(20) {
            input.buttons |= Buttons::GRAB;
        }
        // Right next to a weapon it wants: grab it. Every other frame, so that each
        // one is a new press.
        if let (Some(me), Some(item)) = (me, wanted)
            && view.items[item].blade.handle.distance(me.at) < 1.5
            && view.frame.is_multiple_of(2)
        {
            input.buttons |= Buttons::GRAB;
        }
        let fights = view.phase == Phase::Fight;
        input.aim = match (me, other) {
            (Some(me), Some(other)) if me.blade.kind == ItemKind::Grenade => {
                let (aim, clear) = lob(me, other, solids);
                let pointing = (me.blade.tip - me.blade.handle).normalize_or_zero();
                let aimed = pointing.dot(aim.normalize_or_zero()) > 0.985;
                let far = fight.length();
                let running_out = me.blade.fuse.is_some_and(|left| left < 1.2);
                if fights && (running_out || aimed && clear && (4.0..13.0).contains(&far)) {
                    input.buttons |= Buttons::THROW;
                }
                Input::steps(aim, self.plan.aim)
            }
            (Some(me), Some(other)) if me.blade.kind.is_gun() => {
                let lead = lead(me, other);
                if fights && would_hit(me, other, lead, solids) && view.frame.is_multiple_of(2) {
                    input.buttons |= Buttons::USE;
                }
                Input::steps(lead, self.plan.aim)
            }
            (Some(me), Some(other)) => {
                let holds = fights && self.charges(me, fight, view.frame);
                input.buttons |= if holds { Buttons::USE } else { 0 };
                self.aim(me, other, view.frame)
            }
            _ => self.plan.aim,
        };
        input
    }

    fn think(&mut self, me: Option<&SpiderView>, way: Vec2, solids: &[SolidView], view: &View) {
        let now = view.frame;
        self.until = now + 8 + self.below(if self.flees { 12 } else { 40 });
        let mut buttons = if self.below(3) == 0 { Buttons::JUMP } else { 0 };
        // Far away, a web is the fastest way. But it lets go now and then, or it
        // could hang on one behind a wall for the rest of the match.
        let is_far = way.length() > 5.0 || self.flees;
        if self.flees || (is_far && self.below(5) > 0) || self.below(4) == 0 {
            buttons |= Buttons::WEB;
        }
        let found = me.filter(|_| is_far).and_then(|me| self.find_web(me, way, solids, &view.lava));
        let web = match found {
            Some((web, far)) => {
                // A long web takes a moment to pull somebody in.
                self.until = self.until.max(now + (far * 1.5) as u32);
                web
            }
            // Mostly up, and a bit towards the other one.
            None => Vec2::new(way.x.signum() * self.below(10) as f32 / 10.0, 0.8),
        };
        let walk = Vec2::new(way.x.signum(), way.y.signum() * 0.5);
        let walk = if self.below(6) == 0 && !self.flees { -walk } else { walk };
        self.plan = Input::new(walk, Input::steps(way, 0), Input::steps(web, 0), buttons);
    }

    /// Looks around for something to web to that brings it closer, and says which
    /// way and how far away it is. When a wall is in between, it looks for a place
    /// from where the other one can be seen.
    fn find_web(
        &mut self,
        me: &SpiderView,
        way: Vec2,
        solids: &[SolidView],
        lava: &[Pool],
    ) -> Option<(Vec2, f32)> {
        const LOOKS: u16 = 24;
        let towards = way / way.length().max(0.01);
        let straight = if sees(solids, me.at, me.at + way) { 1.0 } else { 0.4 };
        let first = self.below(u32::from(AIM_STEPS)) as u16;
        let mut best = (f32::MIN, None);
        for i in 0..LOOKS {
            // The sim's own sine, so that a match goes the same way everywhere.
            let web = (first + i * (AIM_STEPS / LOOKS)) % AIM_STEPS;
            let look = Input { web, ..Input::default() }.web_direction();
            let Some(far) = first_wall(solids, me.at, look, me.web_range) else { continue };
            if far < 3.0 {
                continue;
            }
            let there = me.at + look * (far - 0.8);
            // Webs go through lava, and one that does pulls it right in.
            if height_above(lava, there).is_some_and(|height| height < 1.0) {
                continue;
            }
            let helps = if sees(solids, there, me.at + way) { 0.6 } else { 0.0 };
            let score = look.dot(towards) * straight
                + look.y * 0.3
                + helps
                + self.below(100) as f32 / 200.0;
            if score > best.0 {
                best = (score, Some((look, far)));
            }
        }
        best.1
    }

    /// Whether it holds the attack button in this frame.
    fn charges(&mut self, me: &SpiderView, way: Vec2, now: u32) -> bool {
        let far = way.length();
        match self.attack {
            Attack::Later { from } if now >= from && far < LEAP_TO + 3.0 => {
                let wanted = 0.4 + self.below(60) as f32 / 100.0;
                self.attack = Attack::Charging { wanted, give_up: now + 80 };
                true
            }
            Attack::Charging { wanted, give_up } => {
                let blade = me.blade.tip - me.blade.handle;
                // Within about 20 degrees.
                let is_on_target = blade.dot(way) > 0.94 * blade.length() * far;
                let is_near = far < LEAP_FROM && me.blade.charge > 0.25;
                let is_ready = is_near || me.blade.charge >= wanted && far < LEAP_TO;
                if is_ready && is_on_target || now >= give_up {
                    self.attack = Attack::Leaping { until: now + 18 };
                    return false;
                }
                true
            }
            Attack::Leaping { until } if now >= until => {
                self.attack = Attack::Later { from: now + 30 + self.below(120) };
                false
            }
            _ => false,
        }
    }

    fn aim(&self, me: &SpiderView, other: &SpiderView, now: u32) -> u16 {
        let way = other.at - me.at;
        let far = way.length();
        if !matches!(self.attack, Attack::Later { .. }) {
            // Where the other one will be when the blade gets there, and a bit
            // higher, because a leap falls like everything else.
            let seconds = far / 20.0;
            let there = way + (other.velocity - me.velocity * 0.5) * seconds;
            let there = there + Vec2::Y * far * far * 0.02;
            return Input::steps(there, self.plan.aim);
        }
        // The weapon waves past the other spider, to hit it with some speed. From
        // far away it only shows where it wants to go.
        let (turn, reach) = if far < 6.0 { (28, 512) } else { (6, 128) };
        let wave = (now * turn) % reach;
        let wave = wave.min(reach - wave) as u16;
        let straight = Input::steps(way, self.plan.aim) + AIM_STEPS;
        (straight - reach as u16 / 4 + wave) % AIM_STEPS
    }
}

/// The distance each weapon is best at, in meters: closer than the first, it backs
/// off, and further than the second, it comes nearer.
pub(crate) fn best_distance(kind: ItemKind) -> Option<(f32, f32)> {
    match kind {
        ItemKind::Pistol => Some((9.0, 16.0)),
        ItemKind::Shotgun => Some((3.5, 8.0)),
        ItemKind::Grenade => Some((6.0, 12.0)),
        ItemKind::Sword | ItemKind::Spear => None,
    }
}

/// Which way to go, for the weapon it holds, when `fight` leads to the other one.
pub(crate) fn keep_distance(me: &SpiderView, fight: Vec2) -> Vec2 {
    let far = fight.length();
    match me.blade.armed.then(|| best_distance(me.blade.kind)).flatten() {
        Some((near, _)) if far < near => -fight + Vec2::Y * 3.0,
        // Close enough: a step towards it at most, so that it doesn't web in.
        Some((_, distant)) if far <= distant => fight.normalize_or_zero() * 2.0,
        _ => fight,
    }
}

/// A gun or a grenade that lies around and is worth going for: with empty hands
/// anything that's not much further than the fight, with a blade only a gun that's
/// closer than the other one.
pub(crate) fn wanted_item(view: &View, me: &SpiderView, fight: f32) -> Option<usize> {
    if me.limp {
        return None;
    }
    let empty = !me.blade.armed;
    let holds_blade = matches!(me.blade.kind, ItemKind::Sword | ItemKind::Spear);
    if !empty && !holds_blade {
        return None;
    }
    let far = |i: usize| view.items[i].blade.handle.distance(me.at);
    (0..view.items.len())
        .filter(|&i| {
            let item = &view.items[i];
            let loose = item.holder.is_none() && !item.gone && item.blade.fuse.is_none();
            let worth = empty || item.blade.kind.is_gun() && far(i) < fight;
            loose && worth && far(i) < 15.0
        })
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
}

/// The way out from an armed grenade that isn't its own and will blow up close to
/// it, if there is one.
pub(crate) fn blast_near(view: &View, me: &SpiderView) -> Option<Vec2> {
    view.items.iter().enumerate().find_map(|(i, item)| {
        let middle = (item.blade.handle + item.blade.tip) * 0.5;
        let mine = me.blade.armed && me.blade.item == i;
        let danger = item.blade.fuse.is_some() && !item.gone && !mine;
        (danger && middle.distance(me.at) < 6.0).then(|| me.at - middle + Vec2::Y * 3.0)
    })
}

/// Where the other one will be when a shot gets there.
pub(crate) fn lead(me: &SpiderView, other: &SpiderView) -> Vec2 {
    let speed = if me.blade.kind == ItemKind::Shotgun { PELLET_SPEED } else { SHOT_SPEED };
    let mut way = other.at - me.blade.tip;
    // Twice, since the time to get there depends on where that is.
    for _ in 0..2 {
        let flight = way.length() / speed;
        way = other.at - me.blade.tip + (other.velocity - me.velocity) * flight;
    }
    way
}

/// Whether a shot now would hit: it points close enough to where the other one
/// will be, no wall is in between, it's in range, and the other one's blade isn't
/// in the way to send it back.
pub(crate) fn would_hit(
    me: &SpiderView,
    other: &SpiderView,
    lead: Vec2,
    solids: &[SolidView],
) -> bool {
    let pointing = (me.blade.tip - me.blade.handle).normalize_or_zero();
    let ahead = pointing.dot(lead);
    let shotgun = me.blade.kind == ItemKind::Shotgun;
    let aimed = if shotgun {
        // Half the cone, and a bit less, so most pellets go its way.
        ahead > 0.0
            && pointing.dot(lead.normalize_or_zero()) > 0.98
            && lead.length() < PELLET_RANGE * 0.9
    } else {
        ahead > 0.0 && pointing.perp_dot(lead).abs() < other.radius * 0.9
    };
    let target = me.blade.tip + lead;
    let blocked = other.blade.armed
        && matches!(other.blade.kind, ItemKind::Sword | ItemKind::Spear)
        && crosses(me.blade.tip, target, other.blade.handle, other.blade.tip);
    aimed && !blocked && sees(solids, me.blade.tip, target)
}

/// Which way to throw a grenade so that it comes down on the other one, and
/// whether that way is clear of walls and of the other one's blade. It tries a
/// higher throw when the blade is in the way.
pub(crate) fn lob(me: &SpiderView, other: &SpiderView, solids: &[SolidView]) -> (Vec2, bool) {
    let fight = other.at - me.at;
    let far = fight.length();
    // It falls about 10 meters a second squared while it flies at about 20.
    let seconds = far / GRENADE_SPEED;
    let drop = 0.5 * GRENADE_FALL * seconds * seconds;
    let blade = (other.blade.handle, other.blade.tip);
    let raised = other.blade.armed && matches!(other.blade.kind, ItemKind::Sword | ItemKind::Spear);
    let tries = [drop, drop + 1.5, drop + 3.0, drop - 1.0];
    for up in tries {
        let aim = fight + Vec2::Y * up;
        // The middle of its flight, where it's highest above the straight line.
        let peak = me.at + fight * 0.5 + Vec2::Y * (up * 0.5);
        let clear = sees(solids, me.at, peak) && sees(solids, peak, other.at);
        let past = !raised
            || !crosses(me.at, peak, blade.0, blade.1)
                && !crosses(peak, other.at, blade.0, blade.1);
        if clear && past {
            return (aim, true);
        }
    }
    (fight + Vec2::Y * drop, false)
}

/// Whether the line from `a` to `b` crosses the line from `c` to `d`.
fn crosses(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let (ab, cd) = (b - a, d - c);
    let under = ab.perp_dot(cd);
    if under.abs() < 1.0e-6 {
        return false;
    }
    let t = (c - a).perp_dot(cd) / under;
    let u = (c - a).perp_dot(ab) / under;
    (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
}

/// The way out, if it's in lava or will be in a moment.
fn escape(me: &SpiderView, lava: &[Pool]) -> Option<Vec2> {
    let is_low = |seconds: f32| {
        let falls = if me.grip.is_some() { 0.0 } else { 13.0 * seconds * seconds };
        let there = me.at + me.velocity * seconds - Vec2::Y * falls;
        height_above(lava, there).is_some_and(|height| height < TOO_LOW)
    };
    // Up, and on to the side that it's going to already.
    let way = Vec2::new(me.velocity.x.signum() * 4.0, 8.0);
    [0.0, 0.15, 0.3, 0.45].into_iter().any(is_low).then_some(way)
}

/// How high this place is above the surface of the lava below it.
fn height_above(lava: &[Pool], at: Vec2) -> Option<f32> {
    let is_over = |pool: &&Pool| (at.x - pool.at.x).abs() < pool.size.x / 2.0;
    let height = |pool: &Pool| at.y - pool.at.y - pool.size.y / 2.0;
    let is_near = |height: &f32| *height > -10.0;
    lava.iter().filter(is_over).map(height).filter(is_near).min_by(f32::total_cmp)
}

pub(crate) fn sees(solids: &[SolidView], from: Vec2, to: Vec2) -> bool {
    let way = to - from;
    let far = way.length();
    far < 0.01 || first_wall(solids, from, way / far, far).is_none()
}

/// How far it is to the first wall in this direction, if there is one.
pub(crate) fn first_wall(
    solids: &[SolidView],
    from: Vec2,
    direction: Vec2,
    range: f32,
) -> Option<f32> {
    let hits = solids.iter().filter_map(|solid| {
        let up = Vec2::new(-solid.right.y, solid.right.x);
        let turned = |v: Vec2| Vec2::new(v.dot(solid.right), v.dot(up));
        let (start, along) = (turned(from - solid.at), turned(direction));
        // When the line enters and leaves the box, sideways and upwards.
        let a = (-solid.half_size - start) / along;
        let b = (solid.half_size - start) / along;
        let enters = a.min(b).max_element().max(0.0);
        (a.max(b).min_element() > enters && enters < range).then_some(enters)
    });
    hits.min_by(f32::total_cmp)
}

/// The nearest spider that's still standing, besides this player's own.
fn nearest(view: &View, player: usize) -> Option<&SpiderView> {
    let me = view.players[player].spider?;
    let at = view.spiders[me].at;
    let others = view.spiders.iter().enumerate().filter(|(i, spider)| *i != me && !spider.limp);
    others
        .map(|(_, spider)| spider)
        .min_by(|a, b| (a.at - at).length().total_cmp(&(b.at - at).length()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::MAP;
    use sim::{EventKind, MatchConfig, Mode, PlayerSetup, Sim};

    /// Whoever hangs around forever isn't much of an opponent.
    #[test]
    fn bots_leap_and_finish_their_matches() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../data");
        let data = crate::data::read(data.as_ref()).unwrap();
        for (players, seed) in [(2, 1), (2, 6), (3, 7), (4, 5)] {
            let setup = vec![PlayerSetup::new("basic"); players];
            let config = MatchConfig {
                seed,
                mode: Mode::Versus,
                map: MAP.into(),
                players: setup,
                modifiers: Vec::new(),
                wins_needed: None,
            };
            let mut sim = Sim::new(&config, &data).unwrap();
            let solids = sim.solids();
            let mut bots: Vec<_> = (1..=players as u64).map(Bot::new).collect();
            let mut leaps = 0;
            while !matches!(sim.view().phase, Phase::MatchOver { .. }) {
                assert!(sim.frame() < 10 * 60 * 60, "{players} players, seed {seed}: no end");
                let view = sim.view();
                let bots = bots.iter_mut().enumerate();
                let inputs: Vec<_> =
                    bots.map(|(player, bot)| bot.next(&view, &solids, player)).collect();
                sim.step(&inputs);
                // A tap also counts as a leap, but it's a very short one.
                let far = |kind| matches!(kind, EventKind::Leapt { power, .. } if power > 0.4);
                leaps += sim.events().iter().filter(|event| far(event.kind)).count();
            }
            assert!(leaps >= 5, "{players} players, seed {seed}: only {leaps} leaps");
        }
    }
}
