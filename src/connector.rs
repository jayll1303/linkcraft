//! Paths of connectors whose ends are pinned: to a fixed point on a shape
//! (draw.io `exitX` / `entryX`) or to a point on the page.

use crate::model::{End, Id, Link, Node, Sheet};
use eframe::egui::{vec2, Pos2, Rect, Vec2};

/// Straight run a connector makes before its first turn.
const STUB: f32 = 20.;
const SIDES: [Vec2; 4] = [Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT, Vec2::UP];

/// A possible end point: where it touches, which way it leaves, and the shape.
type Exit = (Pos2, Vec2, Option<Rect>);

/// Where a pinned end is on the page, or `None` for a floating one.
pub fn fixed_point(end: End, node: Option<&Node>) -> Option<Pos2> {
    match end {
        End::Auto => None,
        End::Free(p) => Some(p),
        End::Port { at, offset, snap } => {
            let n = node?;
            let p = n.rect.min + vec2(at.x * n.rect.width(), at.y * n.rect.height());
            let p = if snap && p.distance(n.rect.center()) > 0.5 {
                n.anchor(p)
            } else {
                p
            };
            Some(p + offset)
        }
    }
}

fn side_of(p: Pos2, r: Rect) -> Vec2 {
    let gaps = [
        (r.max.x - p.x).abs(),
        (r.max.y - p.y).abs(),
        (p.x - r.min.x).abs(),
        (p.y - r.min.y).abs(),
    ];
    let mut best = 0;
    for i in 1..4 {
        if gaps[i] < gaps[best] {
            best = i;
        }
    }
    SIDES[best]
}

fn exits(end: End, node: Option<&Node>) -> Vec<Exit> {
    if let Some(p) = fixed_point(end, node) {
        return match (end, node) {
            (End::Port { .. }, Some(n)) => vec![(p, side_of(p, n.rect), Some(n.rect))],
            _ => SIDES.iter().map(|d| (p, *d, None)).collect(),
        };
    }
    node.map_or(vec![], |n| {
        SIDES
            .iter()
            .map(|d| (n.anchor(n.rect.center() + *d), *d, Some(n.rect)))
            .collect()
    })
}

/// Path of a link with at least one pinned end; empty when an end is missing.
pub fn pinned_path(link: &Link, sheet: &Sheet) -> Vec<Pos2> {
    let node = |id: Id| sheet.node(id);
    let (a, b) = (node(link.from), node(link.to));
    let (fa, fb) = (fixed_point(link.ends[0], a), fixed_point(link.ends[1], b));
    if (fa.is_none() && a.is_none()) || (fb.is_none() && b.is_none()) {
        return vec![];
    }
    let centre =
        |f: Option<Pos2>, n: Option<&Node>| f.or(n.map(|n| n.rect.center())).unwrap_or(Pos2::ZERO);
    if !link.waypoints.is_empty() || !link.elbow {
        let next = link.waypoints.first().copied().unwrap_or(centre(fb, b));
        let prev = link.waypoints.last().copied().unwrap_or(centre(fa, a));
        let start = fa.or(a.map(|n| n.anchor(next)));
        let end = fb.or(b.map(|n| n.anchor(prev)));
        return start
            .into_iter()
            .chain(link.waypoints.iter().copied())
            .chain(end)
            .collect();
    }
    let mut best: Option<(f32, Vec<Pos2>)> = None;
    for s in exits(link.ends[0], a) {
        for e in exits(link.ends[1], b) {
            let (cost, path) = orthogonal(s, e);
            if best.as_ref().is_none_or(|(c, _)| cost < *c - 0.01) {
                best = Some((cost, path));
            }
        }
    }
    best.map(|b| b.1).unwrap_or_default()
}

/// Cheapest right-angled path between two exits: short, few turns, not through
/// either shape and not doubling back.
fn orthogonal(s: Exit, e: Exit) -> (f32, Vec<Pos2>) {
    // Two sides that face each other share the room between them.
    let gap = (e.0 - s.0).dot(s.1);
    let stub = if s.1 == -e.1 && gap > 0. {
        STUB.min(gap / 2.)
    } else {
        STUB
    };
    let a = s.0 + s.1 * if s.2.is_some() { stub } else { 0. };
    let b = e.0 + e.1 * if e.2.is_some() { stub } else { 0. };
    let mut xs = vec![(a.x + b.x) / 2.];
    let mut ys = vec![(a.y + b.y) / 2.];
    for r in [s.2, e.2].into_iter().flatten() {
        xs.extend([r.min.x - STUB, r.max.x + STUB]);
        ys.extend([r.min.y - STUB, r.max.y + STUB]);
    }
    let p = |x, y| Pos2::new(x, y);
    // Of equally good paths the first wins: a turn half way looks best.
    let mut mids: Vec<Vec<Pos2>> = vec![
        vec![p(xs[0], a.y), p(xs[0], b.y)],
        vec![p(a.x, ys[0]), p(b.x, ys[0])],
        vec![p(b.x, a.y)],
        vec![p(a.x, b.y)],
    ];
    for &x in &xs {
        mids.push(vec![p(x, a.y), p(x, b.y)]);
    }
    for &y in &ys {
        mids.push(vec![p(a.x, y), p(b.x, y)]);
    }
    for &x in &xs {
        for &y in &ys {
            mids.push(vec![p(a.x, y), p(x, y), p(x, b.y)]);
            mids.push(vec![p(x, a.y), p(x, y), p(b.x, y)]);
        }
    }
    let mut best = (f32::INFINITY, vec![s.0, e.0]);
    for mid in mids {
        let mut pts = vec![s.0, a];
        pts.extend(mid);
        pts.extend([b, e.0]);
        let pts = simplify(pts);
        let mut cost: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        cost += pts.len().saturating_sub(2) as f32 * 24.;
        for w in pts.windows(3) {
            if (w[1] - w[0]).dot(w[2] - w[1]) < 0. {
                cost += 400.;
            }
        }
        for r in [s.2, e.2].into_iter().flatten() {
            let inner = r.shrink(1.5);
            let through = pts.windows(2).filter(|w| {
                inner.is_positive() && Rect::from_two_pos(w[0], w[1]).intersects(inner)
            });
            cost += through.count() as f32 * 1000.;
        }
        if cost < best.0 - 0.01 {
            best = (cost, pts);
        }
    }
    best
}

/// Drop repeated points and points in the middle of a straight run.
fn simplify(pts: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_some_and(|q| q.distance(p) < 0.05) {
            continue;
        }
        if out.len() >= 2 {
            let (u, v) = (out[out.len() - 2], out[out.len() - 1]);
            let (d, f) = (v - u, p - v);
            if (d.x * f.y - d.y * f.x).abs() < 0.05 && d.dot(f) > 0. {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Turn draw.io's waypoints for an orthogonal connector into the corners it
/// draws: every segment runs along an axis and ends meet their shape squarely.
pub fn orthogonal_waypoints(start: Joint, waypoints: &[Pos2], end: Joint) -> Vec<Pos2> {
    if waypoints.is_empty() {
        return vec![];
    }
    let mut pts: Vec<Pos2> = Vec::new();
    // Entry corner: the first waypoint is reached straight from the shape when
    // it lies in front of one of its sides, otherwise around one corner.
    pts.extend(start.corner(waypoints[0]));
    for (i, p) in waypoints.iter().enumerate() {
        if i > 0 {
            let q = waypoints[i - 1];
            if (q.x - p.x).abs() > 1. && (q.y - p.y).abs() > 1. {
                // Keep going the way the previous segment went.
                let across = pts
                    .len()
                    .checked_sub(2)
                    .map_or((q.x - p.x).abs() > (q.y - p.y).abs(), |k| {
                        (pts[k].y - q.y).abs() < 1.
                    });
                pts.push(if across {
                    Pos2::new(p.x, q.y)
                } else {
                    Pos2::new(q.x, p.y)
                });
            }
        }
        pts.push(*p);
    }
    pts.extend(end.corner(waypoints[waypoints.len() - 1]));
    simplify(pts)
}

/// What an orthogonal connector is attached to while its corners are worked out.
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub fixed: Option<Pos2>,
    pub rect: Option<Rect>,
}

impl Joint {
    /// Points between this end and `next` so both runs stay on an axis. For a
    /// floating end the last one also fixes where the shape is met.
    fn corner(self, next: Pos2) -> Option<Pos2> {
        if let Some(p) = self.fixed {
            if (p.x - next.x).abs() <= 1. || (p.y - next.y).abs() <= 1. {
                return None;
            }
            let across = self.rect.is_none_or(|r| side_of(p, r).x != 0.);
            return Some(if across {
                Pos2::new(next.x, p.y)
            } else {
                Pos2::new(p.x, next.y)
            });
        }
        let r = self.rect?;
        let c = r.center();
        // How far the waypoint lies beside and above or below the shape.
        let gap = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.);
        let beside = gap(next.x, r.min.x, r.max.x);
        let above = gap(next.y, r.min.y, r.max.y);
        if r.x_range().contains(next.x) || r.y_range().contains(next.y) {
            return None;
        }
        // Diagonal from the shape: leave through the side, turn at the waypoint's column.
        Some(if beside > above {
            Pos2::new(next.x, c.y)
        } else {
            Pos2::new(c.x, next.y)
        })
    }
}

/// Point of `node`'s outline straight across from `p`, when `p` lies beside it.
pub fn square_anchor(node: &Node, p: Pos2) -> Option<Pos2> {
    let r = node.rect;
    let inside = |v: f32, lo: f32, hi: f32| v > lo + 0.5 && v < hi - 0.5;
    let towards = if inside(p.x, r.min.x, r.max.x) && !inside(p.y, r.min.y, r.max.y) {
        vec2(0., if p.y < r.center().y { 1. } else { -1. })
    } else if inside(p.y, r.min.y, r.max.y) && !inside(p.x, r.min.x, r.max.x) {
        vec2(if p.x < r.center().x { 1. } else { -1. }, 0.)
    } else {
        return None;
    };
    let pts = node.outline();
    let mut t = f32::INFINITY;
    for i in 0..pts.len() {
        let (a, s) = (pts[i], pts[(i + 1) % pts.len()] - pts[i]);
        let cross = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
        let d = cross(towards, s);
        if d.abs() < 1e-5 {
            continue;
        }
        let (u, v) = (cross(a - p, s) / d, cross(a - p, towards) / d);
        if u >= 0. && (-0.001..=1.001).contains(&v) {
            t = t.min(u);
        }
    }
    t.is_finite().then(|| p + towards * t)
}

/// Corners of draw.io's elbow connector, whose only waypoint says where its
/// middle run is. `flat` is the variant with a horizontal middle run.
pub fn elbow_waypoints(start: Joint, at: Pos2, end: Joint, flat: bool) -> Vec<Pos2> {
    let of = |p: Pos2| if flat { p.x } else { p.y };
    let v = of(at);
    // No corner is needed where the shape can be met straight from the run.
    let corner = |j: Joint| -> Option<f32> {
        if let Some(p) = j.fixed {
            return Some(of(p));
        }
        let r = j.rect?;
        let (run, lo, hi) = if flat {
            (at.y, r.min.y, r.max.y)
        } else {
            (at.x, r.min.x, r.max.x)
        };
        if run > lo && run < hi {
            return None;
        }
        let level = if flat { r.x_range() } else { r.y_range() };
        // Right at the end of a side there is nothing to meet squarely.
        Some(if v > level.min + 1. && v < level.max - 1. {
            v
        } else {
            level.center()
        })
    };
    let place = |level: f32| {
        if flat {
            Pos2::new(level, at.y)
        } else {
            Pos2::new(at.x, level)
        }
    };
    let ends = [corner(start), corner(end)];
    if ends == [None, None] {
        return vec![at];
    }
    simplify(ends.into_iter().flatten().map(place).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;
    use eframe::egui::pos2;

    fn sheet() -> Sheet {
        let mut s = Sheet::blank("P");
        for (id, x, y) in [(2, 100., 100.), (3, 400., 300.)] {
            let mut n = Node::new(id, Kind::Process, pos2(x, y), 0);
            n.rect = Rect::from_center_size(pos2(x, y), vec2(100., 60.));
            s.nodes.push(n);
        }
        s.links.push(Link::new(9, 2, 3));
        s
    }
    fn port(x: f32, y: f32) -> End {
        End::Port {
            at: vec2(x, y),
            offset: Vec2::ZERO,
            snap: true,
        }
    }

    #[test]
    fn ports_leave_through_their_side() {
        let mut s = sheet();
        s.links[0].ends = [port(1., 0.5), port(0., 0.5)];
        let path = s.links[0].path(&s);
        assert_eq!(
            path,
            [
                pos2(150., 100.),
                pos2(250., 100.),
                pos2(250., 300.),
                pos2(350., 300.)
            ]
        );
        s.links[0].ends = [port(0.5, 1.), port(0.5, 0.)];
        let path = s.links[0].path(&s);
        assert_eq!(path[0], pos2(100., 130.));
        assert_eq!(path[path.len() - 1], pos2(400., 270.));
        // Leaving away from the target goes around the shape, never through it.
        s.links[0].ends = [port(0., 0.5), port(1., 0.5)];
        let path = s.links[0].path(&s);
        for r in [s.nodes[0].rect.shrink(2.), s.nodes[1].rect.shrink(2.)] {
            for w in path.windows(2) {
                assert!(!Rect::from_two_pos(w[0], w[1]).intersects(r), "{path:?}");
            }
        }
    }

    #[test]
    fn free_ends_stay_on_the_page_and_follow_nothing() {
        let mut s = sheet();
        s.links[0].from = 0;
        s.links[0].ends[0] = End::Free(pos2(20., 300.));
        let path = s.links[0].path(&s);
        assert_eq!(path, [pos2(20., 300.), pos2(350., 300.)]);
        s.links[0].to = 0;
        s.links[0].ends[1] = End::Free(pos2(80., 500.));
        s.links[0].elbow = false;
        assert_eq!(s.links[0].path(&s), [pos2(20., 300.), pos2(80., 500.)]);
    }

    #[test]
    fn waypoints_become_right_angles() {
        let r = Rect::from_center_size(pos2(100., 100.), vec2(100., 60.));
        let q = Rect::from_center_size(pos2(400., 300.), vec2(100., 60.));
        let auto = |r| Joint {
            fixed: None,
            rect: Some(r),
        };
        let pts = orthogonal_waypoints(auto(r), &[pos2(250., 200.)], auto(q));
        assert_eq!(pts, [pos2(250., 100.), pos2(250., 300.)]);
        let kept = orthogonal_waypoints(auto(r), &[pos2(100., 300.)], auto(q));
        assert_eq!(kept, [pos2(100., 300.)]);
    }

    #[test]
    fn elbow_connectors_run_through_their_waypoint() {
        let joint = |x: f32, y: f32| Joint {
            fixed: None,
            rect: Some(Rect::from_center_size(pos2(x, y), vec2(100., 60.))),
        };
        let (a, b) = (joint(100., 100.), joint(400., 300.));
        let at = pos2(200., 170.);
        let run = elbow_waypoints(a, at, b, false);
        assert_eq!(run, [pos2(200., 100.), pos2(200., 300.)]);
        let run = elbow_waypoints(a, at, b, true);
        assert_eq!(run, [pos2(100., 170.), pos2(400., 170.)]);
        // Straight up from one shape to the other: no corner inside either.
        let above = joint(110., 300.);
        let run = elbow_waypoints(a, pos2(120., 200.), above, false);
        assert_eq!(run, [pos2(120., 200.)]);
    }
}
