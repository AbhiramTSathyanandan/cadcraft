//! Commands that change one part of one crane: its jib, its telescopic boom sections, its
//! counterweight and its superlift. Each acts on `handle`, or on the one crane selected; the
//! interactive form uses the selected crane at once or asks for one. Every change goes through
//! [`set`](super::set), so it is clamped and is one undo step, and a command that changes nothing
//! says why and records no step.
//!
//! Jibs and superlifts are not drawn yet (Phase 4): while the recipe draws no part for them, the
//! command says so in its result (`note`) and on the command line, and its label says so too.

use cadcraft_doc::Handle;
use cadcraft_doc::lift::{CraneParams, CraneType, JibKind, LiftKind, Part, SuperliftKind, build, limits};
use serde_json::{Map, Value, json};

use super::{CommandSpec, bad, lift_handle, set};
use crate::cmd::curves;
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

#[derive(Clone, Copy)]
enum Action {
    Jib(JibKind),
    JibRemove,
    Sections(i8),
    Slabs(i8),
    Carbody,
    Superlift(SuperliftKind),
    SuperliftRemove,
}

struct PartTool {
    id: &'static str,
    label: &'static str,
    action: Action,
}

const PARTS: [PartTool; 12] = [
    PartTool { id: "lift.jib.fixed_fly", label: "Fixed fly jib (not drawn yet)", action: Action::Jib(JibKind::FixedFly) },
    PartTool { id: "lift.jib.luffing", label: "Luffing jib (not drawn yet)", action: Action::Jib(JibKind::Luffing) },
    PartTool { id: "lift.jib.swing_away", label: "Swing-away jib (not drawn yet)", action: Action::Jib(JibKind::SwingAway) },
    PartTool { id: "lift.jib.remove", label: "Remove jib", action: Action::JibRemove },
    PartTool { id: "lift.boom.extend", label: "Add a boom section", action: Action::Sections(1) },
    PartTool { id: "lift.boom.retract", label: "Remove a boom section", action: Action::Sections(-1) },
    PartTool { id: "lift.counterweight.add", label: "Add a counterweight slab", action: Action::Slabs(1) },
    PartTool { id: "lift.counterweight.remove", label: "Remove a counterweight slab", action: Action::Slabs(-1) },
    PartTool { id: "lift.counterweight.carbody", label: "Carbody counterweight on or off", action: Action::Carbody },
    PartTool { id: "lift.superlift.tray", label: "Superlift with tray (not drawn yet)", action: Action::Superlift(SuperliftKind::Tray) },
    PartTool { id: "lift.superlift.wagon", label: "Superlift with wagon (not drawn yet)", action: Action::Superlift(SuperliftKind::Wagon) },
    PartTool { id: "lift.superlift.remove", label: "Remove superlift", action: Action::SuperliftRemove },
];

const PARAMS: &str = "{handle?: the crane (default: the one crane selected)} → {handle, changed, note?, message?}. `message` says why nothing \
     changed; `note` says when the part is set but not drawn yet";

fn run_n<const N: usize>(s: &mut Session, p: &Value) -> Result<Value> {
    let t = PARTS.get(N).ok_or_else(|| EngineError::Other("unknown lift part command".into()))?;
    let h = target(s, p, t.id)?;
    apply(s, h, t)
}

fn start_n<const N: usize>(_s: &Session) -> Result<Box<dyn Interactive>> {
    let t = PARTS.get(N).ok_or_else(|| EngineError::Other("unknown lift part command".into()))?;
    Ok(Box::new(PartM { tool: t }))
}

fn spec<const N: usize>() -> Option<CommandSpec> {
    let t = PARTS.get(N)?;
    Some(CommandSpec::new(t.id, t.label, run_n::<N>).params(PARAMS).interactive(start_n::<N>))
}

macro_rules! specs {
    ($($n:literal)*) => { [$(spec::<$n>()),*].into_iter().flatten().collect() };
}

pub(super) fn specs() -> Vec<CommandSpec> {
    specs!(0 1 2 3 4 5 6 7 8 9 10 11)
}

/// The crane of `h`, when it is one.
fn crane_of(s: &Session, h: Handle) -> Option<CraneParams> {
    match s.doc().ok()?.lift_of(h).map(|p| &p.kind) {
        Some(LiftKind::Crane(c)) => Some(c.clone()),
        _ => None,
    }
}

/// The one crane selected, if exactly one object is selected and it is a crane.
fn selected_crane(s: &Session) -> Option<Handle> {
    match s.selection().as_slice() {
        [h] if crane_of(s, *h).is_some() => Some(*h),
        _ => None,
    }
}

/// The crane a request names (`handle`), or the one selected.
fn target(s: &Session, p: &Value, id: &str) -> Result<Handle> {
    match p.get("handle") {
        None | Some(Value::Null) => selected_crane(s).ok_or_else(|| bad(id, "select one crane first (or pass handle)")),
        Some(_) => {
            let h = lift_handle(id, s, p)?;
            if crane_of(s, h).is_some() { Ok(h) } else { Err(bad(id, format!("{} is not a crane", h.hex()))) }
        }
    }
}

/// How a crane type is named in a sentence ("Rough-terrain cranes …").
fn type_name(t: CraneType) -> &'static str {
    match t {
        CraneType::AllTerrain => "All-terrain",
        CraneType::RoughTerrain => "Rough-terrain",
        CraneType::TruckMounted => "Truck-mounted",
        CraneType::CrawlerLattice => "Lattice-boom crawler",
        CraneType::CrawlerTelescopic => "Telescopic crawler",
        CraneType::WheeledLattice => "Wheeled lattice-boom",
        CraneType::Tower => "Tower",
        CraneType::MobileTower => "Mobile tower",
        CraneType::MiniSpider => "Mini crawler (spider)",
        CraneType::PickAndCarry => "Pick-and-carry",
    }
}

fn jib_name(k: JibKind) -> &'static str {
    match k {
        JibKind::FixedFly => "fixed fly",
        JibKind::Luffing => "luffing",
        JibKind::SwingAway => "swing-away",
    }
}

fn is_lattice(t: CraneType) -> bool {
    matches!(t, CraneType::CrawlerLattice | CraneType::WheeledLattice)
}

/// What a command does to crane `c`: the patch for `set`, or why nothing changes (`Ok(Err(..))`),
/// or why the crane cannot take it (`Err`).
fn patch(id: &str, c: &CraneParams, action: Action) -> Result<std::result::Result<Value, String>> {
    let l = limits(c.crane_type);
    let ty = type_name(c.crane_type);
    Ok(match action {
        Action::Jib(kind) => {
            if !l.jib_kinds.contains(&kind) {
                return Err(bad(id, format!("{ty} cranes do not take a {} jib", jib_name(kind))));
            }
            let kind = serde_json::to_value(kind).map_err(|e| EngineError::Other(e.to_string()))?;
            Ok(match &c.jib {
                Some(_) => json!({ "jib": { "kind": kind } }),
                None => json!({ "jib": { "kind": kind, "lengthM": l.jib_length.def, "offsetDeg": l.jib_offset.def } }),
            })
        }
        Action::JibRemove => match c.jib {
            Some(_) => Ok(json!({ "jib": null })),
            None => Err("This crane has no jib.".to_string()),
        },
        Action::Sections(d) => {
            if l.boom_sections.min == l.boom_sections.max {
                let what =
                    if is_lattice(c.crane_type) { "a lattice boom".to_string() } else { format!("the boom of a {} crane", ty.to_ascii_lowercase()) };
                return Err(bad(id, format!("{what} has no telescopic sections")));
            }
            let now = c.boom.sections;
            match step(now, d, l.boom_sections.min, l.boom_sections.max) {
                Some(n) => Ok(json!({ "boom": { "sections": n } })),
                None if d > 0 => Err(format!("The boom is at its most sections ({}).", l.boom_sections.max)),
                None => Err(format!("The boom is at its fewest sections ({}).", l.boom_sections.min)),
            }
        }
        Action::Slabs(d) => match step(c.counterweight.slabs, d, l.slabs.min, l.slabs.max) {
            Some(n) => Ok(json!({ "counterweight": { "slabs": n } })),
            None if d > 0 => Err(format!("The counterweight is at its most slabs ({}).", l.slabs.max)),
            None => Err(format!("The counterweight is at its fewest slabs ({}).", l.slabs.min)),
        },
        Action::Carbody => {
            if !l.carbody {
                return Err(bad(id, format!("{ty} cranes have no carbody counterweight")));
            }
            Ok(json!({ "counterweight": { "carbody": !c.counterweight.carbody } }))
        }
        Action::Superlift(kind) => {
            if !l.superlift {
                return Err(bad(id, format!("{ty} cranes do not take a superlift")));
            }
            let kind = serde_json::to_value(kind).map_err(|e| EngineError::Other(e.to_string()))?;
            Ok(match &c.superlift {
                Some(_) => json!({ "superlift": { "kind": kind } }),
                None => json!({ "superlift": { "kind": kind, "mastM": l.superlift_mast.def, "radiusM": l.superlift_radius.def } }),
            })
        }
        Action::SuperliftRemove => match c.superlift {
            Some(_) => Ok(json!({ "superlift": null })),
            None => Err("This crane has no superlift.".to_string()),
        },
    })
}

/// `now` moved one step by `d`, when that stays within `min..=max`.
fn step(now: u32, d: i8, min: u32, max: u32) -> Option<u32> {
    let next = if d > 0 { now.checked_add(1)? } else { now.checked_sub(1)? };
    (min..=max).contains(&next).then_some(next)
}

/// Apply tool `t` to crane `h`: the command's JSON result.
fn apply(s: &mut Session, h: Handle, t: &PartTool) -> Result<Value> {
    let c = crane_of(s, h).ok_or_else(|| bad(t.id, format!("{} is not a crane", h.hex())))?;
    let mut out = Map::new();
    out.insert("handle".into(), json!(h.hex()));
    match patch(t.id, &c, t.action)? {
        Err(why) => {
            out.insert("changed".into(), json!(false));
            out.insert("message".into(), json!(why));
        }
        Ok(p) => {
            let changed = set(s, h, &p)?;
            out.insert("changed".into(), json!(changed));
            if let Some(note) = undrawn_note(s, h, t.action) {
                out.insert("note".into(), json!(note));
            }
        }
    }
    Ok(Value::Object(out))
}

/// The note for a part the crane now has that its drawing does not show yet. Read from what the
/// recipe draws, so it goes away by itself once the part is drawn.
fn undrawn_note(s: &Session, h: Handle, action: Action) -> Option<String> {
    let p = s.doc().ok()?.lift_of(h)?.clone();
    let LiftKind::Crane(c) = &p.kind else { return None };
    let drawn = |part: Part| build(&p).iter().any(|prim| prim.part() == part);
    match action {
        Action::Jib(_) if c.jib.is_some() && !drawn(Part::Jib) => {
            Some("The jib is set (the hook now hangs from its tip) but is not drawn yet.".into())
        }
        Action::Superlift(_) if c.superlift.is_some() && !drawn(Part::Superlift) => Some("The superlift is set but is not drawn yet.".into()),
        _ => None,
    }
}

/// The interactive form: the selected crane at once, or a crane picked in the drawing.
struct PartM {
    tool: &'static PartTool,
}

impl PartM {
    /// Apply to `h` and tell the command line what happened. A refusal is said, not raised, so the
    /// command ends cleanly with nothing changed.
    fn finish(&self, s: &mut Session, h: Handle) -> Result<Step> {
        match apply(s, h, self.tool) {
            Ok(r) => {
                for key in ["message", "note"] {
                    if let Some(m) = r.get(key).and_then(Value::as_str) {
                        s.echo(m.to_string());
                    }
                }
            }
            Err(EngineError::BadParams { msg, .. }) => s.echo(msg),
            Err(e) => return Err(e),
        }
        Ok(Step::Done)
    }

    fn not_a_crane(s: &mut Session) -> Result<Step> {
        s.echo("That is not a crane. Select a crane");
        Ok(Step::Continue)
    }
}

impl Interactive for PartM {
    fn name(&self) -> &'static str {
        self.tool.id
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        match selected_crane(s) {
            Some(h) => self.finish(s, h),
            None => Ok(Step::Continue),
        }
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        Prompt::new("Select a crane", Accept::POINT)
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Point(p) if p.is_finite() => match curves::pick_at(s, p).filter(|h| crane_of(s, *h).is_some()) {
                Some(h) => self.finish(s, h),
                None => Self::not_a_crane(s),
            },
            Input::Pick(hs) => match hs.into_iter().find(|h| crane_of(s, *h).is_some()) {
                Some(h) => self.finish(s, h),
                None => Self::not_a_crane(s),
            },
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            Input::Point(_) => Self::not_a_crane(s),
            _ => Ok(Step::Continue),
        }
    }
}
