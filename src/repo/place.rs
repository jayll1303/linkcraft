//! Places for new shapes in a diagram that somebody has arranged. Nothing that was
//! there moves; groups only grow.

use crate::{
    layout,
    model::{Id, Sheet},
};
use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use std::collections::HashSet;

const GAP: f32 = 64.;
/// Free space around a new shape.
const MARGIN: f32 = 20.;
/// Room for the title and edge of a group: left and top, right and bottom.
const PAD: (Vec2, Vec2) = (vec2(28., 52.), vec2(28., 26.));

/// Give the shapes in `todo` a place. The others of `added` have one.
pub(super) fn all(sheet: &mut Sheet, todo: &[Id], added: &HashSet<Id>) {
    if sheet.nodes.iter().all(|n| added.contains(&n.id)) {
        // The layout forgets bends, also those of an arrow somebody drew that ends
        // at nothing.
        let drawn = sheet.links.clone();
        layout::apply_with_room(sheet);
        for old in drawn.into_iter().filter(|l| !l.waypoints.is_empty()) {
            if let Some(l) = sheet.links.iter_mut().find(|l| l.id == old.id) {
                *l = old;
            }
        }
        return;
    }
    let mut open: HashSet<Id> = todo.iter().copied().collect();
    let fresh: HashSet<Id> = open.intersection(added).copied().collect();
    let parent = |sheet: &Sheet, id: Id| sheet.node(id).and_then(|n| n.parent);
    // A new group is placed as one with what is new in it.
    let mut roots: Vec<Id> = (todo.iter().copied())
        .filter(|id| !parent(sheet, *id).is_some_and(|p| fresh.contains(&p)))
        .collect();
    while !roots.is_empty() {
        // Whatever is connected to something with a place goes next to it.
        let linked = |id: &Id| !neighbours(sheet, &cluster(sheet, *id, &fresh), &open).is_empty();
        let root = roots.remove(roots.iter().position(linked).unwrap_or(0));
        let ids = cluster(sheet, root, &fresh);
        if ids.len() > 1 {
            arrange(sheet, &ids);
        }
        let near = neighbours(sheet, &ids, &open);
        let spot = best_spot(sheet, root, &near, &open);
        let from = sheet.node(root).map_or(spot, |n| n.rect.min);
        shift(sheet, &[root], spot - from);
        for id in &ids {
            open.remove(id);
        }
        grow_around(sheet, root);
    }
}

/// Put the new group `group` around `ids` where they are. `false` if something else
/// is in the way.
pub(super) fn enclose(sheet: &mut Sheet, group: Id, ids: &[Id]) -> bool {
    let Some(parent) = sheet.node(group).map(|n| n.parent) else {
        return false;
    };
    let inside: HashSet<Id> = sheet.descendants(ids).into_iter().collect();
    let rects = sheet.nodes.iter().filter(|n| ids.contains(&n.id));
    if rects.clone().any(|n| n.parent != parent) {
        return false;
    }
    let rect = padded(rects.fold(Rect::NOTHING, |r, n| r.union(n.rect)));
    let free = (sheet.nodes.iter())
        .filter(|n| n.id != group && n.parent == parent && !inside.contains(&n.id))
        .all(|n| !n.rect.intersects(rect));
    // New shapes have no place yet, so they are not in the way.
    if let Some(n) = sheet.nodes.iter_mut().find(|n| n.id == group && free) {
        n.rect = rect;
    }
    free
}

fn padded(r: Rect) -> Rect {
    Rect::from_min_max(r.min - PAD.0, r.max + PAD.1)
}

/// `root` and, when it is a new group, everything that goes into it.
fn cluster(sheet: &Sheet, root: Id, fresh: &HashSet<Id>) -> Vec<Id> {
    let mut out = vec![root];
    let mut at = 0;
    while at < out.len() {
        if fresh.contains(&out[at]) {
            out.extend(sheet.children(out[at]));
        }
        at += 1;
    }
    out
}

/// Lay the shapes of a new group out on their own.
fn arrange(sheet: &mut Sheet, ids: &[Id]) {
    let mut part = Sheet::blank("");
    part.nodes = (sheet.nodes.iter())
        .filter(|n| ids.contains(&n.id))
        .cloned()
        .collect();
    part.links = (sheet.links.iter())
        .filter(|l| ids.contains(&l.from) && ids.contains(&l.to))
        .cloned()
        .collect();
    if let Some(root) = part.nodes.iter_mut().find(|n| n.id == ids[0]) {
        root.parent = None;
    }
    layout::apply_with_room(&mut part);
    for new in part.nodes {
        let Some(n) = sheet.nodes.iter_mut().find(|n| n.id == new.id) else {
            continue;
        };
        let by = new.rect.min - n.rect.min;
        n.rect = new.rect;
        // What somebody drew into a box goes along with it.
        let inner: Vec<Id> = (sheet.children(new.id).into_iter())
            .filter(|c| !ids.contains(c))
            .collect();
        shift(sheet, &inner, by);
    }
}

fn shift(sheet: &mut Sheet, ids: &[Id], by: Vec2) {
    if ids.is_empty() {
        return;
    }
    let all: HashSet<Id> = sheet.descendants(ids).into_iter().collect();
    for n in sheet.nodes.iter_mut().filter(|n| all.contains(&n.id)) {
        n.rect = n.rect.translate(by);
    }
}

/// Middle of every placed shape that is connected to `ids`.
fn neighbours(sheet: &Sheet, ids: &[Id], open: &HashSet<Id>) -> Vec<Pos2> {
    let ends =
        sheet
            .links
            .iter()
            .filter_map(|l| match (ids.contains(&l.from), ids.contains(&l.to)) {
                (true, false) => Some(l.to),
                (false, true) => Some(l.from),
                _ => None,
            });
    ends.filter(|id| !open.contains(id))
        .filter_map(|id| sheet.node(id).map(|n| n.rect.center()))
        .collect()
}

fn best_spot(sheet: &Sheet, root: Id, near: &[Pos2], open: &HashSet<Id>) -> Pos2 {
    let Some(node) = sheet.node(root) else {
        return Pos2::ZERO;
    };
    let size = node.rect.size();
    let siblings: Vec<Rect> = (sheet.nodes.iter())
        .filter(|n| n.parent == node.parent && !open.contains(&n.id))
        .map(|n| n.rect)
        .collect();
    let bounds = siblings.iter().fold(Rect::NOTHING, |r, n| r.union(*n));
    if !bounds.is_finite() {
        let group = node.parent.and_then(|p| sheet.node(p));
        return group.map_or(pos2(72., 68.), |g| g.rect.min + PAD.0);
    }
    let middle = |r: &Rect| r.center() - size / 2.;
    // Below everything is always free.
    let mut spots = vec![pos2(bounds.min.x, bounds.max.y + GAP)];
    for s in &siblings {
        let c = middle(s);
        spots.extend([
            pos2(c.x, s.max.y + GAP),
            pos2(s.max.x + GAP, c.y),
            pos2(c.x, s.min.y - GAP - size.y),
            pos2(s.min.x - GAP - size.x, c.y),
        ]);
    }
    let cost = |at: &Pos2| {
        let rect = Rect::from_min_size(*at, size);
        let room = rect.expand(MARGIN);
        let mut hits = siblings.iter().filter(|s| s.intersects(room)).count();
        // Negative places are off the page.
        hits += (at.x < 0. || at.y < 0.) as usize;
        let mut growth = 0.;
        let mut inner = rect;
        let mut up = node.parent.and_then(|p| sheet.node(p));
        for _ in 0..64 {
            let Some(g) = up else { break };
            let grown = g.rect.union(padded(inner));
            if grown != g.rect {
                growth += grown.area() - g.rect.area();
                hits += (sheet.nodes.iter())
                    .filter(|n| n.parent == g.parent && n.id != g.id && !open.contains(&n.id))
                    .filter(|n| n.rect.intersects(grown) && !n.rect.intersects(g.rect))
                    .count();
            }
            inner = grown;
            up = g.parent.and_then(|p| sheet.node(p));
        }
        let far = |p: &Pos2| p.distance(rect.center());
        let distance = match near.len() {
            0 => far(&bounds.center()),
            n => near.iter().map(far).sum::<f32>() / n as f32,
        };
        hits as f32 * 1e6 + distance + growth.max(0.).sqrt()
    };
    let costs = spots.iter().map(|s| (cost(s), *s));
    let best = costs.reduce(|a, b| if b.0 < a.0 { b } else { a });
    best.map_or(spots[0], |(_, s)| s)
}

/// Make every group around `id` large enough.
fn grow_around(sheet: &mut Sheet, id: Id) {
    let mut at = id;
    for _ in 0..64 {
        let Some((rect, Some(group))) = sheet.node(at).map(|n| (n.rect, n.parent)) else {
            return;
        };
        if let Some(g) = sheet.nodes.iter_mut().find(|n| n.id == group) {
            g.rect = g.rect.union(padded(rect));
        }
        at = group;
    }
}
