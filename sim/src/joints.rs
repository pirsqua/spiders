//! The only place that creates physics joints, so there's one place to check
//! for determinism traps. Never use multibody joints (DESIGN.md section 3).

use crate::{Vec2, math};
use rapier2d::prelude::*;

/// Pins two bodies together at their origins. Both can still turn freely, and
/// they don't collide with each other.
pub fn hinge(
    joints: &mut ImpulseJointSet,
    a: RigidBodyHandle,
    b: RigidBodyHandle,
) -> ImpulseJointHandle {
    joints.insert(a, b, free_hinge(), true)
}

fn free_hinge() -> RevoluteJointBuilder {
    RevoluteJointBuilder::new()
        .local_anchor1(Vec2::ZERO)
        .local_anchor2(Vec2::ZERO)
        .contacts_enabled(false)
}

/// How far the second body of a hinge may turn, seen from the first one.
///
/// Rapier takes the sine of the middle of a range, and it takes it from the
/// operating system, so machines would drift apart. Here the hinge itself is
/// turned to the middle instead, with our own sine. The range that Rapier sees
/// is then centered on zero, whose sine is zero everywhere.
#[cfg_attr(not(test), expect(dead_code, reason = "nothing in the game has a limited hinge yet"))]
#[derive(Copy, Clone, Debug)]
pub struct Range {
    middle: f32,
    half: f32,
}

#[cfg_attr(not(test), expect(dead_code, reason = "nothing in the game has a limited hinge yet"))]
impl Range {
    /// Any two angles in radians, up to a full turn apart.
    pub fn new(from: f32, to: f32) -> Self {
        Range { middle: (from + to) / 2.0, half: (to - from) / 2.0 }
    }

    /// A motor on a limited hinge counts from the middle of the range. This is
    /// what to give it so that the second body turns to `angle`.
    pub fn motor_target(self, angle: f32) -> f32 {
        angle - self.middle
    }
}

/// Like [`hinge`], but the second body can only turn within `range`.
#[cfg_attr(not(test), expect(dead_code, reason = "nothing in the game has a limited hinge yet"))]
pub fn limited_hinge(
    joints: &mut ImpulseJointSet,
    a: RigidBodyHandle,
    b: RigidBodyHandle,
    range: Range,
) -> ImpulseJointHandle {
    #[expect(clippy::disallowed_methods, reason = "the one safe place, see Range")]
    let mut hinge = free_hinge().limits([-range.half, range.half]).build();
    hinge.data.local_frame1.rotation = math::rotation_to(math::direction(range.middle));
    joints.insert(a, b, hinge, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Map;
    use crate::world::{Scratch, World};
    use crate::{FRAMES_PER_SECOND, hash};
    use alloc::{format, vec::Vec};

    /// Ranges whose middle has a different sine on different systems. With
    /// Rapier's own limits, each of these made two Linux builds drift apart.
    const TRICKY: [(f32, f32); 6] =
        [(0.007, 1.107), (0.3, 1.4), (0.655, 1.755), (0.92, 2.02), (1.142, 2.242), (1.362, 2.462)];

    /// A body that's held still, or one that moves, with an arm on a hinge.
    struct Arm {
        world: World,
        scratch: Scratch,
        body: RigidBodyHandle,
        arm: RigidBodyHandle,
        hinge: ImpulseJointHandle,
    }

    impl Arm {
        fn new(range: Range, held: bool) -> Self {
            let room = Vec2::new(20.0, 20.0);
            let floor = Default::default();
            let (spawns, solids) = (Vec::new(), Vec::new());
            let (name, good_for, look) = ("test".into(), "".into(), "".into());
            let tunnels = Vec::new();
            let map = Map {
                name,
                good_for,
                look,
                room,
                floor,
                spawns,
                solids,
                lava: Vec::new(),
                tunnels,
            };
            let mut world = World::new(&map);
            let body = if held { RigidBodyBuilder::fixed() } else { RigidBodyBuilder::dynamic() };
            let body = world.bodies.insert(body);
            let ball = ColliderBuilder::ball(0.4).restitution(0.9);
            world.colliders.insert_with_parent(ball, body, &mut world.bodies);
            // The arm starts in the middle, so that it's never outside the range.
            let turn = math::rotation_to(math::direction(range.middle));
            let arm = RigidBodyBuilder::dynamic().pose(Pose::from_parts(Vec2::ZERO, turn));
            let arm = world.bodies.insert(arm);
            let stick = ColliderBuilder::capsule_x(0.7, 0.08).translation(Vec2::new(1.0, 0.0));
            world.colliders.insert_with_parent(stick, arm, &mut world.bodies);
            let hinge = limited_hinge(&mut world.joints, body, arm, range);
            Arm { world, scratch: Scratch::new(), body, arm, hinge }
        }

        fn step(&mut self, torque: f32) {
            let arm = &mut self.world.bodies[self.arm];
            arm.reset_torques(true);
            arm.add_torque(torque, true);
            self.world.step(&mut self.scratch);
        }

        /// How far the arm is turned from the middle of the range.
        fn turned_from_middle(&self, range: Range) -> f32 {
            let pointing = |handle: RigidBodyHandle| {
                let turn = self.world.bodies[handle].rotation();
                Vec2::new(turn.re, turn.im)
            };
            let middle = math::turned(math::direction(range.middle), pointing(self.body));
            math::angle_between(middle, pointing(self.arm))
        }
    }

    #[test]
    fn a_limited_hinge_stops_at_both_ends() {
        for (from, to) in [(0.007, 1.107), (-2.5, -1.0), (2.0, 4.5), (-0.4, 0.4), (0.0, 6.0)] {
            let range = Range::new(from, to);
            for push in [6.0, -6.0] {
                let mut arm = Arm::new(range, true);
                for _ in 0..4 * FRAMES_PER_SECOND {
                    arm.step(push);
                }
                let end = range.half * f32::signum(push);
                let at = arm.turned_from_middle(range);
                assert!((at - end).abs() < 0.05, "{from} to {to}: at {at}, not {end}");
            }
        }
    }

    #[test]
    fn a_motor_on_a_limited_hinge_turns_to_the_right_angle() {
        let range = Range::new(0.5, 2.5);
        // The last two are out of reach, so the arm stops at the nearest end.
        for (target, ends_at) in [(0.8, 0.8), (1.5, 1.5), (2.2, 2.2), (3.0, 2.5), (0.0, 0.5)] {
            let mut arm = Arm::new(range, true);
            let hinge = arm.world.joints.get_mut(arm.hinge, true).unwrap();
            hinge.data.set_motor_position(JointAxis::AngX, range.motor_target(target), 400.0, 80.0);
            for _ in 0..4 * FRAMES_PER_SECOND {
                arm.step(0.0);
            }
            let at = range.middle + arm.turned_from_middle(range);
            assert!((at - ends_at).abs() < 0.05, "asked for {target}: at {at}, not {ends_at}");
        }
    }

    /// The same numbers on every computer, like `sim/tests/same_result.rs`.
    #[test]
    fn limited_hinges_match_the_known_numbers() {
        let mut got = Vec::new();
        for (from, to) in TRICKY {
            let mut arm = Arm::new(Range::new(from, to), false);
            arm.world.bodies[arm.body].set_linvel(Vec2::new(7.0, 4.0), true);
            let mut all = 0u64;
            for frame in 0..1200 {
                arm.step(if frame / 40 % 2 == 0 { 5.0 } else { -5.0 });
                all = all.rotate_left(5) ^ hash::hash_of(&arm.world);
            }
            got.push(format!("{all:016x}"));
        }
        let known = [
            "9f8b16e17cd03a85",
            "13df27d81f82cbfc",
            "41dcac1aa21f0cc6",
            "71692c3d7e379dee",
            "1c2c871119e836d3",
            "248c44b085f9f387",
        ];
        assert_eq!(got, known);
    }
}
