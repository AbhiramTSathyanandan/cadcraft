//! `lift.zone`: a crane's swing zone or exclusion zone in plan. A circle on the crane's slew
//! centre and its label, on layer `LIFT-ZONES`, in the crane's space:
//!
//! - swing zone: the rear reach (`rearReachM`: the counterweight's tail swing, or a superlift
//!   tray or wagon behind it when farther; a tower's counter-jib) plus a margin, amber (ACI 40),
//!   dashed when the drawing has `DASHED`;
//! - exclusion zone: the farthest the hook, the boom tip or the jib tip reaches from the slew
//!   centre, plus a margin, red (ACI 1).
//!
//! Labels are drawn in ink (colour 7) so they read on light and dark drawing areas and on paper.
//! Orange is the brand's action colour and is never used in a drawing. Both entities carry
//! `CRANEYE` xdata `1000 LIFTZONE, 1005 <crane>, 1000 swing|exclusion`, so running the same kind
//! on the same crane again replaces them in one undo step. A zone is drawn once: it does not
//! follow later edits to the crane, and every form of the command says so.

use cadcraft_color::Color;
use cadcraft_doc::lift::{LiftKind, LiftParams, View, anchors, limits};
use cadcraft_doc::{Common, Drawing, EntityKind, HAlign, Handle, RawTag, Text, VAlign, set_xdata_app, xdata_of};
use cadcraft_geom::Vec3;
use serde_json::{Value, json};

use super::attach::{APP, picked};
use super::{CommandSpec, WorldFrame, bad, lift_handle};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const ZONE: &str = "lift.zone";
const MARK: &str = "LIFTZONE";
/// The layer zones are drawn on.
pub(crate) const LAYER: &str = "LIFT-ZONES";
/// A zone's margin when none is given, metres.
const MARGIN_DEF: f64 = 1.0;
/// A dashed swing ring's dash cycle, metres in the model.
const DASH_CYCLE_M: f64 = 2.0;
/// A zone label's height, metres in the model (2.5 mm at 1:200).
const TEXT_M: f64 = 0.5;
/// What every form of the command says.
pub(crate) const NOTE: &str = "Zones do not follow later edits to the crane; run it again to redraw.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Swing,
    Exclusion,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Swing => "swing",
            Kind::Exclusion => "exclusion",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Kind::Swing => "Swing zone",
            Kind::Exclusion => "Exclusion zone",
        }
    }
    /// Amber for the swing zone, red for the exclusion zone (never the brand's orange).
    fn color(self) -> Color {
        match self {
            Kind::Swing => Color::Index(40),
            Kind::Exclusion => Color::Index(1),
        }
    }
}

const TOOL_PARAMS: &str = "{crane, marginM?: metres ≥ 0 (default 1.0)} → as lift.zone. Zones do not follow later edits to the crane";

fn run_swing(s: &mut Session, p: &Value) -> Result<Value> {
    run_tool(s, p, Kind::Swing)
}

fn run_exclusion(s: &mut Session, p: &Value) -> Result<Value> {
    run_tool(s, p, Kind::Exclusion)
}

fn start_swing(_s: &Session) -> Result<Box<dyn Interactive>> {
    Ok(Box::new(ZoneM { kind: Kind::Swing, crane: None }))
}

fn start_exclusion(_s: &Session) -> Result<Box<dyn Interactive>> {
    Ok(Box::new(ZoneM { kind: Kind::Exclusion, crane: None }))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(ZONE, "Lift Zone", run_zone).params(
            "{crane: a crane drawn in plan, kind: \"swing\" (rear reach: counterweight tail or superlift behind it) | \"exclusion\" \
             (the farthest of hook, boom tip and jib tip), marginM?: metres ≥ 0 (default 1.0)} → {handle (the circle), label, radiusM, \
             note}. A circle on the slew centre and its label on layer LIFT-ZONES; running it again for the same crane and kind \
             replaces it. Refused in elevation, for a swing zone on a crane that does not slew, and on a stretched reference. \
             Zones do not follow later edits to the crane",
        ),
        CommandSpec::new("lift.zone.swing", "Swing zone", run_swing).params(TOOL_PARAMS).interactive(start_swing),
        CommandSpec::new("lift.zone.exclusion", "Exclusion zone", run_exclusion).params(TOOL_PARAMS).interactive(start_exclusion),
    ]
}

fn margin_arg(p: &Value) -> Result<f64> {
    match p.get("marginM") {
        None | Some(Value::Null) => Ok(MARGIN_DEF),
        Some(v) => {
            v.as_f64().filter(|m| m.is_finite() && *m >= 0.0 && *m <= 1e6).ok_or_else(|| bad(ZONE, "`marginM` must be a margin in metres, 0 or more"))
        }
    }
}

fn crane_arg(s: &Session, p: &Value) -> Result<Handle> {
    let v = p.get("crane").filter(|v| !v.is_null()).ok_or_else(|| bad(ZONE, "`crane` is required"))?;
    let h = lift_handle(ZONE, s, &json!({ "handle": v }))?;
    if !is_crane(s, h) {
        return Err(bad(ZONE, format!("{} is not a crane", h.hex())));
    }
    Ok(h)
}

fn run_zone(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = match p.get("kind").and_then(Value::as_str) {
        Some("swing") => Kind::Swing,
        Some("exclusion") => Kind::Exclusion,
        _ => return Err(bad(ZONE, "`kind` must be \"swing\" or \"exclusion\"")),
    };
    let crane = crane_arg(s, p)?;
    draw(s, crane, kind, margin_arg(p)?)
}

fn run_tool(s: &mut Session, p: &Value, kind: Kind) -> Result<Value> {
    let crane = crane_arg(s, p)?;
    draw(s, crane, kind, margin_arg(p)?)
}

fn is_crane(s: &Session, h: Handle) -> bool {
    s.doc().ok().and_then(|d| d.lift_of(h)).is_some_and(|p| matches!(p.kind, LiftKind::Crane(_)))
}

/// The zone's radius in metres before the margin.
fn reach(p: &LiftParams, kind: Kind) -> Result<f64> {
    let LiftKind::Crane(c) = &p.kind else { return Err(bad(ZONE, "not a crane")) };
    if p.view != View::Plan {
        return Err(bad(ZONE, "zones are drawn on a plan view; this crane is drawn in elevation"));
    }
    let a = anchors(p);
    Ok(match kind {
        Kind::Swing if !limits(c.crane_type).slews => {
            return Err(bad(ZONE, "this crane does not slew, so it has no swing zone (a pick-and-carry does not slew)"));
        }
        Kind::Swing => a.rear_reach_m,
        Kind::Exclusion => [a.hook, a.boom_tip, a.jib_tip].iter().map(|q| (*q - a.slew_centre).len()).fold(0.0, f64::max),
    })
}

/// The zone entities of `crane` and `kind` in `d` (any space).
fn existing(d: &Drawing, crane: Handle, kind: Kind) -> Vec<Handle> {
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities));
    stores
        .flat_map(|s| s.iter())
        .filter(|e| {
            xdata_of(&e.common.xdata, APP).is_some_and(|g| match g {
                [mark, who, what, ..] => mark.value == MARK && who.value == crane.hex() && what.value == kind.word(),
                _ => false,
            })
        })
        .map(|e| e.handle)
        .collect()
}

fn draw(s: &mut Session, crane: Handle, kind: Kind, margin: f64) -> Result<Value> {
    let d = s.doc()?;
    let p = d.lift_of(crane).cloned().ok_or_else(|| bad(ZONE, format!("{} is not a crane", crane.hex())))?;
    let r = reach(&p, kind)?;
    let frame = WorldFrame::of(d, crane).ok_or_else(|| bad(ZONE, "the crane is not a block reference"))?;
    let (sx, sy) = (frame.scale.x.abs(), frame.scale.y.abs());
    if !(sx.is_finite() && sx > 0.0 && (sx - sy).abs() <= 1e-9 * sx.max(1.0)) {
        return Err(bad(ZONE, "the crane's reference is stretched (its X and Y scales differ), so a zone would not be a circle"));
    }
    let metres = r + margin;
    let radius = metres * frame.k * sx;
    let centre = frame.to_world(anchors(&p).slew_centre);
    if !(radius.is_finite() && radius > 0.0 && centre.is_finite()) {
        return Err(bad(ZONE, "the zone is out of range"));
    }
    let space = d.space_of(crane).ok_or_else(|| EngineError::Other("the crane is in no space".into()))?;
    let label = format!("{} R {metres:.2} m", kind.title());
    let dashed = kind == Kind::Swing && d.linetype("DASHED").is_some();
    let old = existing(d, crane, kind);
    let mut common =
        Common { layer: LAYER.into(), color: kind.color(), linetype: if dashed { "DASHED".into() } else { "ByLayer".into() }, ..Common::default() };
    let tags =
        [RawTag { code: 1000, value: MARK.into() }, RawTag { code: 1005, value: crane.hex() }, RawTag { code: 1000, value: kind.word().into() }];
    set_xdata_app(&mut common.xdata, APP, Some(&tags));
    // A dashed ring's dash cycle is about 2 m whatever the drawing's units.
    if let Some(lt) = d.linetype("DASHED").filter(|_| dashed) {
        let cycle = lt.pattern_length() * d.header.f64("LTSCALE", 1.0);
        if cycle.is_finite() && cycle > 0.0 {
            common.ltscale = DASH_CYCLE_M * frame.k * sx / cycle;
        }
    }
    // The label in ink (colour 7: black on a light drawing area or paper, white on a dark one),
    // so it reads wherever it is drawn or printed; the ring keeps the zone's colour.
    let text_common = Common { linetype: "ByLayer".into(), color: Color::Index(7), ltscale: 1.0, ..common.clone() };
    let top = Vec3::new(centre.x, centre.y + radius, 0.0);
    let text = Text {
        insert: top,
        align_pt: Some(top),
        height: TEXT_M * frame.k * sx,
        value: label.clone(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign: HAlign::Center,
        valign: VAlign::Bottom,
        backwards: false,
        upside_down: false,
    };
    let d = s.doc_mut()?;
    for h in old {
        d.remove_entity(h);
    }
    let circle = d
        .add(&space, common, EntityKind::Circle(cadcraft_doc::Circle { center: Vec3::new(centre.x, centre.y, 0.0), radius }))
        .map_err(|e| EngineError::Other(e.to_string()))?;
    d.add(&space, text_common, EntityKind::Text(text)).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(json!({ "handle": circle.hex(), "label": label, "radiusM": metres, "note": NOTE }))
}

struct ZoneM {
    kind: Kind,
    crane: Option<Handle>,
}

impl Interactive for ZoneM {
    fn name(&self) -> &'static str {
        "LIFTZONE"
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
            Some(_) => Prompt::new("Specify margin (m)", Accept::NUMBER).default("1.0"),
        }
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
        let margin = match &i {
            Input::Enter => MARGIN_DEF,
            Input::Text(t) => match t.trim().parse::<f64>() {
                Ok(m) if m.is_finite() && (0.0..=1e6).contains(&m) => m,
                _ => {
                    s.echo("Requires a margin in metres, 0 or more.");
                    return Ok(Step::Continue);
                }
            },
            _ => return Ok(Step::Continue),
        };
        match draw(s, crane, self.kind, margin) {
            Ok(r) => {
                s.echo(format!("{}. {NOTE}", r["label"].as_str().unwrap_or_default()));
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
