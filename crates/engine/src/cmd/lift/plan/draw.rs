//! Drawing a whole lift plan: the steps, in order, each one a registered lift command run inside
//! `lift.plan.draw`, so the sheet is exactly what a person would draw by hand and the whole thing
//! is one undo step.
//!
//! Order: the site and every stage's cranes, loads and rigging in plan at the site's own
//! coordinates; then, left of the plan, an elevation for every crane in every stage with its
//! ground line and caption; zones and dimensions; the plan's file kept in marker points; the title
//! block last, so its viewport shows everything. Everything drawn is tagged (`store::APP`) with the
//! plan's id, so drawing the same plan again removes exactly that and draws it afresh.

use std::collections::{BTreeMap, BTreeSet};

use cadcraft_doc::lift::{LiftParams, View, anchors, metres_scale};
use cadcraft_doc::{Block, Common, Entity, EntityKind, Handle, Lineweight, Point, Space, entity_bounds, set_xdata_app};
use cadcraft_geom::{Bounds2, Vec2, Vec3};
use cadcraft_liftplan::checks::{Check, lengths_differ};
use cadcraft_liftplan::{Crane, DISCLAIMER, LiftPlan, Load, Paper, Pose, Problem, Rigging};
use serde_json::{Map, Value, json};
use std::sync::Arc;

use super::super::titleblock::{TB_HEIGHT, TB_LEFT, TB_MARGIN, TB_WIDTH};
use super::sheet::{self, CAPTION_H_M, CAPTION_LIFT_M, MARGIN_M};
use super::{store, table};
use crate::Session;

pub(super) type R<T> = std::result::Result<T, Problem>;

pub(super) fn fail(code: &'static str, pointer: &str, e: impl std::fmt::Display) -> Problem {
    Problem::new(code, pointer, e.to_string())
}

fn word<T: serde::Serialize>(t: &T) -> String {
    serde_json::to_value(t).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// The layer a stage's crane objects are drawn on.
fn stage_layer(stage_id: &str) -> String {
    format!("LIFT-STAGE-{stage_id}")
}

fn rigging_for<'p>(plan: &'p LiftPlan, crane_id: &str, load_id: &str) -> Option<&'p Rigging> {
    plan.rigging.iter().find(|r| r.crane == crane_id && r.load == load_id)
}

fn load_named<'p>(plan: &'p LiftPlan, id: &str) -> Option<&'p Load> {
    plan.loads.iter().find(|l| l.id == id)
}

/// The layer of the markers that show where a check found something: not plotted.
pub(super) const CHECKS_LAYER: &str = "LIFT-CHECKS";

/// The scale a sheet is drawn at and where its viewport looks.
struct SheetFit {
    /// The title block's SCALE text.
    label: String,
    /// Paper millimetres per drawing unit.
    paper_per_unit: f64,
    centre: Vec2,
}

pub(super) struct Ctx<'a> {
    pub(super) s: &'a mut Session,
    pub(super) plan: &'a LiftPlan,
    /// The drawing as the command found it.
    pub(super) before: Arc<cadcraft_doc::Drawing>,
    pub(super) k: f64,
    /// Every entity this plan drew: handle, role, source pointer.
    pub(super) tracked: Vec<(Handle, String, String)>,
    /// Notices about the sheet (its scale, the table, text cut to a column).
    pub(super) warnings: Vec<Value>,
    /// What the geometry says against the file and against itself.
    pub(super) checks: Vec<Check>,
    /// crane id → stage id → (elevation, plan).
    pub(super) cranes: BTreeMap<String, BTreeMap<String, (Option<Handle>, Option<Handle>)>>,
    pub(super) loads: Vec<Value>,
    pub(super) rigging: Vec<Value>,
    pub(super) site: Map<String, Value>,
    pub(super) zones: Vec<Value>,
    pub(super) dims: Vec<Value>,
}

pub(super) fn draw(s: &mut Session, plan: &LiftPlan, text: &str, replace: bool, before: &Arc<cadcraft_doc::Drawing>) -> R<Value> {
    let k = metres_scale(s.doc().map_err(|e| fail("draw_failed", "", e))?.header.i64("INSUNITS", 0));
    if !(k.is_finite() && k > 0.0) {
        return Err(fail("draw_failed", "", "the drawing's units have no length"));
    }
    let mut c = Ctx {
        s,
        plan,
        before: before.clone(),
        k,
        tracked: Vec::new(),
        warnings: Vec::new(),
        checks: Vec::new(),
        cranes: BTreeMap::new(),
        loads: Vec::new(),
        rigging: Vec::new(),
        site: Map::new(),
        zones: Vec::new(),
        dims: Vec::new(),
    };
    c.run(text, replace)
}

impl Ctx<'_> {
    fn doc(&self) -> R<&cadcraft_doc::Drawing> {
        self.s.doc().map_err(|e| fail("draw_failed", "", e))
    }

    /// Runs command `id`; every entity it makes is tracked under `role` and `pointer`.
    fn cmd(&mut self, id: &str, params: Value, role: &str, pointer: &str) -> R<Value> {
        let before = store::handles(self.doc()?);
        let spec = crate::cmd::find_command(id).ok_or_else(|| fail("draw_failed", pointer, format!("no command {id}")))?;
        let r = (spec.run)(self.s, &params).map_err(|e| fail("draw_failed", pointer, format!("{id}: {e}")))?;
        let made: Vec<Handle> = store::entities(self.doc()?).filter(|e| !before.contains(&e.handle)).map(|e| e.handle).collect();
        self.tracked.extend(made.into_iter().map(|h| (h, role.to_string(), pointer.to_string())));
        Ok(r)
    }

    fn handle(r: &Value, key: &str, pointer: &str) -> R<Handle> {
        r.get(key)
            .and_then(Value::as_str)
            .and_then(Handle::parse_hex)
            .ok_or_else(|| fail("draw_failed", pointer, format!("a command gave no `{key}`")))
    }

    fn inspect(&mut self, h: Handle, pointer: &str) -> R<Value> {
        let spec = crate::cmd::find_command("lift.inspect").ok_or_else(|| fail("draw_failed", pointer, "no command lift.inspect"))?;
        (spec.run)(self.s, &json!({ "handle": h.hex() })).map_err(|e| fail("draw_failed", pointer, e))
    }

    fn params_of(&self, h: Handle) -> Option<LiftParams> {
        self.s.doc().ok()?.lift_of(h).cloned()
    }

    /// Puts `h` on `layer`.
    fn on_layer(&mut self, h: Handle, layer: &str, pointer: &str) -> R<()> {
        let d = self.s.doc_mut().map_err(|e| fail("draw_failed", pointer, e))?;
        d.ensure_layer(layer);
        d.modify_entity(h, |e| e.common.layer = layer.to_string()).map_err(|e| fail("draw_failed", pointer, e))
    }

    /// The layer of stage `index`: later stages dashed when the drawing has a dashed linetype.
    fn make_stage_layer(&mut self, name: &str, later: bool) {
        if let Ok(d) = self.s.doc_mut() {
            d.ensure_layer(name);
            let dashed = later && d.linetype("DASHED").is_some();
            if let Some(l) = d.layer_mut(name) {
                l.linetype = if dashed { "DASHED".into() } else { "Continuous".into() };
            }
        }
    }

    fn run(&mut self, text: &str, replace: bool) -> R<Value> {
        let plan = self.plan;
        let id = plan.id.clone();
        // What the plan drew before.
        let d = self.doc()?;
        let drawn_before: Vec<Handle> = store::entities(d).filter(|e| store::tag_of(e).is_some_and(|(p, _, _)| p == id)).map(|e| e.handle).collect();
        if !drawn_before.is_empty() && !replace {
            return Err(Problem::new("plan_exists", "/id", format!("a plan \"{id}\" is already drawn here; draw it with `replace` to redraw it")));
        }
        let overwritten: Vec<String> = drawn_before
            .iter()
            .filter_map(|h| d.entity(*h))
            .filter(|e| store::tag_of(e).is_some_and(|(_, role, print)| role != "data" && print != store::fingerprint(d, e)))
            .map(|e| e.handle.hex())
            .collect();
        let layout_of_role = |role: &str| {
            drawn_before
                .iter()
                .filter(|h| d.entity(**h).is_some_and(|e| store::tag_of(e).is_some_and(|t| t.1 == role)))
                .find_map(|h| d.layouts.iter().find(|l| l.entities.iter().any(|e| e.handle == *h)).map(|l| l.name.clone()))
        };
        let old_layout = layout_of_role("titleBlock");
        let old_data_layout = layout_of_role("dataTitleBlock");
        let d = self.s.doc_mut().map_err(|e| fail("draw_failed", "", e))?;
        for h in &drawn_before {
            d.remove_entity(*h);
        }
        self.cmd("layout.set", json!({ "name": "Model" }), "", "")?;

        self.site()?;
        self.plan_view()?;
        self.elevations()?;
        self.geometry_checks()?;
        self.check_markers()?;
        self.zones_and_dims()?;
        self.keep_file(text)?;
        let (layout, title) = self.title_block(old_layout)?;
        let table = self.data_table(&layout, old_data_layout)?;
        let all = self.all_warnings();
        self.keep_checks(&all)?;
        self.tag_everything()?;

        let cranes_json: Map<String, Value> = self
            .cranes
            .iter()
            .map(|(c, st)| {
                let stages: Map<String, Value> =
                    st.iter().map(|(sid, (e, p))| (sid.clone(), json!({ "elevation": e.map(|h| h.hex()), "plan": p.map(|h| h.hex()) }))).collect();
                (c.clone(), Value::Object(stages))
            })
            .collect();
        Ok(json!({
            "ok": true,
            "planId": id,
            "layout": layout,
            "handles": {
                "cranes": cranes_json,
                "loads": self.loads,
                "rigging": self.rigging,
                "site": self.site,
                "zones": self.zones,
                "dims": self.dims,
                "titleBlock": title.hex(),
                "table": table,
            },
            "warnings": all,
            "overwritten": overwritten,
            "disclaimer": DISCLAIMER,
        }))
    }

    fn wants(&self, view: &str) -> bool {
        match &self.plan.sheet {
            Some(sh) if !sh.views.is_empty() => sh.views.iter().any(|v| word(v) == view),
            _ => true,
        }
    }

    fn site(&mut self) -> R<()> {
        let Some(site) = self.plan.site.as_ref() else { return Ok(()) };
        if !self.wants("plan") {
            return Ok(());
        }
        self.s.doc_mut().map_err(|e| fail("draw_failed", "", e))?.ensure_layer("LIFT-SITE");
        for (i, o) in site.objects.iter().enumerate() {
            let ptr = format!("/site/objects/{i}");
            let mut params = Map::new();
            params.insert("kind".into(), json!(word(&o.kind)));
            params.insert("widthM".into(), json!(o.width_m));
            if let Some(v) = o.depth_m {
                params.insert("depthM".into(), json!(v));
            }
            if let Some(v) = o.height_m {
                params.insert("heightM".into(), json!(v));
            }
            let r = self.cmd(
                "lift.place",
                json!({ "type": "site", "view": "plan", "at": [o.at[0] * self.k, o.at[1] * self.k], "rotation": o.rotation_deg.unwrap_or(0.0), "params": params }),
                "site",
                &ptr,
            )?;
            let h = Self::handle(&r, "handle", &ptr)?;
            self.on_layer(h, "LIFT-SITE", &ptr)?;
            self.site.insert(o.id.clone(), json!(h.hex()));
            if let Some(label) = &o.label {
                self.caption(label, o.at[0], o.at[1], &ptr, "siteLabel")?;
            }
        }
        Ok(())
    }

    /// A line of text at site metres `(x, y)` on the captions layer.
    fn caption(&mut self, text: &str, x: f64, y: f64, pointer: &str, role: &str) -> R<()> {
        let n = self.tracked.len();
        self.cmd("text", json!({ "at": [x * self.k, y * self.k], "text": text, "height": CAPTION_H_M * self.k }), role, pointer)?;
        let made: Vec<Handle> = self.tracked.get(n..).unwrap_or_default().iter().map(|t| t.0).collect();
        for h in made {
            self.on_layer(h, "LIFT-PLAN-CAPTIONS", pointer)?;
        }
        Ok(())
    }

    /// The parameters of `c` posed as `pose`, as `lift.place` takes them.
    fn crane_params(c: &Crane, pose: &Pose) -> Value {
        let mut p = Map::new();
        if let Some(v) = pose.slew_deg {
            p.insert("slewDeg".into(), json!(v));
        }
        let mut boom = Map::new();
        let cfg = c.configuration.as_ref();
        if let Some(b) = cfg.and_then(|g| g.boom.as_ref()) {
            boom.insert("lengthM".into(), json!(b.length_m));
            if let Some(n) = b.sections {
                boom.insert("sections".into(), json!(n));
            }
        }
        if let Some(v) = pose.boom_angle_deg {
            boom.insert("angleDeg".into(), json!(v));
        }
        if let Some(v) = pose.trolley_m {
            boom.insert("trolleyM".into(), json!(v));
        }
        if !boom.is_empty() {
            p.insert("boom".into(), Value::Object(boom));
        }
        if let Some(j) = cfg.and_then(|g| g.jib.as_ref()) {
            let mut jib = Map::new();
            jib.insert("lengthM".into(), json!(j.length_m));
            if let Some(kind) = j.kind {
                jib.insert("kind".into(), json!(word(&kind)));
            }
            if let Some(v) = pose.jib_offset_deg {
                jib.insert("offsetDeg".into(), json!(v));
            }
            p.insert("jib".into(), Value::Object(jib));
        }
        if let Some(w) = cfg.and_then(|g| g.counterweight.as_ref()) {
            let mut cw = Map::new();
            if let Some(n) = w.slabs {
                cw.insert("slabs".into(), json!(n));
            }
            if let Some(b) = w.carbody {
                cw.insert("carbody".into(), json!(b));
            }
            if !cw.is_empty() {
                p.insert("counterweight".into(), Value::Object(cw));
            }
        }
        if let Some(sl) = cfg.and_then(|g| g.superlift.as_ref()) {
            p.insert("superlift".into(), json!({ "kind": word(&sl.kind) }));
        }
        if let Some(o) = cfg.and_then(|g| g.outriggers.as_ref()) {
            let mut out = Map::new();
            if let Some(v) = o.position {
                out.insert("position".into(), json!(word(&v)));
            }
            if let Some(v) = o.pad_m {
                out.insert("padM".into(), json!(v));
            }
            if let Some(v) = o.mats {
                out.insert("mats".into(), json!(v));
            }
            if !out.is_empty() {
                p.insert("outriggers".into(), Value::Object(out));
            }
        }
        if let Some(v) = pose.articulation_deg {
            p.insert("chassis".into(), json!({ "articulationDeg": v }));
        }
        if let Some(Value::Object(d)) = c.dims.as_ref().and_then(|d| serde_json::to_value(d).ok()) {
            let d: Map<String, Value> = d.into_iter().filter(|(k, v)| !k.starts_with("x-") && !v.is_null()).collect();
            if !d.is_empty() {
                p.insert("dims".into(), Value::Object(d));
            }
        }
        Value::Object(p)
    }

    /// One crane in one stage drawn in plan: placed at its site position and heading, posed by
    /// the radius where the file gives one, its hook height set.
    fn plan_crane(&mut self, c: &Crane, stage_ix: usize, m: usize, stage_id: &str) -> R<Handle> {
        let ptr = format!("/stages/{stage_ix}/cranes/{m}");
        let Some(sc) = self.plan.stages.get(stage_ix).and_then(|s| s.cranes.get(m)) else {
            return Err(fail("draw_failed", &ptr, "no such stage entry"));
        };
        let pose = &sc.pose;
        let type_name = word(&c.crane_type);
        let r = self.cmd(
            "lift.place",
            json!({
                "type": type_name, "view": "plan",
                "at": [c.position.at[0] * self.k, c.position.at[1] * self.k],
                "rotation": c.position.heading_deg.unwrap_or(0.0),
                "params": Self::crane_params(c, pose),
            }),
            "crane",
            &ptr,
        )?;
        let h = Self::handle(&r, "handle", &ptr)?;
        self.on_layer(h, &stage_layer(stage_id), &ptr)?;
        if let Some(radius) = pose.radius_m {
            let by_angle = pose.boom_angle_deg.is_some() || pose.trolley_m.is_some();
            if !by_angle {
                let spec = crate::cmd::find_command("lift.radius").ok_or_else(|| fail("draw_failed", &ptr, "no command lift.radius"))?;
                (spec.run)(self.s, &json!({ "handle": h.hex(), "radiusM": radius }))
                    .map_err(|e| fail("radius_unreachable", &format!("{ptr}/pose/radiusM"), e))?;
            } else if let Some(p) = self.params_of(h) {
                // Both given: drawn by the angle (or trolley); the radius is checked, never forced.
                let got = anchors(&p).radius_m;
                if lengths_differ(radius, got) {
                    self.checks.push(
                        Check::new(
                            "radius_mismatch",
                            format!("{ptr}/pose/radiusM"),
                            format!("the pose says a radius of {radius} m, but drawn by its angle (or trolley) the hook is at {got:.3} m; it is drawn as the angle says"),
                        )
                        .of(&c.id, stage_id)
                        .at(c.position.at)
                        .numbers(radius, got),
                    );
                }
            }
        }
        if let Some(height) = pose.hook_height_m {
            self.hook_height(h, height, &ptr, c, stage_id)?;
        }
        Ok(h)
    }

    /// Lowers or raises the hook to `height` metres above the ground, from where the hoist line
    /// leaves the crane; when the hook cannot be there it is drawn as near as it can be, and the
    /// check says so.
    fn hook_height(&mut self, h: Handle, height: f64, ptr: &str, c: &Crane, stage_id: &str) -> R<()> {
        let Some(mut p) = self.params_of(h) else { return Ok(()) };
        p.view = View::Elevation;
        let hang = anchors(&p).hang.y;
        self.cmd("lift.set", json!({ "handle": h.hex(), "params": { "hookDropM": (hang - height).max(0.0) } }), "", ptr)?;
        let drawn = self.params_of(h).map(|mut q| {
            q.view = View::Elevation;
            anchors(&q).hook.y
        });
        if let Some(drawn) = drawn
            && lengths_differ(height, drawn)
        {
            self.checks.push(
                Check::new(
                    "hook_height_unreachable",
                    format!("{ptr}/pose/hookHeightM"),
                    format!("the pose puts the hook {height} m above the ground, but the hoist line leaves the crane {hang:.3} m up and the hook can be no nearer than {drawn:.3} m; it is drawn there"),
                )
                .of(&c.id, stage_id)
                .at(c.position.at)
                .numbers(height, drawn),
            );
        }
        Ok(())
    }

    pub(super) fn hook_world(&mut self, crane: Handle, ptr: &str) -> R<[f64; 2]> {
        let i = self.inspect(crane, ptr)?;
        match (i["anchors"]["hook"][0].as_f64(), i["anchors"]["hook"][1].as_f64()) {
            (Some(x), Some(y)) => Ok([x, y]),
            _ => Err(fail("draw_failed", ptr, "the crane's hook is not a point in the drawing")),
        }
    }

    fn place_load(&mut self, l: &Load, view: &str, at: [f64; 2], ptr: &str) -> R<Handle> {
        let r = self.cmd(
            "lift.place",
            json!({
                "type": "load", "view": view, "at": at,
                "params": { "shape": word(&l.shape), "lengthM": l.length_m, "widthM": l.width_m, "heightM": l.height_m, "label": l.label.clone().unwrap_or_default() },
            }),
            "load",
            ptr,
        )?;
        Self::handle(&r, "handle", ptr)
    }

    /// Rigging hung from `crane`'s hook as the file describes it (the first crane's also holds
    /// `load` by its pick points), placed by hand for a shackle, which `lift.rig` does not make.
    fn hang_rigging(&mut self, view: &str, crane: Handle, load: Option<Handle>, rg: Option<&Rigging>, ptr: &str) -> R<Handle> {
        let kind = rg.map(|r| word(&r.kind)).unwrap_or_else(|| "sling2Leg".into());
        let mut extra = Map::new();
        if let Some(r) = rg {
            for (key, v) in [("spreadM", r.spread_m), ("spreadWidthM", r.spread_width_m), ("dropM", r.drop_m)] {
                if let Some(v) = v {
                    extra.insert(key.into(), json!(v));
                }
            }
        }
        let leg = rg.and_then(|r| r.leg_m);
        let rig = match (load, kind.as_str()) {
            (Some(load), k) if k != "shackle" => {
                let mut p = json!({ "crane": crane.hex(), "load": load.hex(), "kind": kind });
                if let Some(v) = leg {
                    p["legM"] = json!(v);
                }
                let r = self.cmd("lift.rig", p, "rigging", ptr)?;
                let rig = Self::handle(&r, "rigging", ptr)?;
                if !extra.is_empty() {
                    self.cmd("lift.set", json!({ "handle": rig.hex(), "params": extra }), "", ptr)?;
                }
                rig
            }
            _ => {
                let hook = self.hook_world(crane, ptr)?;
                let mut params = extra;
                params.insert("kind".into(), json!(kind));
                if let Some(v) = leg {
                    params.insert("lengthM".into(), json!(v));
                }
                let r = self.cmd("lift.place", json!({ "type": "rigging", "view": view, "at": hook, "params": params }), "rigging", ptr)?;
                let rig = Self::handle(&r, "handle", ptr)?;
                self.cmd("lift.attach", json!({ "handle": rig.hex(), "to": crane.hex(), "anchor": "hook" }), "", ptr)?;
                if let Some(load) = load {
                    self.cmd("lift.attach", json!({ "handle": load.hex(), "to": rig.hex(), "anchor": "bottom" }), "", ptr)?;
                }
                rig
            }
        };
        Ok(rig)
    }

    fn plan_view(&mut self) -> R<()> {
        if !self.wants("plan") {
            return Ok(());
        }
        let plan = self.plan;
        for (j, stage) in plan.stages.iter().enumerate() {
            let layer = stage_layer(&stage.id);
            self.make_stage_layer(&layer, j > 0);
            let mut hung: BTreeMap<&str, Handle> = BTreeMap::new();
            for (m, sc) in stage.cranes.iter().enumerate() {
                let Some(crane) = plan.cranes.iter().find(|c| c.id == sc.crane) else { continue };
                let ptr = format!("/stages/{j}/cranes/{m}");
                let h = self.plan_crane(crane, j, m, &stage.id)?;
                self.cranes.entry(crane.id.clone()).or_default().entry(stage.id.clone()).or_default().1 = Some(h);
                let Some(load_id) = sc.load.as_deref() else { continue };
                let Some(load) = load_named(plan, load_id) else { continue };
                let rg = rigging_for(plan, &crane.id, load_id);
                match hung.get(load_id).copied() {
                    None => {
                        let hook = self.hook_world(h, &ptr)?;
                        let lh = self.place_load(load, "plan", hook, &ptr)?;
                        let rig = self.hang_rigging("plan", h, Some(lh), rg, &ptr)?;
                        self.on_layer(lh, &layer, &ptr)?;
                        self.on_layer(rig, &layer, &ptr)?;
                        self.loads.push(json!({ "handle": lh.hex(), "stage": stage.id, "view": "plan", "crane": crane.id, "load": load_id }));
                        self.rigging.push(json!({ "handle": rig.hex(), "stage": stage.id, "view": "plan", "crane": crane.id, "load": load_id }));
                        hung.insert(load_id, lh);
                    }
                    Some(_) => {
                        // A tandem lift: this crane's rigging hangs from its own hook; the load
                        // is held by the first crane's.
                        let rig = self.hang_rigging("plan", h, None, rg, &ptr)?;
                        self.on_layer(rig, &layer, &ptr)?;
                        self.rigging.push(json!({ "handle": rig.hex(), "stage": stage.id, "view": "plan", "crane": crane.id, "load": load_id }));
                    }
                }
            }
        }
        Ok(())
    }

    fn elevations(&mut self) -> R<()> {
        if !self.wants("elevation") {
            return Ok(());
        }
        let plan = self.plan;
        // Each elevation to draw: which crane, which stage entry, its crane parameters (from
        // the plan crane when there is one, else placed afresh below), and its slot.
        struct Item {
            j: usize,
            m: usize,
            crane_ix: usize,
            params: LiftParams,
            bounds: sheet::Bounds,
        }
        let mut items: Vec<Item> = Vec::new();
        let mut order: Vec<(usize, usize, usize)> = Vec::new();
        for (ci, c) in plan.cranes.iter().enumerate() {
            for (j, st) in plan.stages.iter().enumerate() {
                if let Some(m) = st.cranes.iter().position(|sc| sc.crane == c.id) {
                    order.push((ci, j, m));
                }
            }
        }
        for (ci, j, m) in order {
            let Some(crane) = plan.cranes.get(ci) else { continue };
            let Some(stage) = plan.stages.get(j) else { continue };
            let ptr = format!("/stages/{j}/cranes/{m}");
            let existing = self.cranes.get(&crane.id).and_then(|s| s.get(&stage.id)).and_then(|(_, p)| *p);
            let params = match existing.and_then(|h| self.params_of(h)) {
                Some(p) => p,
                None => {
                    // No plan was drawn (the sheet shows elevations only): pose a crane here.
                    let h = self.plan_crane(crane, j, m, &stage.id)?;
                    let p = self.params_of(h).ok_or_else(|| fail("draw_failed", &ptr, "the crane has no parameters"))?;
                    let d = self.s.doc_mut().map_err(|e| fail("draw_failed", &ptr, e))?;
                    d.remove_entity(h);
                    self.tracked.retain(|t| t.0 != h);
                    p
                }
            };
            let load_half = stage
                .cranes
                .get(m)
                .and_then(|sc| sc.load.as_deref())
                .and_then(|l| load_named(plan, l))
                .map_or(0.0, |l| l.length_m.max(l.width_m) / 2.0);
            let Some(bounds) = sheet::elevation_bounds(&params, load_half) else { continue };
            items.push(Item { j, m, crane_ix: ci, params, bounds });
        }
        // The plan's left edge, in site metres.
        let mut min_x = f64::INFINITY;
        for (ci, c) in plan.cranes.iter().enumerate() {
            let _ = ci;
            if let Some(p) = items.iter().find(|i| plan.cranes.get(i.crane_ix).is_some_and(|x| x.id == c.id)).map(|i| &i.params) {
                min_x = min_x.min(c.position.at[0] - sheet::plan_reach(p));
            }
        }
        for o in plan.site.iter().flat_map(|s| s.objects.iter()) {
            min_x = min_x.min(o.at[0] - o.width_m.hypot(o.depth_m.unwrap_or(o.width_m)) / 2.0);
        }
        if !min_x.is_finite() {
            min_x = 0.0;
        }
        let widths: Vec<f64> = items.iter().map(|i| i.bounds.max_x - i.bounds.min_x + 2.0 * MARGIN_M).collect();
        let starts = sheet::slots(&widths, min_x);
        self.s.doc_mut().map_err(|e| fail("draw_failed", "", e))?.ensure_layer("LIFT-PLAN-CAPTIONS");
        for ((item, width), left) in items.iter().zip(&widths).zip(&starts) {
            let Some(crane) = plan.cranes.get(item.crane_ix) else { continue };
            let Some(stage) = plan.stages.get(item.j) else { continue };
            let ptr = format!("/stages/{}/cranes/{}", item.j, item.m);
            let layer = stage_layer(&stage.id);
            self.make_stage_layer(&layer, item.j > 0);
            // The crane as the plan drew it, drawn again in elevation, its slew centre placed so
            // its left-most point is a margin inside the slot.
            let x = left + MARGIN_M - item.bounds.min_x;
            let mut body = serde_json::to_value(&item.params.kind).unwrap_or(Value::Null);
            if let Some(o) = body.as_object_mut() {
                o.insert("view".into(), json!("elevation"));
            }
            let r = self.cmd(
                "lift.place",
                json!({ "type": word(&crane.crane_type), "view": "elevation", "at": [x * self.k, 0.0], "params": body }),
                "crane",
                &ptr,
            )?;
            let h = Self::handle(&r, "handle", &ptr)?;
            self.on_layer(h, &layer, &ptr)?;
            self.cranes.entry(crane.id.clone()).or_default().entry(stage.id.clone()).or_default().0 = Some(h);
            // The ground under it.
            let gl = self.cmd(
                "lift.place",
                json!({ "type": "site", "view": "elevation", "at": [(left + width / 2.0) * self.k, 0.0], "params": { "kind": "groundLine", "widthM": width.max(0.1), "heightM": 0.5 } }),
                "ground",
                &ptr,
            )?;
            let gh = Self::handle(&gl, "handle", &ptr)?;
            self.on_layer(gh, "LIFT-SITE", &ptr)?;
            if let Some(load_id) = stage.cranes.get(item.m).and_then(|sc| sc.load.as_deref())
                && let Some(load) = load_named(plan, load_id)
            {
                let rg = rigging_for(plan, &crane.id, load_id);
                let hook = self.hook_world(h, &ptr)?;
                let lh = self.place_load(load, "elevation", hook, &ptr)?;
                let rig = self.hang_rigging("elevation", h, Some(lh), rg, &ptr)?;
                self.on_layer(lh, &layer, &ptr)?;
                self.on_layer(rig, &layer, &ptr)?;
                self.loads.push(json!({ "handle": lh.hex(), "stage": stage.id, "view": "elevation", "crane": crane.id, "load": load_id }));
                self.rigging.push(json!({ "handle": rig.hex(), "stage": stage.id, "view": "elevation", "crane": crane.id, "load": load_id }));
            }
            let name = crane.label.clone().unwrap_or_else(|| crane.id.clone());
            let stage_name = stage.name.clone().unwrap_or_else(|| stage.id.clone());
            self.caption(&format!("{name} \u{b7} Stage: {stage_name}"), left + MARGIN_M, item.bounds.max_y + CAPTION_LIFT_M, &ptr, "caption")?;
        }
        Ok(())
    }

    fn zones_and_dims(&mut self) -> R<()> {
        let plan = self.plan;
        let first = plan.stages.first().map(|s| s.id.clone()).unwrap_or_default();
        for (i, z) in plan.zones.iter().enumerate() {
            let ptr = format!("/zones/{i}");
            let stage = z.stage.clone().unwrap_or_else(|| first.clone());
            let Some(h) = self.cranes.get(&z.crane).and_then(|s| s.get(&stage)).and_then(|(_, p)| *p) else {
                self.warnings.push(json!({ "code": "zone_needs_plan", "pointer": ptr, "message": "a zone is drawn on the plan, and this sheet shows no plan of that crane in that stage" }));
                continue;
            };
            let mut p = json!({ "crane": h.hex(), "kind": word(&z.kind) });
            if let Some(m) = z.margin_m {
                p["marginM"] = json!(m);
            }
            let r = self.cmd("lift.zone", p, "zone", &ptr)?;
            self.zones.push(r["handle"].clone());
        }
        for (i, dm) in plan.dimensions.iter().enumerate() {
            let ptr = format!("/dimensions/{i}");
            let stage = dm.stage.clone().unwrap_or_else(|| first.clone());
            let what = word(&dm.what);
            let in_plan = matches!(what.as_str(), "radius" | "tailSwing");
            let pair = self.cranes.get(&dm.crane).and_then(|s| s.get(&stage)).copied();
            let Some(h) = pair.and_then(|(e, p)| if in_plan { p } else { e }) else {
                self.warnings.push(json!({ "code": "dimension_needs_view", "pointer": ptr, "message": format!("a {what} dimension is drawn on the {}, which this sheet does not show for that crane", if in_plan { "plan" } else { "elevation" }) }));
                continue;
            };
            let r = self.cmd("lift.dim", json!({ "crane": h.hex(), "what": what }), "dimension", &ptr)?;
            self.dims.push(r["handle"].clone());
        }
        Ok(())
    }

    /// The plan's file kept in the drawing on marker points, so it can be read back, and the
    /// plan found and replaced later.
    fn keep_file(&mut self, text: &str) -> R<()> {
        let id = self.plan.id.clone();
        let d = self.s.doc_mut().map_err(|e| fail("draw_failed", "", e))?;
        d.ensure_layer(store::DATA_LAYER);
        if let Some(l) = d.layer_mut(store::DATA_LAYER) {
            l.plot = false;
        }
        for tags in store::markers(store::DATA, &id, text) {
            let mut common = Common { layer: store::DATA_LAYER.into(), ..Common::default() };
            set_xdata_app(&mut common.xdata, store::APP, Some(&tags));
            d.add(&Space::Model, common, EntityKind::Point(Point { p: Vec3::ZERO, angle: 0.0 })).map_err(|e| fail("draw_failed", "", e))?;
        }
        Ok(())
    }

    /// Every notice of the draw as JSON: the geometry checks first, then the notices about the
    /// sheet, each with its kind and severity.
    fn all_warnings(&self) -> Vec<Value> {
        let mut all: Vec<Value> = self.checks.iter().map(Check::to_json).collect();
        for w in &self.warnings {
            let mut w = w.clone();
            if let Some(o) = w.as_object_mut() {
                o.entry("kind").or_insert(json!("sheet"));
                o.entry("severity").or_insert(json!("warning"));
            }
            all.push(w);
        }
        all
    }

    /// A small amber ring on the layer `LIFT-CHECKS` (not plotted) at each check that has a place,
    /// so it can be found in the drawing.
    fn check_markers(&mut self) -> R<()> {
        let located: Vec<(String, [f64; 2])> = self.checks.iter().filter_map(|c| c.at.map(|a| (c.pointer.clone(), a))).collect();
        if located.is_empty() {
            return Ok(());
        }
        let k = self.k;
        let d = self.s.doc_mut().map_err(|e| fail("draw_failed", "", e))?;
        d.ensure_layer(CHECKS_LAYER);
        if let Some(l) = d.layer_mut(CHECKS_LAYER) {
            l.plot = false;
        }
        let mut made = Vec::new();
        for (pointer, at) in located {
            let common = Common { layer: CHECKS_LAYER.into(), color: cadcraft_color::Color::Index(40), ..Common::default() };
            let ring = cadcraft_doc::Circle { center: Vec3::new(at[0] * k, at[1] * k, 0.0), radius: 0.75 * k };
            let h = d.add(&Space::Model, common, EntityKind::Circle(ring)).map_err(|e| fail("draw_failed", &pointer, e))?;
            made.push((h, "check".to_string(), pointer));
        }
        self.tracked.extend(made);
        Ok(())
    }

    /// The notices of this draw kept in the drawing, so `lift.plan.checks` can give them back
    /// after the drawing is saved and reopened.
    fn keep_checks(&mut self, all: &[Value]) -> R<()> {
        let id = self.plan.id.clone();
        let text = serde_json::to_string(all).map_err(|e| fail("draw_failed", "", e))?;
        let d = self.s.doc_mut().map_err(|e| fail("draw_failed", "", e))?;
        for tags in store::markers(store::CHECKS, &id, &text) {
            let mut common = Common { layer: store::DATA_LAYER.into(), ..Common::default() };
            set_xdata_app(&mut common.xdata, store::APP, Some(&tags));
            d.add(&Space::Model, common, EntityKind::Point(Point { p: Vec3::ZERO, angle: 0.0 })).map_err(|e| fail("draw_failed", "", e))?;
        }
        Ok(())
    }

    fn title_block(&mut self, old_layout: Option<String>) -> R<(String, Handle)> {
        let plan = self.plan;
        let paper = match plan.sheet.as_ref().and_then(|s| s.paper) {
            Some(Paper::A1) => "A1",
            _ => "A3",
        };
        let default = format!("Lift plan {paper}");
        let layout = match old_layout {
            Some(n) => n,
            None if self.doc()?.layout(&default).is_some() => format!("{default} - {}", plan.id),
            None => default,
        };
        let mut values = Map::new();
        let fit = self.sheet_scale(paper)?;
        if let Some(t) = &plan.title_block {
            for (tag, v) in [
                ("PROJECT", &t.project),
                ("CLIENT", &t.client),
                ("TITLE", &t.title),
                ("DRAWING_NO", &t.drawing_no),
                ("REVISION", &t.revision),
                ("SCALE", &None),
                ("SHEET", &t.sheet),
                ("DATE", &t.date),
                ("DRAWN_BY", &t.drawn_by),
                ("CHECKED_BY", &t.checked_by),
                ("APPROVED_BY", &t.approved_by),
            ] {
                if let Some(v) = v {
                    values.insert(tag.into(), json!(v));
                }
            }
        }
        if let Some(f) = &fit {
            values.insert("SCALE".into(), json!(f.label));
        } else if let Some(v) = plan.title_block.as_ref().and_then(|t| t.scale.as_ref()) {
            values.insert("SCALE".into(), json!(v));
        }
        let r = self.cmd("lift.titleblock", json!({ "paper": paper, "layout": layout, "values": values }), "titleBlock", "/titleBlock")?;
        let h = Self::handle(&r, "handle", "/titleBlock")?;
        let name = r["layout"].as_str().unwrap_or(&layout).to_string();
        if let Some(f) = fit {
            self.frame_content(&name, &f)?;
        }
        Ok((name, h))
    }

    /// The box of everything the plan drew in model space, text boxes and circles included.
    fn content_bounds(&self) -> R<Bounds2> {
        let d = self.doc()?;
        let mut b = Bounds2::EMPTY;
        for (h, _, _) in &self.tracked {
            if let Some(e) = d.entity(*h)
                && d.space_of(*h) == Some(Space::Model)
            {
                let eb = entity_bounds(d, e, 0);
                if !eb.is_empty() && eb.min.is_finite() && eb.max.is_finite() {
                    b = b.union(&eb);
                }
            }
        }
        Ok(b)
    }

    /// The scale the sheet is drawn at, from what it holds: the title block's own `1:N` when
    /// everything fits at it, else the largest standard scale at which it does (and the title
    /// block says so); `None` when nothing was drawn in model space.
    fn sheet_scale(&mut self, paper: &str) -> R<Option<SheetFit>> {
        let b = self.content_bounds()?;
        if b.is_empty() {
            return Ok(None);
        }
        let (w, h) = if paper == "A1" { (841.0, 594.0) } else { (420.0, 297.0) };
        // The drawing area `lift.titleblock` gives the viewport.
        let (area_w, area_h) = ((w - TB_MARGIN - 2.0) - (TB_LEFT + 2.0), (h - TB_MARGIN - 2.0) - (TB_MARGIN + TB_HEIGHT + 2.0));
        let k = self.k;
        let (cw, ch) = (b.width(), b.height());
        let typed = self.plan.title_block.as_ref().and_then(|t| t.scale.clone()).filter(|t| !t.trim().is_empty());
        let fitting = sheet::largest_fitting(cw, ch, k, area_w, area_h);
        let (label, paper_per_unit) = match typed.as_deref() {
            Some(t) => match sheet::one_to_n(t) {
                Some(n) if sheet::fits(cw, ch, sheet::paper_per_unit(n, k), area_w, area_h) => (t.to_string(), sheet::paper_per_unit(n, k)),
                Some(n) => {
                    self.warnings.push(json!({
                        "code": "scale_changed_to_fit",
                        "pointer": "/titleBlock/scale",
                        "message": format!("everything drawn does not fit the sheet at the stated scale 1:{n}, so it is drawn at 1:{fitting} and the title block says 1:{fitting}"),
                    }));
                    (format!("1:{fitting}"), sheet::paper_per_unit(fitting, k))
                }
                // Words with no digit (NTS, As shown) stay as typed and the drawing is fitted to the
                // sheet. Anything that reads as a scale but is not a usable 1:N (2:1, 1:200 (A3),
                // 1:0, 50 %) would print a scale the drawing does not have: the sheet says the
                // scale it is drawn at instead, and warns.
                None if !t.chars().any(|c| c.is_ascii_digit()) => {
                    let s = ((area_w - 2.0 * sheet::FIT_MARGIN_MM) / cw.max(1e-12)).min((area_h - 2.0 * sheet::FIT_MARGIN_MM) / ch.max(1e-12));
                    (t.to_string(), s)
                }
                None => {
                    let shown: String = t.chars().filter(|c| !c.is_control()).take(40).collect();
                    self.warnings.push(json!({
                        "code": "scale_changed_to_fit",
                        "pointer": "/titleBlock/scale",
                        "message": format!("the stated scale \"{shown}\" is not a scale of the form 1:N, so the sheet is drawn at 1:{fitting} and the title block says 1:{fitting}"),
                    }));
                    (format!("1:{fitting}"), sheet::paper_per_unit(fitting, k))
                }
            },
            None => (format!("1:{fitting}"), sheet::paper_per_unit(fitting, k)),
        };
        // Printed height of the smallest text the sheet draws, mm.
        let printed = sheet::SMALLEST_TEXT_M * k * paper_per_unit;
        if printed < sheet::MIN_PRINTED_MM {
            self.warnings.push(json!({
                "code": "scale_too_small_to_read",
                "pointer": "/titleBlock/scale",
                "message": format!("to fit one sheet the drawing is scaled so small that its smallest text prints {printed:.2} mm high; split the lift over more than one plan, or bring the elevations closer"),
            }));
        }
        Ok(Some(SheetFit { label, paper_per_unit, centre: b.center() }))
    }

    /// Points the sheet's viewport at the content: centred on its box, at the scale chosen.
    fn frame_content(&mut self, layout: &str, f: &SheetFit) -> R<()> {
        let vps: Vec<Handle> = self
            .doc()?
            .layout(layout)
            .map(|l| l.entities.iter().filter(|e| matches!(e.kind, EntityKind::Viewport(_))).map(|e| e.handle).collect())
            .unwrap_or_default();
        let d = self.s.doc_mut().map_err(|e| fail("draw_failed", "/titleBlock", e))?;
        for v in vps {
            d.modify_entity(v, |e| {
                if let EntityKind::Viewport(vp) = &mut e.kind {
                    vp.view_center = f.centre;
                    vp.view_height = vp.height / f.paper_per_unit;
                }
            })
            .map_err(|e| fail("draw_failed", "/titleBlock", e))?;
        }
        Ok(())
    }

    /// A block named `name` of the table's marks, its top-left corner at `at` mm.
    fn make_block(&mut self, name: &str, marks: &[table::Mark], at: Vec2) -> R<()> {
        let d = self.s.doc_mut().map_err(|e| fail("draw_failed", "/liftData", e))?;
        d.ensure_layer("LIFT-DATA");
        let mut b = Block::new(name);
        b.description = "Craneye lift data table".into();
        for (color, kind) in table::entities(marks, at) {
            let common =
                Common { layer: "LIFT-DATA".into(), color, linetype: "ByLayer".into(), lineweight: Lineweight::ByLayer, ..Common::default() };
            b.entities.push(Entity { handle: d.new_handle(), common, kind });
        }
        d.blocks.insert(name.to_string(), Arc::new(b));
        Ok(())
    }

    /// Inserts block `name` on layout `layout` at the sheet's origin and tracks it.
    fn insert_block(&mut self, layout: &str, name: &str, role: &str) -> R<Handle> {
        self.cmd("layout.set", json!({ "name": layout }), "", "/liftData")?;
        let h = crate::cmd::blocks::insert(self.s, name, Vec2::ZERO, 1.0, 0.0, &Map::new()).map_err(|e| fail("draw_failed", "/liftData", e))?;
        self.on_layer(h, "LIFT-DATA", "/liftData")?;
        self.tracked.push((h, role.to_string(), "/liftData".to_string()));
        Ok(h)
    }

    /// The lift data table and the disclaimer on the sheet: beside the title box when the table
    /// fits there, else on a second sheet `Lift data` with its own title block, the main sheet then
    /// carrying the disclaimer and a note where the table went.
    fn data_table(&mut self, main: &str, old_data: Option<String>) -> R<Value> {
        let plan = self.plan;
        let (w, h) = match plan.sheet.as_ref().and_then(|s| s.paper) {
            Some(Paper::A1) => (841.0, 594.0),
            _ => (420.0, 297.0),
        };
        // Beside the title box: left of it, under the viewport's area.
        let box_left = w - TB_MARGIN - TB_WIDTH;
        let (x0, top) = (TB_LEFT + 2.0, TB_MARGIN + TB_HEIGHT - 1.0);
        let (avail_w, avail_h) = (box_left - 4.0 - x0, top - (TB_MARGIN + 2.0));
        let block = format!("CRANEYE_LIFT_DATA_{}", plan.id);
        let laid = table::lay_out(plan, table::CAPS[0]);
        let main_fits = laid.width <= avail_w && laid.height <= avail_h;
        if main_fits {
            self.warnings.extend(laid.warnings.iter().cloned());
            self.make_block(&block, &laid.marks, Vec2::new(x0, top))?;
            let ins = self.insert_block(main, &block, "table")?;
            if let Some(old) = old_data {
                // The table no longer needs the second sheet.
                if let Err(p) = self.cmd("layout.delete", json!({ "name": old }), "", "/liftData") {
                    self.warnings.push(json!({
                        "code": "layout_not_deleted",
                        "pointer": "/liftData",
                        "message": format!("the sheet \"{old}\" held this plan's lift data table before and could not be deleted: {}", p.message),
                    }));
                }
            }
            // And the note that said where it went.
            if let Ok(d) = self.s.doc_mut() {
                d.blocks.remove(&format!("CRANEYE_LIFT_NOTE_{}", plan.id));
            }
            self.cmd("layout.set", json!({ "name": main }), "", "/liftData")?;
            return Ok(json!({ "handle": ins.hex(), "layout": main, "block": block }));
        }
        // A second sheet, and on the first the disclaimer and where the table went.
        let paper = if h > 400.0 { "A1" } else { "A3" };
        let data_default = "Lift data".to_string();
        let data_name = match old_data {
            Some(n) => n,
            None if self.doc()?.layout(&data_default).is_some() => format!("{data_default} - {}", plan.id),
            None => data_default,
        };
        let mut values = Map::new();
        if let Some(t) = &plan.title_block {
            for (tag, v) in [
                ("PROJECT", &t.project),
                ("CLIENT", &t.client),
                ("TITLE", &t.title),
                ("DRAWING_NO", &t.drawing_no),
                ("REVISION", &t.revision),
                ("SHEET", &t.sheet),
                ("DATE", &t.date),
                ("DRAWN_BY", &t.drawn_by),
                ("CHECKED_BY", &t.checked_by),
                ("APPROVED_BY", &t.approved_by),
            ] {
                if let Some(v) = v {
                    values.insert(tag.into(), json!(v));
                }
            }
        }
        let r = self.cmd("lift.titleblock", json!({ "paper": paper, "layout": data_name, "values": values }), "dataTitleBlock", "/titleBlock")?;
        let data_layout = r["layout"].as_str().unwrap_or(&data_name).to_string();
        // A data sheet shows no drawing: its viewport goes.
        let vps: Vec<Handle> = self
            .doc()?
            .layout(&data_layout)
            .map(|l| l.entities.iter().filter(|e| matches!(e.kind, EntityKind::Viewport(_))).map(|e| e.handle).collect())
            .unwrap_or_default();
        if let Ok(d) = self.s.doc_mut() {
            for v in vps {
                d.remove_entity(v);
            }
        }
        self.warnings.push(json!({
            "code": "table_on_second_sheet",
            "pointer": "/liftData",
            "message": format!("the lift data table does not fit beside the title box, so it is on the sheet \"{data_layout}\"; the disclaimer is on both sheets"),
        }));
        let (avail2_w, top2) = (w - 12.0 - x0, h - 12.0);
        let avail2_h = top2 - (TB_MARGIN + TB_HEIGHT + 2.0);
        let mut laid = table::lay_out(plan, table::CAPS[0]);
        for cap in table::CAPS {
            laid = table::lay_out(plan, cap);
            if laid.width <= avail2_w {
                break;
            }
        }
        if laid.height > avail2_h || laid.width > avail2_w {
            self.warnings.push(json!({
                "code": "table_overflows_sheet",
                "pointer": "/liftData",
                "message": "the lift data table is larger than its sheet even with narrow columns; it runs past the frame",
            }));
        }
        self.warnings.extend(laid.warnings.iter().cloned());
        self.make_block(&block, &laid.marks, Vec2::new(x0, top2))?;
        let ins = self.insert_block(&data_layout, &block, "table")?;
        let (note, _, _) = table::note(&data_layout);
        let note_block = format!("CRANEYE_LIFT_NOTE_{}", plan.id);
        self.make_block(&note_block, &note, Vec2::new(x0, top))?;
        self.insert_block(main, &note_block, "note")?;
        self.cmd("layout.set", json!({ "name": main }), "", "/liftData")?;
        Ok(json!({ "handle": ins.hex(), "layout": data_layout, "block": block }))
    }

    /// Tags everything drawn with the plan's id, role, source pointer and what it looks like now.
    fn tag_everything(&mut self) -> R<()> {
        let id = self.plan.id.clone();
        let mut seen = BTreeSet::new();
        let tracked: Vec<(Handle, String, String)> = std::mem::take(&mut self.tracked).into_iter().filter(|t| seen.insert(t.0)).collect();
        // Writing a tag on rigging makes what hangs from it follow, so the tags are written in
        // rounds: each round's fingerprints are taken after the one before has settled, and the
        // last round is the one whose fingerprints still match the drawing (two rounds in
        // practice; three at most).
        // What the session does for every command after it ends (loads and rigging follow their
        // hooks), done now, so the drawing is already as it will stay when it is fingerprinted.
        let uid = self.s.state().ok().map(|st| st.uid);
        super::super::follow::after_command(self.s, Some(&self.before), uid);
        let mut prints: Vec<String> = vec![String::new(); tracked.len()];
        for _ in 0..3 {
            let now: Vec<String> = {
                let d = self.doc()?;
                tracked.iter().map(|t| d.entity(t.0).map(|e| store::fingerprint(d, e)).unwrap_or_default()).collect()
            };
            if now == prints {
                break;
            }
            prints = now;
            for ((h, role, pointer), print) in tracked.iter().zip(&prints) {
                if self.doc()?.entity(*h).is_none() {
                    continue;
                }
                let tags = store::tag(&id, role, pointer, print);
                self.s
                    .doc_mut()
                    .map_err(|e| fail("draw_failed", "", e))?
                    .modify_entity(*h, |e| set_xdata_app(&mut e.common.xdata, store::APP, Some(&tags)))
                    .map_err(|e| fail("draw_failed", pointer, e))?;
            }
        }
        Ok(())
    }
}
