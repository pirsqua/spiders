//! One spider: crawling, jumping, steering in the air and swinging on a web.
//!
//! The body is a single ball that never spins. The legs are only drawn. What
//! they do in the rules is pull the ball towards a fixed distance from the
//! nearest surface.

use crate::data::Feel;
use crate::event::EventKind;
use crate::input::{Buttons, Input};
use crate::lava::Lava;
use crate::weapons::Item;
use crate::world::{Surface, World, group};
use crate::{STEP, Vec2, math};
use alloc::vec::Vec;
use rapier2d::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Spider {
    pub body: RigidBodyHandle,
    collider: ColliderHandle,
    /// This spider's own numbers. No rule reads the shared feel file.
    pub feel: Feel,
    /// The item it holds, by its place in the list of the match.
    pub holding: Option<usize>,
    /// The last one it held. The grab button calls it back.
    pub last_held: Option<usize>,
    /// Where the right stick points, always of length 1.
    pub aim: Vec2,
    /// The left stick in this frame, at most of length 1.
    stick: Vec2,
    /// What the legs hold on to right now.
    pub grip: Option<Grip>,
    /// Points away from the surface it held last. Jumps go this way.
    away: Vec2,
    pub web: Option<Web>,
    /// The web button was pressed too soon after the last web. The next one goes
    /// this way as soon as it can, so no press is ever lost.
    next_web: Option<Vec2>,
    /// How fast it was before the last physics step. A wall it hits takes the
    /// speed away before the legs get to grab it.
    speed_before: f32,
    pub hits_left: u8,
    /// Knocked out: it falls, and its player can't do anything.
    pub limp: bool,
    /// The buttons in the last frame, to tell a press from holding.
    held: u16,
    timers: Timers,
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Grip {
    pub point: Vec2,
    pub normal: Vec2,
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Web {
    pub anchor: Vec2,
    /// The rope is tight when the spider is further away than this.
    pub length: f32,
    /// Frames since it stuck.
    age: u16,
}

/// Frames until something ends. They all count down to 0.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Timers {
    /// The legs can't grab while this runs.
    regrip: u16,
    /// A jump is still allowed while this runs, although the wall is gone.
    late: u16,
    /// A jump was pressed a moment ago and is waiting for a wall.
    early: u16,
    /// No new web while this runs.
    web: u16,
    grace: u16,
}

impl Timers {
    fn count_down(&mut self) {
        let Timers { regrip, late, early, web, grace } = self;
        for timer in [regrip, late, early, web, grace] {
            *timer = timer.saturating_sub(1);
        }
    }
}

impl Spider {
    /// A spider that holds nothing yet.
    pub fn new(world: &mut World, feel: &Feel, at: Vec2, aim: Vec2) -> Self {
        // It never spins and never falls asleep.
        let body = RigidBodyBuilder::dynamic()
            .translation(at)
            .lock_rotations()
            .can_sleep(false)
            .ccd_enabled(true);
        let body = world.bodies.insert(body);
        let ball = ColliderBuilder::ball(feel.body.radius)
            .mass(feel.body.weight)
            .friction(0.0)
            .restitution(0.0)
            .collision_groups(group::SPIDER_BODY);
        let collider = world.colliders.insert_with_parent(ball, body, &mut world.bodies);
        Spider {
            body,
            collider,
            holding: None,
            last_held: None,
            feel: feel.clone(),
            aim,
            stick: Vec2::ZERO,
            grip: None,
            away: Vec2::Y,
            web: None,
            next_web: None,
            speed_before: 0.0,
            hits_left: feel.body.hits,
            limp: false,
            held: 0,
            timers: Timers::default(),
        }
    }

    /// Swaps in new numbers while the game runs.
    pub fn retune(&mut self, world: &mut World, feel: &Feel) {
        self.feel = feel.clone();
        self.hits_left = self.hits_left.min(feel.body.hits);
        if let Some(ball) = world.colliders.get_mut(self.collider) {
            ball.set_shape(SharedShape::ball(feel.body.radius));
            ball.set_mass(feel.body.weight);
        }
    }

    pub fn position(&self, world: &World) -> Vec2 {
        world.bodies[self.body].translation()
    }

    pub fn velocity(&self, world: &World) -> Vec2 {
        world.bodies[self.body].linvel()
    }

    pub fn set_velocity(&self, world: &mut World, velocity: Vec2) {
        world.bodies[self.body].set_linvel(velocity, true);
    }

    /// How much of the wait for the next web is left, from 1 to 0.
    pub fn web_wait(&self) -> f32 {
        let whole = math::frames(self.feel.web.wait).max(1);
        (f32::from(self.timers.web) / f32::from(whole)).min(1.0)
    }

    pub fn can_be_hit(&self) -> bool {
        !self.limp && self.timers.grace == 0
    }

    /// Takes one hit. Says whether it was the last one.
    pub fn take_hit(&mut self) -> bool {
        self.hits_left = self.hits_left.saturating_sub(1);
        self.timers.grace = math::frames(self.feel.body.hit_grace);
        self.hits_left == 0
    }

    /// Lets go of what it holds.
    pub fn go_limp(&mut self, world: &mut World, items: &mut [Item]) {
        self.limp = true;
        self.grip = None;
        self.web = None;
        self.next_web = None;
        self.stick = Vec2::ZERO;
        if let Some(ball) = world.colliders.get_mut(self.collider) {
            ball.set_collision_groups(group::LIMP_THING);
            ball.set_friction(0.8);
        }
        if let Some(item) = self.holding.take() {
            items[item].let_go(world);
        }
    }

    /// Reads the buttons: once per frame, before the physics. Says which ones were
    /// pressed just now.
    pub fn start_frame(
        &mut self,
        me: usize,
        input: Input,
        world: &mut World,
        items: &mut [Item],
        events: &mut Vec<EventKind>,
    ) -> u16 {
        self.timers.count_down();
        let pressed = input.buttons & !self.held;
        self.held = input.buttons;
        if self.limp {
            return 0;
        }
        self.stick = input.stick();
        self.aim = input.aim_direction();

        if pressed & Buttons::JUMP != 0 {
            self.timers.early = math::frames(self.feel.jump.early).max(1);
        }
        let can_jump = self.grip.is_some() || self.timers.late > 0;
        if self.timers.early > 0 && can_jump {
            self.jump(world, items);
            events.push(EventKind::Jumped { spider: me });
        }

        let sword = self.holding.filter(|&item| items[item].is_sword());
        let charged = sword.and_then(|item| {
            let blade = items[item].blade_mut();
            let power = blade.charge(input.holds(Buttons::USE))?;
            Some((power, blade.values.leap * power, blade.pointing(world)))
        });
        if let Some((power, speed, forward)) = charged {
            self.leap(power, forward * speed, world, items);
            events.push(EventKind::Leapt { spider: me, power });
        }

        if pressed & Buttons::WEB != 0 {
            self.next_web = Some(input.web_direction());
        }
        if let Some(towards) = self.next_web.take_if(|_| self.timers.web == 0) {
            // Also when the last one is still out, because a tap lasts a moment.
            self.let_go_of_web(me, events);
            events.push(self.shoot_web(me, towards, world, items));
        } else if let Some(web) = &mut self.web {
            // Even a short tap gives a real pull.
            web.age = web.age.saturating_add(1);
            if !input.holds(Buttons::WEB) && web.age >= math::frames(self.feel.web.least) {
                self.let_go_of_web(me, events);
            }
        }
        pressed
    }

    /// Changes the speed of the spider and of what it holds, so that the weapon
    /// comes along instead of being dragged behind and twisted.
    pub(crate) fn change_velocity(&self, world: &mut World, items: &[Item], to: Vec2) {
        let change = to - self.velocity(world);
        self.set_velocity(world, to);
        if let Some(item) = self.holding {
            items[item].blade().carry(world, change);
        }
    }

    fn jump(&mut self, world: &mut World, items: &[Item]) {
        let jump = &self.feel.jump;
        let direction = math::unit_or(self.away + self.stick * jump.tilt, self.away);
        // Speed along the surface is kept. Speed into or away from it is
        // replaced, so every jump is equally strong.
        let velocity = self.velocity(world);
        let along = velocity - self.away * velocity.dot(self.away);
        self.timers.regrip = math::frames(jump.regrip);
        self.timers.late = 0;
        self.timers.early = 0;
        self.grip = None;
        self.change_velocity(world, items, along * jump.keep + direction * jump.speed);
    }

    /// Follows the weapon that just snapped out. It comes on top of the speed
    /// it had, so a leap right after a jump goes much further.
    fn leap(&mut self, power: f32, forward: Vec2, world: &mut World, items: &[Item]) {
        let regrip = math::frames(self.feel.jump.regrip * power);
        if regrip > 0 {
            self.timers.regrip = self.timers.regrip.max(regrip);
            self.timers.late = 0;
            self.grip = None;
        }
        self.change_velocity(world, items, self.velocity(world) + forward);
    }

    fn shoot_web(
        &mut self,
        me: usize,
        towards: Vec2,
        world: &mut World,
        items: &[Item],
    ) -> EventKind {
        let from = self.position(world);
        let feel = &self.feel.web;
        // It counts from the shot, and it's always the same.
        self.timers.web = math::frames(feel.wait);
        match world.first_solid(from, towards, feel.max_length) {
            Some(Surface { point: anchor, .. }) => {
                let length = math::length(anchor - from).max(feel.min_length);
                self.web = Some(Web { anchor, length, age: 0 });
                // Not on top of the speed it has that way already. Many quick
                // webs would be faster than one that's held.
                let velocity = self.velocity(world);
                let tug = (feel.tug - velocity.dot(towards)).clamp(0.0, feel.tug);
                self.change_velocity(world, items, velocity + towards * tug);
                EventKind::WebStuck { spider: me, at: anchor }
            }
            None => EventKind::WebMissed { spider: me, towards },
        }
    }

    fn let_go_of_web(&mut self, me: usize, events: &mut Vec<EventKind>) {
        if self.web.take().is_some() {
            events.push(EventKind::WebReleased { spider: me });
        }
    }

    /// The web pulled it all the way in, and the wall there stopped it. Then
    /// the legs take over, even if the button is still held. A spider that's
    /// still fast is only passing by, on its way around an edge.
    fn has_arrived(&self, position: Vec2, velocity: Vec2) -> bool {
        self.web.is_some_and(|web| {
            math::length(web.anchor - position) < self.feel.crawl.reach
                && math::length(velocity) < self.feel.web.arrive
        })
    }

    /// Pushes the body around: before every physics step.
    pub fn push(
        &mut self,
        me: usize,
        world: &mut World,
        items: &mut [Item],
        lava: &Lava,
        events: &mut Vec<EventKind>,
    ) {
        let position = self.position(world);
        let mut velocity = self.velocity(world);
        let depth = lava.depth(position, self.feel.body.radius);
        if self.limp {
            velocity = lava.float(self.fall(velocity), depth);
            self.set_velocity(world, velocity);
            return;
        }

        // A web takes the spider off its feet: the legs let go while it's out.
        if self.has_arrived(position, velocity) {
            self.let_go_of_web(me, events);
        }
        let surface = if self.web.is_none() && self.timers.regrip == 0 {
            self.choose_surface(world, lava, position)
        } else {
            None
        };
        if let Some(surface) = surface {
            if self.grip.is_none() {
                let speed = math::length(velocity).max(self.speed_before);
                events.push(EventKind::Landed { spider: me, speed });
            }
            self.grip = Some(Grip { point: surface.point, normal: surface.normal });
            self.away = surface.normal;
            velocity = self.crawl(velocity, surface);
        } else {
            if self.grip.take().is_some() {
                self.timers.late = math::frames(self.feel.jump.late);
            }
            velocity = self.fall(velocity);
            velocity = self.steer_in_air(velocity);
            velocity = self.pull_web(position, velocity);
            velocity = lava.float(velocity, depth);
        }
        velocity = math::limit(velocity, self.feel.body.max_speed);
        self.speed_before = math::length(velocity);
        self.change_velocity(world, items, velocity);
        let held = self.grip.map(|grip| grip.normal);
        if let Some(item) = self.holding {
            items[item].blade_mut().push(world, self.body, self.aim, held);
        }
    }

    /// Picks what to hold when several surfaces are in reach, like in a corner:
    /// the one that lets the spider go where the stick points. Without the
    /// stick it's the nearest.
    fn choose_surface(&self, world: &World, lava: &Lava, position: Vec2) -> Option<Surface> {
        // Legs that hold on already can be stretched a bit further.
        let feel = &self.feel.crawl;
        let reach = if self.grip.is_some() { feel.reach.max(feel.let_go) } else { feel.reach };
        let score = |surface: &Surface| {
            let along = self.stick.dot(math::quarter_turn(surface.normal)).abs();
            along + 0.4 * (1.0 - surface.distance / reach)
        };
        let mut best: Option<(f32, Surface)> = None;
        for surface in world.surfaces_near(position, reach) {
            if lava.covers(surface.point) {
                continue;
            }
            let score = score(&surface);
            if best.is_none_or(|(highest, _)| score > highest) {
                best = Some((score, surface));
            }
        }
        best.map(|(_, surface)| surface)
    }

    /// The new velocity while the legs hold on to a surface.
    fn crawl(&self, velocity: Vec2, surface: Surface) -> Vec2 {
        let feel = &self.feel.crawl;
        let away = surface.normal;
        let along = math::quarter_turn(away);

        // Legs work like a spring that keeps the body at riding distance.
        let speed_away = velocity.dot(away);
        let pull = feel.grip * (feel.ride - surface.distance) - feel.grip_damp * speed_away;
        let speed_away = speed_away + pull.clamp(-feel.grip_max, feel.grip_max) * STEP;

        // Along the surface it goes where the stick points.
        let speed_along = velocity.dot(along);
        let wanted = self.stick.dot(along) * feel.speed;
        let too_fast = speed_along.abs() > feel.speed && speed_along * wanted > 0.0;
        let most = if too_fast { feel.slide_drag } else { feel.accel } * STEP;
        let speed_along = speed_along + (wanted - speed_along).clamp(-most, most);

        away * speed_away + along * speed_along
    }

    /// Gravity. The faster it falls already, the harder it's pulled down, up to a
    /// limit. So it hangs in the air for a moment at the top, and then it drops.
    fn fall(&self, mut velocity: Vec2) -> Vec2 {
        let feel = &self.feel.air;
        let mut gravity = self.feel.body.gravity;
        if feel.plunge > 0.0 && velocity.y < 0.0 {
            gravity *= 1.0 + feel.plunge * math::share(-velocity.y, feel.plunge_speed);
        }
        velocity.y -= gravity * STEP;
        velocity
    }

    fn steer_in_air(&self, velocity: Vec2) -> Vec2 {
        let feel = &self.feel.air;
        let mut velocity = velocity * (1.0 - feel.drag * STEP).max(0.0);
        if self.web.is_none() {
            // The stick can add speed up to a limit, but never takes away
            // speed that a swing gave.
            let wanted = self.stick.x * feel.speed;
            let missing = wanted - velocity.x;
            if missing * self.stick.x > 0.0 {
                velocity.x += missing.clamp(-feel.accel * STEP, feel.accel * STEP);
            }
            // Pushing down makes it fall faster.
            velocity.y += self.stick.y.min(0.0) * feel.dive * STEP;
        }
        velocity
    }

    /// The web winds itself up like a winch, just as hard on a long web as on a
    /// short one. It starts softly and gets stronger for a moment: that's the
    /// whip. It's also a stretchy rope that never gets longer than it was, and
    /// that's what turns a fast pass into a swing.
    fn pull_web(&mut self, position: Vec2, mut velocity: Vec2) -> Vec2 {
        let Some(web) = &mut self.web else { return velocity };
        let feel = &self.feel.web;
        let distance = math::length(web.anchor - position);
        let towards = math::unit_or(web.anchor - position, Vec2::Y);

        if feel.pull > 0.0 {
            if distance > feel.min_length {
                let mut pull = feel.pull;
                if feel.whip > 0.0 {
                    pull *=
                        1.0 + feel.whip * math::share(f32::from(web.age) * STEP, feel.whip_time);
                }
                let missing = (feel.pull_speed - velocity.dot(towards)).max(0.0);
                velocity += towards * missing.min(pull * STEP);
            }
            web.length = web.length.min(distance.max(feel.min_length));
        }
        // Something may be holding the spider back, so the web never gets
        // shorter than what it can stretch to.
        web.length = web.length.max(distance - feel.stretch);

        // Pushing the stick along the swing makes it bigger.
        let along = math::quarter_turn(towards);
        velocity += along * (self.stick.dot(along) * feel.swing * STEP);

        let stretched = distance - web.length;
        if stretched > 0.0 {
            let speed_out = -velocity.dot(towards);
            let pull = feel.stiffness * stretched + feel.damping * speed_out;
            velocity += towards * (pull.max(0.0) * STEP);
            if feel.catch > 0.0 {
                velocity = catch(velocity, towards, speed_out, feel.catch);
            }
        }
        velocity
    }
}

/// A tight web stops a spider that flies away from the anchor. Without this, all
/// of that speed would be lost. Here a share of it goes into the swing instead,
/// so a web that catches a fast spider whips it around. It only makes a turn
/// faster that's there already, because a web can't decide which way to go.
fn catch(velocity: Vec2, towards: Vec2, speed_out: f32, share: f32) -> Vec2 {
    let still_out = (-velocity.dot(towards)).max(0.0);
    let lost = speed_out * speed_out - still_out * still_out;
    if speed_out <= 0.0 || lost <= 0.0 {
        return velocity;
    }
    let along = math::quarter_turn(towards);
    let swing = velocity.dot(along);
    let faster = libm::sqrtf(swing * swing + share * lost);
    // Never more than this much faster in one step.
    let faster = faster.min(swing.abs() * MOST_CATCH);
    velocity + along * (faster - swing.abs()) * swing.signum()
}

/// How much faster `catch` can make a swing in one step, as a factor.
const MOST_CATCH: f32 = 1.25;
