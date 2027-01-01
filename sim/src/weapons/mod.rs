//! Weapons. Each kind is one file here plus a data file. A weapon is a thing of
//! its own, an [`Item`]: it lies around, gets grabbed, thrown, called back and
//! worn out, and a spider only says which one it holds. The blade is the only
//! kind so far. A gun is one more variant of [`Weapon`], and the rest stays.

mod blade;
mod gun;
mod lost;

pub use blade::Blade;
pub use gun::{Shot, ShotHit};
pub use lost::bring_back;
pub mod grenade;

use crate::data::{Arsenal, BladeFeel, Feel, GrenadeRules, GunRules};
use crate::event::EventKind;
use crate::input::{Buttons, Input};
use crate::spider::Spider;
use crate::world::World;
use crate::{STEP, Vec2, WeaponKind, math};
use alloc::vec::Vec;
use rapier2d::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub enum Weapon {
    Blade(Blade),
}

/// A weapon somewhere in the match: in somebody's hand, in the air or on the
/// ground. Items stay in their list for the whole round, also once they broke,
/// so that their number never changes.
/// What kind of weapon an item is, and what's left of it.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Sword,
    /// A long shaft with a short, wide blade at its end. It doesn't spin when it's
    /// thrown.
    Spear,
    Pistol {
        shots_left: u8,
        /// Frames until it can shoot again.
        wait: u16,
    },
    /// Like the pistol, but each shot is a blast of pellets.
    Shotgun {
        shots_left: u8,
        wait: u16,
    },
    Grenade {
        /// Frames until it blows up, once it's armed.
        fuse: Option<u16>,
        /// Who armed it: a blast counts as theirs.
        by: Option<usize>,
        /// The blade it stuck to.
        stuck: Option<grenade::Stuck>,
    },
}

impl Kind {
    /// Shots left and frames until the next, for a gun.
    pub fn gun_mut(&mut self) -> Option<(&mut u8, &mut u16)> {
        match self {
            Kind::Pistol { shots_left, wait } | Kind::Shotgun { shots_left, wait } => {
                Some((shots_left, wait))
            }
            Kind::Sword | Kind::Spear | Kind::Grenade { .. } => None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub weapon: Weapon,
    pub kind: Kind,
    /// The spider that holds it.
    pub holder: Option<usize>,
    /// While it's thrown, and dangerous.
    pub flight: Option<Flight>,
    /// The spider that called it back. It flies home and is grabbed on arrival.
    pub called_by: Option<usize>,
    /// The player whose spider began the round with it. Its values come from that
    /// player's sword, also when somebody else picks it up.
    pub origin: usize,
    /// Broken: it's gone from the match, but keeps its place in the list.
    pub gone: bool,
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Flight {
    /// Who threw it. They can't be hit by it.
    pub by: usize,
    pub frames_left: u16,
}

/// One spider hurting another.
pub struct Hit {
    pub by: usize,
    pub target: usize,
    pub at: Vec2,
    pub speed: f32,
    /// What did it.
    pub item: usize,
}

impl Item {
    /// A new weapon in the hand of `holder`, a spider and its body.
    pub fn held(
        make: Make,
        world: &mut World,
        holder: (usize, RigidBodyHandle),
        at: Vec2,
        aim: Vec2,
    ) -> Self {
        let mut item = Item::new(make, world, Some(holder.1), at, aim);
        item.holder = Some(holder.0);
        item
    }

    /// A new weapon that lies around, or falls from `at`.
    pub fn new(
        make: Make,
        world: &mut World,
        owner: Option<RigidBodyHandle>,
        at: Vec2,
        aim: Vec2,
    ) -> Self {
        let Make { kind, origin, feel, arsenal } = make;
        let Arsenal { pistol, shotgun, spear, grenade } = arsenal;
        let (values, cuts, kind) = match kind {
            WeaponKind::Blade => (feel.blade.clone(), true, Kind::Sword),
            WeaponKind::Spear => (spear.clone(), true, Kind::Spear),
            WeaponKind::Pistol => {
                let full = Kind::Pistol { shots_left: pistol.shots, wait: 0 };
                (gun_values(pistol, &feel.blade), false, full)
            }
            WeaponKind::Grenade => {
                let fresh = Kind::Grenade { fuse: None, by: None, stuck: None };
                (grenade_values(grenade, &feel.blade), false, fresh)
            }
            WeaponKind::Shotgun => {
                let full = Kind::Shotgun { shots_left: shotgun.shots, wait: 0 };
                (gun_values(shotgun, &feel.blade), false, full)
            }
        };
        let weapon = Weapon::Blade(Blade::new(world, owner, at, aim, &values, cuts));
        Item { weapon, kind, holder: None, flight: None, called_by: None, origin, gone: false }
    }

    pub fn is_sword(&self) -> bool {
        self.kind == Kind::Sword
    }

    /// A sword or a spear: it cuts, clashes and charges a leap.
    pub fn cuts(&self) -> bool {
        self.blade().cuts
    }

    pub fn blade(&self) -> &Blade {
        let Weapon::Blade(blade) = &self.weapon;
        blade
    }

    pub fn blade_mut(&mut self) -> &mut Blade {
        let Weapon::Blade(blade) = &mut self.weapon;
        blade
    }

    pub fn values(&self) -> &BladeFeel {
        &self.blade().values
    }

    /// Lies around, or flies. Somebody can pick it up.
    pub fn is_loose(&self) -> bool {
        self.holder.is_none() && !self.gone && !self.is_stuck()
    }

    /// A grenade that stuck to a blade.
    pub fn is_stuck(&self) -> bool {
        matches!(self.kind, Kind::Grenade { stuck: Some(_), .. })
    }

    pub fn retune(&mut self, world: &mut World, values: &BladeFeel) {
        self.blade_mut().retune(world, values);
    }

    /// Once per frame, before the physics.
    pub fn start_frame(&mut self) {
        self.blade_mut().start_frame();
        if let Some((_, wait)) = self.kind.gun_mut() {
            *wait = wait.saturating_sub(1);
        }
        if let Kind::Grenade { fuse: Some(fuse), .. } = &mut self.kind {
            *fuse = fuse.saturating_sub(1);
        }
        if let Some(flight) = &mut self.flight {
            flight.frames_left = flight.frames_left.saturating_sub(1);
            if flight.frames_left == 0 {
                self.flight = None;
            }
        }
    }

    /// Nobody holds it anymore. It keeps the speed it has.
    pub fn let_go(&mut self, world: &mut World) {
        self.holder = None;
        self.blade_mut().let_go(world);
    }

    /// Wears it down. Says whether that broke it.
    fn wear(&mut self, world: &mut World, share: f32) -> bool {
        if self.gone || !self.blade_mut().wear(share) {
            return false;
        }
        self.disappear(world);
        true
    }

    fn disappear(&mut self, world: &mut World) {
        self.gone = true;
        self.holder = None;
        self.flight = None;
        self.called_by = None;
        self.blade_mut().vanish(world);
    }

    /// The point of it that's closest to `to`, for grabbing.
    fn nearest_point(&self, world: &World, to: Vec2) -> Vec2 {
        let [handle, tip] = self.blade().ends(world);
        math::closest_on_segment(handle, tip, to)
    }
}

/// How a gun is held, turned and thrown. It never cuts, so the values for that
/// don't matter, and it falls like a sword.
pub(crate) fn gun_values(pistol: &GunRules, sword: &BladeFeel) -> BladeFeel {
    BladeFeel {
        length: pistol.length,
        width: pistol.width,
        hold: pistol.hold,
        weight: pistol.weight,
        turn_speed: pistol.turn_speed,
        turn_snap: pistol.turn_snap,
        strength: pistol.strength,
        wear_clash: 0.0,
        wear_hit: 0.0,
        throw_time: 0.0,
        ..sword.clone()
    }
}

/// How a grenade is held, turned and thrown. It never cuts, and it falls like a
/// sword.
pub(crate) fn grenade_values(grenade: &GrenadeRules, sword: &BladeFeel) -> BladeFeel {
    BladeFeel {
        length: grenade.length,
        width: grenade.width,
        hold: grenade.hold,
        weight: grenade.weight,
        turn_speed: grenade.turn_speed,
        turn_snap: grenade.turn_snap,
        strength: grenade.strength,
        bounce: grenade.bounce,
        throw_speed: grenade.throw_speed,
        throw_spin: grenade.throw_spin,
        wear_clash: 0.0,
        wear_hit: 0.0,
        throw_time: 0.0,
        ..sword.clone()
    }
}

/// What a new weapon is made of. A sword gets its values from `feel`, the feel of
/// the player `origin`.
pub struct Make<'a> {
    pub kind: WeaponKind,
    pub origin: usize,
    pub feel: &'a Feel,
    pub arsenal: &'a Arsenal,
}

/// What the hands need to know that isn't a spider's own.
pub struct Arms<'a> {
    pub arsenal: &'a Arsenal,
    pub shots: &'a mut Vec<Shot>,
}

/// Grabbing, throwing, shooting and calling back, from the buttons of this frame.
/// Before the physics, so that a new hinge and a removed one are used up by the
/// next step.
/// `buttons` are the input of this frame and the buttons pressed just now.
pub fn hands(
    me: usize,
    (input, pressed): (&Input, u16),
    spiders: &mut [Spider],
    items: &mut [Item],
    arms: Arms,
    world: &mut World,
    events: &mut Vec<EventKind>,
) {
    if spiders[me].limp {
        return;
    }
    let arsenal = arms.arsenal;
    if pressed & Buttons::USE != 0
        && let Some(item) = spiders[me].holding
        && !items[item].cuts()
    {
        if matches!(items[item].kind, Kind::Grenade { .. }) {
            grenade::arm(me, item, items, arsenal, events);
        } else {
            gun::fire(me, item, spiders, items, arms, world, events);
        }
    }
    if pressed & Buttons::THROW != 0
        && let Some(item) = spiders[me].holding
    {
        // A grenade is armed when it's thrown, if it wasn't yet.
        grenade::arm(me, item, items, arsenal, events);
        throw(me, item, input, spiders, items, world, events);
        return;
    }
    if pressed & Buttons::GRAB == 0 {
        return;
    }
    let spider = &spiders[me];
    let at = spider.position(world);
    let reach = spider.feel.hands.grab_reach;
    let nearest = items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.is_loose())
        .map(|(i, item)| (i, math::length(item.nearest_point(world, at) - at)))
        .filter(|&(_, distance)| distance <= reach)
        .reduce(|best, next| if next.1 < best.1 { next } else { best });
    match nearest {
        Some((item, _)) => {
            if let Some(old) = spiders[me].holding {
                items[old].let_go(world);
            }
            grab(me, item, spiders, items, world, events);
        }
        None => {
            // Nothing in reach: the last one comes back, if it can.
            let Some(last) = spiders[me].last_held else { return };
            let item = &mut items[last];
            if spiders[me].holding.is_none() && item.is_loose() {
                item.called_by = Some(me);
                item.flight = None;
                // It comes straight home, through the map, or a wall in between
                // would keep it forever.
                item.blade_mut().stick(world);
                events.push(EventKind::Recalled { spider: me, item: last });
            }
        }
    }
}

fn throw(
    me: usize,
    item: usize,
    input: &Input,
    spiders: &mut [Spider],
    items: &mut [Item],
    world: &mut World,
    events: &mut Vec<EventKind>,
) {
    let spider = &mut spiders[me];
    let values = items[item].values().clone();
    let from = spider.position(world);
    let aim = input.aim_direction();
    let velocity = spider.velocity(world) + aim * values.throw_speed;
    // A spear keeps the turn it had, so it flies straight.
    let spin = if items[item].kind == Kind::Spear {
        world.bodies[items[item].blade().body].angvel()
    } else {
        values.throw_spin
    };
    items[item].let_go(world);
    items[item].blade_mut().fly(world, velocity, spin);
    items[item].flight = Some(Flight { by: me, frames_left: math::frames(values.throw_time) });
    spider.holding = None;
    spider.last_held = Some(item);
    events.push(EventKind::Thrown { spider: me, item, at: from });
}

fn grab(
    me: usize,
    item: usize,
    spiders: &mut [Spider],
    items: &mut [Item],
    world: &mut World,
    events: &mut Vec<EventKind>,
) {
    let spider = &mut spiders[me];
    let (at, velocity) = (spider.position(world), spider.velocity(world));
    let thing = &mut items[item];
    thing.holder = Some(me);
    thing.flight = None;
    thing.called_by = None;
    thing.blade_mut().take_hold(world, spider.body, at, spider.aim, velocity);
    spider.holding = Some(item);
    spider.last_held = Some(item);
    events.push(EventKind::Grabbed { spider: me, item });
}

/// Before every physics step: whatever nobody holds falls, and whatever was
/// called back flies home. One that arrives is grabbed.
pub fn move_loose(
    spiders: &mut [Spider],
    items: &mut [Item],
    world: &mut World,
    events: &mut Vec<EventKind>,
) {
    for i in 0..items.len() {
        if !items[i].is_loose() {
            continue;
        }
        let body = items[i].blade().body;
        if let Some(me) = items[i].called_by {
            let spider = &spiders[me];
            if spider.limp || spider.holding.is_some() {
                items[i].called_by = None;
                items[i].blade_mut().unstick(world);
                continue;
            }
            let home = spider.position(world);
            let at = items[i].nearest_point(world, home);
            if math::length(home - at) <= spider.feel.hands.grab_reach {
                grab(me, i, spiders, items, world, events);
                continue;
            }
            // Straight home, on top of where the spider goes.
            let towards = math::unit_or(home - at, Vec2::ZERO);
            let speed = spider.feel.hands.recall_speed;
            let velocity = spider.velocity(world) + towards * speed;
            world.bodies[body].set_linvel(velocity, true);
        } else {
            let fall = items[i].values().fall;
            let thing = &mut world.bodies[body];
            thing.set_linvel(thing.linvel() - Vec2::Y * (fall * STEP), true);
        }
    }
}

/// What everything was doing just before a physics step. Comparing it with the
/// result afterwards shows what a fast blade passed through in between, and how
/// fast things were going before they bumped into each other.
pub struct Before {
    spiders: Vec<SpiderBefore>,
    items: Vec<blade::Motion>,
}

struct SpiderBefore {
    at: Vec2,
    velocity: Vec2,
}

impl Before {
    pub fn new(world: &World, spiders: &[Spider], items: &[Item]) -> Self {
        let look = |spider: &Spider| SpiderBefore {
            at: spider.position(world),
            velocity: spider.velocity(world),
        };
        Before {
            spiders: spiders.iter().map(look).collect(),
            items: items.iter().map(|item| item.blade().motion(world)).collect(),
        }
    }
}

/// After every physics step: blades that clashed push both spiders back, and a
/// held blade stops a thrown one. Both wear down.
pub fn clashes(
    world: &mut World,
    spiders: &mut [Spider],
    items: &mut [Item],
    before: &Before,
    events: &mut Vec<EventKind>,
) {
    for [a, b] in blade::clashes(world, spiders, items, before, events) {
        for item in [a, b] {
            let share = items[item].values().wear_clash;
            wear(item, share, spiders, items, world, events);
        }
    }
}

/// After every physics step: who got hurt. Nothing is applied yet, so two
/// spiders can knock each other out at the same moment. What hit somebody
/// wears down.
pub fn hits(
    world: &mut World,
    spiders: &mut [Spider],
    items: &mut [Item],
    before: &Before,
    events: &mut Vec<EventKind>,
) -> Vec<Hit> {
    let hits = blade::hits(world, spiders, items, before);
    for hit in &hits {
        let share = items[hit.item].values().wear_hit;
        wear(hit.item, share, spiders, items, world, events);
    }
    hits
}

/// Wears an item down, and lets the spider that held it know when it broke.
fn wear(
    item: usize,
    share: f32,
    spiders: &mut [Spider],
    items: &mut [Item],
    world: &mut World,
    events: &mut Vec<EventKind>,
) {
    let holder = items[item].holder;
    let at = items[item].blade().ends(world)[1];
    if items[item].wear(world, share) {
        forget(item, holder, spiders, items);
        events.push(EventKind::Broke { item, at });
    }
}

/// An item that's done, like an empty gun: it's gone at once.
fn vanish(
    item: usize,
    at: Vec2,
    spiders: &mut [Spider],
    items: &mut [Item],
    world: &mut World,
    events: &mut Vec<EventKind>,
) {
    let holder = items[item].holder;
    items[item].disappear(world);
    forget(item, holder, spiders, items);
    events.push(EventKind::Broke { item, at });
}

/// Nobody holds or calls back an item that's gone. Whoever had it last calls back
/// their own first sword instead, if it's still there.
fn forget(item: usize, holder: Option<usize>, spiders: &mut [Spider], items: &[Item]) {
    if let Some(spider) = holder {
        spiders[spider].holding = None;
    }
    for (i, spider) in spiders.iter_mut().enumerate() {
        if spider.last_held == Some(item) {
            // Every spider's first sword has the same number as the spider.
            spider.last_held = items.get(i).filter(|it| it.is_sword() && !it.gone).map(|_| i);
        }
    }
}

/// Before every physics step: shots fly. Says whom they hit.
pub fn shots(
    world: &World,
    spiders: &[Spider],
    items: &mut [Item],
    shots: &mut Vec<Shot>,
    events: &mut Vec<EventKind>,
) -> Vec<ShotHit> {
    gun::fly(world, spiders, items, shots, events)
}
