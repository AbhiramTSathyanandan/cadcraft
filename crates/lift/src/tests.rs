use super::*;

fn crane(p: &LiftParams) -> &CraneParams {
    match &p.kind {
        LiftKind::Crane(c) => c,
        other => panic!("not a crane: {other:?}"),
    }
}

fn with_crane(t: CraneType, edit: impl FnOnce(&mut CraneParams)) -> LiftParams {
    let mut p = LiftParams::default_for(t, View::Elevation);
    if let LiftKind::Crane(c) = &mut p.kind {
        edit(c);
    }
    p
}

/// A crane with every option switched on and every number wild, to be tidied by `clamped`.
fn wild(t: CraneType) -> LiftParams {
    with_crane(t, |c| {
        c.chassis.length_m = f64::NAN;
        c.chassis.width_m = 1e9;
        c.chassis.axles = 40;
        c.chassis.track_gauge_m = -5.0;
        c.chassis.mast_height_m = f64::INFINITY;
        c.chassis.articulation_deg = 500.0;
        c.outriggers = Outriggers { position: OutriggerPosition::Full, pad_m: 99.0, mats: true };
        c.slew_deg = 725.0;
        c.boom.length_m = 1e6;
        c.boom.angle_deg = 200.0;
        c.boom.sections = 0;
        c.boom.trolley_m = 1e6;
        c.jib = Some(JibParams { kind: JibKind::Luffing, length_m: f64::NAN, offset_deg: 400.0 });
        c.counterweight = CounterweightParams { slabs: 99, carbody: true, counter_jib_m: -1.0 };
        c.superlift = Some(SuperliftParams { kind: SuperliftKind::Wagon, mast_m: 1e9, radius_m: 0.0 });
        c.hook_drop_m = 1e9;
    })
}

#[test]
fn clamped_fixes_out_of_range() {
    let p = with_crane(CraneType::AllTerrain, |c| {
        c.boom.angle_deg = 200.0;
        c.chassis.axles = 0;
    })
    .clamped();
    assert_eq!(crane(&p).boom.angle_deg, limits(CraneType::AllTerrain).boom_angle.max);
    assert_eq!(crane(&p).chassis.axles, 2, "axles 0 rises to the type minimum (at least 1)");

    let p = with_crane(CraneType::AllTerrain, |c| c.chassis.axles = 40).clamped();
    assert_eq!(crane(&p).chassis.axles, limits(CraneType::AllTerrain).axles.max);

    let p = with_crane(CraneType::AllTerrain, |c| {
        c.boom.angle_deg = f64::NAN;
        c.chassis.length_m = f64::INFINITY;
    })
    .clamped();
    assert_eq!(crane(&p).boom.angle_deg, limits(CraneType::AllTerrain).boom_angle.def);
    assert_eq!(crane(&p).chassis.length_m, limits(CraneType::AllTerrain).chassis_length.def);
}

#[test]
fn every_type_has_at_least_one_axle_or_none_by_design() {
    for t in CraneType::ALL {
        let a = limits(t).axles;
        assert!(a.min <= a.def && a.def <= a.max, "{t:?}");
        let tracked = matches!(t, CraneType::CrawlerLattice | CraneType::CrawlerTelescopic | CraneType::MiniSpider | CraneType::Tower);
        assert_eq!(a.max == 0, tracked, "{t:?}: only tracked machines and towers have no axles");
    }
}

#[test]
fn default_for_every_type_and_view_is_already_clamped() {
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            let p = LiftParams::default_for(t, v);
            assert_eq!(p.clone().clamped(), p, "{t:?} {v:?}");
            assert_eq!(p.view, v);
        }
    }
}

#[test]
fn clamped_is_idempotent_for_every_type() {
    for t in CraneType::ALL {
        let once = wild(t).clamped();
        assert_eq!(once.clone().clamped(), once, "{t:?}");
    }
}

#[test]
fn options_a_type_does_not_take_are_removed_or_reset() {
    let rt = wild(CraneType::RoughTerrain).clamped();
    let rt = crane(&rt);
    assert_eq!(rt.superlift, None);
    assert_eq!(rt.jib.map(|j| j.kind), Some(JibKind::SwingAway));
    assert!(!rt.counterweight.carbody);
    assert_eq!(rt.counterweight.slabs, 1);
    assert_eq!(rt.chassis.axles, 2);

    let tower = wild(CraneType::Tower).clamped();
    let tower = crane(&tower);
    assert_eq!(tower.jib, None);
    assert_eq!(tower.boom.angle_deg, 0.0);
    assert_eq!(tower.outriggers.position, OutriggerPosition::None);
    assert!(!tower.outriggers.mats);
    assert!(tower.boom.trolley_m <= tower.boom.length_m, "the trolley stays on the jib");
    // The hook may go down to the ground and no further (Phase 4): the drop stops at the hang point.
    assert!(tower.hook_drop_m <= crate::recipe::hang_height(tower) + 1e-9);

    let spider = with_crane(CraneType::MiniSpider, |c| c.outriggers.position = OutriggerPosition::None).clamped();
    assert_eq!(crane(&spider).outriggers.position, OutriggerPosition::Full);

    let crawler = wild(CraneType::CrawlerLattice).clamped();
    assert!(crane(&crawler).counterweight.carbody, "a lattice crawler keeps its carbody weight");
    assert_eq!(crane(&crawler).outriggers.position, OutriggerPosition::None);

    let pc = wild(CraneType::PickAndCarry).clamped();
    assert_eq!(crane(&pc).chassis.articulation_deg, 40.0);
    assert_eq!(crane(&pc).slew_deg, 0.0, "a pick-and-carry does not slew (Task 4.6)");
}

#[test]
fn hook_drop_never_puts_the_hook_below_ground() {
    for t in CraneType::ALL {
        let p = wild(t).clamped();
        let c = crane(&p);
        // The drop is held to the hang point's height (Phase 4, Open question 2): the hook may
        // reach the ground and no lower.
        assert!(c.hook_drop_m <= crate::recipe::hang_height(c) + 1e-9, "{t:?}");
        let deepest = with_crane(t, |c| c.hook_drop_m = f64::MAX).clamped();
        let hook = crate::anchors(&deepest).hook;
        assert!(hook.y.abs() < 1e-9, "{t:?}: the hook stops at {} above the ground", hook.y);
    }
}

#[test]
fn load_label_is_capped_and_never_interpreted() {
    let long = "é".repeat(500);
    let l = LoadParams { label: long, width_m: f64::NAN, ..LoadParams::default() }.clamped();
    assert_eq!(l.label.chars().count(), 200);
    assert_eq!(l.width_m, LoadParams::default().width_m);
    let kept = LoadParams { label: "42 t".into(), ..LoadParams::default() }.clamped();
    assert_eq!(kept.label, "42 t");
}

#[test]
fn label_clamp_is_idempotent_and_keeps_the_text() {
    let edge = format!("{} \n", "a".repeat(199));
    for label in [edge.as_str(), "\t12.5 t\n", "Approx. 40 T", "١٢٫٥ ط", "  ", "1e400"] {
        let once = LoadParams { label: label.into(), ..LoadParams::default() }.clamped();
        assert_eq!(once.clone().clamped(), once, "{label:?}");
        assert!(!once.label.chars().any(char::is_control), "{label:?}");
        // Only control characters and the ends change: the rest is the label as typed.
        assert!(label.replace(|c: char| c.is_control(), " ").contains(&once.label), "{label:?} → {:?}", once.label);
    }
}

#[test]
fn unknown_rigging_fields_are_ignored_on_read() {
    let r: RiggingParams =
        serde_json::from_str(r#"{"kind":"spreaderBeam","lengthM":3.0,"spreadM":4.0,"dropM":1.5,"futureField":[1,2],"another":"x"}"#).unwrap();
    assert_eq!((r.kind, r.spread_m, r.drop_m), (RiggingKind::SpreaderBeam, 4.0, Some(1.5)));
}

#[test]
fn other_kinds_are_clamped_and_idempotent() {
    let r = LiftParams {
        version: 1,
        view: View::Plan,
        kind: LiftKind::Rigging(RiggingParams { kind: RiggingKind::Shackle, length_m: -3.0, spread_m: f64::NAN, ..RiggingParams::default() }),
    }
    .clamped();
    let s = LiftParams {
        version: 1,
        view: View::Plan,
        kind: LiftKind::Site(SiteParams { kind: SiteKind::Road, width_m: 1e12, height_m: 0.0, ..SiteParams::default() }),
    }
    .clamped();
    for p in [r, s] {
        assert_eq!(p.clone().clamped(), p);
    }
}

#[test]
fn serde_round_trip() {
    let mut all = vec![
        LiftParams { version: 1, view: View::Plan, kind: LiftKind::Load(LoadParams { label: "x".into(), ..LoadParams::default() }) },
        LiftParams { version: 1, view: View::Elevation, kind: LiftKind::Rigging(RiggingParams::default()) },
        LiftParams { version: 1, view: View::Elevation, kind: LiftKind::Site(SiteParams::default()) },
    ];
    for t in CraneType::ALL {
        all.push(wild(t).clamped());
    }
    for p in all {
        let json = serde_json::to_string(&p).unwrap();
        let back: LiftParams = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p, "{json}");
    }
}

#[test]
fn wire_names_are_camel_case() {
    let json = serde_json::to_value(LiftParams::default_for(CraneType::CrawlerLattice, View::Plan)).unwrap();
    assert_eq!(json["view"], "plan");
    assert_eq!(json["kind"]["type"], "crane");
    assert_eq!(json["kind"]["craneType"], "crawlerLattice");
    assert!(json["kind"]["hookDropM"].is_number());
}

#[test]
fn unknown_version_is_rejected_not_guessed() {
    let mut json = serde_json::to_value(LiftParams::default_for(CraneType::Tower, View::Elevation)).unwrap();
    for v in [0, 2, 99] {
        json["version"] = v.into();
        assert!(serde_json::from_value::<LiftParams>(json.clone()).is_err(), "version {v}");
    }
    json.as_object_mut().unwrap().remove("version");
    assert!(serde_json::from_value::<LiftParams>(json).is_err(), "a missing version is not guessed either");
}

#[test]
fn unknown_fields_are_ignored_and_missing_ones_default() {
    let json = r#"{"version":1,"view":"plan","future":true,
        "kind":{"type":"crane","craneType":"tower","extra":1,"boom":{"lengthM":60}}}"#;
    let p: LiftParams = serde_json::from_str(json).unwrap();
    let c = crane(&p);
    assert_eq!(c.crane_type, CraneType::Tower);
    assert_eq!(c.boom.length_m, 60.0);
    assert_eq!(c.jib, None);
    assert_eq!(p.clone().clamped().view, View::Plan);
}

#[test]
fn missing_fields_take_the_crane_types_defaults() {
    for t in CraneType::ALL {
        let json = serde_json::json!({"version": 1, "view": "plan", "kind": {"type": "crane", "craneType": t}});
        let p: LiftParams = serde_json::from_value(json).unwrap();
        assert_eq!(crane(&p), &CraneParams::default_for(t), "{t:?}");
    }
    // A partly given group keeps the type's defaults for what it omits.
    let json = r#"{"version":1,"view":"plan","kind":{"type":"crane","craneType":"tower","boom":{"lengthM":60}}}"#;
    let p: LiftParams = serde_json::from_str(json).unwrap();
    let want = CraneParams::default_for(CraneType::Tower);
    assert_eq!(crane(&p).boom.length_m, 60.0);
    assert_eq!(crane(&p).boom.trolley_m, want.boom.trolley_m);
    assert_eq!(crane(&p).chassis, want.chassis);
    assert_eq!(crane(&p).counterweight, want.counterweight);
    // A bare jib or superlift takes the table's defaults for this type.
    let json = r#"{"version":1,"view":"plan","kind":{"type":"crane","craneType":"allTerrain","jib":{},"superlift":{}}}"#;
    let p: LiftParams = serde_json::from_str(json).unwrap();
    let l = limits(CraneType::AllTerrain);
    assert_eq!(crane(&p).jib.map(|j| j.length_m), Some(l.jib_length.def));
    assert_eq!(crane(&p).superlift.map(|s| s.mast_m), Some(l.superlift_mast.def));
}

#[test]
fn slew_wraps_into_zero_to_360_and_stays_idempotent() {
    for s in [-1e-20, -1e-300, -0.0, 360.0, -360.0, 725.0, -725.5, 359.999_999_999_999_9, f64::NAN, f64::INFINITY] {
        let once = with_crane(CraneType::AllTerrain, |c| c.slew_deg = s).clamped();
        let a = crane(&once).slew_deg;
        assert!((0.0..360.0).contains(&a), "{s}: {a}");
        assert_eq!(once.clone().clamped(), once, "slew {s}");
    }
}

/// What the addendum table allows, written out here and not read back from `limits()`.
struct Rule {
    t: CraneType,
    axles: (u32, u32),
    jibs: &'static [JibKind],
    superlift: bool,
    outriggers: &'static [OutriggerPosition],
    slabs_cap: Option<(u32, u32)>,
    carbody: bool,
    max_angle: f64,
}

#[test]
fn every_type_obeys_the_addendum_table() {
    use CraneType::*;
    use JibKind::{FixedFly, Luffing, SwingAway};
    use OutriggerPosition as O;
    let all_o: &[O] = &[O::None, O::Retracted, O::Half, O::Full];
    let rules = [
        Rule {
            t: AllTerrain,
            axles: (2, 9),
            jibs: &[FixedFly, SwingAway, Luffing],
            superlift: true,
            outriggers: all_o,
            slabs_cap: None,
            carbody: false,
            max_angle: 88.0,
        },
        Rule {
            t: RoughTerrain,
            axles: (2, 2),
            jibs: &[SwingAway],
            superlift: false,
            outriggers: all_o,
            slabs_cap: Some((1, 1)),
            carbody: false,
            max_angle: 85.0,
        },
        Rule {
            t: TruckMounted,
            axles: (2, 5),
            jibs: &[SwingAway],
            superlift: false,
            outriggers: all_o,
            slabs_cap: Some((0, 2)),
            carbody: false,
            max_angle: 85.0,
        },
        Rule {
            t: CrawlerLattice,
            axles: (0, 0),
            jibs: &[FixedFly, Luffing],
            superlift: true,
            outriggers: &[O::None],
            slabs_cap: None,
            carbody: true,
            max_angle: 88.0,
        },
        Rule {
            t: CrawlerTelescopic,
            axles: (0, 0),
            jibs: &[SwingAway],
            superlift: false,
            outriggers: &[O::None],
            slabs_cap: None,
            carbody: false,
            max_angle: 88.0,
        },
        Rule {
            t: WheeledLattice,
            axles: (4, 9),
            jibs: &[FixedFly, Luffing],
            superlift: true,
            outriggers: all_o,
            slabs_cap: None,
            carbody: false,
            max_angle: 88.0,
        },
        Rule { t: Tower, axles: (0, 0), jibs: &[], superlift: false, outriggers: &[O::None], slabs_cap: None, carbody: false, max_angle: 0.0 },
        Rule { t: MobileTower, axles: (3, 6), jibs: &[], superlift: false, outriggers: all_o, slabs_cap: None, carbody: false, max_angle: 30.0 },
        Rule {
            t: MiniSpider,
            axles: (0, 0),
            jibs: &[FixedFly],
            superlift: false,
            outriggers: &[O::Full, O::Half, O::Retracted],
            slabs_cap: Some((0, 0)),
            carbody: false,
            max_angle: 85.0,
        },
        Rule {
            t: PickAndCarry,
            axles: (2, 2),
            jibs: &[],
            superlift: false,
            outriggers: &[O::None],
            slabs_cap: Some((1, 1)),
            carbody: false,
            max_angle: 60.0,
        },
    ];
    assert_eq!(rules.len(), CraneType::ALL.len());
    for r in &rules {
        let t = r.t;
        let c = |p: LiftParams| crane(&p.clamped()).clone();
        assert_eq!(c(with_crane(t, |c| c.chassis.axles = 0)).chassis.axles, r.axles.0, "{t:?} min axles");
        assert_eq!(c(with_crane(t, |c| c.chassis.axles = 40)).chassis.axles, r.axles.1, "{t:?} max axles");
        let a = c(with_crane(t, |c| c.boom.angle_deg = 200.0)).boom.angle_deg;
        assert_eq!(a, r.max_angle, "{t:?} max boom angle");
        for kind in [FixedFly, SwingAway, Luffing] {
            let jib = c(with_crane(t, |c| c.jib = Some(JibParams { kind, length_m: 10.0, offset_deg: 0.0 }))).jib;
            match (r.jibs.first(), jib) {
                (None, j) => assert_eq!(j, None, "{t:?} takes no jib"),
                (Some(_), None) => panic!("{t:?} lost its jib"),
                (Some(first), Some(j)) => {
                    let want = if r.jibs.contains(&kind) { kind } else { *first };
                    assert_eq!(j.kind, want, "{t:?} jib {kind:?}");
                }
            }
        }
        let sl = c(with_crane(t, |c| c.superlift = Some(SuperliftParams { kind: SuperliftKind::Tray, mast_m: 10.0, radius_m: 10.0 }))).superlift;
        assert_eq!(sl.is_some(), r.superlift, "{t:?} superlift");
        for pos in all_o {
            let got = c(with_crane(t, |c| c.outriggers.position = *pos)).outriggers.position;
            let want = if r.outriggers.contains(pos) { *pos } else { r.outriggers[0] };
            assert_eq!(got, want, "{t:?} outriggers {pos:?}");
        }
        for slabs in [0, 1, 99] {
            let got = c(with_crane(t, |c| c.counterweight.slabs = slabs)).counterweight.slabs;
            if let Some((lo, hi)) = r.slabs_cap {
                assert!((lo..=hi).contains(&got), "{t:?} slabs {slabs} -> {got}");
            }
        }
        assert_eq!(c(with_crane(t, |c| c.counterweight.carbody = true)).counterweight.carbody, r.carbody, "{t:?} carbody");
    }
}

/// The ERP solves a boom up to 88° (owner ruling 2026-12-03): a steep lattice pose it sends, such
/// as 86.13° on a 126 m crawler lattice boom, is kept exactly; past 88° it is held at 88°.
#[test]
fn a_steep_boom_the_erp_solves_is_kept_and_past_88_degrees_clamps() {
    use CraneType::*;
    for t in [AllTerrain, CrawlerTelescopic, CrawlerLattice, WheeledLattice] {
        let at = |deg: f64, len: f64| {
            let p = with_crane(t, |c| {
                c.boom.length_m = len;
                c.boom.angle_deg = deg;
            })
            .clamped();
            crane(&p).boom.angle_deg
        };
        let len = limits(t).boom_length.max.min(126.0);
        assert_eq!(at(86.13, len), 86.13, "{t:?}: 86.13° was not kept");
        assert_eq!(at(88.0, len), 88.0, "{t:?}: 88° was not kept");
        assert_eq!(at(88.01, len), 88.0, "{t:?}: 88.01° was not held at 88°");
    }
}
