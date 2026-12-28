use eframe::egui::{Pos2, Rect};
use linkcraft::{
    export,
    model::{Id as Item, Kind, Link, Look, Node, Sheet},
    routing::Routes,
};
use std::collections::HashMap;

pub(super) struct CachedRoute {
    pub(super) pts: Vec<Pos2>,
    pub(super) bounds: Rect,
}

/// Paths of the page on the canvas. They depend on each other, so they are kept in
/// line with the whole page at once.
#[derive(Default)]
pub(super) struct RouteCache {
    page: usize,
    routes: Routes,
    entries: HashMap<Item, CachedRoute>,
}

impl RouteCache {
    pub(super) fn sync(&mut self, page: usize, sheet: &Sheet) {
        if self.page != page {
            *self = Self {
                page,
                ..Self::default()
            };
        }
        if !self.routes.update(sheet) {
            return;
        }
        self.entries = (sheet.links.iter().zip(self.routes.paths()))
            .map(|(link, pts)| {
                let bounds = pts.iter().fold(Rect::NOTHING, |b, &p| {
                    b.union(Rect::from_center_size(p, eframe::egui::Vec2::ZERO))
                });
                let pts = pts.clone();
                (link.id, CachedRoute { pts, bounds })
            })
            .collect();
    }

    /// The path of a connector of the page given to `sync`.
    pub(super) fn get(&self, id: Item) -> Option<&CachedRoute> {
        self.entries.get(&id)
    }

    pub(super) fn hit_test(&self, link: &Link, p: Pos2, radius: f32) -> bool {
        let Some(cached) = self.get(link.id).filter(|c| c.pts.len() > 1) else {
            return false;
        };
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
    pub(super) fn searched(&self) -> u64 {
        self.routes.searched()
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
