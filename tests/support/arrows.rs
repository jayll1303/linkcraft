//! How well a person can follow the arrows of a diagram, in numbers.

use eframe::egui::{pos2, Pos2, Rect};
use linkcraft::model::{Id, Kind, Node, Place, Sheet};
use std::fmt;

/// Lines closer than this look like one.
const CLOSE: f32 = 3.;
/// Arrows with a common start or end may run together for this long at its box.
const SHARED: f32 = 40.;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measure {
    pub arrows: usize,
    /// Pairs of arrows that lie on top of each other where they must not.
    pub on_top: Vec<String>,
    /// Arrows through a box that is not their start or end.
    pub through_box: Vec<String>,
    /// Arrows through the title of a group.
    pub through_title: Vec<String>,
    /// Arrows through a group that holds neither their start nor their end.
    pub through_group: Vec<String>,
    /// Pairs of arrows that touch a box at one point although its side has room.
    pub same_point: Vec<String>,
    pub crossings: usize,
    pub bends: usize,
    /// Arrows that go more than 60 beyond all boxes.
    pub far_out: usize,
    pub length: f32,
}

impl Measure {
    /// What makes an arrow impossible to follow without guessing.
    pub fn faults(&self) -> Vec<&String> {
        let all = [&self.on_top, &self.through_box, &self.through_title];
        all.into_iter().flatten().chain(&self.same_point).collect()
    }
}

impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:>4} | {:>3} | {:>3} | {:>3} | {:>3} | {:>3} | {:>4} | {:>4} | {:>3} | {:>6.0}",
            self.arrows,
            self.on_top.len(),
            self.through_box.len(),
            self.through_title.len(),
            self.through_group.len(),
            self.same_point.len(),
            self.crossings,
            self.bends,
            self.far_out,
            self.length
        )
    }
}

type Line = (Pos2, Pos2);

fn lines(path: &[Pos2]) -> impl Iterator<Item = Line> + '_ {
    path.windows(2).map(|w| (w[0], w[1]))
}

/// The common piece of two lines that run along each other.
fn common(a: Line, b: Line) -> Option<Line> {
    let d = a.1 - a.0;
    let len = d.length();
    if len < 0.5 || b.0.distance(b.1) < 0.5 {
        return None;
    }
    let u = d / len;
    let off = |p: Pos2| ((p - a.0).x * u.y - (p - a.0).y * u.x).abs();
    if off(b.0) >= CLOSE || off(b.1) >= CLOSE {
        return None;
    }
    let t = |p: Pos2| (p - a.0).dot(u);
    let (lo, hi) = (t(b.0).min(t(b.1)).max(0.), t(b.0).max(t(b.1)).min(len));
    (hi - lo > CLOSE).then(|| (a.0 + u * lo, a.0 + u * hi))
}

fn cross(a: Line, b: Line) -> bool {
    let side = |l: Line, p: Pos2| {
        let (d, e) = (l.1 - l.0, p - l.0);
        d.x * e.y - d.y * e.x
    };
    side(a, b.0) * side(a, b.1) < 0. && side(b, a.0) * side(b, a.1) < 0.
}

/// Does the line go through the inside of `r`?
fn hits(l: Line, r: Rect) -> bool {
    if !r.is_positive() {
        return false;
    }
    let (mut from, mut to) = (0_f32, 1_f32);
    let d = l.1 - l.0;
    for (p, d, lo, hi) in [
        (l.0.x, d.x, r.min.x, r.max.x),
        (l.0.y, d.y, r.min.y, r.max.y),
    ] {
        if d.abs() < 1e-4 {
            if p <= lo || p >= hi {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo - p) / d, (hi - p) / d);
        from = from.max(a.min(b));
        to = to.min(a.max(b));
    }
    to - from > 1e-4
}

/// Where the text of a group's title is.
fn title(n: &Node) -> Option<Rect> {
    let line = n.text.lines().next()?.trim();
    if n.kind != Kind::Container || line.is_empty() {
        return None;
    }
    let spot = n.label_spot();
    let (w, h) = (line.chars().count() as f32 * n.size * 0.55, n.size * 1.2);
    let (w, h) = if spot.turned { (h, w) } else { (w, h) };
    let from = |at: f32, size: f32, place: Place| match place {
        Place::Start => at,
        Place::Middle => at - size / 2.,
        Place::End => at - size,
    };
    let min = pos2(
        from(spot.at.x, w, spot.align),
        from(spot.at.y, h, spot.valign),
    );
    Some(Rect::from_min_size(min, eframe::egui::vec2(w, h)))
}

pub fn measure(sheet: &Sheet) -> Measure {
    let mut out = Measure::default();
    let text = |id: Id| {
        sheet
            .node(id)
            .map_or("nothing".into(), |n| n.text.replace('\n', " "))
    };
    let all: Vec<_> = (sheet.links.iter())
        .map(|l| {
            (
                l,
                l.path(sheet),
                format!("{} -> {}", text(l.from), text(l.to)),
            )
        })
        .filter(|(_, path, _)| path.len() > 1)
        .collect();
    let bounds = sheet.bounds().expand(60.);
    let flat = |k: Kind| matches!(k, Kind::Frame | Kind::Section | Kind::Activation);
    for (l, path, name) in &all {
        out.arrows += 1;
        out.bends += path.len() - 2;
        out.length += lines(path).map(|(a, b)| a.distance(b)).sum::<f32>();
        out.far_out += !path.iter().all(|p| bounds.contains(*p)) as usize;
        for n in sheet
            .nodes
            .iter()
            .filter(|n| !flat(n.kind) && !n.kind.is_lifeline())
        {
            let is_end = n.id == l.from || n.id == l.to;
            let holds = sheet.is_ancestor(n.id, l.from) || sheet.is_ancestor(n.id, l.to);
            let through = |r: Rect| lines(path).any(|s| hits(s, r));
            if !is_end && !holds && through(n.rect.shrink(1.)) {
                let list = match n.kind {
                    Kind::Container => &mut out.through_group,
                    _ => &mut out.through_box,
                };
                list.push(format!("{name} through {}", text(n.id)));
            }
            // Out of the back of its own box. Arrows meet slanted sides further in.
            let core = match n.boxy() {
                true => n.rect.shrink(12.),
                false => Rect::from_center_size(n.rect.center(), n.rect.size() / 2.),
            };
            if is_end && !holds && n.kind != Kind::Container && through(core) {
                out.through_box.push(format!("{name} through its own box"));
            }
            if !is_end && title(n).is_some_and(through) {
                out.through_title
                    .push(format!("{name} through {}", text(n.id)));
            }
        }
    }
    for (i, (a, pa, na)) in all.iter().enumerate() {
        for (b, pb, nb) in &all[i + 1..] {
            // Boxes that both touch with the same end.
            let mut shared: Vec<Pos2> = vec![];
            if a.from == b.from {
                shared.extend([pa[0], pb[0]]);
            }
            if a.to == b.to {
                shared.extend([pa[pa.len() - 1], pb[pb.len() - 1]]);
            }
            let near = |p: Pos2| shared.iter().any(|s| s.distance(p) <= SHARED);
            let bad = lines(pa).any(|s| {
                lines(pb).any(|t| common(s, t).is_some_and(|(p, q)| !(near(p) && near(q))))
            });
            if bad {
                out.on_top.push(format!("{na} and {nb}"));
            }
            for s in lines(pa) {
                out.crossings += lines(pb).filter(|t| cross(s, *t)).count();
            }
            let ends = |l: &linkcraft::model::Link, p: &[Pos2]| {
                [(l.from, p[0], p[1]), (l.to, p[p.len() - 1], p[p.len() - 2])]
            };
            for (id, p, next) in ends(a, pa) {
                for (other, q, _) in ends(b, pb) {
                    if id == other && p.distance(q) < CLOSE {
                        let Some(n) = sheet.node(id) else { continue };
                        let upright = (next.x - p.x).abs() < (next.y - p.y).abs();
                        let side = if upright {
                            n.rect.width()
                        } else {
                            n.rect.height()
                        };
                        let users = (all.iter())
                            .flat_map(|(l, path, _)| ends(l, path))
                            .filter(|(i, r, _)| {
                                let off = if upright { r.y - p.y } else { r.x - p.x };
                                *i == id && off.abs() < 1.
                            })
                            .count();
                        if side / (users as f32 + 1.) >= 6. {
                            out.same_point
                                .push(format!("{na} and {nb} at {}", text(id)));
                        }
                    }
                }
            }
        }
    }
    out
}
