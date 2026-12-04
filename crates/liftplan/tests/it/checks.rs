use cadcraft_liftplan::checks::{Footprint, Member, angles_differ, clearance_over, lengths_differ};

#[test]
fn lengths_agree_within_the_larger_of_the_two_tolerances() {
    assert!(!lengths_differ(10.0, 10.04));
    assert!(lengths_differ(10.0, 10.2));
    // A long length gets the relative allowance, a short one the absolute.
    assert!(!lengths_differ(100.0, 100.4));
    assert!(lengths_differ(1.0, 1.1));
}

#[test]
fn angles_are_compared_round_the_circle() {
    assert!(!angles_differ(359.9, 0.0));
    assert!(angles_differ(10.0, 10.5));
}

#[test]
fn a_member_over_a_box_reports_how_far_above_or_through_it() {
    let f = Footprint { centre: [10.0, 0.0], along_m: 4.0, across_m: 4.0, rotation_deg: 0.0 };
    let m = Member { from: [0.0, 0.0], to: [20.0, 0.0], from_height_m: 10.0, to_height_m: 10.0 };
    let (c, at) = clearance_over(&m, &f, 12.0).unwrap();
    assert!(c < 0.0 && (8.0..=12.0).contains(&at[0]));
    assert!(clearance_over(&m, &f, 5.0).unwrap().0 > 0.0);
    let away = Member { from: [0.0, 10.0], to: [20.0, 10.0], ..m };
    assert!(clearance_over(&away, &f, 12.0).is_none());
}

#[test]
fn footprints_overlap_when_they_touch_or_cross_and_not_when_apart() {
    let a = Footprint { centre: [0.0, 0.0], along_m: 2.0, across_m: 1.0, rotation_deg: 0.0 };
    let crossing = Footprint { centre: [0.0, 0.0], along_m: 2.0, across_m: 1.0, rotation_deg: 90.0 };
    let apart = Footprint { centre: [5.0, 0.0], ..a };
    assert!(a.overlaps(&crossing));
    assert!(!a.overlaps(&apart));
}
