//! The post-command pass that keeps hanging loads and rigging on their crane's hook. It runs
//! after every command (beside the associative-dimension pass), before the undo step is recorded,
//! so whatever it changes belongs to the command that caused it.
//!
//! For each object carrying an attachment record: a copy (the record names another object) is
//! not attached; an object whose crane is gone or is no longer a crane is detached where it is;
//! an object the command moved while its crane stayed put has been moved away from the hook and
//! is detached; anything else is moved to the hook plus its offset. The pass only ever removes
//! records, never writes one.

use std::sync::Arc;

use cadcraft_doc::{Drawing, EntityKind, Handle};
use cadcraft_geom::Vec2;

use super::attach::{attachment_of, hang_world, has_record, hook_world, with_attachment};
use crate::Session;

/// A hanging object closer than this to where it belongs is left alone.
const SNAP: f64 = 1e-9;

enum Change {
    /// Remove the record, saying why when the user should know.
    Strip(Option<String>),
    /// Put the insertion point here.
    Move(Vec2),
}

/// The pass, called by `Session::after_command`. `before` is the drawing the command started
/// from and `uid` the document it started in.
pub(crate) fn after_command(s: &mut Session, before: Option<&Arc<Drawing>>, uid: Option<u64>) {
    let Some(before) = before else { return };
    let mut notes = Vec::new();
    if let Ok(st) = s.state_mut()
        && uid.is_none_or(|u| u == st.uid)
        && !Arc::ptr_eq(before, &st.doc)
    {
        notes = update(&mut st.doc, before);
    }
    notes.into_iter().for_each(|n| s.echo(n));
}

fn is_crane(d: &Drawing, h: Handle) -> bool {
    d.lift_of(h).is_some_and(|p| matches!(p.kind, cadcraft_doc::lift::LiftKind::Crane(_)))
}

/// Whether crane `h` is the same in both drawings (its reference and its parameters).
fn crane_unchanged(before: &Drawing, after: &Drawing, h: Handle) -> bool {
    match (before.entity(h), after.entity(h)) {
        (Some(b), Some(a)) => b == a && before.lift_of(h) == after.lift_of(h),
        _ => false,
    }
}

fn insert_point(k: &EntityKind) -> Option<Vec2> {
    match k {
        EntityKind::Insert(i) => Some(Vec2::new(i.insert.x, i.insert.y)),
        _ => None,
    }
}

/// What the pass changes in `after`, applied; returns the messages for the command line. Every
/// object of model space and the layouts is looked at (the check per object is a glance at its
/// xdata), and so is every block definition, where a record can only be stale: an object put into
/// a block (an associative array) no longer hangs from anything.
fn update(after: &mut Arc<Drawing>, before: &Drawing) -> Vec<String> {
    let mut changes: Vec<(Handle, Change)> = Vec::new();
    let mut in_blocks: Vec<String> = Vec::new();
    {
        let d: &Drawing = after;
        let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities));
        for e in stores.flat_map(|s| s.iter()) {
            if !has_record(e) {
                continue;
            }
            let h = e.handle;
            let Some(a) = attachment_of(e) else {
                changes.push((h, Change::Strip(None)));
                continue;
            };
            if a.own != h {
                changes.push((h, Change::Strip(Some(format!("{} is a copy of a hanging object; the copy is not attached to a crane.", h.hex())))));
                continue;
            }
            let Some(at) = insert_point(&e.kind) else {
                changes.push((h, Change::Strip(None)));
                continue;
            };
            let Some(hook) = hook_world(d, a.crane) else {
                // A record naming a crane the drawing never had is dropped without a word.
                let why = if !is_crane(before, a.crane) {
                    None
                } else if d.entity(a.crane).is_none() {
                    Some(format!("Detached {}: its crane was deleted or exploded.", h.hex()))
                } else {
                    Some(format!("Detached {}: its crane is no longer a crane.", h.hex()))
                };
                changes.push((h, Change::Strip(why)));
                continue;
            };
            // Moved on its own: it was attached the same way before, its position changed, and the
            // crane did not.
            let moved_alone = before.entity(h).is_some_and(|b| {
                attachment_of(b) == Some(a) && insert_point(&b.kind).is_some_and(|p| (p - at).len() > SNAP) && crane_unchanged(before, d, a.crane)
            });
            if moved_alone {
                changes.push((h, Change::Strip(Some(format!("Detached {}: it was moved away from the hook.", h.hex())))));
                continue;
            }
            // Its hang point goes on the hook (plus the recorded offset): wherever the crane put the
            // hook, and wherever a change to the object itself (its size) put the hang point.
            let target = hang_world(d, h).map(|hang| at + (hook + a.offset - hang));
            match target {
                Some(want) if want.is_finite() && hook.is_finite() => {
                    if (want - at).len() > SNAP {
                        changes.push((h, Change::Move(want)));
                    }
                }
                _ => changes.push((h, Change::Strip(Some(format!("Detached {}: its position could not be computed.", h.hex()))))),
            }
        }
        for b in d.blocks.values() {
            if b.entities.iter().any(|e| has_record(e)) {
                in_blocks.push(b.name.clone());
            }
        }
    }
    if changes.is_empty() && in_blocks.is_empty() {
        return Vec::new();
    }
    let d = Arc::make_mut(after);
    let mut notes = Vec::new();
    for (h, c) in changes {
        match c {
            Change::Strip(why) => {
                let common = d.entity(h).map(|e| with_attachment(e, None));
                if let Some(common) = common {
                    let _ = d.modify_entity(h, |e| e.common = common);
                }
                notes.extend(why);
            }
            Change::Move(p) => {
                let _ = d.modify_entity(h, |e| {
                    if let EntityKind::Insert(i) = &mut e.kind {
                        i.insert.x = p.x;
                        i.insert.y = p.y;
                    }
                });
            }
        }
    }
    for name in in_blocks {
        let Some(old) = d.block(&name).cloned() else { continue };
        let mut blk = (*old).clone();
        let mut owners: Vec<String> = Vec::new();
        let mut store = cadcraft_doc::EntityStore::new();
        for e in old.entities.iter() {
            let mut e = (**e).clone();
            if has_record(&e) {
                let who = attachment_of(&e).map_or(e.handle, |a| a.own).hex();
                if !owners.contains(&who) {
                    owners.push(who);
                }
                e.common = with_attachment(&e, None);
            }
            store.push(e);
        }
        blk.entities = store;
        d.blocks.insert(name.clone(), Arc::new(blk));
        for who in owners {
            notes.push(format!("{who} was put into block {name} and is not attached to a crane any more."));
        }
    }
    notes
}
