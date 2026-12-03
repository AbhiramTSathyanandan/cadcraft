//! The post-command pass that keeps hanging loads and rigging on their crane's hook, and loads on
//! their rigging. It runs after every command (beside the associative-dimension pass), before the
//! undo step is recorded, so whatever it changes belongs to the command that caused it.
//!
//! Two rounds, in chain order: first everything hung from a hook (rigging, or a load straight on
//! the hook), then every load hung from rigging, which sees where the first round put the rigging.
//! For each object carrying an attachment record: a copy (the record names another object) is
//! not attached; an object whose holder is gone, is no longer a crane (or rigging), or (rigging)
//! no longer hangs from a crane is detached where it is; an object the command moved while its
//! holder stayed put has been moved away and is detached; anything else is moved to the holder's
//! point plus its offset. The pass only ever removes records, never writes one.

use std::sync::Arc;

use cadcraft_doc::lift::LiftKind;
use cadcraft_doc::{Drawing, EntityKind, Handle};
use cadcraft_geom::Vec2;

use super::attach::{Anchor, attachment_of, hang_world, has_record, hook_world, rigging_bottom_world, rigging_crane, with_attachment};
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
    d.lift_of(h).is_some_and(|p| matches!(p.kind, LiftKind::Crane(_)))
}

fn is_rigging(d: &Drawing, h: Handle) -> bool {
    d.lift_of(h).is_some_and(|p| matches!(p.kind, LiftKind::Rigging(_)))
}

/// Whether holder `h` is the same in both drawings (its reference and its parameters).
fn holder_unchanged(before: &Drawing, after: &Drawing, h: Handle) -> bool {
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

/// The changes one round makes: every record of `anchor` (the first round also strips the
/// records nobody can read). `d` is the drawing as the previous round left it.
fn round(d: &Drawing, before: &Drawing, anchor: Anchor) -> Vec<(Handle, Change)> {
    let mut changes: Vec<(Handle, Change)> = Vec::new();
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities));
    for e in stores.flat_map(|s| s.iter()) {
        if !has_record(e) {
            continue;
        }
        let h = e.handle;
        let Some(a) = attachment_of(e) else {
            if anchor == Anchor::Hook {
                changes.push((h, Change::Strip(None)));
            }
            continue;
        };
        if a.anchor != anchor {
            continue;
        }
        // Only what the commands hang: a load or rigging from a hook, a load from rigging. Any
        // other record (a hand-edited file) is dropped without a word.
        let hangs = matches!(
            (d.lift_of(h).map(|p| &p.kind), anchor),
            (Some(LiftKind::Load(_) | LiftKind::Rigging(_)), Anchor::Hook) | (Some(LiftKind::Load(_)), Anchor::Bottom)
        );
        if !hangs {
            changes.push((h, Change::Strip(None)));
            continue;
        }
        if a.own != h {
            let what = if anchor == Anchor::Hook { "a crane" } else { "rigging" };
            changes.push((h, Change::Strip(Some(format!("{} is a copy of a hanging object; the copy is not attached to {what}.", h.hex())))));
            continue;
        }
        let Some(at) = insert_point(&e.kind) else {
            changes.push((h, Change::Strip(None)));
            continue;
        };
        let held = match anchor {
            Anchor::Hook => hook_world(d, a.to).ok_or_else(|| {
                // A record naming a crane the drawing never had is dropped without a word.
                if !is_crane(before, a.to) {
                    None
                } else if d.entity(a.to).is_none() {
                    Some(format!("Detached {}: its crane was deleted or exploded.", h.hex()))
                } else {
                    Some(format!("Detached {}: its crane is no longer a crane.", h.hex()))
                }
            }),
            Anchor::Bottom => {
                if !is_rigging(d, a.to) {
                    Err(if !is_rigging(before, a.to) {
                        None
                    } else if d.entity(a.to).is_none() {
                        Some(format!("Detached {}: its rigging was deleted or exploded.", h.hex()))
                    } else {
                        Some(format!("Detached {}: its rigging is no longer rigging.", h.hex()))
                    })
                } else if rigging_crane(d, a.to).is_none() {
                    Err(Some(format!("Detached {}: its rigging no longer hangs from a crane.", h.hex())))
                } else {
                    rigging_bottom_world(d, a.to).ok_or(None)
                }
            }
        };
        let held = match held {
            Ok(p) => p,
            Err(why) => {
                changes.push((h, Change::Strip(why)));
                continue;
            }
        };
        // Moved on its own: it was attached the same way before, its position changed, and its
        // holder did not.
        let moved_alone = before.entity(h).is_some_and(|b| {
            attachment_of(b) == Some(a) && insert_point(&b.kind).is_some_and(|p| (p - at).len() > SNAP) && holder_unchanged(before, d, a.to)
        });
        if moved_alone {
            let from = if anchor == Anchor::Hook { "the hook" } else { "its rigging" };
            changes.push((h, Change::Strip(Some(format!("Detached {}: it was moved away from {from}.", h.hex())))));
            continue;
        }
        // Its hang point goes on the holder's point (plus the recorded offset): wherever the crane
        // put it, and wherever a change to the object itself (its size) put the hang point.
        let target = hang_world(d, h, anchor).map(|hang| at + (held + a.offset - hang));
        match target {
            Some(want) if want.is_finite() && held.is_finite() => {
                if (want - at).len() > SNAP {
                    changes.push((h, Change::Move(want)));
                }
            }
            _ => changes.push((h, Change::Strip(Some(format!("Detached {}: its position could not be computed.", h.hex()))))),
        }
    }
    changes
}

/// `changes` made to `d`; the messages for the command line.
fn apply(d: &mut Drawing, changes: Vec<(Handle, Change)>) -> Vec<String> {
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
    notes
}

/// What the pass changes in `after`, applied; returns the messages for the command line. Every
/// object of model space and the layouts is looked at (the check per object is a glance at its
/// xdata), and so is every block definition, where a record can only be stale: an object put into
/// a block (an associative array) no longer hangs from anything.
fn update(after: &mut Arc<Drawing>, before: &Drawing) -> Vec<String> {
    let mut notes = Vec::new();
    for anchor in [Anchor::Hook, Anchor::Bottom] {
        let changes = round(after, before, anchor);
        if !changes.is_empty() {
            notes.extend(apply(Arc::make_mut(after), changes));
        }
    }
    let in_blocks: Vec<String> = after.blocks.values().filter(|b| b.entities.iter().any(|e| has_record(e))).map(|b| b.name.clone()).collect();
    if in_blocks.is_empty() {
        return notes;
    }
    let d = Arc::make_mut(after);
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
