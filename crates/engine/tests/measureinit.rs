//! MEASUREINIT: the units of a new drawing made without a template (issue #1182). It is a profile
//! setting, so a metric choice survives restarts; an explicit `metric` or template still wins.
//! craneye: Craneye CAD starts metric (MEASUREINIT 1): lift objects are drawn in metres, and an
//! inch drawing showed a default crane at 1,600 units in a 12-unit view.

use cadcraft_engine::Session;
use serde_json::json;

fn var(s: &mut Session, name: &str) -> serde_json::Value {
    s.execute("getvar", &json!({ "name": name })).unwrap()["value"].clone()
}

// craneye: was `imperial_by_default` (MEASUREINIT 0, INSUNITS 1).
#[test]
fn metric_by_default() {
    let mut s = Session::empty();
    assert_eq!(var(&mut s, "MEASUREINIT"), json!(1));
    s.execute("new", &json!({})).unwrap();
    assert_eq!(var(&mut s, "INSUNITS"), json!(4));
    assert_eq!(var(&mut s, "MEASUREMENT"), json!(1));
    assert_eq!(var(&mut s, "DIMSTYLE"), json!("ISO-25"));
    // Imperial is still one explicit choice away.
    s.execute("new", &json!({ "metric": false })).unwrap();
    assert_eq!(var(&mut s, "INSUNITS"), json!(1));
    s.execute("options", &json!({ "MEASUREINIT": 0 })).unwrap();
    s.execute("new", &json!({})).unwrap();
    assert_eq!(var(&mut s, "INSUNITS"), json!(1));
}

// craneye: a drawing that is opened keeps its own units, whatever a new drawing would get.
#[test]
fn an_opened_imperial_drawing_stays_imperial() {
    use cadcraft_engine::cmd::file::{IoHooks, set_io};
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    let mut s = Session::empty();
    s.execute("new", &json!({ "metric": false })).unwrap();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let data = s.execute("document.bytes", &json!({ "format": "dxf" })).unwrap()["data"].as_str().unwrap().to_string();
    let mut fresh = Session::empty();
    assert_eq!(var(&mut fresh, "MEASUREINIT"), json!(1));
    fresh.execute("open", &json!({ "data": data, "name": "inches.dxf" })).unwrap();
    assert_eq!(var(&mut fresh, "INSUNITS"), json!(1));
    assert_eq!(var(&mut fresh, "MEASUREMENT"), json!(0));
}

#[test]
fn new_follows_measureinit() {
    let mut s = Session::empty();
    s.execute("options", &json!({ "MEASUREINIT": 1 })).unwrap();
    s.execute("new", &json!({})).unwrap();
    assert_eq!(var(&mut s, "INSUNITS"), json!(4));
    assert_eq!(var(&mut s, "MEASUREMENT"), json!(1));
    assert_eq!(var(&mut s, "DIMSTYLE"), json!("ISO-25"));
    // An explicit choice still wins.
    s.execute("new", &json!({ "metric": false })).unwrap();
    assert_eq!(var(&mut s, "INSUNITS"), json!(1));
}

#[test]
fn only_zero_or_one() {
    let mut s = Session::empty();
    let default = var(&mut s, "MEASUREINIT"); // craneye: the default is 1, not 0
    for bad in [json!(2), json!(-1), json!("metric")] {
        assert!(s.execute("options", &json!({ "MEASUREINIT": bad })).is_err(), "{bad}");
    }
    assert_eq!(var(&mut s, "MEASUREINIT"), default); // craneye: unchanged, whatever the default
}

#[test]
fn kept_in_the_profile() {
    let mut s = Session::empty();
    // craneye: the saved choice is the one that is not the default (was 1).
    s.execute("options", &json!({ "MEASUREINIT": 0 })).unwrap();
    let saved = cadcraft_engine::cmd::options::profile(&s);
    assert_eq!(saved["MEASUREINIT"], json!(0));
    let mut restarted = Session::empty();
    cadcraft_engine::cmd::options::restore(&mut restarted, &saved);
    assert_eq!(var(&mut restarted, "MEASUREINIT"), json!(0));
}
