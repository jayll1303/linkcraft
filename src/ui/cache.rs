use eframe::egui::{Pos2, Rect};
use linkcraft::{
    export,
    model::{End, Id as Item, Kind, Link, Look, Node, Sheet},
};
use std::collections::{HashMap, HashSet};

pub(super) struct CachedRoute {
    from: Item,
    to: Item,
    elbow: bool,
    waypoints: Vec<Pos2>,
    ends: [End; 2],
    pub(super) pts: Vec<Pos2>,
    pub(super) bounds: Rect,
}

#[derive(Default)]
pub(super) struct RouteCache {
    page: usize,
    initialized: bool,
    node_geo: HashMap<Item, (Rect, Kind, Option<Item>)>,
    entries: HashMap<Item, CachedRoute>,
    #[cfg(test)]
    hits: u64,
    #[cfg(test)]
    misses: u64,
}

impl RouteCache {
    pub(super) fn sync(&mut self, page: usize, sheet: &Sheet) {
        if !self.initialized || self.page != page {
            self.page = page;
            self.initialized = true;
            self.node_geo.clear();
            self.entries.clear();
            for n in &sheet.nodes {
                self.node_geo.insert(n.id, (n.rect, n.kind, n.parent));
            }
            return;
        }

        let mut dirty_ids: HashSet<Item> = HashSet::new();
        let mut dirty_rects: Vec<Rect> = Vec::new();
        let mut seen: HashSet<Item> = HashSet::with_capacity(sheet.nodes.len());

        for n in &sheet.nodes {
            seen.insert(n.id);
            let geo = (n.rect, n.kind, n.parent);
            match self.node_geo.get(&n.id) {
                Some(&prev) if prev == geo => {}
                Some(&(old_rect, _, _)) => {
                    dirty_ids.insert(n.id);
                    dirty_rects.push(old_rect.expand(36.));
                    dirty_rects.push(n.rect.expand(36.));
                    self.node_geo.insert(n.id, geo);
                }
                None => {
                    dirty_ids.insert(n.id);
                    dirty_rects.push(n.rect.expand(36.));
                    self.node_geo.insert(n.id, geo);
                }
            }
        }

        if seen.len() < self.node_geo.len() {
            self.node_geo.retain(|id, (old_rect, _, _)| {
                if seen.contains(id) {
                    true
                } else {
                    dirty_ids.insert(*id);
                    dirty_rects.push(old_rect.expand(36.));
                    false
                }
            });
        }

        if !dirty_ids.is_empty() {
            self.entries.retain(|_, cached| {
                if dirty_ids.contains(&cached.from) || dirty_ids.contains(&cached.to) {
                    return false;
                }
                let expanded = cached.bounds.expand(24.);
                !dirty_rects.iter().any(|dr| dr.intersects(expanded))
            });
        }

        if self.entries.len() > sheet.links.len() {
            let live_links: HashSet<Item> = sheet.links.iter().map(|l| l.id).collect();
            self.entries.retain(|id, _| live_links.contains(id));
        }
    }

    pub(super) fn path_for(&mut self, link: &Link, sheet: &Sheet) -> &CachedRoute {
        let hit = self.entries.get(&link.id).is_some_and(|c| {
            c.from == link.from
                && c.to == link.to
                && c.elbow == link.elbow
                && c.waypoints == link.waypoints
                && c.ends == link.ends
        });
        if hit {
            #[cfg(test)]
            {
                self.hits += 1;
            }
            return self.entries.get(&link.id).unwrap();
        }
        #[cfg(test)]
        {
            self.misses += 1;
        }
        let pts = link.path(sheet);
        let bounds = pts.iter().fold(Rect::NOTHING, |b, &p| {
            b.union(Rect::from_center_size(p, eframe::egui::Vec2::ZERO))
        });
        self.entries.insert(
            link.id,
            CachedRoute {
                from: link.from,
                to: link.to,
                elbow: link.elbow,
                waypoints: link.waypoints.clone(),
                ends: link.ends,
                pts,
                bounds,
            },
        );
        self.entries.get(&link.id).unwrap()
    }

    pub(super) fn hit_test(&mut self, link: &Link, sheet: &Sheet, p: Pos2, radius: f32) -> bool {
        let cached = self.path_for(link, sheet);
        if cached.pts.len() < 2 {
            return false;
        }
        let margin = if link.text.is_empty() {
            radius
        } else {
            radius.max(17.)
        };
        if !cached.bounds.expand(margin).contains(p) {
            return false;
        }
        cached
            .pts
            .windows(2)
            .any(|s| dist_to_segment(p, s[0], s[1]) < radius)
            || (!link.text.is_empty() && link.label_point(&cached.pts).distance(p) < 17.)
    }

    #[cfg(test)]
    pub(super) fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }
}

struct CachedText {
    text: String,
    width_bits: u32,
    size_bits: u32,
    kind: Kind,
    label_below: bool,
    look: Look,
    formatted: String,
}

#[derive(Default)]
pub(super) struct TextCache {
    entries: HashMap<Item, CachedText>,
}

impl TextCache {
    pub(super) fn formatted_for(&mut self, n: &Node) -> &str {
        let width_bits = n.rect.width().to_bits();
        let size_bits = n.size.to_bits();
        let hit = self.entries.get(&n.id).is_some_and(|c| {
            c.width_bits == width_bits
                && c.size_bits == size_bits
                && c.kind == n.kind
                && c.label_below == n.label_below
                && c.look == n.look
                && c.text == n.text
        });
        if !hit {
            if self.entries.len() > 2048 {
                self.entries.clear();
            }
            let formatted = export::lines(n).join("\n");
            self.entries.insert(
                n.id,
                CachedText {
                    text: n.text.clone(),
                    width_bits,
                    size_bits,
                    kind: n.kind,
                    label_below: n.label_below,
                    look: n.look,
                    formatted,
                },
            );
        }
        &self.entries.get(&n.id).unwrap().formatted
    }
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l = ab.length_sq();
    let t = if l < 1e-4 {
        0.
    } else {
        ((p - a).dot(ab) / l).clamp(0., 1.)
    };
    p.distance(a + ab * t)
}
