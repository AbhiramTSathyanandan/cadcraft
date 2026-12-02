//! The poses every crane type is drawn in, shared by the snapshots and the lift engineer's review
//! sheet (Task 4.10a).

use cadcraft_lift::{CraneType, LiftKind, LiftParams, OutriggerPosition, View};

/// The type's defaults.
pub fn default_pose(t: CraneType, v: View) -> LiftParams {
    LiftParams::default_for(t, v)
}

/// Boom angle 30°, slew 180°, outriggers half out where the type has them.
pub fn second_pose(t: CraneType, v: View) -> LiftParams {
    let mut p = LiftParams::default_for(t, v);
    if let LiftKind::Crane(c) = &mut p.kind {
        c.boom.angle_deg = 30.0;
        c.slew_deg = 180.0;
        if cadcraft_lift::limits(t).outriggers.contains(&OutriggerPosition::Half) {
            c.outriggers.position = OutriggerPosition::Half;
        }
    }
    p
}

/// A pose that shows what is particular to the type; each type task fills in its own. Until
/// then, the second pose.
pub fn third_pose(t: CraneType, v: View) -> LiftParams {
    second_pose(t, v)
}
