//! Craneye CAD lift objects in the drawing: a crane, load, rigging or site shape kept as a block
//! reference to an anonymous block (`*U…`, the *lift block*) whose geometry is regenerated from
//! parameters kept on the block ([`Block::lift`](crate::Block)), as associative arrays keep
//! theirs ([`crate::ArrayParams`]). Other programs see an ordinary block reference.
//!
//! The parameter types and the recipes that draw them come from `cadcraft-lift` and are
//! re-exported here. Recipes are in metres; the lift block is drawn in drawing units
//! ([`metres_scale`]).

pub use cadcraft_lift::*;

use std::sync::Arc;

use cadcraft_geom::{PolyVertex, Vec2, Vec3};

use crate::{Block, Common, DocError, Drawing, Entity, EntityKind, EntityStore, Handle, Insert, Lineweight, Result};

/// Drawing units per metre for an `INSUNITS` value: inches (1), feet (2), millimetres (4),
/// centimetres (5) and metres (6). A unitless drawing (0) and any other unit are drawn in
/// millimetres.
pub fn metres_scale(insunits: i64) -> f64 {
    match insunits {
        1 => 1.0 / 0.0254,
        2 => 1.0 / 0.3048,
        5 => 100.0,
        6 => 1.0,
        _ => 1000.0,
    }
}

/// `v` when finite, else 0.
fn finite(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

impl Drawing {
    /// Drawing units per metre for this drawing ([`metres_scale`] of its `INSUNITS`).
    fn lift_scale(&self) -> f64 {
        metres_scale(self.header.i64("INSUNITS", 0))
    }

    /// The entities of a lift block for `p`: one per primitive of its recipe, scaled to drawing
    /// units, on layer 0 with ByBlock properties so they take the reference's. Handles are
    /// allocated from the drawing.
    fn lift_entities(&mut self, p: &LiftParams) -> Vec<Entity> {
        let k = self.lift_scale();
        let at = |v: Vec2| Vec3::new(v.x * k, v.y * k, 0.0);
        let common = Common {
            layer: "0".into(),
            color: cadcraft_color::Color::ByBlock,
            linetype: "ByBlock".into(),
            lineweight: Lineweight::ByBlock,
            ..Common::default()
        };
        let prims = build(p);
        let mut out = Vec::with_capacity(prims.len());
        for prim in prims {
            let kind = match prim {
                Prim::Line { a, b, .. } => EntityKind::Line(crate::Line { a: at(a), b: at(b) }),
                Prim::Polyline { pts, closed, .. } => EntityKind::LwPolyline(crate::LwPolyline {
                    vertices: pts.into_iter().map(|v| PolyVertex { p: v * k, ..PolyVertex::default() }).collect(),
                    closed,
                    const_width: 0.0,
                    elevation: 0.0,
                    plinegen: false,
                }),
                Prim::Circle { c, r, .. } => EntityKind::Circle(crate::Circle { center: at(c), radius: r * k }),
                Prim::Arc { c, r, start, end, .. } => EntityKind::Arc(crate::Arc { center: at(c), radius: r * k, start, end }),
            };
            out.push(Entity { handle: self.new_handle(), common: common.clone(), kind });
        }
        out
    }

    /// The name of the lift block `reference` refers to, when it is a lift object.
    fn lift_block_name(&self, reference: Handle) -> Option<String> {
        let EntityKind::Insert(i) = &self.entity(reference)?.kind else { return None };
        let b = self.block(&i.block)?;
        b.lift.is_some().then(|| b.name.clone())
    }

    /// Whether anything but `reference` refers to block `name`: another reference in a space or
    /// a block definition (a copy that shares the block).
    fn lift_block_shared(&self, name: &str, reference: Handle) -> bool {
        let other = |e: &Arc<Entity>| e.handle != reference && matches!(&e.kind, EntityKind::Insert(i) if i.block.eq_ignore_ascii_case(name));
        self.model.iter().any(other)
            || self.layouts.iter().any(|l| l.entities.iter().any(other))
            || self.blocks.values().any(|b| b.entities.iter().any(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block.eq_ignore_ascii_case(name))))
    }

    /// Point `reference` at block `name`.
    fn retarget(&mut self, reference: Handle, name: &str) -> Result<()> {
        self.modify_entity(reference, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.block = name.to_string();
            }
        })
    }

    /// Place a lift object in model space: a new anonymous lift block drawn from `params`
    /// (clamped, in drawing units) and a block reference to it at `at`, turned `rotation`
    /// radians, on layer 0. Returns the reference.
    pub fn place_lift(&mut self, params: LiftParams, at: Vec3, rotation: f64) -> Handle {
        let params = params.clamped();
        let name = self.anonymous_block_name("*U");
        let mut blk = Block::new(&name);
        for e in self.lift_entities(&params) {
            blk.entities.push(e);
        }
        blk.lift = Some(params);
        self.blocks.insert(name.clone(), Arc::new(blk));
        let ins = Insert {
            block: name,
            insert: Vec3::new(finite(at.x), finite(at.y), finite(at.z)),
            scale: Vec3::new(1.0, 1.0, 1.0),
            rotation: finite(rotation),
            attribs: Vec::new(),
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
            clip: None,
        };
        let h = self.new_handle();
        self.model.push(Entity { handle: h, common: Common::default(), kind: EntityKind::Insert(ins) });
        h
    }

    /// Change the parameters of lift object `reference` (clamped) and regenerate its block in
    /// place: the block keeps its name and the reference its handle, position, rotation and
    /// scale; only the block's entities are replaced. The block is replaced, never changed in
    /// place, so an undo snapshot taken before keeps the old parameters and geometry together.
    ///
    /// When another reference shares the block (a copy made without [`Drawing::unshare_lift`]),
    /// `reference` moves to a new block of its own and the others keep the old one.
    pub fn set_lift(&mut self, reference: Handle, params: LiftParams) -> Result<()> {
        let name = self.lift_block_name(reference).ok_or_else(|| DocError::Invalid(format!("{reference:?} is not a lift object")))?;
        let old = self.block(&name).cloned().ok_or(DocError::NoBlock(name.clone()))?;
        let params = params.clamped();
        let mut blk = Block { entities: EntityStore::new(), lift: Some(params.clone()), ..(*old).clone() };
        for e in self.lift_entities(&params) {
            blk.entities.push(e);
        }
        if self.lift_block_shared(&name, reference) {
            blk.name = self.anonymous_block_name("*U");
            self.retarget(reference, &blk.name)?;
        }
        self.blocks.insert(blk.name.clone(), Arc::new(blk));
        Ok(())
    }

    /// The parameters of lift object `reference`; `None` when it is not a lift object (another
    /// entity, or a block whose parameters were missing or unreadable in its file).
    pub fn lift_of(&self, reference: Handle) -> Option<&LiftParams> {
        let EntityKind::Insert(i) = &self.entity(reference)?.kind else { return None };
        self.block(&i.block)?.lift.as_ref()
    }

    /// Give the lift object `reference` a block of its own when it shares one with another
    /// reference: a copy of the block (its entities with new handles, the same parameters)
    /// under a new anonymous name. Run on every copy made, so a copied crane is an independent
    /// object. Returns whether it moved; anything that is not a lift object is left alone.
    pub fn unshare_lift(&mut self, reference: Handle) -> bool {
        let Some(name) = self.lift_block_name(reference) else { return false };
        if !self.lift_block_shared(&name, reference) {
            return false;
        }
        let Some(old) = self.block(&name).cloned() else { return false };
        let mut blk = Block { name: self.anonymous_block_name("*U"), entities: EntityStore::new(), ..(*old).clone() };
        for e in old.entities.iter() {
            blk.entities.push(Entity { handle: self.new_handle(), ..(**e).clone() });
        }
        if self.retarget(reference, &blk.name).is_err() {
            return false;
        }
        self.blocks.insert(blk.name.clone(), Arc::new(blk));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, EntityKind, entity_bounds};

    fn crane() -> LiftParams {
        LiftParams::default_for(CraneType::AllTerrain, View::Elevation)
    }

    fn longer_boom(p: &LiftParams) -> LiftParams {
        let mut p = p.clone();
        if let LiftKind::Crane(c) = &mut p.kind {
            c.boom.length_m += 10.0;
        }
        p
    }

    fn insert_of(d: &Drawing, h: Handle) -> Option<crate::Insert> {
        match &d.entity(h)?.kind {
            EntityKind::Insert(i) => Some(i.clone()),
            _ => None,
        }
    }

    /// The lift block's entities, as they are (handles included).
    fn geometry(d: &Drawing, h: Handle) -> Vec<Entity> {
        insert_of(d, h).and_then(|i| d.block(&i.block).map(|b| b.entities.iter().map(|e| (**e).clone()).collect())).unwrap_or_default()
    }

    /// COPY as the engine does it: the reference cloned with a new handle, in the same space.
    fn engine_copy(d: &mut Drawing, h: Handle) -> Handle {
        let e = d.entity(h).map(|e| (**e).clone()).unwrap();
        let nh = d.new_handle();
        d.model.push(Entity { handle: nh, ..e });
        nh
    }

    #[test]
    fn metres_scale_to_drawing_units() {
        // INSUNITS: 1 in, 2 ft, 4 mm, 5 cm, 6 m; 0 (unitless) and anything else read as mm.
        let one_metre = |u: i64| metres_scale(u);
        assert!((one_metre(6) - 1.0).abs() < 1e-12);
        assert!((one_metre(4) - 1000.0).abs() < 1e-9);
        assert!((one_metre(5) - 100.0).abs() < 1e-9);
        assert!((one_metre(1) * 0.0254 - 1.0).abs() < 1e-12);
        assert!((one_metre(2) * 0.3048 - 1.0).abs() < 1e-12);
        assert_eq!(one_metre(0), one_metre(4));
        assert_eq!(one_metre(-3), one_metre(4));
        // A crane placed in a metric (mm) drawing is a thousand times the size of one in metres.
        let mut mm = Drawing::new_metric();
        let mut m = Drawing::new_metric();
        m.header.set_i64("INSUNITS", 6);
        let (hm, hmm) = (m.place_lift(crane(), Vec3::ZERO, 0.0), mm.place_lift(crane(), Vec3::ZERO, 0.0));
        let (bm, bmm) = (entity_bounds(&m, m.entity(hm).unwrap(), 0), entity_bounds(&mm, mm.entity(hmm).unwrap(), 0));
        assert!(!bm.is_empty() && (bmm.width() / bm.width() - 1000.0).abs() < 1e-6, "{bm:?} vs {bmm:?}");
    }

    #[test]
    fn place_then_inspect_returns_same_params() {
        let mut d = Drawing::new_metric();
        let p = crane();
        let h = d.place_lift(p.clone(), Vec3::new(5.0, 7.0, 0.0), 0.5);
        assert_eq!(d.lift_of(h), Some(&p.clone().clamped()));
        let ins = insert_of(&d, h).unwrap();
        assert!(ins.block.starts_with("*U"), "{}", ins.block);
        assert_eq!((ins.insert, ins.rotation), (Vec3::new(5.0, 7.0, 0.0), 0.5));
        let b = d.block(&ins.block).unwrap();
        assert!(b.anonymous && b.array.is_none());
        // The block draws the recipe: one entity per primitive, on layer 0 and ByBlock.
        assert_eq!(b.entities.len(), build(&p).len());
        assert!(b.entities.iter().all(|e| e.common.layer == "0" && e.common.color == cadcraft_color::Color::ByBlock));
        // Out-of-range parameters are clamped on the way in.
        let mut wild = p.clone();
        if let LiftKind::Crane(c) = &mut wild.kind {
            c.boom.angle_deg = 400.0;
        }
        let h2 = d.place_lift(wild.clone(), Vec3::ZERO, 0.0);
        assert_eq!(d.lift_of(h2), Some(&wild.clamped()));
        // Not a lift object: nothing.
        let line = d
            .add(&crate::Space::Model, crate::Common::default(), EntityKind::Line(crate::Line { a: Vec3::ZERO, b: Vec3::new(1.0, 0.0, 0.0) }))
            .unwrap();
        assert!(d.lift_of(line).is_none());
    }

    #[test]
    fn set_regenerates_geometry_and_keeps_handle() {
        let mut d = Drawing::new_metric();
        let h = d.place_lift(crane(), Vec3::new(1.0, 2.0, 0.0), 0.25);
        let before = insert_of(&d, h).unwrap();
        let tall = entity_bounds(&d, d.entity(h).unwrap(), 0);
        let p = longer_boom(&crane());
        d.set_lift(h, p.clone()).unwrap();
        assert_eq!(d.lift_of(h), Some(&p.clamped()));
        // Same reference, same block, same place; only the block's contents changed.
        let after = insert_of(&d, h).unwrap();
        assert_eq!(after, before);
        let taller = entity_bounds(&d, d.entity(h).unwrap(), 0);
        assert!(taller.height() > tall.height() + 1.0, "{tall:?} → {taller:?}");
        assert_eq!(d.blocks.values().filter(|b| b.lift.is_some()).count(), 1);
        // Not a lift object: an error, nothing changed.
        let line = d
            .add(&crate::Space::Model, crate::Common::default(), EntityKind::Line(crate::Line { a: Vec3::ZERO, b: Vec3::new(1.0, 0.0, 0.0) }))
            .unwrap();
        let snapshot = d.clone();
        assert!(d.set_lift(line, crane()).is_err());
        assert!(d.set_lift(Handle(0xDEAD_BEEF), crane()).is_err());
        assert_eq!(d, snapshot);
    }

    #[test]
    fn copy_makes_independent_object() {
        let mut d = Drawing::new_metric();
        let a = d.place_lift(crane(), Vec3::ZERO, 0.0);
        let a_geometry = geometry(&d, a);
        // COPY, with the hook the engine runs on every copy it makes.
        let b = engine_copy(&mut d, a);
        assert!(d.unshare_lift(b));
        let (ia, ib) = (insert_of(&d, a).unwrap(), insert_of(&d, b).unwrap());
        assert_ne!(ia.block, ib.block, "the copy has its own block");
        assert_eq!(d.lift_of(b), d.lift_of(a));
        assert_eq!(geometry(&d, b).len(), a_geometry.len());
        // Entity handles stay unique across the two blocks.
        let mut hs: Vec<Handle> = geometry(&d, a).iter().chain(geometry(&d, b).iter()).map(|e| e.handle).collect();
        hs.sort();
        hs.dedup();
        assert_eq!(hs.len(), 2 * a_geometry.len());
        // Editing the copy leaves the original as it was.
        d.set_lift(b, longer_boom(&crane())).unwrap();
        assert_eq!(d.lift_of(a), Some(&crane().clamped()));
        assert_eq!(geometry(&d, a), a_geometry);
        assert_ne!(d.lift_of(b), d.lift_of(a));
        // A reference already alone in its block is left as it is.
        assert!(!d.unshare_lift(a));

        // A copy made by a path without the hook (a paste, another program) still separates
        // on its first edit: the edited one moves to a block of its own.
        let c = engine_copy(&mut d, a);
        d.set_lift(c, longer_boom(&crane())).unwrap();
        assert_ne!(insert_of(&d, c).unwrap().block, insert_of(&d, a).unwrap().block);
        assert_eq!(d.lift_of(a), Some(&crane().clamped()));
        assert_eq!(geometry(&d, a), a_geometry);
    }

    #[test]
    fn undo_restores_previous_params_in_one_step() {
        // Undo keeps a snapshot of the whole drawing (a clone) before each step: the parameters
        // and the geometry both live in the drawing, and an edit never reaches into a snapshot.
        let mut d = Drawing::new_metric();
        let h = d.place_lift(crane(), Vec3::ZERO, 0.0);
        let snapshot = d.clone();
        let (p0, g0) = (d.lift_of(h).cloned(), geometry(&d, h));
        d.set_lift(h, longer_boom(&crane())).unwrap();
        assert_ne!(d.lift_of(h).cloned(), p0);
        assert_eq!(snapshot.lift_of(h).cloned(), p0, "the edit changed the snapshot's parameters");
        assert_eq!(geometry(&snapshot, h), g0, "the edit changed the snapshot's geometry");
        // One step back restores both.
        d = snapshot;
        assert_eq!(d.lift_of(h).cloned(), p0);
        assert_eq!(geometry(&d, h), g0);
    }
}
