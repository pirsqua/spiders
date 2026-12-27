//! The only place that creates physics joints, so there's one place to check
//! for determinism traps: never add angle limits here unless they're centered
//! on zero, and never use multibody joints (DESIGN.md section 3).

use crate::Vec2;
use rapier2d::prelude::*;

/// Pins two bodies together at their origins. Both can still turn freely, and
/// they don't collide with each other.
pub fn hinge(
    joints: &mut ImpulseJointSet,
    a: RigidBodyHandle,
    b: RigidBodyHandle,
) -> ImpulseJointHandle {
    let hinge = RevoluteJointBuilder::new()
        .local_anchor1(Vec2::ZERO)
        .local_anchor2(Vec2::ZERO)
        .contacts_enabled(false);
    joints.insert(a, b, hinge, true)
}
