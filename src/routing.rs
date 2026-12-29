//! Paths of the connectors of a page, worked out together so that each can be
//! followed.
//!
//! Every right-angled connector without fixed ends or bends first gets a path of its
//! own around boxes, titles and other groups. Then all lines that would lie on top of
//! each other are put side by side: in the order that needs the fewest crossings, and
//! only as far as boxes leave room. That gives separate connection points too, since a
//! point on a side is where the first line of a path starts. Connectors that meet no
//! other keep the path they would have alone, and fixed ones are never touched.

use crate::{
    connector::square_anchor,
    model::{End, Id, Kind, LabelAt, Link, Look, Node, Place, Sheet},
};
use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
};

/// Distance between lines side by side, if there is room.
const LANE: f32 = 12.;
/// The same between two flat lines that both have their text on them.
const LABEL: f32 = 24.;
/// Distance to boxes and titles a line passes.
const CLEAR: f32 = 8.;
/// Distance to the edges of groups a line runs along.
const EDGE: f32 = 6.;
/// Straight run at a box: enough for an arrowhead.
const STUB: f32 = 16.;
/// What a bend costs, as length.
const BEND: f32 = 28.;

/// The path of every connector of `sheet`, in their order. Empty when an end is
/// missing.
pub fn routes(sheet: &Sheet) -> Vec<Vec<Pos2>> {
    let mut routes = Routes::default();
    routes.update(sheet);
    routes.paths
}

/// The path of a connector that is not part of `sheet`.
pub(crate) fn alone(link: &Link, sheet: &Sheet) -> Vec<Pos2> {
    Page::new(sheet).own_path(link).pts
}

/// How many pairs of connectors run side by side too close to be told apart easily.
pub(crate) fn tight_pairs(sheet: &Sheet) -> usize {
    let paths = routes(sheet);
    let mut out = 0;
    for upright in [true, false] {
        // Where each line is, from where to where it runs, and its connector.
        let mut lines: Vec<(f32, f32, f32, usize)> = vec![];
        for (i, path) in paths.iter().enumerate() {
            for w in path.windows(2) {
                let [a, b] = [w[0], w[1]].map(|p| if upright { (p.x, p.y) } else { (p.y, p.x) });
                if (a.0 - b.0).abs() < 0.5 {
                    lines.push((a.0, a.1.min(b.1), a.1.max(b.1), i));
                }
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (k, a) in lines.iter().enumerate() {
            let near = lines[k + 1..].iter().take_while(|b| b.0 - a.0 < LANE / 2.);
            out += near
                .filter(|b| a.3 != b.3 && a.1.max(b.1) < a.2.min(b.2) - STUB)
                .count();
        }
    }
    out
}

/// The path a connector would have alone.
#[derive(Clone, Debug)]
struct Own {
    pts: Vec<Pos2>,
    /// Whether its lines may be moved.
    is_loose: bool,
    /// The part of the page that was looked at to find a way around something.
    /// Outside of it, only what gets in the way of the path can change it.
    region: Option<Rect>,
}

/// What the paths depend on in a connector.
#[derive(Clone, Debug, PartialEq)]
struct Course {
    ends: [(Id, End); 2],
    is_elbow: bool,
    waypoints: Vec<Pos2>,
    /// Where it has a text, if it has one.
    label: Option<LabelAt>,
}

/// What the paths depend on in a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Body {
    id: Id,
    parent: Option<Id>,
    kind: Kind,
    rect: Rect,
    look: Look,
    is_icon: bool,
    title: Option<Rect>,
}

impl Body {
    /// Everything of the shape that connectors keep away from.
    fn reach(&self) -> Rect {
        let title = self.title.unwrap_or(Rect::NOTHING);
        self.rect.union(title).expand(CLEAR)
    }
}

/// The paths of a page that changes, such as while a shape is dragged. They are the
/// same as those of [`routes`], but only what a change can affect is searched again.
#[derive(Default)]
pub struct Routes {
    bodies: Vec<Body>,
    courses: Vec<(Id, Course)>,
    own: Vec<Own>,
    paths: Vec<Vec<Pos2>>,
    searched: u64,
}

impl Routes {
    /// The path of every connector, in the order of the page last given to `update`.
    pub fn paths(&self) -> &[Vec<Pos2>] {
        &self.paths
    }

    /// How many connectors were looked at so far, each on its own.
    pub fn searched(&self) -> u64 {
        self.searched
    }

    /// Bring the paths in line with `sheet`. False when there was nothing to do.
    pub fn update(&mut self, sheet: &Sheet) -> bool {
        let bodies: Vec<Body> = (sheet.nodes.iter())
            .map(|n| Body {
                id: n.id,
                parent: n.parent,
                kind: n.kind,
                rect: n.rect,
                look: n.look,
                is_icon: n.is_icon(),
                title: title(n),
            })
            .collect();
        let courses: Vec<(Id, Course)> = (sheet.links.iter())
            .map(|l| {
                let course = Course {
                    ends: [(l.from, l.ends[0]), (l.to, l.ends[1])],
                    is_elbow: l.elbow,
                    waypoints: l.waypoints.clone(),
                    label: (!l.text.is_empty()).then_some(l.label_at),
                };
                (l.id, course)
            })
            .collect();
        if bodies == self.bodies && courses == self.courses {
            return false;
        }
        let change = Change::between(&self.bodies, &bodies);
        let mut known: HashMap<Id, (Course, Own)> = HashMap::new();
        if let Some(change) = &change {
            let old = std::mem::take(&mut self.courses);
            for ((id, course), own) in old.into_iter().zip(std::mem::take(&mut self.own)) {
                if !change.affects(&course, &own) {
                    known.insert(id, (course, own));
                }
            }
        }
        let page = Page::new(sheet);
        self.own = (sheet.links.iter().zip(&courses))
            .map(|(link, (id, course))| match known.remove(id) {
                Some((was, own)) if was == *course => own,
                _ => {
                    self.searched += 1;
                    page.own_path(link)
                }
            })
            .collect();
        self.paths = page.spread(&self.own);
        self.bodies = bodies;
        self.courses = courses;
        true
    }
}

/// Shapes that differ between two states of a page.
struct Change {
    ids: HashSet<Id>,
    /// Where they were and are.
    rects: Vec<Rect>,
    has_flat: bool,
}

impl Change {
    /// `None` when groups hold other shapes than before, which can matter anywhere.
    fn between(old: &[Body], new: &[Body]) -> Option<Self> {
        let mut out = Self {
            ids: HashSet::new(),
            rects: vec![],
            has_flat: false,
        };
        let mut gone: HashMap<Id, &Body> = old.iter().map(|b| (b.id, b)).collect();
        let mut note = |b: &Body| {
            out.ids.insert(b.id);
            out.rects.push(b.reach());
            out.has_flat |= is_flat(b.kind);
        };
        for b in new {
            match gone.remove(&b.id) {
                Some(was) if was == b => {}
                Some(was) if was.parent != b.parent => return None,
                was => {
                    was.into_iter().for_each(&mut note);
                    note(b);
                }
            }
        }
        gone.into_values().for_each(note);
        Some(out)
    }

    fn affects(&self, course: &Course, own: &Own) -> bool {
        if course.ends.iter().any(|(id, _)| self.ids.contains(id)) {
            return true;
        }
        if !own.is_loose {
            // Messages of a sequence diagram end at the blocks on a lifeline.
            return self.has_flat;
        }
        self.rects.iter().any(|r| {
            own.region.is_some_and(|region| region.intersects(*r))
                || own.pts.windows(2).any(|w| hits(w[0], w[1], *r))
        })
    }
}

/// What a page looks like to a connector.
struct Page<'a> {
    sheet: &'a Sheet,
    index: HashMap<Id, usize>,
    /// Groups around every node, the closest first.
    around: Vec<Vec<usize>>,
    /// Text of the titles of groups.
    titles: Vec<Option<Rect>>,
}

impl<'a> Page<'a> {
    fn new(sheet: &'a Sheet) -> Self {
        let nodes = &sheet.nodes;
        let index: HashMap<Id, usize> =
            (nodes.iter().enumerate()).map(|(i, n)| (n.id, i)).collect();
        let around = (0..nodes.len())
            .map(|i| {
                let mut out: Vec<usize> = vec![];
                let mut at = i;
                while let Some(up) = nodes[at].parent.and_then(|p| index.get(&p).copied()) {
                    if up == i || out.contains(&up) {
                        break;
                    }
                    out.push(up);
                    at = up;
                }
                out
            })
            .collect();
        Self {
            sheet,
            index,
            around,
            titles: nodes.iter().map(title).collect(),
        }
    }

    fn own_path(&self, link: &Link) -> Own {
        self.loose_path(link).unwrap_or_else(|| Own {
            pts: link.own_path(self.sheet),
            is_loose: false,
            region: None,
        })
    }

    /// Path of a connector that may go where it likes.
    fn loose_path(&self, link: &Link) -> Option<Own> {
        let (a, b) = (*self.index.get(&link.from)?, *self.index.get(&link.to)?);
        let holds = self.around[a].contains(&b) || self.around[b].contains(&a);
        let nodes = &self.sheet.nodes;
        if !link.is_loose() || a == b || holds {
            return None;
        }
        if [a, b].iter().any(|i| is_flat(nodes[*i].kind)) {
            return None;
        }
        let things = self.things(a, b);
        let (na, nb) = (&nodes[a], &nodes[b]);
        let own = |pts: Vec<Pos2>, region: Option<Rect>| Own {
            pts,
            is_loose: true,
            region,
        };
        let both = na.rect.union(nb.rect);
        let simple = simple_paths(na, nb);
        let mut seen = both.expand(1.);
        for plan in [Avoid::Groups, Avoid::Boxes] {
            let in_way = |r: Rect| {
                let all = things.iter().filter(move |t| plan.minds(t));
                all.map(|t| t.rect)
                    .filter(move |t| t.intersects(r))
                    .collect::<Vec<Rect>>()
            };
            let near = in_way(both.expand(1.));
            let is_free = |pts: &Vec<Pos2>| {
                !pts.windows(2)
                    .any(|w| near.iter().any(|r| hits(w[0], w[1], *r)))
            };
            if let Some(i) = simple.iter().position(is_free) {
                let is_usual = i == 0 && matches!(plan, Avoid::Groups);
                return Some(own(simple[i].clone(), (!is_usual).then_some(seen)));
            }
            for reach in [160., 600., 3000_f32] {
                let region = both.expand(reach);
                seen = seen.union(region);
                let Some(pts) = search(na, nb, &in_way(region)) else {
                    continue;
                };
                // Around something large it can leave the region and meet others.
                let is_hit = |t: &Thing| pts.windows(2).any(|w| hits(w[0], w[1], t.rect));
                if !things.iter().any(|t| plan.minds(t) && is_hit(t)) {
                    return Some(own(pts, Some(seen)));
                }
                seen = Rect::EVERYTHING;
            }
        }
        let pts = simple.into_iter().next()?;
        Some(own(pts, Some(seen)))
    }

    /// Everything that a connector from `a` to `b` should not go through.
    fn things(&self, a: usize, b: usize) -> Vec<Thing> {
        let mut out = vec![];
        for (i, n) in self.sheet.nodes.iter().enumerate() {
            if i == a || i == b || is_flat(n.kind) {
                continue;
            }
            let holds = self.around[a].contains(&i) || self.around[b].contains(&i);
            if !holds {
                out.push(Thing {
                    rect: n.rect.expand(CLEAR - 0.5),
                    is_group: n.kind == Kind::Container,
                });
            } else if let Some(t) = self.titles[i] {
                out.push(Thing {
                    rect: t.expand(4.),
                    is_group: false,
                });
            }
        }
        out
    }
}

struct Thing {
    rect: Rect,
    is_group: bool,
}

#[derive(Clone, Copy)]
enum Avoid {
    Groups,
    Boxes,
}
impl Avoid {
    fn minds(self, t: &Thing) -> bool {
        matches!(self, Self::Groups) || !t.is_group
    }
}

/// Drawn on top of others, such as a block of a sequence diagram.
fn is_flat(kind: Kind) -> bool {
    kind.is_lifeline() || matches!(kind, Kind::Frame | Kind::Section | Kind::Activation)
}

/// Where the title of a group is written.
fn title(n: &Node) -> Option<Rect> {
    let line = n.text.lines().next()?.trim();
    if n.kind != Kind::Container || line.is_empty() {
        return None;
    }
    let spot = n.label_spot();
    let mut size = vec2(line.chars().count() as f32 * n.size * 0.6, n.size * 1.3);
    if spot.turned {
        size = vec2(size.y, size.x);
    }
    let from = |at: f32, size: f32, place| match place {
        Place::Start => at,
        Place::Middle => at - size / 2.,
        Place::End => at - size,
    };
    let min = pos2(
        from(spot.at.x, size.x, spot.align),
        from(spot.at.y, size.y, spot.valign),
    );
    Some(Rect::from_min_size(min, size))
}

fn hits(a: Pos2, b: Pos2, r: Rect) -> bool {
    a.x.min(b.x) < r.max.x
        && a.x.max(b.x) > r.min.x
        && a.y.min(b.y) < r.max.y
        && a.y.max(b.y) > r.min.y
}

/// Part of a side that lines may end at.
fn port_range(n: &Node, upright: bool) -> (f32, f32) {
    let r = if upright {
        n.rect.x_range()
    } else {
        n.rect.y_range()
    };
    let (c, half) = (r.center(), r.span() / 2.);
    let reach = match n.boxy() {
        true => half - (half * 0.3).min(10.),
        false => half * 0.5,
    };
    (c - reach, c + reach)
}

/// Paths with at most two bends that make no detour, the usual one first.
fn simple_paths(a: &Node, b: &Node) -> Vec<Vec<Pos2>> {
    let (p, q) = (a.rect.center(), b.rect.center());
    let mut out = vec![];
    // Boxes that are almost in line get a straight line, not a small step.
    for upright in [true, false] {
        let (s, t) = (port_range(a, upright), port_range(b, upright));
        let (lo, hi) = (s.0.max(t.0), s.1.min(t.1));
        let (u, v) = if upright { (p.x, q.x) } else { (p.y, q.y) };
        let apart = if upright {
            b.rect.min.y > a.rect.max.y || a.rect.min.y > b.rect.max.y
        } else {
            b.rect.min.x > a.rect.max.x || a.rect.min.x > b.rect.max.x
        };
        if apart && lo <= hi && (u - v).abs() < 20. && a.boxy() && b.boxy() {
            let at = ((u + v) / 2.).clamp(lo, hi);
            let (from, to) = if upright {
                (pos2(at, p.y), pos2(at, q.y))
            } else {
                (pos2(p.x, at), pos2(q.x, at))
            };
            out.push(
                [square_anchor(a, to), square_anchor(b, from)]
                    .into_iter()
                    .flatten()
                    .collect(),
            );
        }
    }
    out.push(crate::model::default_elbow(a, b, true));
    let gap_x = (b.rect.min.x - a.rect.max.x).max(a.rect.min.x - b.rect.max.x);
    let gap_y = (b.rect.min.y - a.rect.max.y).max(a.rect.min.y - b.rect.max.y);
    let mut around = |mid: Vec<Pos2>| {
        let mut pts = vec![a.anchor(mid[0])];
        pts.extend(&mid);
        pts.push(b.anchor(mid[mid.len() - 1]));
        out.push(pts);
    };
    if gap_y > 2. * STUB {
        let y = if q.y > p.y {
            (a.rect.max.y + b.rect.min.y) / 2.
        } else {
            (a.rect.min.y + b.rect.max.y) / 2.
        };
        around(vec![pos2(p.x, y), pos2(q.x, y)]);
    }
    if gap_x > 2. * STUB {
        let x = if q.x > p.x {
            (a.rect.max.x + b.rect.min.x) / 2.
        } else {
            (a.rect.min.x + b.rect.max.x) / 2.
        };
        around(vec![pos2(x, p.y), pos2(x, q.y)]);
    }
    if gap_x > STUB && gap_y > STUB {
        around(vec![pos2(q.x, p.y)]);
        around(vec![pos2(p.x, q.y)]);
    }
    out.retain(|p| p.len() > 1);
    out
}

/// The cheapest path around `walls`, on a grid of the lines beside them.
fn search(a: &Node, b: &Node, walls: &[Rect]) -> Option<Vec<Pos2>> {
    let mut xs = vec![a.rect.center().x, b.rect.center().x];
    let mut ys = vec![a.rect.center().y, b.rect.center().y];
    let off = 8.;
    let ends = [a.rect.expand(STUB - off), b.rect.expand(STUB - off)];
    for r in ends.iter().chain(walls) {
        xs.extend([r.min.x - off, r.max.x + off]);
        ys.extend([r.min.y - off, r.max.y + off]);
    }
    let (xs, ys) = (distinct(xs), distinct(ys));
    let (w, h) = (xs.len(), ys.len());
    if w * h > 60_000 {
        return None;
    }
    // Steps to the right of and below every crossing that are blocked.
    let mut shut = vec![[false; 2]; w * h];
    let own = [a.rect.expand(2.), b.rect.expand(2.)];
    for r in walls.iter().chain(&own) {
        let within = |v: &[f32], lo: f32, hi: f32| {
            let from = v.partition_point(|x| *x <= lo);
            (from, v.partition_point(|x| *x < hi).max(from))
        };
        let (x0, x1) = within(&xs, r.min.x, r.max.x);
        let (y0, y1) = within(&ys, r.min.y, r.max.y);
        // A step is hit when one of its ends is inside or it spans the wall.
        for y in y0..y1 {
            for x in x0.saturating_sub(1)..x1.max(x0) {
                shut[y * w + x][0] = true;
            }
        }
        for x in x0..x1 {
            for y in y0.saturating_sub(1)..y1.max(y0) {
                shut[y * w + x][1] = true;
            }
        }
    }
    let at = |v: &[f32], x: f32| {
        let i = v.partition_point(|u| *u < x - 1.5);
        i.min(v.len() - 1)
    };
    // Next to the middle of every side: the crossing and which way the line runs.
    let ports = |n: &Node| {
        let (r, c) = (n.rect.expand(STUB), n.rect.center());
        [
            (at(&xs, c.x), at(&ys, r.max.y), 1),
            (at(&xs, c.x), at(&ys, r.min.y), 1),
            (at(&xs, r.max.x), at(&ys, c.y), 0),
            (at(&xs, r.min.x), at(&ys, c.y), 0),
        ]
    };
    let open = |p: &(usize, usize, usize)| {
        let p = pos2(xs[p.0], ys[p.1]);
        !walls.iter().any(|r| r.contains(p))
    };
    let goals: Vec<_> = ports(b).into_iter().filter(open).collect();
    let near = b.rect.expand(STUB);
    let guess = |x: usize, y: usize| {
        let p = pos2(xs[x], ys[y]);
        (near.min.x - p.x).max(p.x - near.max.x).max(0.)
            + (near.min.y - p.y).max(p.y - near.max.y).max(0.)
    };
    let mut cost = vec![f32::INFINITY; w * h * 2];
    let mut from = vec![usize::MAX; w * h * 2];
    let mut heap = BinaryHeap::new();
    // Costs in the queue are whole numbers, which can be compared.
    let key = |c: f32| (c * 16.) as u64;
    for (x, y, d) in ports(a).into_iter().filter(open) {
        let s = (y * w + x) * 2 + d;
        cost[s] = 0.;
        heap.push(Reverse((key(guess(x, y)), s)));
    }
    let mut best: Option<(f32, usize)> = None;
    while let Some(Reverse((k, s))) = heap.pop() {
        if best.is_some_and(|(c, _)| k >= key(c)) {
            break;
        }
        let (x, y, d) = (s / 2 % w, s / 2 / w, s % 2);
        let c = cost[s];
        if k > key(c + guess(x, y)) {
            continue;
        }
        for goal in goals.iter().filter(|g| (g.0, g.1) == (x, y)) {
            let c = c + if goal.2 == d { 0. } else { BEND };
            if best.is_none_or(|b| c < b.0) {
                best = Some((c, s));
            }
        }
        let steps = [
            (x > 0 && !shut[y * w + x - 1][0]).then(|| (x - 1, y, 0)),
            (x + 1 < w && !shut[y * w + x][0]).then(|| (x + 1, y, 0)),
            (y > 0 && !shut[(y - 1) * w + x][1]).then(|| (x, y - 1, 1)),
            (y + 1 < h && !shut[y * w + x][1]).then(|| (x, y + 1, 1)),
        ];
        for (u, v, e) in steps.into_iter().flatten() {
            let step = (xs[u] - xs[x]).abs() + (ys[v] - ys[y]).abs();
            let c = c + step + if d == e { 0. } else { BEND };
            let t = (v * w + u) * 2 + e;
            if c < cost[t] - 0.01 {
                cost[t] = c;
                from[t] = s;
                heap.push(Reverse((key(c + guess(u, v)), t)));
            }
        }
    }
    let mut s = best?.1;
    let mut pts = vec![];
    while s != usize::MAX {
        pts.push(pos2(xs[s / 2 % w], ys[s / 2 / w]));
        s = from[s];
    }
    pts.reverse();
    let (first, last) = (pts[0], pts[pts.len() - 1]);
    pts.insert(
        0,
        square_anchor(a, first).unwrap_or_else(|| a.anchor(first)),
    );
    pts.push(square_anchor(b, last).unwrap_or_else(|| b.anchor(last)));
    Some(straight(pts))
}

fn distinct(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_by(f32::total_cmp);
    let mut out: Vec<f32> = vec![];
    for x in v {
        if out.last().is_none_or(|last| x - last > 1.) {
            out.push(x);
        }
    }
    out
}

/// Without points in the middle of a straight run.
fn straight(pts: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = vec![];
    for p in pts {
        if out.last().is_some_and(|q| q.distance(p) < 0.05) {
            continue;
        }
        if let [.., a, b] = out[..] {
            let same =
                |f: fn(Pos2) -> f32| (f(a) - f(b)).abs() < 0.05 && (f(b) - f(p)).abs() < 0.05;
            if same(|p| p.x) || same(|p| p.y) {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// One line of a path, seen across: upright ones by x, flat ones by y.
#[derive(Clone, Debug)]
struct Line {
    link: usize,
    /// Its first point in the path.
    k: usize,
    /// Where it is, where it would like to be, and how far it may move.
    at: f32,
    wish: f32,
    range: (f32, f32),
    /// From where to where it runs.
    span: (f32, f32),
    gap: f32,
}

impl Line {
    fn meets(&self, o: &Line) -> bool {
        self.link != o.link
            && self.span.0 < o.span.1 + EDGE
            && o.span.0 < self.span.1 + EDGE
            && self.range.0 < o.range.1 + self.gap.min(o.gap)
            && o.range.0 < self.range.1 + self.gap.min(o.gap)
    }
}

impl Page<'_> {
    /// Put lines side by side that would lie on top of each other.
    fn spread(&self, own: &[Own]) -> Vec<Vec<Pos2>> {
        let first: Vec<Vec<Pos2>> = own.iter().map(|o| o.pts.clone()).collect();
        let mut paths = first.clone();
        // The order is decided once, on the paths as they were found.
        let order = [true, false].map(|upright| {
            let lines = self.lines(own, &paths, upright);
            let ranks = ranks(&lines, &first, upright);
            let by: HashMap<(usize, usize), usize> = lines
                .iter()
                .zip(ranks)
                .map(|(l, r)| ((l.link, l.k), r))
                .collect();
            by
        });
        // Moving one line makes those it is joined to longer or shorter.
        for upright in [true, false, true, false] {
            let mut lines = self.lines(own, &paths, upright);
            for l in &mut lines {
                let p = first[l.link][l.k];
                l.wish = if upright { p.x } else { p.y };
            }
            let ranks = &order[!upright as usize];
            lines.sort_by_key(|l| ranks.get(&(l.link, l.k)).copied().unwrap_or(usize::MAX));
            place(&mut lines);
            for l in lines.iter().filter(|l| own[l.link].is_loose) {
                for p in &mut paths[l.link][l.k..l.k + 2] {
                    *if upright { &mut p.x } else { &mut p.y } = l.at;
                }
            }
        }
        for (i, path) in paths.iter_mut().enumerate() {
            if !own[i].is_loose || *path == first[i] {
                continue;
            }
            let link = &self.sheet.links[i];
            let n = path.len();
            // Slanted and round sides are met further in or out.
            for (id, end, next) in [(link.from, 0, 1), (link.to, n - 1, n - 2)] {
                let node = &self.sheet.nodes[self.index[&id]];
                if let Some(p) = square_anchor(node, path[next]).filter(|_| !node.boxy()) {
                    path[end] = p;
                }
            }
            *path = straight(std::mem::take(path));
        }
        paths
    }

    fn lines(&self, own: &[Own], paths: &[Vec<Pos2>], upright: bool) -> Vec<Line> {
        let mut out = vec![];
        for (link, path) in paths.iter().enumerate() {
            let labelled = &self.sheet.links[link];
            let label = (!upright && !labelled.text.is_empty() && path.len() > 1)
                .then(|| labelled.label_point(path));
            for (k, w) in path.windows(2).enumerate() {
                let d = w[1] - w[0];
                let (off, along) = if upright { (d.x, d.y) } else { (d.y, d.x) };
                if off.abs() > 0.5 || along.abs() < 0.5 {
                    continue;
                }
                let across = |p: Pos2| if upright { p.x } else { p.y };
                let run = |p: Pos2| if upright { p.y } else { p.x };
                let at = across(w[0]);
                let mut line = Line {
                    link,
                    k,
                    at,
                    wish: at,
                    range: (at, at),
                    span: (run(w[0]).min(run(w[1])), run(w[0]).max(run(w[1]))),
                    gap: match label {
                        Some(p) if Rect::from_two_pos(w[0], w[1]).expand(1.).contains(p) => LABEL,
                        _ => LANE,
                    },
                };
                if own[link].is_loose {
                    line.range = self.room(&line, path.len(), upright);
                }
                out.push(line);
            }
        }
        out
    }

    /// How far a line can move across before it comes too close to something.
    fn room(&self, line: &Line, points: usize, upright: bool) -> (f32, f32) {
        let link = &self.sheet.links[line.link];
        let (a, b) = (self.index[&link.from], self.index[&link.to]);
        let nodes = &self.sheet.nodes;
        let at = line.at;
        let (mut lo, mut hi) = (at - 400., at + 400.);
        for (n, is_mine) in [(a, line.k == 0), (b, line.k + 2 == points)] {
            if is_mine {
                let (from, to) = port_range(&nodes[n], upright);
                (lo, hi) = (lo.max(from.min(at)), hi.min(to.max(at)));
            }
        }
        let sides = |r: Rect| {
            let (x, y) = (r.x_range(), r.y_range());
            if upright {
                (x, y)
            } else {
                (y, x)
            }
        };
        let mut edge = |e: f32, clear: f32| {
            if e <= at {
                lo = lo.max((e + clear).min(at));
            } else {
                hi = hi.min((e - clear).max(at));
            }
        };
        for (i, n) in nodes.iter().enumerate() {
            if is_flat(n.kind) {
                continue;
            }
            let is_end = i == a || i == b;
            let clear = if is_end { STUB - 2. } else { CLEAR };
            let (x, y) = sides(n.rect);
            let beside = line.span.0 < y.max + 4. && line.span.1 > y.min - 4.;
            // Its own box does not limit a line that starts there.
            let starts = is_end && (line.k == 0 && i == a || line.k + 2 == points && i == b);
            if beside && !starts {
                if n.kind == Kind::Container && !is_end {
                    edge(x.min, EDGE);
                    edge(x.max, EDGE);
                } else if at <= x.min || at >= x.max {
                    edge(if at <= x.min { x.min } else { x.max }, clear);
                }
            }
            if let Some(t) = self.titles[i].filter(|_| !is_end) {
                let (x, y) = sides(t);
                if line.span.0 < y.max && line.span.1 > y.min && (at <= x.min || at >= x.max) {
                    edge(if at <= x.min { x.min } else { x.max }, 4.);
                }
            }
        }
        (lo, hi)
    }
}

/// The place of every line among the others: by where it is, and for lines on top of
/// each other so that they cross as little as possible.
fn ranks(lines: &[Line], paths: &[Vec<Pos2>], upright: bool) -> Vec<usize> {
    let mut sorted: Vec<usize> = (0..lines.len()).collect();
    sorted.sort_by(|a, b| lines[*a].at.total_cmp(&lines[*b].at));
    let mut out = vec![0; lines.len()];
    let mut next = 0;
    let mut from = 0;
    while from < sorted.len() {
        let mut to = from + 1;
        while to < sorted.len() && lines[sorted[to]].at - lines[sorted[to - 1]].at < 1. {
            to += 1;
        }
        let mut same = sorted[from..to].to_vec();
        same.sort_unstable();
        // How strongly the others want to be before each.
        let mut push = vec![0_i32; same.len()];
        let wants: Vec<Vec<i32>> = (same.iter())
            .map(|a| {
                let of = |b: &usize| before(&lines[*a], &lines[*b], paths, upright);
                same.iter().map(of).collect()
            })
            .collect();
        for row in &wants {
            for (p, w) in push.iter_mut().zip(row) {
                *p += w;
            }
        }
        let mut open: Vec<usize> = (0..same.len()).collect();
        while let Some(i) = (0..open.len()).min_by_key(|i| (push[open[*i]], open[*i])) {
            let first = open.remove(i);
            for o in &open {
                push[*o] -= wants[first][*o];
            }
            out[same[first]] = next;
            next += 1;
        }
        from = to;
    }
    out
}

/// Positive when `a` should be left of (or above) `b`, negative for the opposite.
fn before(a: &Line, b: &Line, paths: &[Vec<Pos2>], upright: bool) -> i32 {
    if a.link == b.link || a.span.0 >= b.span.1 + EDGE || b.span.0 >= a.span.1 + EDGE {
        return 0;
    }
    let forth = if upright { vec2(0., -1.) } else { vec2(1., 0.) };
    let (p, q) = (&paths[a.link][..], &paths[b.link][..]);
    let vote = turns_left(p, a.k, q, b.k, forth) - turns_left(p, a.k, q, b.k, -forth);
    if vote != 0 {
        return vote * 4;
    }
    // Either order crosses as often. Keep the same one all along the common piece.
    let first = if a.link < b.link { a } else { b };
    let path = &paths[first.link];
    let along = (path[first.k + 1] - path[first.k]).dot(forth) > 0.;
    if along == (a.link < b.link) {
        1
    } else {
        -1
    }
}

/// Follow two paths that run together in direction `way` until they part. 1 when the
/// first is then on the left hand, -1 when it is on the right hand.
fn turns_left(p: &[Pos2], mut i: usize, q: &[Pos2], mut j: usize, mut way: Vec2) -> i32 {
    // The end of a line in that direction, and the line after it.
    let end = |path: &[Pos2], k: usize, way: Vec2| {
        let onward = (path[k + 1] - path[k]).dot(way) > 0.;
        let tip = if onward { path[k + 1] } else { path[k] };
        let next = match onward {
            true => (k + 2 < path.len()).then(|| (k + 1, path[k + 2] - path[k + 1])),
            false => k.checked_sub(1).map(|k| (k, path[k] - path[k + 1])),
        };
        (tip.to_vec2().dot(way), next)
    };
    let left = |way: Vec2, to: Vec2| {
        let c = way.y * to.x - way.x * to.y;
        (c > 0.5) as i32 - (c < -0.5) as i32
    };
    for _ in 0..p.len() + q.len() {
        let ((s, a), (t, b)) = (end(p, i, way), end(q, j, way));
        let (la, lb) = (
            a.map_or(0, |(_, d)| left(way, d)),
            b.map_or(0, |(_, d)| left(way, d)),
        );
        if s < t - 1. {
            return la;
        }
        if t < s - 1. {
            return -lb;
        }
        if la != lb {
            return (la - lb).signum();
        }
        let (Some((k, d)), Some((m, _))) = (a, b) else {
            return 0;
        };
        if la == 0 {
            return 0;
        }
        (i, j, way) = (k, m, d.normalized());
    }
    0
}

/// Move sorted lines apart, each as close as possible to where it wants to be.
fn place(lines: &mut [Line]) {
    let n = lines.len();
    let mut earlier: Vec<Vec<usize>> = vec![vec![]; n];
    for i in 0..n {
        for j in 0..i {
            if lines[i].meets(&lines[j]) {
                earlier[i].push(j);
            }
        }
    }
    let (mut least, mut most) = (vec![0.; n], vec![0.; n]);
    for _ in 0..24 {
        for i in 0..n {
            least[i] = (earlier[i].iter())
                .map(|j| least[*j] + lines[i].gap.min(lines[*j].gap))
                .fold(lines[i].range.0, f32::max);
        }
        for i in 0..n {
            most[i] = lines[i].range.1;
        }
        for i in (0..n).rev() {
            for j in &earlier[i] {
                most[*j] = f32::min(most[*j], most[i] - lines[i].gap.min(lines[*j].gap));
            }
        }
        // Too many lines for the room they have move closer together.
        let mut is_tight = false;
        for i in 0..n {
            if least[i] > most[i] + 0.01 && lines[i].gap > 0.2 {
                lines[i].gap *= 0.8;
                is_tight = true;
            }
        }
        if !is_tight {
            break;
        }
    }
    let fit = |i: usize, v: f32| v.max(least[i]).min(most[i].max(least[i]));
    // Pushed only up and pushed only down; halfway is fair to all.
    let (mut up, mut down) = (vec![0.; n], vec![0.; n]);
    for i in 0..n {
        let from = (earlier[i].iter())
            .map(|j| up[*j] + lines[i].gap.min(lines[*j].gap))
            .fold(lines[i].wish, f32::max);
        up[i] = fit(i, from);
    }
    for i in 0..n {
        down[i] = lines[i].wish;
    }
    for i in (0..n).rev() {
        down[i] = fit(i, down[i]);
        for j in &earlier[i] {
            down[*j] = f32::min(down[*j], down[i] - lines[i].gap.min(lines[*j].gap));
        }
    }
    for i in 0..n {
        lines[i].at = (up[i] + down[i]) / 2.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(mut seed: u32) -> impl FnMut(usize) -> usize {
        move |below| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % below
        }
    }

    /// Four groups of six boxes with connectors between any of them, one of them fixed.
    fn sheet(random: &mut impl FnMut(usize) -> usize) -> Sheet {
        let mut s = Sheet::blank("P");
        for group in 0..4 {
            let at = pos2((group % 2) as f32 * 700., (group / 2) as f32 * 500.);
            let mut n = Node::new(s.next(), Kind::Container, at, 1);
            n.rect = Rect::from_min_size(at, vec2(600., 400.));
            let parent = n.id;
            s.nodes.push(n);
            for i in 0..6 {
                let kind = [Kind::Process, Kind::Data, Kind::Decision][random(3)];
                let mut n = Node::new(s.next(), kind, at, 1);
                let corner = at + vec2(40. + (i % 3) as f32 * 180., 80. + (i / 3) as f32 * 150.);
                n.rect = Rect::from_min_size(corner, vec2(120., 60.));
                n.parent = Some(parent);
                s.nodes.push(n);
            }
        }
        for _ in 0..40 {
            let (a, b) = (random(s.nodes.len()), random(s.nodes.len()));
            let mut l = Link::new(s.next(), s.nodes[a].id, s.nodes[b].id);
            l.text = ["", "text"][random(2)].into();
            s.links.push(l);
        }
        s.links[0].waypoints = vec![pos2(650., 450.)];
        s
    }

    #[test]
    fn a_changed_page_gets_the_paths_of_a_new_one() {
        let mut random = numbers(5);
        let mut s = sheet(&mut random);
        let mut kept = Routes::default();
        for step in 0..150 {
            let i = random(s.nodes.len());
            let by = vec2(random(200) as f32 - 100., random(200) as f32 - 100.);
            match step % 10 {
                7 => {
                    let n = Node::new(s.next(), Kind::Process, pos2(300., 300.) + by, 1);
                    s.nodes.push(n);
                }
                8 => {
                    let id = s.nodes[i].id;
                    s.nodes[i].parent = None;
                    if s.nodes.len() > 24 && s.nodes[i].kind != Kind::Container {
                        s.remove(&[id]);
                    }
                }
                9 => {
                    s.nodes[i].text = format!("a longer title {step}");
                    let k = random(s.links.len());
                    s.links[k].text = ["", "text"][random(2)].into();
                }
                _ => s.nodes[i].rect = s.nodes[i].rect.translate(by),
            }
            kept.update(&s);
            assert_eq!(kept.paths(), routes(&s), "step {step}");
            assert!(!kept.update(&s), "nothing changed");
        }
    }

    #[test]
    fn texts_of_connectors_side_by_side_do_not_cover_each_other() {
        let mut s = Sheet::blank("P");
        for x in [100., 500.] {
            let n = Node::new(s.next(), Kind::Process, pos2(x, 100.), 1);
            s.nodes.push(n);
        }
        let ids = [s.nodes[0].id, s.nodes[1].id];
        for (from, to) in [(0, 1), (1, 0)] {
            let mut l = Link::new(s.next(), ids[from], ids[to]);
            l.text = "text".into();
            s.links.push(l);
        }
        let paths = routes(&s);
        let [a, b] = [0, 1].map(|i| s.links[i].label_point(&paths[i]));
        assert!((a.y - b.y).abs() > 20., "{a} {b}");
    }

    #[test]
    fn fixed_connectors_of_real_files_stay_as_they_are() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/drawio-files");
        let mut fixed = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|e| e != "drawio") {
                continue;
            }
            for s in crate::drawio::load(&path).unwrap().pages {
                for (l, drawn) in s.links.iter().zip(routes(&s)) {
                    if !l.is_loose() {
                        assert_eq!(drawn, l.own_path(&s), "{}", path.display());
                        fixed += 1;
                    }
                }
            }
        }
        assert!(fixed > 200, "{fixed}");
    }
}
