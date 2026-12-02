//! Loads, rigging and site objects, each drawn by its own recipe: `loads.rs`, `rigging.rs`,
//! `site.rs`. Origins: a load or site object stands on its bottom centre in elevation and is
//! centred in plan; rigging hangs from its top (the hook) in elevation and is centred in plan.

use super::{loads, rigging, site};
use crate::params::{LoadParams, RiggingParams, SiteParams, View};
use crate::prim::Prim;

pub(crate) fn load(l: &LoadParams, v: View) -> Vec<Prim> {
    loads::build(l, v)
}

pub(crate) fn rigging(r: &RiggingParams, v: View) -> Vec<Prim> {
    rigging::draw(r, v).0
}

pub(crate) fn site(o: &SiteParams, v: View) -> Vec<Prim> {
    site::build(o, v)
}
