//! `lift.underlay.scale`: scale a site plan brought in under the drawing (a PDF or a DXF/DWG
//! imported into it, an image or a reference attached to it) so that two points on it are a
//! known real distance apart.
//!
//! The objects are scaled about the first point through the registered `scale` command, in the
//! same command (one undo step), by `distanceM` × the drawing's units per metre ÷ the picked
//! distance. The site plan's own text keeps the size it had relative to the plan.

use cadcraft_doc::Handle;
use cadcraft_doc::lift::metres_scale;
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, bad};
use crate::cmd::find_command;
use crate::cmd::machines::{SelOutcome, SelectPhase};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const CMD: &str = "lift.underlay.scale";
/// The scale factors taken: outside them two points were picked on top of each other, or the
/// distance was typed in the wrong unit.
const MIN_FACTOR: f64 = 1e-6;
const MAX_FACTOR: f64 = 1e6;
/// The most objects one call scales (a site plan PDF can hold many thousand).
const MAX_HANDLES: usize = 1_000_000;

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Scale by Two Points", run)
            .params(
                "{handles: [handle], p1: [x, y], p2: [x, y], distanceM} → {factor}: scales the objects about p1 so that p1 and p2 end up \
                 distanceM metres apart in the drawing's units (one undo step). Refused when the points are the same, the distance is \
                 not above 0, or the factor is outside 1e-6 … 1e6. Typed: select objects, two points, then the real distance between \
                 them in metres",
            )
            .interactive(|_| Ok(Box::new(ScaleM::default()))),
    ]
}

fn point_arg(p: &Value, key: &str) -> Result<Vec2> {
    let v = p.get(key).ok_or_else(|| bad(CMD, format!("`{key}` is required")))?;
    match (v.get(0).and_then(Value::as_f64), v.get(1).and_then(Value::as_f64)) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() && x.abs() < 1e12 && y.abs() < 1e12 => Ok(Vec2::new(x, y)),
        _ => Err(bad(CMD, format!("`{key}` must be a point [x, y]"))),
    }
}

fn handles_arg(s: &Session, p: &Value) -> Result<Vec<Handle>> {
    let a = p.get("handles").and_then(Value::as_array).ok_or_else(|| bad(CMD, "`handles` must be a list of handles"))?;
    if a.is_empty() {
        return Err(bad(CMD, "no objects to scale"));
    }
    if a.len() > MAX_HANDLES {
        return Err(bad(CMD, format!("at most {MAX_HANDLES} objects")));
    }
    let d = s.doc()?;
    a.iter()
        .map(|v| {
            v.as_str()
                .and_then(Handle::parse_hex)
                .filter(|h| d.entity(*h).is_some())
                .ok_or_else(|| bad(CMD, format!("{v} is not an object in this drawing")))
        })
        .collect()
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    if !p.is_object() {
        return Err(bad(CMD, "the parameters must be an object"));
    }
    let hs = handles_arg(s, p)?;
    let (p1, p2) = (point_arg(p, "p1")?, point_arg(p, "p2")?);
    let d = p.get("distanceM").and_then(Value::as_f64).ok_or_else(|| bad(CMD, "`distanceM` (the real distance in metres) is required"))?;
    let f = factor(s, p1, p2, d)?;
    scale(s, &hs, p1, f)?;
    Ok(json!({ "factor": f }))
}

/// The factor that makes `p1`–`p2` `metres` long in the drawing's units.
fn factor(s: &Session, p1: Vec2, p2: Vec2, metres: f64) -> Result<f64> {
    if !(metres.is_finite() && metres > 0.0) {
        return Err(bad(CMD, "the real distance must be more than 0 m"));
    }
    let len = p1.dist(p2);
    if !(len.is_finite() && len > 0.0) {
        return Err(bad(CMD, "the two points are the same; pick two points a known distance apart"));
    }
    let k = metres_scale(s.doc()?.header.i64("INSUNITS", 0));
    let f = metres * k / len;
    if !(f.is_finite() && (MIN_FACTOR..=MAX_FACTOR).contains(&f)) {
        return Err(bad(CMD, format!("that would scale the objects by {f:e}; check the points and the distance (in metres)")));
    }
    Ok(f)
}

fn scale(s: &mut Session, hs: &[Handle], base: Vec2, f: f64) -> Result<()> {
    let c = find_command("scale").ok_or_else(|| EngineError::UnknownCommand("scale".into()))?;
    let handles: Vec<String> = hs.iter().map(|h| h.hex()).collect();
    (c.run)(s, &json!({ "handles": handles, "base": [base.x, base.y], "factor": f }))?;
    Ok(())
}

/// Typed: the objects, the two points, then the distance.
#[derive(Default)]
struct ScaleM {
    sel: SelectPhase,
    objs: Vec<Handle>,
    p1: Option<Vec2>,
    p2: Option<Vec2>,
}

impl Interactive for ScaleM {
    fn name(&self) -> &'static str {
        "LIFTUNDERLAYSCALE"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.sel = SelectPhase::begin(s);
        if self.sel.done {
            self.objs = self.sel.picked.clone();
        }
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match (self.objs.is_empty(), self.p1, self.p2) {
            (true, _, _) => self.sel.prompt(),
            (false, None, _) => Prompt::new("First point of a known distance", Accept::POINT),
            (false, Some(a), None) => Prompt { base: Some(a), ..Prompt::new("Second point", Accept::POINT) },
            (false, Some(_), Some(_)) => Prompt::new("Real distance between them (m)", Accept::NUMBER),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if matches!(i, Input::Cancel) {
            return Ok(Step::Cancel);
        }
        if self.objs.is_empty() {
            return match self.sel.feed(s, &i)? {
                SelOutcome::More => Ok(Step::Continue),
                SelOutcome::Done(v) => {
                    self.objs = v;
                    Ok(Step::Continue)
                }
                SelOutcome::Empty => Ok(Step::Cancel),
            };
        }
        let Some(a) = self.p1 else {
            match i {
                Input::Point(p) if p.is_finite() => self.p1 = Some(p),
                Input::Enter => return Ok(Step::Cancel),
                _ => {}
            }
            return Ok(Step::Continue);
        };
        let Some(b) = self.p2 else {
            match i {
                Input::Point(p) if p.is_finite() && !p.near(a, 0.0) => self.p2 = Some(p),
                Input::Point(_) => s.echo("The second point must differ from the first."),
                Input::Enter => return Ok(Step::Cancel),
                _ => {}
            }
            return Ok(Step::Continue);
        };
        let metres = match &i {
            // Metres: a bare number, or one "m" after it; "40000mm" or "40 ft" is refused, not read as metres.
            Input::Text(t) => match t.trim().strip_suffix('m').unwrap_or(t.trim()).trim().parse::<f64>() {
                Ok(m) => m,
                Err(_) => {
                    s.echo("Requires the real distance in metres, more than 0.");
                    return Ok(Step::Continue);
                }
            },
            Input::Enter => return Ok(Step::Cancel),
            _ => return Ok(Step::Continue),
        };
        let objs = self.objs.clone();
        match factor(s, a, b, metres).and_then(|f| scale(s, &objs, a, f).map(|()| f)) {
            Ok(f) => {
                s.echo(format!("Scaled by {f:.6}: the two points are now {metres} m apart."));
                Ok(Step::Done)
            }
            Err(EngineError::BadParams { msg, .. }) => {
                s.echo(msg);
                Ok(Step::Continue)
            }
            Err(e) => Err(e),
        }
    }
}
