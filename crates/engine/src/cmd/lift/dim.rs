//! `lift.dim`: an ordinary dimension of what a lift plan states about a crane, measured between
//! the crane's anchor points: the radius, the boom length, the boom angle, the jib angle (its
//! offset from the boom line, as Properties' "Jib offset"), the hook height and the tail swing.
//!
//! Built with the registered `dimlinear`, `dimaligned` and `dimangular` commands in the same
//! command (one undo step), then put on layer `LIFT-DIMS` in the dimension style `Craneye lift`,
//! made once from the drawing's current style with `DIMLFAC` = 1 / drawing units per metre and
//! `DIMPOST "<> m"`, so a millimetre drawing still reads in metres. Angles, and anything measured
//! on a reference scaled other than 1, carry their value as text instead. The dimensions are not
//! associative: they do not follow later edits to the crane, and every form says so.

use cadcraft_doc::lift::{LiftKind, LiftParams, View, anchors, limits};
use cadcraft_doc::{DimStyle, EntityKind, Handle};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::attach::picked;
use super::{CommandSpec, WorldFrame, bad, lift_handle};
use crate::cmd::find_command;
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const DIM: &str = "lift.dim";
/// The layer and the dimension style lift dimensions use.
const LAYER: &str = "LIFT-DIMS";
const STYLE: &str = "Craneye lift";
/// The text height of the style, metres in the model (2.5 mm at 1:200).
const TEXT_M: f64 = 0.5;
/// How far from what it measures a dimension line goes when no place is given, metres.
const OFFSET_M: f64 = 3.0;
/// What every form of the command says.
pub(crate) const NOTE: &str = "Lift dimensions do not follow later edits to the crane; run it again to redraw.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Radius,
    BoomLength,
    BoomAngle,
    JibAngle,
    HookHeight,
    TailSwing,
}

impl What {
    fn parse(s: &str) -> Option<What> {
        Some(match s {
            "radius" => What::Radius,
            "boomLength" => What::BoomLength,
            "boomAngle" => What::BoomAngle,
            "jibAngle" => What::JibAngle,
            "hookHeight" => What::HookHeight,
            "tailSwing" => What::TailSwing,
            _ => return None,
        })
    }
    fn word(self) -> &'static str {
        match self {
            What::Radius => "radius",
            What::BoomLength => "boomLength",
            What::BoomAngle => "boomAngle",
            What::JibAngle => "jibAngle",
            What::HookHeight => "hookHeight",
            What::TailSwing => "tailSwing",
        }
    }
}

/// The tool commands: id, label, what.
const TOOLS: [(&str, &str, What); 6] = [
    ("lift.dim.radius", "Radius dimension", What::Radius),
    ("lift.dim.boom_length", "Boom length dimension", What::BoomLength),
    ("lift.dim.boom_angle", "Boom angle dimension", What::BoomAngle),
    ("lift.dim.jib_angle", "Jib angle dimension", What::JibAngle),
    ("lift.dim.hook_height", "Hook height dimension", What::HookHeight),
    ("lift.dim.tail_swing", "Tail swing dimension", What::TailSwing),
];

const TOOL_PARAMS: &str = "{crane, at?: [x, y]} → as lift.dim. Lift dimensions do not follow later edits to the crane";

fn run_n<const N: usize>(s: &mut Session, p: &Value) -> Result<Value> {
    let (_, _, what) = TOOLS.get(N).copied().ok_or_else(|| EngineError::Other("unknown lift dimension".into()))?;
    let crane = crane_arg(s, p)?;
    make(s, crane, what, at_arg(p)?)
}

fn start_n<const N: usize>(_s: &Session) -> Result<Box<dyn Interactive>> {
    let (_, _, what) = TOOLS.get(N).copied().ok_or_else(|| EngineError::Other("unknown lift dimension".into()))?;
    Ok(Box::new(DimM { what, crane: None }))
}

fn spec<const N: usize>() -> Option<CommandSpec> {
    let (id, label, _) = TOOLS.get(N).copied()?;
    Some(CommandSpec::new(id, label, run_n::<N>).params(TOOL_PARAMS).interactive(start_n::<N>))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    let mut v = vec![CommandSpec::new(DIM, "Lift Dimension", run_dim).params(
        "{crane, what: radius|boomLength|boomAngle|jibAngle|hookHeight|tailSwing, at?: [x, y] (the dimension line's place; default \
         beside what it measures)} → {handle, what, value, unit: m|°, note}. An ordinary dimension on layer LIFT-DIMS in style \
         Craneye lift (metres whatever the drawing's units; the drawing's own dimension variables do not apply); a reference \
         scaled other than 1 gets its value as text, a stretched one is refused. Radius and tail swing in both views; the rest \
         in elevation; jib angle (the offset from the boom line) needs a jib; boom angle is refused on a crane whose jib is \
         fixed horizontal (a tower). Lift dimensions do not follow later edits to the crane",
    )];
    v.extend([spec::<0>(), spec::<1>(), spec::<2>(), spec::<3>(), spec::<4>(), spec::<5>()].into_iter().flatten());
    v
}

fn crane_arg(s: &Session, p: &Value) -> Result<Handle> {
    let v = p.get("crane").filter(|v| !v.is_null()).ok_or_else(|| bad(DIM, "`crane` is required"))?;
    let h = lift_handle(DIM, s, &json!({ "handle": v }))?;
    if !is_crane(s, h) {
        return Err(bad(DIM, format!("{} is not a crane", h.hex())));
    }
    Ok(h)
}

fn at_arg(p: &Value) -> Result<Option<Vec2>> {
    match p.get("at") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let (x, y) = (v.get(0).and_then(Value::as_f64), v.get(1).and_then(Value::as_f64));
            match (x, y) {
                (Some(x), Some(y)) if x.is_finite() && y.is_finite() && x.abs() < 1e12 && y.abs() < 1e12 => Ok(Some(Vec2::new(x, y))),
                _ => Err(bad(DIM, "`at` must be a point [x, y]")),
            }
        }
    }
}

fn run_dim(s: &mut Session, p: &Value) -> Result<Value> {
    let what = p
        .get("what")
        .and_then(Value::as_str)
        .and_then(What::parse)
        .ok_or_else(|| bad(DIM, "`what` must be one of radius, boomLength, boomAngle, jibAngle, hookHeight, tailSwing"))?;
    let crane = crane_arg(s, p)?;
    make(s, crane, what, at_arg(p)?)
}

fn is_crane(s: &Session, h: Handle) -> bool {
    s.doc().ok().and_then(|d| d.lift_of(h)).is_some_and(|p| matches!(p.kind, LiftKind::Crane(_)))
}

/// A dimension to build: which command, its points in the crane's own metres, and the value.
struct Plan {
    cmd: &'static str,
    p1: Vec2,
    p2: Vec2,
    /// `dimangular`'s vertex.
    vertex: Option<Vec2>,
    at: Vec2,
    /// A `dimlinear`'s direction: along the crane's x axis (false) or up it (true).
    vertical: bool,
    value: f64,
    angle: bool,
}

fn plan(p: &LiftParams, what: What) -> Result<Plan> {
    let LiftKind::Crane(c) = &p.kind else { return Err(bad(DIM, "not a crane")) };
    let a = anchors(p);
    let elevation = p.view == View::Elevation;
    let only_elevation = |name: &str| -> Result<()> {
        if elevation { Ok(()) } else { Err(bad(DIM, format!("the {name} is dimensioned in elevation; this crane is drawn in plan"))) }
    };
    // The side the boom points to, from the slew centre: +1 or -1 along x (elevation), or the
    // boom's direction (plan).
    let boom_dir = {
        let d = a.boom_tip - a.slew_centre;
        if d.len() > 1e-9 { d * (1.0 / d.len()) } else { Vec2::new(1.0, 0.0) }
    };
    let perp = Vec2::new(-boom_dir.y, boom_dir.x);
    Ok(match what {
        What::Radius if elevation => Plan {
            cmd: "dimlinear",
            p1: a.slew_centre,
            p2: a.hook,
            vertex: None,
            at: Vec2::new((a.slew_centre.x + a.hook.x) / 2.0, -OFFSET_M),
            vertical: false,
            value: a.radius_m,
            angle: false,
        },
        What::Radius => Plan {
            cmd: "dimaligned",
            p1: a.slew_centre,
            p2: a.hook,
            vertex: None,
            at: (a.slew_centre + a.hook) * 0.5 + perp * OFFSET_M,
            vertical: false,
            value: a.radius_m,
            angle: false,
        },
        What::BoomLength => {
            if !elevation {
                return Err(bad(DIM, "the boom is foreshortened in plan; dimension its length in elevation"));
            }
            let d = a.boom_tip - a.boom_pivot;
            let n = if d.len() > 1e-9 { Vec2::new(-d.y, d.x) * (1.0 / d.len()) } else { Vec2::new(0.0, 1.0) };
            // Above the boom: the normal that points up.
            let up = if n.y >= 0.0 { n } else { n * -1.0 };
            Plan {
                cmd: "dimaligned",
                p1: a.boom_pivot,
                p2: a.boom_tip,
                vertex: None,
                at: (a.boom_pivot + a.boom_tip) * 0.5 + up * OFFSET_M,
                vertical: false,
                value: d.len(),
                angle: false,
            }
        }
        What::BoomAngle => {
            only_elevation("boom angle")?;
            let l = limits(c.crane_type).boom_angle;
            if l.max - l.min < 1e-9 {
                return Err(bad(DIM, "the jib is horizontal on this crane; it has no boom angle to dimension"));
            }
            let d = a.boom_tip - a.boom_pivot;
            let len = d.len().max(1e-6);
            let side = if d.x < 0.0 { -1.0 } else { 1.0 };
            let ray = a.boom_pivot + Vec2::new(side * len * 0.5, 0.0);
            let bis = (Vec2::new(side, 0.0) + d * (1.0 / len)) * 0.5;
            Plan {
                cmd: "dimangular",
                p1: ray,
                p2: a.boom_tip,
                vertex: Some(a.boom_pivot),
                at: a.boom_pivot + bis * (len * 0.35 / bis.len().max(1e-9)),
                vertical: false,
                value: c.boom.angle_deg,
                angle: true,
            }
        }
        What::JibAngle => {
            only_elevation("jib angle")?;
            let j = c.jib.ok_or_else(|| bad(DIM, "this crane has no jib, so it has no jib angle"))?;
            let d = a.boom_tip - a.boom_pivot;
            let dl = d.len().max(1e-6);
            let jd = a.jib_tip - a.boom_tip;
            let jl = jd.len().max(1e-6);
            let ray = a.boom_tip + d * (jl * 0.6 / dl);
            let bis = (d * (1.0 / dl) + jd * (1.0 / jl)) * 0.5;
            Plan {
                cmd: "dimangular",
                p1: ray,
                p2: a.jib_tip,
                vertex: Some(a.boom_tip),
                at: a.boom_tip + bis * (jl * 0.45 / bis.len().max(1e-9)),
                vertical: false,
                value: j.offset_deg,
                angle: true,
            }
        }
        What::HookHeight => {
            only_elevation("hook height")?;
            let ground = Vec2::new(a.hook.x, a.slew_centre.y);
            let side = if a.hook.x < a.slew_centre.x { -1.0 } else { 1.0 };
            Plan {
                cmd: "dimlinear",
                p1: ground,
                p2: a.hook,
                vertex: None,
                at: Vec2::new(a.hook.x + side * OFFSET_M, (ground.y + a.hook.y) / 2.0),
                vertical: true,
                value: a.hook.y - a.slew_centre.y,
                angle: false,
            }
        }
        What::TailSwing => {
            // Behind the slew centre, away from the boom.
            let back = boom_dir * -1.0;
            let tail = a.slew_centre + back * a.tail_swing_m;
            if elevation {
                let back_x = if boom_dir.x < 0.0 { 1.0 } else { -1.0 };
                let tail = a.slew_centre + Vec2::new(back_x * a.tail_swing_m, 0.0);
                Plan {
                    cmd: "dimlinear",
                    p1: a.slew_centre,
                    p2: tail,
                    vertex: None,
                    at: Vec2::new((a.slew_centre.x + tail.x) / 2.0, -OFFSET_M),
                    vertical: false,
                    value: a.tail_swing_m,
                    angle: false,
                }
            } else {
                Plan {
                    cmd: "dimaligned",
                    p1: a.slew_centre,
                    p2: tail,
                    vertex: None,
                    at: (a.slew_centre + tail) * 0.5 + perp * OFFSET_M,
                    vertical: false,
                    value: a.tail_swing_m,
                    angle: false,
                }
            }
        }
    })
}

/// The `Craneye lift` dimension style, made from the current style the first time; a copy made
/// for other drawing units or edited by hand is put right (its metres, suffix and decimals).
fn ensure_style(s: &mut Session, k: f64) -> Result<()> {
    let d = s.doc_mut()?;
    if let Some(st) = d.dim_styles.iter_mut().find(|st| st.name.eq_ignore_ascii_case(STYLE)) {
        if (st.linear_factor - 1.0 / k).abs() > 1e-12 * (1.0 / k).max(1.0) || st.post != "<> m" || st.decimals != 2 || st.zero_suppression != 0 {
            st.linear_factor = 1.0 / k;
            st.post = "<> m".into();
            st.decimals = 2;
            st.zero_suppression = 0;
        }
        return Ok(());
    }
    let current = d.header.str("DIMSTYLE", "Standard");
    let base = d.dim_style(&current).cloned().unwrap_or_default();
    d.dim_styles.push(DimStyle {
        name: STYLE.into(),
        scale: 1.0,
        text_height: TEXT_M * k,
        arrow_size: 0.4 * k,
        ext_offset: 0.2 * k,
        ext_extend: 0.3 * k,
        text_gap: 0.1 * k,
        decimals: 2,
        angular_decimals: 1,
        // Trailing zeros kept: "40.00 m", as a lift plan states it.
        zero_suppression: 0,
        linear_factor: 1.0 / k,
        post: "<> m".into(),
        annotative: false,
        ..base
    });
    Ok(())
}

fn make(s: &mut Session, crane: Handle, what: What, at: Option<Vec2>) -> Result<Value> {
    let saved = s.state()?.doc.clone();
    match build(s, crane, what, at) {
        Ok(v) => Ok(v),
        Err(e) => {
            s.state_mut()?.doc = saved;
            Err(e)
        }
    }
}

fn build(s: &mut Session, crane: Handle, what: What, at: Option<Vec2>) -> Result<Value> {
    let d = s.doc()?;
    let p = d.lift_of(crane).cloned().ok_or_else(|| bad(DIM, format!("{} is not a crane", crane.hex())))?;
    let plan = plan(&p, what)?;
    if d.space_of(crane) != Some(s.space()) {
        return Err(bad(DIM, "the crane is not in the current space"));
    }
    let frame = WorldFrame::of(d, crane).ok_or_else(|| bad(DIM, "the crane is not a block reference"))?;
    let (sx, sy) = (frame.scale.x.abs(), frame.scale.y.abs());
    if !(sx.is_finite() && sx > 0.0 && (sx - sy).abs() <= 1e-9 * sx.max(1.0)) {
        return Err(bad(DIM, "the crane's reference is stretched (its X and Y scales differ), so its dimensions would not measure the crane"));
    }
    let unit_scale = (frame.scale.x.abs() - 1.0).abs() < 1e-9 && (frame.scale.y.abs() - 1.0).abs() < 1e-9;
    let w = |v: Vec2| frame.to_world(v);
    let (p1, p2, at_w) = (w(plan.p1), w(plan.p2), at.unwrap_or_else(|| w(plan.at)));
    let vertex = plan.vertex.map(w);
    if !(p1.is_finite() && p2.is_finite() && at_w.is_finite() && vertex.is_none_or(|v| v.is_finite())) {
        return Err(bad(DIM, "the crane's points are out of range"));
    }
    ensure_style(s, frame.k)?;
    let previous = s.doc()?.header.str("DIMSTYLE", "Standard");
    s.doc_mut()?.header.set_str("DIMSTYLE", STYLE);
    let params = match plan.cmd {
        "dimangular" => {
            json!({ "vertex": [vertex.unwrap_or(p1).x, vertex.unwrap_or(p1).y], "p1": [p1.x, p1.y], "p2": [p2.x, p2.y], "at": [at_w.x, at_w.y] })
        }
        "dimlinear" => {
            let rot = frame.rotation.to_degrees() + if plan.vertical { 90.0 } else { 0.0 };
            json!({ "p1": [p1.x, p1.y], "p2": [p2.x, p2.y], "at": [at_w.x, at_w.y], "rotation": rot })
        }
        _ => json!({ "p1": [p1.x, p1.y], "p2": [p2.x, p2.y], "at": [at_w.x, at_w.y] }),
    };
    let ran = find_command(plan.cmd).ok_or_else(|| EngineError::UnknownCommand(plan.cmd.into())).and_then(|c| (c.run)(s, &params));
    s.doc_mut()?.header.set_str("DIMSTYLE", &previous);
    let made = ran?;
    let h = made["handle"].as_str().and_then(Handle::parse_hex).ok_or_else(|| EngineError::Other("the dimension was not made".into()))?;
    let text = if plan.angle {
        format!("{:.1}°", plan.value)
    } else if unit_scale {
        String::new()
    } else {
        format!("{:.2} m", plan.value)
    };
    s.doc_mut()?.ensure_layer(LAYER);
    s.doc_mut()?
        .modify_entity(h, |e| {
            e.common.layer = LAYER.into();
            if let EntityKind::Dimension(dm) = &mut e.kind {
                dm.text = text.clone();
                // The `Craneye lift` style alone governs it: no dimension variable of the drawing
                // (a file's header, a SETVAR) reaches it as an override.
                dm.overrides.clear();
                // Not associative: a lift dimension does not follow the crane.
                dm.assoc.clear();
            }
        })
        .map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(json!({ "handle": h.hex(), "what": what.word(), "value": plan.value, "unit": if plan.angle { "°" } else { "m" }, "note": NOTE }))
}

/// The ghost of a lift dimension with its line through `c`: the extension lines and the dimension
/// line (an arc for an angle), from the crane's points as `build` would measure them. Empty when
/// the crane cannot carry this dimension (the command then says why).
fn ghost(s: &Session, crane: Handle, what: What, c: Vec2) -> Vec<EntityKind> {
    let Ok(d) = s.doc() else { return Vec::new() };
    let Some(p) = d.lift_of(crane) else { return Vec::new() };
    let Ok(plan) = plan(p, what) else { return Vec::new() };
    let Some(frame) = WorldFrame::of(d, crane) else { return Vec::new() };
    let w = |v: Vec2| frame.to_world(v);
    let (p1, p2) = (w(plan.p1), w(plan.p2));
    let line = |a: Vec2, b: Vec2| EntityKind::Line(cadcraft_doc::Line { a: a.to3(0.0), b: b.to3(0.0) });
    if !(p1.is_finite() && p2.is_finite() && c.is_finite()) {
        return Vec::new();
    }
    if let Some(v) = plan.vertex.map(w) {
        // An angle: the two sides and the arc between them at the cursor's distance.
        let r = v.dist(c);
        let (a1, a2) = ((p1 - v).y.atan2((p1 - v).x), (p2 - v).y.atan2((p2 - v).x));
        // The arc on the cursor's side, as the dimension measures the angle the point lies in.
        let ac = (c - v).y.atan2((c - v).x);
        let tau = std::f64::consts::TAU;
        let (start, end) = if (ac - a1).rem_euclid(tau) <= (a2 - a1).rem_euclid(tau) { (a1, a2) } else { (a2, a1) };
        return vec![line(v, p1), line(v, p2), EntityKind::Arc(cadcraft_doc::Arc { center: v.to3(0.0), radius: r, start, end })];
    }
    let dir = match plan.cmd {
        "dimlinear" => {
            let a = frame.rotation + if plan.vertical { std::f64::consts::FRAC_PI_2 } else { 0.0 };
            Vec2::new(a.cos(), a.sin())
        }
        _ => (p2 - p1).normalized(),
    };
    let n = dir.perp();
    let (e1, e2) = (p1 + n * (c - p1).dot(n), p2 + n * (c - p2).dot(n));
    vec![line(p1, e1), line(p2, e2), line(e1, e2)]
}

struct DimM {
    what: What,
    crane: Option<Handle>,
}

impl Interactive for DimM {
    fn name(&self) -> &'static str {
        "LIFTDIM"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        if let [h] = s.selection().as_slice()
            && is_crane(s, *h)
        {
            self.crane = Some(*h);
        }
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.crane {
            None => Prompt::new("Select crane", Accept::POINT),
            Some(_) => Prompt::new("Specify dimension line location", Accept::POINT),
        }
    }
    fn preview(&self, s: &Session, cursor: Vec2) -> Vec<EntityKind> {
        self.crane.map(|c| ghost(s, c, self.what, cursor)).unwrap_or_default()
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if matches!(i, Input::Cancel) {
            return Ok(Step::Cancel);
        }
        let Some(crane) = self.crane else {
            match picked(s, &i, is_crane) {
                Some(Some(h)) => self.crane = Some(h),
                Some(None) => s.echo("That is not a crane. Select crane"),
                None if matches!(i, Input::Enter) => return Ok(Step::Cancel),
                None => {}
            }
            return Ok(Step::Continue);
        };
        let at = match i {
            Input::Point(p) if p.is_finite() && p.x.abs() < 1e12 && p.y.abs() < 1e12 => Some(p),
            Input::Point(_) => {
                s.echo("Point is out of range.");
                return Ok(Step::Continue);
            }
            Input::Enter => None,
            _ => return Ok(Step::Continue),
        };
        match make(s, crane, self.what, at) {
            Ok(r) => {
                let value = r["value"].as_f64().unwrap_or(f64::NAN);
                let shown = if r["unit"] == "°" { format!("{value:.1}°") } else { format!("{value:.2} m") };
                let label = TOOLS.iter().find(|(_, _, w)| *w == self.what).map_or(self.what.word(), |(_, l, _)| *l);
                s.echo(format!("{label}: {shown}. {NOTE}"));
                Ok(Step::Done)
            }
            Err(EngineError::BadParams { msg, .. }) => {
                s.echo(msg);
                Ok(Step::Cancel)
            }
            Err(e) => Err(e),
        }
    }
}
