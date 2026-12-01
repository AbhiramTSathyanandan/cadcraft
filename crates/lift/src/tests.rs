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
    assert!(tower.hook_drop_m <= tower.chassis.mast_height_m);

    let spider = with_crane(CraneType::MiniSpider, |c| c.outriggers.position = OutriggerPosition::None).clamped();
    assert_eq!(crane(&spider).outriggers.position, OutriggerPosition::Full);

    let crawler = wild(CraneType::CrawlerLattice).clamped();
    assert!(crane(&crawler).counterweight.carbody, "a lattice crawler keeps its carbody weight");
    assert_eq!(crane(&crawler).outriggers.position, OutriggerPosition::None);

    let pc = wild(CraneType::PickAndCarry).clamped();
    assert_eq!(crane(&pc).chassis.articulation_deg, 40.0);
}

#[test]
fn hook_drop_never_exceeds_the_boom_tip_height() {
    for t in CraneType::ALL {
        let p = wild(t).clamped();
        let c = crane(&p);
        let base = if matches!(t, CraneType::Tower | CraneType::MobileTower) { c.chassis.mast_height_m } else { 0.0 };
        let tip = base + c.boom.length_m * c.boom.angle_deg.to_radians().sin();
        assert!(c.hook_drop_m <= tip + 1e-9, "{t:?}");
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
fn other_kinds_are_clamped_and_idempotent() {
    let r = LiftParams {
        version: 1,
        view: View::Plan,
        kind: LiftKind::Rigging(RiggingParams { kind: RiggingKind::Shackle, length_m: -3.0, spread_m: f64::NAN }),
    }
    .clamped();
    let s = LiftParams { version: 1, view: View::Plan, kind: LiftKind::Site(SiteParams { kind: SiteKind::Road, width_m: 1e12, height_m: 0.0 }) }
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
