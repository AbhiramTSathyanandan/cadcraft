//! The poses every crane type is drawn in, shared by the snapshots and the lift engineer's review
//! sheet (Task 4.10a).

use cadcraft_lift::{CraneType, JibKind, JibParams, LiftKind, LiftParams, OutriggerPosition, View, limits};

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
        // A pick-and-carry does not slew and its default boom is already at 30°: it shows its
        // articulation instead, with the boom low.
        if t == CraneType::PickAndCarry {
            c.chassis.articulation_deg = 30.0;
            c.boom.angle_deg = 15.0;
        }
        if cadcraft_lift::limits(t).outriggers.contains(&OutriggerPosition::Half) {
            c.outriggers.position = OutriggerPosition::Half;
        }
    }
    p
}

/// A pose that shows what is particular to the type; the four ported types, drawn as the ERP's
/// sheet draws them, take the second pose.
pub fn third_pose(t: CraneType, v: View) -> LiftParams {
    let mut p = LiftParams::default_for(t, v);
    let LiftKind::Crane(c) = &mut p.kind else { return p };
    let l = limits(t);
    match t {
        // Boom high and long, the swing-away jib on, outriggers full out on mats, slewed across
        // the truck in plan.
        CraneType::TruckMounted => {
            c.boom.angle_deg = 75.0;
            c.boom.sections = 6;
            c.jib = Some(JibParams { kind: JibKind::SwingAway, length_m: l.jib_length.def, offset_deg: l.jib_offset.def });
            c.outriggers.position = OutriggerPosition::Full;
            c.outriggers.mats = true;
            c.slew_deg = if v == View::Plan { 90.0 } else { 0.0 };
        }
        // Boom high and fully telescoped with the swing-away jib, outriggers full out on mats.
        CraneType::RoughTerrain => {
            c.boom.angle_deg = 70.0;
            c.boom.sections = l.boom_sections.max;
            c.jib = Some(JibParams { kind: JibKind::SwingAway, length_m: l.jib_length.def, offset_deg: l.jib_offset.def });
            c.outriggers.position = OutriggerPosition::Full;
            c.outriggers.mats = true;
        }
        // Legs half out on mats, the boom high and at full length with the fly jib on.
        CraneType::MiniSpider => {
            c.outriggers.position = OutriggerPosition::Half;
            c.outriggers.mats = true;
            c.boom.angle_deg = 75.0;
            // The cited model's published maximum (Unic URW-295, 8.65 m), not the type's
            // provisional upper bound.
            c.boom.length_m = 8.65;
            c.jib = Some(JibParams { kind: JibKind::FixedFly, length_m: l.jib_length.def, offset_deg: l.jib_offset.def });
        }
        // Articulated in plan with the boom high and long; in elevation travelling, boom down.
        CraneType::PickAndCarry => {
            // The cited model's published maximum (Franna AT-15, 13.85 m).
            c.boom.length_m = 13.85;
            if v == View::Plan {
                c.chassis.articulation_deg = -30.0;
                c.boom.angle_deg = 50.0;
            } else {
                c.boom.angle_deg = 0.0;
            }
        }
        // The trolley near the tip, the counter-jib at full reach with all its ballast, slewed
        // round so the counter-jib faces forward.
        CraneType::Tower => {
            c.boom.trolley_m = c.boom.length_m - 3.0;
            c.counterweight.counter_jib_m = l.counter_jib.max;
            c.counterweight.slabs = l.slabs.max;
            c.slew_deg = if v == View::Plan { 135.0 } else { 180.0 };
        }
        // Working: the jib luffed to its top, the trolley out near the tip, outriggers full out on
        // mats, slewed across the carrier in plan.
        CraneType::MobileTower => {
            c.boom.angle_deg = l.boom_angle.max;
            c.boom.trolley_m = c.boom.length_m - 4.0;
            c.outriggers.position = OutriggerPosition::Full;
            c.outriggers.mats = true;
            c.slew_deg = if v == View::Plan { 90.0 } else { 0.0 };
        }
        _ => return second_pose(t, v),
    }
    p
}
