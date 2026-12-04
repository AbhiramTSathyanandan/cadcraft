//! The lift tool groups, drawn at the top of the Drafting tool set ahead of Draw: one button per
//! `lift.place.<kind>` command. Same shape as `palettes::DRAFTING`: (group, large tools, small
//! tools), each tool (icon, command id, tooltip). The tooltips are the commands' labels.
//!
//! The ten cranes are large buttons; the part, rigging, load and site tools are small ones, one
//! row per group, so Draw stays within the first screen of the tool set.
//!
//! Booms and jibs and Counterweights act on one crane (the selected one, or one picked). Attach
//! and Detach join Rigging and Loads with their commands (Task 3.4).
//!
//! The lift plan group (lift dimensions and Clearance, [`LIFT_PLAN`]) is the exception: it comes
//! after the drafting groups, at the end of the Drafting tool set.

use cadcraft_doc::lift::{CraneType, JibKind, LoadShape, RiggingKind, SiteKind, SuperliftKind};

use crate::icons::Icon;
use crate::icons::lift_icons::{DimWhat, LiftIcon, UnderlayIcon, ZoneKind};

type Tool = (Icon, &'static str, &'static str);

const fn crane(t: CraneType) -> Icon {
    Icon::Lift(LiftIcon::Crane(t))
}

const fn part(i: LiftIcon) -> Icon {
    Icon::Lift(i)
}

const fn load(s: LoadShape) -> Icon {
    Icon::Lift(LiftIcon::Load(s))
}

const fn rigging(k: RiggingKind) -> Icon {
    Icon::Lift(LiftIcon::Rigging(k))
}

const fn site(k: SiteKind) -> Icon {
    Icon::Lift(LiftIcon::Site(k))
}

pub const LIFT: &[(&str, &[Tool], &[Tool])] = &[
    (
        "Cranes",
        &[
            (crane(CraneType::AllTerrain), "lift.place.all_terrain", "All-terrain crane"),
            (crane(CraneType::RoughTerrain), "lift.place.rough_terrain", "Rough-terrain crane"),
            (crane(CraneType::TruckMounted), "lift.place.truck_mounted", "Truck-mounted crane"),
            (crane(CraneType::CrawlerLattice), "lift.place.crawler_lattice", "Crawler crane, lattice boom"),
            (crane(CraneType::CrawlerTelescopic), "lift.place.crawler_telescopic", "Crawler crane, telescopic boom"),
            (crane(CraneType::WheeledLattice), "lift.place.wheeled_lattice", "Wheeled lattice-boom crane"),
            (crane(CraneType::Tower), "lift.place.tower", "Tower crane"),
            (crane(CraneType::MobileTower), "lift.place.mobile_tower", "Mobile tower crane"),
            (crane(CraneType::MiniSpider), "lift.place.mini_spider", "Mini crawler (spider) crane"),
            (crane(CraneType::PickAndCarry), "lift.place.pick_and_carry", "Pick-and-carry crane"),
        ],
        &[],
    ),
    (
        "Booms and jibs",
        &[],
        &[
            (part(LiftIcon::Jib(JibKind::FixedFly)), "lift.jib.fixed_fly", "Fixed fly jib"),
            (part(LiftIcon::Jib(JibKind::Luffing)), "lift.jib.luffing", "Luffing jib"),
            (part(LiftIcon::Jib(JibKind::SwingAway)), "lift.jib.swing_away", "Swing-away jib"),
            (part(LiftIcon::JibRemove), "lift.jib.remove", "Remove jib"),
            (part(LiftIcon::BoomExtend), "lift.boom.extend", "Add a boom section"),
            (part(LiftIcon::BoomRetract), "lift.boom.retract", "Remove a boom section"),
        ],
    ),
    (
        "Counterweights",
        &[],
        &[
            (part(LiftIcon::SlabAdd), "lift.counterweight.add", "Add a counterweight slab"),
            (part(LiftIcon::SlabRemove), "lift.counterweight.remove", "Remove a counterweight slab"),
            (part(LiftIcon::Carbody), "lift.counterweight.carbody", "Carbody counterweight on or off"),
            (part(LiftIcon::Superlift(SuperliftKind::Tray)), "lift.superlift.tray", "Superlift with tray"),
            (part(LiftIcon::Superlift(SuperliftKind::Wagon)), "lift.superlift.wagon", "Superlift with wagon"),
            (part(LiftIcon::SuperliftRemove), "lift.superlift.remove", "Remove superlift"),
        ],
    ),
    (
        "Rigging",
        &[],
        &[
            (rigging(RiggingKind::Sling2Leg), "lift.place.rigging.sling_2_leg", "Two-leg sling"),
            (rigging(RiggingKind::Sling4Leg), "lift.place.rigging.sling_4_leg", "Four-leg sling"),
            (rigging(RiggingKind::Shackle), "lift.place.rigging.shackle", "Shackle"),
            (rigging(RiggingKind::SpreaderBeam), "lift.place.rigging.spreader_beam", "Spreader beam"),
            (rigging(RiggingKind::LiftingBeam), "lift.place.rigging.lifting_beam", "Lifting beam"),
            (part(LiftIcon::Rig), "lift.rig", "Rig a load"),
        ],
    ),
    (
        "Loads",
        &[],
        &[
            (load(LoadShape::Box), "lift.place.load.box", "Box load"),
            (load(LoadShape::VesselHorizontal), "lift.place.load.vessel_horizontal", "Horizontal vessel"),
            (load(LoadShape::VesselVertical), "lift.place.load.vessel_vertical", "Vertical vessel"),
            (load(LoadShape::Beam), "lift.place.load.beam", "Beam"),
            (load(LoadShape::Module), "lift.place.load.module", "Module"),
        ],
    ),
    (
        "Site",
        &[],
        &[
            (site(SiteKind::Building), "lift.place.site.building", "Building"),
            (site(SiteKind::PipeRack), "lift.place.site.pipe_rack", "Pipe rack"),
            (site(SiteKind::Tank), "lift.place.site.tank", "Tank"),
            (site(SiteKind::Fence), "lift.place.site.fence", "Fence"),
            (site(SiteKind::Road), "lift.place.site.road", "Road"),
            (site(SiteKind::GroundLine), "lift.place.site.ground_line", "Ground line"),
            (part(LiftIcon::Zone(ZoneKind::Swing)), "lift.zone.swing", "Swing zone (does not follow later edits)"),
            (part(LiftIcon::Zone(ZoneKind::Exclusion)), "lift.zone.exclusion", "Exclusion zone (does not follow later edits)"),
            (part(LiftIcon::Underlay(UnderlayIcon::Plan)), "lift.underlay", "Site plan underlay"),
            (part(LiftIcon::Underlay(UnderlayIcon::Image)), "lift.underlay.image", "Site plan image (desktop only)"),
            (part(LiftIcon::Underlay(UnderlayIcon::Reference)), "lift.underlay.xref", "Site plan reference (desktop only)"),
        ],
    ),
];

/// The lift plan group (lift dimensions, Clearance and the title blocks), drawn after the drafting groups at the
/// end of the Drafting tool set, so the drafting tools stay within its first screen.
pub const LIFT_PLAN: &[(&str, &[Tool], &[Tool])] = &[(
    "Lift plan",
    &[],
    &[
        (part(LiftIcon::Dim(DimWhat::Radius)), "lift.dim.radius", "Radius dimension (does not follow later edits)"),
        (part(LiftIcon::Dim(DimWhat::BoomLength)), "lift.dim.boom_length", "Boom length dimension (does not follow later edits)"),
        (part(LiftIcon::Dim(DimWhat::BoomAngle)), "lift.dim.boom_angle", "Boom angle dimension (does not follow later edits)"),
        (part(LiftIcon::Dim(DimWhat::JibAngle)), "lift.dim.jib_angle", "Jib angle dimension (does not follow later edits)"),
        (part(LiftIcon::Dim(DimWhat::HookHeight)), "lift.dim.hook_height", "Hook height dimension (does not follow later edits)"),
        (part(LiftIcon::Dim(DimWhat::TailSwing)), "lift.dim.tail_swing", "Tail swing dimension (does not follow later edits)"),
        (part(LiftIcon::Clearance), "dimaligned", "Clearance (an aligned dimension between two points)"),
        (part(LiftIcon::TitleBlock(false)), "lift.titleblock.a3", "Title block A3"),
        (part(LiftIcon::TitleBlock(true)), "lift.titleblock.a1", "Title block A1"),
        (part(LiftIcon::Checks), "lift.plan.checks.show", "Show Lift Plan Checks"),
        (part(LiftIcon::ImportPlan), "lift.plan.import", "Import Lift Plan"),
    ],
)];

/// The icon on a lift group's header (a representative member); `None` for every other group,
/// whose header stays as it was.
pub fn group_icon(name: &str) -> Option<Icon> {
    match name {
        "Cranes" => Some(crane(CraneType::AllTerrain)),
        "Booms and jibs" => Some(part(LiftIcon::Jib(JibKind::FixedFly))),
        "Counterweights" => Some(part(LiftIcon::SlabAdd)),
        "Rigging" => Some(rigging(RiggingKind::Sling2Leg)),
        "Loads" => Some(load(LoadShape::Box)),
        "Site" => Some(site(SiteKind::Building)),
        "Lift plan" => Some(part(LiftIcon::Dim(DimWhat::Radius))),
        _ => None,
    }
}

/// Size of a large tool button in a tool-set group, the gap between two, and the indent before
/// the first, as `palettes::toolsets` lays them out.
pub const LARGE_SIZE: f32 = 40.0;
pub const LARGE_GAP: f32 = 8.0;
pub const LARGE_INDENT: f32 = 8.0;

/// How many large tool buttons fit on one row of a group `width` wide (the width available where
/// the row starts): at least one. n buttons take the indent, n sizes and n − 1 gaps, so n fit
/// while `n × (size + gap) <= width − indent + gap`; a hair of slack keeps an exact fit on one row.
pub fn large_per_row(width: f32) -> usize {
    let n = ((width - LARGE_INDENT + LARGE_GAP + 1e-3) / (LARGE_SIZE + LARGE_GAP)).floor();
    if n.is_finite() && n >= 1.0 { n as usize } else { 1 }
}
