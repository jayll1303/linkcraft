use super::*;
use widgets::*;
const CORNERS: [Vec2; 4] = [vec2(-1., -1.), vec2(1., -1.), vec2(1., 1.), vec2(-1., 1.)];

fn corners(r: Rect) -> [Pos2; 4] {
    [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
}
fn ports(n: &Node) -> [Pos2; 4] {
    [Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT, Vec2::UP].map(|d| n.anchor(n.rect.center() + d))
}
fn snap_move_with_guides(
    raw_d: Vec2,
    originals: &[(Item, Rect)],
    nodes: &[Node],
    tol: f32,
) -> (Vec2, Vec<Guide>) {
    let moving_bounds = originals
        .iter()
        .fold(Rect::NOTHING, |acc, (_, r)| acc.union(r.translate(raw_d)));
    if !moving_bounds.is_finite() {
        return (snap_pos(raw_d.to_pos2()).to_vec2(), vec![]);
    }
    let others: Vec<Rect> = nodes
        .iter()
        .filter(|n| !originals.iter().any(|(id, _)| *id == n.id))
        .map(|n| n.rect)
        .collect();

    // X-axis alignment & equal-spacing candidates
    let mx = [
        moving_bounds.left(),
        moving_bounds.center().x,
        moving_bounds.right(),
    ];
    let mut best_dx: Option<f32> = None;
    for o in &others {
        for target in [o.left(), o.center().x, o.right()] {
            for m in mx {
                let diff = target - m;
                if diff.abs() <= tol && best_dx.is_none_or(|b| diff.abs() < b.abs()) {
                    best_dx = Some(diff);
                }
            }
        }
    }

    // Horizontal equal-spacing distribution among vertically nearby shapes
    let mut spacing_h: Option<(f32, Vec<Guide>)> = None;
    let h_peers: Vec<Rect> = others
        .iter()
        .copied()
        .filter(|o| {
            o.bottom() >= moving_bounds.top() - 40. && o.top() <= moving_bounds.bottom() + 40.
        })
        .collect();
    let left_n = h_peers
        .iter()
        .copied()
        .filter(|o| o.right() <= moving_bounds.left() + tol)
        .max_by(|a, b| a.right().total_cmp(&b.right()));
    let right_n = h_peers
        .iter()
        .copied()
        .filter(|o| o.left() >= moving_bounds.right() - tol)
        .min_by(|a, b| a.left().total_cmp(&b.left()));
    if let (Some(l), Some(r)) = (left_n, right_n) {
        let gap = (r.left() - l.right() - moving_bounds.width()) * 0.5;
        if gap > 4. {
            let target_cx = (l.right() + r.left()) * 0.5;
            let diff = target_cx - moving_bounds.center().x;
            if diff.abs() <= tol {
                let y = moving_bounds.center().y;
                let left_edge = moving_bounds.left() + diff;
                let right_edge = moving_bounds.right() + diff;
                spacing_h = Some((
                    diff,
                    vec![
                        Guide::SpacingH {
                            y,
                            x0: l.right(),
                            x1: left_edge,
                            gap,
                        },
                        Guide::SpacingH {
                            y,
                            x0: right_edge,
                            x1: r.left(),
                            gap,
                        },
                    ],
                ));
            }
        }
    }
    if spacing_h.is_none() {
        if let Some(l1) = left_n {
            if let Some(l2) = h_peers
                .iter()
                .copied()
                .filter(|o| o.right() < l1.left() - 4.)
                .max_by(|a, b| a.right().total_cmp(&b.right()))
            {
                let gap = l1.left() - l2.right();
                let diff = (l1.right() + gap) - moving_bounds.left();
                if gap > 4. && diff.abs() <= tol {
                    let y = moving_bounds.center().y;
                    spacing_h = Some((
                        diff,
                        vec![
                            Guide::SpacingH {
                                y,
                                x0: l2.right(),
                                x1: l1.left(),
                                gap,
                            },
                            Guide::SpacingH {
                                y,
                                x0: l1.right(),
                                x1: moving_bounds.left() + diff,
                                gap,
                            },
                        ],
                    ));
                }
            }
        }
    }
    if spacing_h.is_none() {
        if let Some(r1) = right_n {
            if let Some(r2) = h_peers
                .iter()
                .copied()
                .filter(|o| o.left() > r1.right() + 4.)
                .min_by(|a, b| a.left().total_cmp(&b.left()))
            {
                let gap = r2.left() - r1.right();
                let diff = (r1.left() - gap) - moving_bounds.right();
                if gap > 4. && diff.abs() <= tol {
                    let y = moving_bounds.center().y;
                    spacing_h = Some((
                        diff,
                        vec![
                            Guide::SpacingH {
                                y,
                                x0: moving_bounds.right() + diff,
                                x1: r1.left(),
                                gap,
                            },
                            Guide::SpacingH {
                                y,
                                x0: r1.right(),
                                x1: r2.left(),
                                gap,
                            },
                        ],
                    ));
                }
            }
        }
    }

    // Y-axis alignment & equal-spacing candidates
    let my = [
        moving_bounds.top(),
        moving_bounds.center().y,
        moving_bounds.bottom(),
    ];
    let mut best_dy: Option<f32> = None;
    for o in &others {
        for target in [o.top(), o.center().y, o.bottom()] {
            for m in my {
                let diff = target - m;
                if diff.abs() <= tol && best_dy.is_none_or(|b| diff.abs() < b.abs()) {
                    best_dy = Some(diff);
                }
            }
        }
    }

    let mut spacing_v: Option<(f32, Vec<Guide>)> = None;
    let v_peers: Vec<Rect> = others
        .iter()
        .copied()
        .filter(|o| {
            o.right() >= moving_bounds.left() - 40. && o.left() <= moving_bounds.right() + 40.
        })
        .collect();
    let above_n = v_peers
        .iter()
        .copied()
        .filter(|o| o.bottom() <= moving_bounds.top() + tol)
        .max_by(|a, b| a.bottom().total_cmp(&b.bottom()));
    let below_n = v_peers
        .iter()
        .copied()
        .filter(|o| o.top() >= moving_bounds.bottom() - tol)
        .min_by(|a, b| a.top().total_cmp(&b.top()));
    if let (Some(t), Some(b)) = (above_n, below_n) {
        let gap = (b.top() - t.bottom() - moving_bounds.height()) * 0.5;
        if gap > 4. {
            let target_cy = (t.bottom() + b.top()) * 0.5;
            let diff = target_cy - moving_bounds.center().y;
            if diff.abs() <= tol {
                let x = moving_bounds.center().x;
                let top_edge = moving_bounds.top() + diff;
                let bot_edge = moving_bounds.bottom() + diff;
                spacing_v = Some((
                    diff,
                    vec![
                        Guide::SpacingV {
                            x,
                            y0: t.bottom(),
                            y1: top_edge,
                            gap,
                        },
                        Guide::SpacingV {
                            x,
                            y0: bot_edge,
                            y1: b.top(),
                            gap,
                        },
                    ],
                ));
            }
        }
    }
    if spacing_v.is_none() {
        if let Some(t1) = above_n {
            if let Some(t2) = v_peers
                .iter()
                .copied()
                .filter(|o| o.bottom() < t1.top() - 4.)
                .max_by(|a, b| a.bottom().total_cmp(&b.bottom()))
            {
                let gap = t1.top() - t2.bottom();
                let diff = (t1.bottom() + gap) - moving_bounds.top();
                if gap > 4. && diff.abs() <= tol {
                    let x = moving_bounds.center().x;
                    spacing_v = Some((
                        diff,
                        vec![
                            Guide::SpacingV {
                                x,
                                y0: t2.bottom(),
                                y1: t1.top(),
                                gap,
                            },
                            Guide::SpacingV {
                                x,
                                y0: t1.bottom(),
                                y1: moving_bounds.top() + diff,
                                gap,
                            },
                        ],
                    ));
                }
            }
        }
    }
    if spacing_v.is_none() {
        if let Some(b1) = below_n {
            if let Some(b2) = v_peers
                .iter()
                .copied()
                .filter(|o| o.top() > b1.bottom() + 4.)
                .min_by(|a, b| a.top().total_cmp(&b.top()))
            {
                let gap = b2.top() - b1.bottom();
                let diff = (b1.top() - gap) - moving_bounds.bottom();
                if gap > 4. && diff.abs() <= tol {
                    let x = moving_bounds.center().x;
                    spacing_v = Some((
                        diff,
                        vec![
                            Guide::SpacingV {
                                x,
                                y0: moving_bounds.bottom() + diff,
                                y1: b1.top(),
                                gap,
                            },
                            Guide::SpacingV {
                                x,
                                y0: b1.bottom(),
                                y1: b2.top(),
                                gap,
                            },
                        ],
                    ));
                }
            }
        }
    }

    let mut guides = Vec::new();
    let dx = match (best_dx, &spacing_h) {
        (Some(a), Some((s, sg))) => {
            if s.abs() < a.abs() {
                guides.extend_from_slice(sg);
                raw_d.x + *s
            } else {
                raw_d.x + a
            }
        }
        (Some(a), None) => raw_d.x + a,
        (None, Some((s, sg))) => {
            guides.extend_from_slice(sg);
            raw_d.x + *s
        }
        (None, None) => (raw_d.x / 10.).round() * 10.,
    };
    let dy = match (best_dy, &spacing_v) {
        (Some(a), Some((s, sg))) => {
            if s.abs() < a.abs() {
                guides.extend_from_slice(sg);
                raw_d.y + *s
            } else {
                raw_d.y + a
            }
        }
        (Some(a), None) => raw_d.y + a,
        (None, Some((s, sg))) => {
            guides.extend_from_slice(sg);
            raw_d.y + *s
        }
        (None, None) => (raw_d.y / 10.).round() * 10.,
    };

    let snapped = vec2(dx, dy);
    let sb = moving_bounds.translate(snapped - raw_d);
    let sx = [sb.left(), sb.center().x, sb.right()];
    let sy = [sb.top(), sb.center().y, sb.bottom()];

    for o in &others {
        for tx in [o.left(), o.center().x, o.right()] {
            if sx.iter().any(|x| (*x - tx).abs() < 0.5) {
                let y0 = sb.top().min(o.top()) - 12.;
                let y1 = sb.bottom().max(o.bottom()) + 12.;
                if let Some(Guide::Vertical {
                    y0: ey0, y1: ey1, ..
                }) = guides
                    .iter_mut()
                    .find(|g| matches!(g, Guide::Vertical { x, .. } if (*x - tx).abs() < 0.5))
                {
                    *ey0 = ey0.min(y0);
                    *ey1 = ey1.max(y1);
                } else {
                    guides.push(Guide::Vertical { x: tx, y0, y1 });
                }
            }
        }
        for ty in [o.top(), o.center().y, o.bottom()] {
            if sy.iter().any(|y| (*y - ty).abs() < 0.5) {
                let x0 = sb.left().min(o.left()) - 12.;
                let x1 = sb.right().max(o.right()) + 12.;
                if let Some(Guide::Horizontal {
                    x0: ex0, x1: ex1, ..
                }) = guides
                    .iter_mut()
                    .find(|g| matches!(g, Guide::Horizontal { y, .. } if (*y - ty).abs() < 0.5))
                {
                    *ex0 = ex0.min(x0);
                    *ex1 = ex1.max(x1);
                } else {
                    guides.push(Guide::Horizontal { y: ty, x0, x1 });
                }
            }
        }
    }

    (snapped, guides)
}
impl Editor {
    pub(super) fn world(&self, at: Pos2) -> Pos2 {
        ((at - self.last_view.center() - self.pan) / self.zoom).to_pos2()
    }
    pub(super) fn screen(&self, pos: Pos2) -> Pos2 {
        self.last_view.center() + self.pan + pos.to_vec2() * self.zoom
    }
    pub(super) fn zoom_at(&mut self, factor: f32, at: Pos2) {
        if !self.last_view.is_finite() {
            return;
        }
        self.follow_page = false;
        let world = self.world(at);
        self.zoom = (self.zoom * factor).clamp(0.1, 4.);
        self.pan += at - self.screen(world);
    }
    fn node_at(&self, world: Pos2) -> Option<Item> {
        self.sheet()
            .nodes
            .iter()
            .rev()
            .find(|n| n.contains(world))
            .map(|n| n.id)
    }
    fn active_node(&self) -> Option<&Node> {
        if self.selected.len() == 1 {
            self.sheet().node(self.selected[0])
        } else {
            None
        }
    }
    fn active_link(&self) -> Option<&Link> {
        if self.selected.len() == 1 {
            self.sheet().link(self.selected[0])
        } else {
            None
        }
    }
    fn waypoint_handle(&self, mouse: Pos2) -> Option<(Item, usize, bool)> {
        if self.tool != Tool::Select {
            return None;
        }
        let link = self.active_link()?;
        for (i, pt) in link.waypoints.iter().enumerate() {
            if self.screen(*pt).distance(mouse) < 8. {
                return Some((link.id, i, false));
            }
        }
        let path = &self.route_cache.get(link.id)?.pts;
        for (i, seg) in path.windows(2).enumerate() {
            if seg[0].distance(seg[1]) * self.zoom < 24. {
                continue;
            }
            let mid = seg[0].lerp(seg[1], 0.5);
            if self.screen(mid).distance(mouse) < 8. {
                return Some((link.id, i, true));
            }
        }
        None
    }
    fn hot_port(&self, mouse: Pos2) -> Option<Item> {
        self.sheet()
            .nodes
            .iter()
            .rev()
            .find(|n| {
                ports(n)
                    .iter()
                    .any(|p| self.screen(*p).distance(mouse) < 8.)
            })
            .map(|n| n.id)
    }
    fn handle(&self, mouse: Pos2) -> Option<(Item, Rect, usize)> {
        let n = self.active_node()?;
        corners(n.rect)
            .iter()
            .position(|p| self.screen(*p).distance(mouse) < 8.)
            .map(|i| (n.id, n.rect, i))
    }
    fn arrows(&self) -> Vec<(Pos2, Vec2)> {
        if self.tool != Tool::Select
            || !self.auto_connect
            || self.edit.is_some()
            || !matches!(self.gesture, Gesture::Idle)
        {
            return vec![];
        }
        let Some(n) = self.active_node() else {
            return vec![];
        };
        let bounds = Rect::from_min_max(self.screen(n.rect.min), self.screen(n.rect.max));
        [Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT, Vec2::UP]
            .into_iter()
            .filter(|d| d.y == 0. || !n.kind.is_lifeline())
            .filter_map(|d| {
                let at = bounds.center() + d * (bounds.size() * 0.5 + Vec2::splat(20.));
                (self.last_view.shrink(7.).contains(at) && self.node_at(self.world(at)).is_none())
                    .then_some((at, d))
            })
            .collect()
    }
    fn auto_add(&mut self, d: Vec2) {
        let Some(src) = self.active_node() else {
            return;
        };
        if self.sheet().nodes.len() + self.sheet().links.len() > 2998 {
            return;
        }
        let from = src.id;
        // A life line continues with the next participant.
        let (kind, size) = if src.kind.is_lifeline() {
            (Kind::Lifeline, src.rect.size())
        } else {
            (Kind::Process, Kind::Process.size())
        };
        let first = src.rect.center() + d * ((src.rect.size() + size) * 0.5 + Vec2::splat(50.));
        let mut center = first;
        // Move past occupied positions while preserving the original row or column.
        for _ in 0..=self.sheet().nodes.len() {
            let test = Rect::from_center_size(center, size).expand(15.);
            let Some(other) = self.sheet().nodes.iter().find(|n| test.intersects(n.rect)) else {
                break;
            };
            let shift = (other.rect.size() + size) * 0.5 + Vec2::splat(50.);
            center += d * ((other.rect.center() - center).dot(d) + d.abs().dot(shift));
        }
        self.begin();
        let id = self.sheet().next();
        let mut n = Node::new(id, kind, center, self.color);
        n.rect = Rect::from_center_size(center, size);
        self.sheet_mut().nodes.push(n);
        self.connect(from, id, None);
        self.selected = vec![id];
        let screen_bounds =
            Rect::from_center_size(self.screen(center), size * self.zoom).expand(34.);
        if !self.last_view.contains_rect(screen_bounds) {
            self.fit = true;
        }
    }
    fn press(&mut self, mouse: Pos2, add: bool) {
        let at = self.world(mouse);
        let hit = self.node_at(at);
        if self.tool == Tool::Pan {
            self.gesture = Gesture::Pan;
            return;
        }
        if self.tool == Tool::Text {
            self.insert(Kind::Text, at);
            return;
        }
        if self.tool == Tool::Connect {
            if let Some(id) = hit.or_else(|| self.hot_port(mouse)) {
                if let Some(from) = self.source.take() {
                    if from != id {
                        self.connect(from, id, Some(at.y));
                        self.tool = Tool::Select;
                        return;
                    }
                }
                self.gesture = Gesture::Wire(id);
                self.source = Some(id);
                self.selected = vec![id];
            } else {
                self.source = None;
                self.selected.clear()
            }
            return;
        }
        if let Some((_, d)) = self
            .arrows()
            .iter()
            .find(|(at, _)| at.distance(mouse) < 10.)
        {
            self.auto_add(*d);
            return;
        }
        if let Some((id, r, i)) = self.handle(mouse) {
            self.begin();
            self.gesture = Gesture::Size(id, r, i);
            return;
        }
        self.sync_routes();
        if let Some((link_id, idx, is_new)) = self.waypoint_handle(mouse) {
            self.begin();
            let insert_at = if is_new {
                let path = (self.route_cache.get(link_id))
                    .map(|c| c.pts.clone())
                    .unwrap_or_default();
                let mid = path
                    .get(idx)
                    .zip(path.get(idx + 1))
                    .map(|(a, b)| a.lerp(*b, 0.5))
                    .unwrap_or(at);
                if let Some(link) = self.sheet_mut().links.iter_mut().find(|l| l.id == link_id) {
                    if link.waypoints.is_empty() && path.len() > 2 {
                        link.waypoints = path[1..path.len() - 1].to_vec();
                    }
                    let pos = idx.min(link.waypoints.len());
                    link.waypoints.insert(pos, mid);
                    pos
                } else {
                    idx
                }
            } else {
                idx
            };
            self.gesture = Gesture::Waypoint(link_id, insert_at);
            return;
        }
        if let Some(id) = self.hot_port(mouse) {
            self.gesture = Gesture::Wire(id);
            self.source = Some(id);
            self.selected = vec![id];
            return;
        }
        if let Some(id) = hit {
            if add && self.selected.contains(&id) {
                self.selected.retain(|k| *k != id);
                return;
            }
            if !self.selected.contains(&id) {
                if !add {
                    self.selected.clear()
                }
                self.selected.push(id)
            }
            let moving = self.sheet().descendants(&self.selected);
            let orig = self
                .sheet()
                .nodes
                .iter()
                .filter(|n| moving.contains(&n.id))
                .map(|n| (n.id, n.rect))
                .collect();
            self.begin();
            self.gesture = Gesture::Move(at, orig);
        } else if let Some(edge_id) = self.link_at(at, 7. / self.zoom) {
            self.selected = vec![edge_id];
        } else {
            if !add {
                self.selected.clear()
            }
            self.gesture = Gesture::Box(at, self.selected.clone());
        }
    }
    fn sync_routes(&mut self) {
        let active = self.book.active;
        self.route_cache.sync(active, &self.book.pages[active]);
    }
    fn link_at(&mut self, world: Pos2, radius: f32) -> Option<Item> {
        self.sync_routes();
        self.sheet()
            .links
            .iter()
            .rev()
            .find(|e| self.route_cache.hit_test(e, world, radius))
            .map(|e| e.id)
    }
    fn drag(&mut self, mouse: Pos2, delta: Vec2, release: bool, unsnap: bool) {
        let at = self.world(mouse);
        let snap = self.snap && !unsnap;
        self.guides.clear();
        self.drop_container = None;
        match &self.gesture {
            Gesture::Idle => return,
            Gesture::Drop(k) => {
                if release && self.last_view.contains(mouse) {
                    let kind = *k;
                    self.insert(kind, at);
                }
            }
            Gesture::Pan => {
                self.follow_page = false;
                self.pan += delta;
            }
            Gesture::Box(start, prev) => {
                let marquee = Rect::from_two_pos(*start, at);
                let mut ids = prev.clone();
                if marquee.width() + marquee.height() > 4. / self.zoom {
                    for n in &self.sheet().nodes {
                        if marquee.intersects(n.rect) && !ids.contains(&n.id) {
                            ids.push(n.id)
                        }
                    }
                }
                self.selected = ids;
            }
            Gesture::Move(start, originals) => {
                let raw_d = at - *start;
                let originals = originals.clone();
                let (d, guides) = if snap {
                    let tol = (6.0 / self.zoom).clamp(4.0, 10.0);
                    snap_move_with_guides(raw_d, &originals, &self.sheet().nodes, tol)
                } else {
                    (raw_d, vec![])
                };
                if !release {
                    self.guides = guides;
                }
                for node in &mut self.book.pages[self.book.active].nodes {
                    if let Some((_, r)) = originals.iter().find(|v| v.0 == node.id) {
                        node.rect = r.translate(d)
                    }
                }
                let moving_ids: Vec<Item> = originals.iter().map(|(id, _)| *id).collect();
                let top_selected: Vec<Item> = self
                    .selected
                    .iter()
                    .copied()
                    .filter(|id| {
                        self.sheet()
                            .node(*id)
                            .is_some_and(|n| n.parent.is_none_or(|p| !moving_ids.contains(&p)))
                    })
                    .collect();
                let find_container = |sheet: &Sheet, id: Item, center: Pos2| -> Option<Item> {
                    let bar = sheet.node(id).is_some_and(|n| n.kind == Kind::Activation);
                    if bar {
                        // An activation bar snaps to the life line it is dropped on.
                        return sheet
                            .nodes
                            .iter()
                            .filter(|n| n.kind.is_lifeline() && n.rect.contains(center))
                            .map(|n| ((n.rect.center().x - center.x).abs(), n.id))
                            .filter(|(d, _)| *d <= 24.)
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, id)| id);
                    }
                    sheet
                        .nodes
                        .iter()
                        .rev()
                        .find(|n| {
                            n.kind == Kind::Container
                                && !moving_ids.contains(&n.id)
                                && n.rect.contains(center)
                        })
                        .map(|n| n.id)
                };
                if !release {
                    if let Some(&first_id) = top_selected.first() {
                        if let Some(n) = self.sheet().node(first_id) {
                            self.drop_container =
                                find_container(self.sheet(), first_id, n.rect.center());
                        }
                    }
                } else {
                    let mut reparented = false;
                    for id in top_selected {
                        let Some(n) = self.sheet().node(id) else {
                            continue;
                        };
                        let center = n.rect.center();
                        let n_rect = n.rect;
                        let cur_parent = n.parent;
                        if let Some(cid) = find_container(self.sheet(), id, center) {
                            if cur_parent != Some(cid) && self.sheet_mut().set_parent(id, Some(cid))
                            {
                                reparented = true;
                            }
                        } else if let Some(old_pid) = cur_parent {
                            if !moving_ids.contains(&old_pid)
                                && self
                                    .sheet()
                                    .node(old_pid)
                                    .is_some_and(|p| !p.rect.intersects(n_rect))
                                && self.sheet_mut().set_parent(id, None)
                            {
                                reparented = true;
                            }
                        }
                    }
                    if reparented {
                        self.sheet_mut().ensure_parent_order();
                    }
                }
            }
            Gesture::Size(id, r, i) => {
                let fixed = corners(*r)[(i + 2) % 4];
                let mut dif = if snap { snap_pos(at) } else { at } - fixed;
                let dir = CORNERS[*i];
                let min = self
                    .sheet()
                    .node(*id)
                    .map_or(vec2(40., 28.), |n| n.kind.min_size());
                dif.x = (dif.x * dir.x).clamp(min.x, MAX_EXTENT) * dir.x;
                dif.y = (dif.y * dir.y).clamp(min.y, MAX_EXTENT) * dir.y;
                if let Some(n) = self.book.pages[self.book.active]
                    .nodes
                    .iter_mut()
                    .find(|n| n.id == *id)
                {
                    n.rect = Rect::from_two_pos(fixed, fixed + dif)
                }
            }
            Gesture::Waypoint(link_id, idx) => {
                let target = if snap { snap_pos(at) } else { at };
                if let Some(link) = self.book.pages[self.book.active]
                    .links
                    .iter_mut()
                    .find(|l| l.id == *link_id)
                {
                    if let Some(pt) = link.waypoints.get_mut(*idx) {
                        *pt = target;
                    }
                }
            }
            Gesture::Wire(from) => {
                if release {
                    let from = *from;
                    if let Some(to) = self
                        .node_at(at)
                        .or_else(|| self.hot_port(mouse))
                        .filter(|id| *id != from)
                    {
                        self.connect(from, to, Some(at.y));
                        self.tool = Tool::Select;
                    } else if self.tool == Tool::Select {
                        self.source = None
                    }
                }
            }
        }
        if release {
            self.gesture = Gesture::Idle;
            self.commit()
        }
    }
    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        let (outer, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let r = self.viewport(outer);
        let painter = ui.painter_at(r);
        let ctx = ui.ctx();
        let mm_rect = self.minimap_rect(r);
        let (mouse, pri, middle, down, delta, scroll_vec, zoom_delta, mods, space) =
            ctx.input(|i| {
                (
                    i.pointer.interact_pos(),
                    i.pointer.primary_pressed(),
                    i.pointer.button_pressed(PointerButton::Middle),
                    i.pointer.primary_down() || i.pointer.middle_down(),
                    i.pointer.delta(),
                    i.smooth_scroll_delta,
                    i.zoom_delta(),
                    i.modifiers,
                    i.key_down(Key::Space),
                )
            });
        // Button-down and the entire drag can arrive in one frame.
        let (origin, secondary_pos) = ctx.input(|i| {
            let mut pri_mid = None;
            let mut sec = None;
            for e in &i.events {
                if let Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } = e
                {
                    match button {
                        PointerButton::Primary | PointerButton::Middle if pri_mid.is_none() => {
                            pri_mid = Some(*pos);
                        }
                        PointerButton::Secondary if sec.is_none() => {
                            sec = Some(*pos);
                        }
                        _ => {}
                    }
                }
            }
            (pri_mid, sec)
        });
        if let Some(sec_pos) =
            secondary_pos.filter(|p| r.contains(*p) && !self.help && self.edit.is_none())
        {
            let world = self.world(sec_pos);
            if let Some(id) = self.node_at(world) {
                if !self.selected.contains(&id) {
                    self.selected = vec![id];
                }
                self.open_context_menu(sec_pos, ContextTarget::Shape(id));
            } else if let Some(link_id) = self.link_at(world, 8. / self.zoom) {
                self.selected = vec![link_id];
                self.open_context_menu(sec_pos, ContextTarget::Link(link_id));
            } else {
                self.open_context_menu(sec_pos, ContextTarget::Canvas(world));
            }
        }
        if let Some(start) = origin.filter(|p| {
            r.contains(*p)
                && !mm_rect.is_some_and(|mm| mm.contains(*p))
                && ctx.layer_id_at(*p) == Some(ui.layer_id())
                && !self.help
                && self.edit.is_none()
                && matches!(self.gesture, Gesture::Idle)
        }) {
            if middle || space {
                self.gesture = Gesture::Pan
            } else if pri {
                self.press(start, mods.shift || mods.command)
            }
        }
        let hover = mouse.filter(|q| {
            r.contains(*q)
                && !mm_rect.is_some_and(|mm| mm.contains(*q))
                && !self.help
                && self.edit.is_none()
                && resp.contains_pointer()
        });
        if let Some(m) = hover {
            if (zoom_delta - 1.0).abs() > 1e-4 {
                // Native trackpad pinch-to-zoom or Ctrl/Cmd + wheel
                self.zoom_at(zoom_delta, m);
            } else if scroll_vec != Vec2::ZERO {
                if scroll_vec.x.abs() >= 0.5 || mods.shift {
                    // Two-finger trackpad pan or Shift+wheel pan
                    self.follow_page = false;
                    self.pan += scroll_vec;
                } else {
                    self.zoom_at((scroll_vec.y * 0.0022).exp(), m);
                }
            }

            if resp.clicked() && self.tool == Tool::Select && self.source.is_none() {
                let wpos = self.world(m);
                let hit_id = self
                    .node_at(wpos)
                    .or_else(|| self.link_at(wpos, 7. / self.zoom));
                if let Some(id) = hit_id {
                    if self.selected == [id] && repeated_click(&resp, resp.id.with(id)) {
                        self.commit();
                        self.gesture = Gesture::Idle;
                        self.edit_label(id);
                    }
                }
            }
            ctx.set_cursor_icon(
                if matches!(self.gesture, Gesture::Pan | Gesture::Waypoint(_, _)) {
                    CursorIcon::Grabbing
                } else if self.tool == Tool::Pan || space || self.waypoint_handle(m).is_some() {
                    CursorIcon::Grab
                } else if self.tool == Tool::Text {
                    CursorIcon::Text
                } else if self.arrows().iter().any(|(p, _)| p.distance(m) < 10.) {
                    CursorIcon::PointingHand
                } else if let Some((_, _, i)) = self.handle(m) {
                    if i % 2 == 0 {
                        CursorIcon::ResizeNwSe
                    } else {
                        CursorIcon::ResizeNeSw
                    }
                } else if self.tool == Tool::Connect
                    || self.hot_port(m).is_some()
                    || matches!(self.gesture, Gesture::Wire(_))
                {
                    CursorIcon::Crosshair
                } else if self.node_at(self.world(m)).is_some() {
                    CursorIcon::Move
                } else {
                    CursorIcon::Default
                },
            );
        }
        if let Some(m) = mouse {
            self.drag(m, delta, !down, mods.alt)
        } else if !down {
            self.gesture = Gesture::Idle;
            self.guides.clear();
            self.drop_container = None;
            self.commit()
        }
        self.paper(ui, outer);
        let z = self.zoom;
        let pan = self.pan;
        let view_center = self.last_view.center();
        let to_screen = |pt: Pos2| view_center + pan + pt.to_vec2() * z;
        let hot = hover.and_then(|q| self.node_at(self.world(q)).or_else(|| self.hot_port(q)));
        let active = self.book.active;
        let sh = &self.book.pages[active];
        self.route_cache.sync(active, sh);
        if sh.nodes.is_empty() && matches!(self.gesture, Gesture::Idle) {
            painter.text(
                r.center() - vec2(0., 14.),
                Align2::CENTER_CENTER,
                "Start your diagram",
                font(21., true),
                rgb(INK),
            );
            painter.text(
                r.center() + vec2(0., 18.),
                Align2::CENTER_CENTER,
                "Drag in a shape or click one in the library.",
                font(15., false),
                rgb(MUTED),
            );
        }
        let selected = &self.selected;
        let drop_container = self.drop_container;
        let source = self.source;
        let edit_id = self.edit.as_ref().map(|e| e.id);
        let tool = self.tool;
        let text_cache = &mut self.text_cache;
        let mut draw_canvas_node = |n: &Node| {
            let rect = Rect::from_min_max(to_screen(n.rect.min), to_screen(n.rect.max));
            if !rect.expand(15.).intersects(r) {
                return;
            }
            let sel = selected.contains(&n.id);
            let focus = hot == Some(n.id) && source.is_some() && source != Some(n.id);
            if drop_container == Some(n.id) {
                painter.rect(
                    rect.expand(4.),
                    4.,
                    Color32::from_rgba_unmultiplied(16, 124, 16, 26),
                    Stroke::new(2_f32, rgb(VISIO_GREEN)),
                    StrokeKind::Outside,
                );
            } else if focus {
                // Visio glue target highlight box
                painter.rect_stroke(
                    rect.expand(4.),
                    2.,
                    Stroke::new(2_f32, rgb(VISIO_GREEN)),
                    StrokeKind::Outside,
                );
            } else if sel {
                // Signature MS Visio dashed green selection bounding box
                let sel_rect = rect.expand(4.);
                let sel_stroke = Stroke::new(1.25_f32, rgb(VISIO_GREEN));
                let c = corners(sel_rect);
                for edge in [[c[0], c[1]], [c[1], c[2]], [c[2], c[3]], [c[3], c[0]]] {
                    painter.extend(Shape::dashed_line(&edge, sel_stroke, 4., 3.));
                }
            }
            let class = class_layout(n);
            let node_stroke = Stroke::new((n.width * z).max(0.8), rgb(n.stroke));
            if let Some(cl) = &class {
                // Members fill the box, so draw the outline and our own dividers.
                painter.add(Shape::convex_polygon(
                    n.kind.outline(rect),
                    rgb(n.fill),
                    node_stroke,
                ));
                for y in &cl.dividers {
                    let y = to_screen(pos2(0., *y)).y;
                    painter.line_segment([pos2(rect.min.x, y), pos2(rect.max.x, y)], node_stroke);
                }
            } else if n.kind != Kind::Text {
                draw_node_shape(&painter, n, to_screen, node_stroke);
                draw_badge(&painter, n, rect.center(), z);
            }
            if let (Some(cl), true) = (&class, edit_id != Some(n.id)) {
                painter.text(
                    pos2(rect.center().x, rect.min.y + cl.header_h * 0.5 * z),
                    Align2::CENTER_CENTER,
                    cl.title.join("\n"),
                    font(n.size * z, true),
                    rgb(n.ink),
                );
                let x = rect.min.x + 10. * z;
                let member = font(n.size * 0.9 * z, false);
                let mut y = rect.min.y + (cl.header_h + 4.) * z;
                for line in &cl.attrs {
                    painter.text(
                        pos2(x, y),
                        Align2::LEFT_TOP,
                        line,
                        member.clone(),
                        rgb(n.ink),
                    );
                    y += cl.line_h * z;
                }
                if let Some(d) = cl.dividers.get(1) {
                    y = to_screen(pos2(0., *d)).y + 4. * z;
                }
                for line in &cl.methods {
                    painter.text(
                        pos2(x, y),
                        Align2::LEFT_TOP,
                        line,
                        member.clone(),
                        rgb(n.ink),
                    );
                    y += cl.line_h * z;
                }
            } else if edit_id != Some(n.id) {
                let text = text_cache.formatted_for(n);
                draw_label(&painter, n, text, to_screen(n.label_spot().at), z);
            }
            if sel && selected.len() == 1 {
                // Signature MS Visio white square handles with green border
                for pt in corners(rect) {
                    painter.rect(
                        Rect::from_center_size(pt, Vec2::splat(7.5)),
                        1.,
                        Color32::WHITE,
                        Stroke::new(1.5_f32, rgb(VISIO_GREEN)),
                        StrokeKind::Inside,
                    );
                }
            }
            if (sel || hot == Some(n.id) || source == Some(n.id)) && tool != Tool::Pan {
                // Signature MS Visio connection points (×) with green glue-snap hover box
                for at in ports(n) {
                    let sp = to_screen(at);
                    let port_hot = hover.is_some_and(|m| sp.distance(m) < 8.);
                    if port_hot {
                        painter.rect(
                            Rect::from_center_size(sp, Vec2::splat(11.)),
                            1.5,
                            Color32::from_rgba_unmultiplied(16, 124, 16, 36),
                            Stroke::new(1.5_f32, rgb(VISIO_GREEN)),
                            StrokeKind::Inside,
                        );
                    }
                    let s = Stroke::new(
                        1.5_f32,
                        rgb(if port_hot { VISIO_GREEN } else { VISIO_BLUE }),
                    );
                    painter.line_segment([sp + vec2(-3.2, -3.2), sp + vec2(3.2, 3.2)], s);
                    painter.line_segment([sp + vec2(3.2, -3.2), sp + vec2(-3.2, 3.2)], s);
                }
            }
        };
        for layer in [0, 1] {
            for n in sh.nodes.iter().filter(|n| n.kind.layer() == layer) {
                draw_canvas_node(n);
            }
        }
        for edge in &sh.links {
            let Some(cached) = self.route_cache.get(edge.id).filter(|c| c.pts.len() > 1) else {
                continue;
            };
            let is_selected = selected.contains(&edge.id);
            let screen_bounds =
                Rect::from_min_max(to_screen(cached.bounds.min), to_screen(cached.bounds.max));
            let cull_margin = if edge.text.is_empty() {
                24. + edge.width * z
            } else {
                140. + edge.width * z
            };
            if !is_selected && !screen_bounds.expand(cull_margin).intersects(r) {
                continue;
            }
            let path = &cached.pts;
            let pts: Vec<_> = path.iter().map(|p| to_screen(*p)).collect();
            let c = if is_selected {
                rgb(VISIO_GREEN)
            } else {
                rgb(edge.color)
            };
            let stroke = Stroke::new((edge.width * z).max(1.), c);
            if is_selected {
                painter.add(Shape::line(
                    pts.clone(),
                    Stroke::new(7_f32, Color32::from_rgba_unmultiplied(16, 124, 16, 36)),
                ));
            }
            if edge.dashed {
                painter.extend(Shape::dashed_line(&pts, stroke, 6. * z, 6. * z))
            } else {
                painter.add(Shape::line(pts, stroke));
            }
            let last = path.len() - 1;
            for (i, (tip, from)) in [(path[0], path[1]), (path[last], path[last - 1])]
                .into_iter()
                .enumerate()
            {
                let on = if i == 0 { edge.start_arrow } else { edge.arrow };
                if edge.heads[i] == Head::Auto {
                    if on {
                        let tri = if i == 0 { start_head(path) } else { head(path) };
                        painter.add(Shape::convex_polygon(
                            tri.iter().map(|p| to_screen(*p)).collect(),
                            c,
                            Stroke::NONE,
                        ));
                    }
                } else {
                    let line = Stroke::new((edge.width * z).max(1.), c);
                    for part in head_marks(edge.heads[i], tip, from) {
                        let pts: Vec<Pos2> = part.pts.iter().map(|p| to_screen(*p)).collect();
                        match part.fill {
                            Some(filled) => {
                                let fill = if filled { c } else { Color32::WHITE };
                                painter.add(Shape::convex_polygon(pts, fill, line));
                            }
                            None => {
                                painter.add(Shape::line(pts, line));
                            }
                        }
                    }
                }
                let label = edge.end_labels[i].trim();
                if !label.is_empty() {
                    painter.text(
                        to_screen(end_label_at(tip, from)),
                        Align2::CENTER_CENTER,
                        label,
                        font(12. * z, false),
                        c,
                    );
                }
            }
            if !edge.text.is_empty() && edit_id != Some(edge.id) {
                let at = to_screen(edge.label_point(path));
                let galley = painter.layout(
                    edge.text.clone(),
                    font(edge.font.size * z, edge.font.bold),
                    if is_selected { c } else { rgb(edge.font.ink) },
                    f32::INFINITY,
                );
                let bounds = Rect::from_center_size(at, galley.size());
                painter.rect_filled(bounds.expand2(vec2(6., 2.)), 3., Color32::WHITE);
                painter.galley(bounds.min, galley, c);
            }
            if is_selected && selected.len() == 1 && tool == Tool::Select {
                for seg in path.windows(2) {
                    if seg[0].distance(seg[1]) * z < 24. {
                        continue;
                    }
                    let mid = to_screen(seg[0].lerp(seg[1], 0.5));
                    painter.circle(
                        mid,
                        3.6,
                        Color32::from_rgba_unmultiplied(16, 124, 16, 170),
                        Stroke::new(1_f32, Color32::WHITE),
                    );
                }
                for wp in &edge.waypoints {
                    painter.rect(
                        Rect::from_center_size(to_screen(*wp), Vec2::splat(7.5)),
                        1.,
                        Color32::WHITE,
                        Stroke::new(1.6_f32, rgb(VISIO_GREEN)),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        for n in sh.nodes.iter().filter(|n| n.kind.layer() == 2) {
            draw_canvas_node(n);
        }
        // Signature MS Visio Dynamic Grid alignment & equal-spacing guides (Visio Green)
        let guide_color = rgb(VISIO_GREEN);
        let guide_stroke = Stroke::new(1.1_f32, guide_color);
        for g in &self.guides {
            match *g {
                Guide::Vertical { x, y0, y1 } => {
                    let a = to_screen(pos2(x, y0));
                    let b = to_screen(pos2(x, y1));
                    painter.extend(Shape::dashed_line(&[a, b], guide_stroke, 4., 3.));
                }
                Guide::Horizontal { y, x0, x1 } => {
                    let a = to_screen(pos2(x0, y));
                    let b = to_screen(pos2(x1, y));
                    painter.extend(Shape::dashed_line(&[a, b], guide_stroke, 4., 3.));
                }
                Guide::SpacingH { y, x0, x1, gap } => {
                    let a = to_screen(pos2(x0, y));
                    let b = to_screen(pos2(x1, y));
                    painter.line_segment([a, b], guide_stroke);
                    painter.line_segment([a - vec2(0., 4.), a + vec2(0., 4.)], guide_stroke);
                    painter.line_segment([b - vec2(0., 4.), b + vec2(0., 4.)], guide_stroke);
                    let mid = a.lerp(b, 0.5);
                    let pill = Rect::from_center_size(mid, vec2(26., 15.));
                    painter.rect_filled(pill, 3., guide_color);
                    painter.text(
                        mid,
                        Align2::CENTER_CENTER,
                        format!("{gap:.0}"),
                        font(10., true),
                        Color32::WHITE,
                    );
                }
                Guide::SpacingV { x, y0, y1, gap } => {
                    let a = to_screen(pos2(x, y0));
                    let b = to_screen(pos2(x, y1));
                    painter.line_segment([a, b], guide_stroke);
                    painter.line_segment([a - vec2(4., 0.), a + vec2(4., 0.)], guide_stroke);
                    painter.line_segment([b - vec2(4., 0.), b + vec2(4., 0.)], guide_stroke);
                    let mid = a.lerp(b, 0.5);
                    let pill = Rect::from_center_size(mid, vec2(26., 15.));
                    painter.rect_filled(pill, 3., guide_color);
                    painter.text(
                        mid,
                        Align2::CENTER_CENTER,
                        format!("{gap:.0}"),
                        font(10., true),
                        Color32::WHITE,
                    );
                }
            }
        }
        // Signature MS Visio light-blue translucent AutoConnect directional triangles
        for (at, d) in self.arrows() {
            let hot = hover.is_some_and(|m| m.distance(at) < 10.);
            let a = if hot { 8.5 } else { 6.5 };
            let side = vec2(-d.y, d.x) * a;
            painter.add(Shape::convex_polygon(
                vec![at + d * a, at - d * 4. + side, at - d * 4. - side],
                if hot {
                    rgb(ACC)
                } else {
                    Color32::from_rgba_unmultiplied(113, 175, 229, 210)
                },
                Stroke::new(1_f32, rgb(if hot { 0x104599 } else { VISIO_BLUE })),
            ));
        }
        if let Some(m) = mouse {
            let sh = self.sheet();
            if let Some(start) = self.source.and_then(|i| sh.node(i)) {
                let a = self.screen(start.anchor(self.world(m)));
                if a.distance(m) > 4. {
                    painter.arrow(a, m - a, Stroke::new(1.8_f32, rgb(VISIO_GREEN)));
                }
            }
            if let Gesture::Box(start, _) = self.gesture {
                painter.rect(
                    Rect::from_two_pos(self.screen(start), m),
                    1.,
                    Color32::from_rgba_unmultiplied(24, 90, 189, 26),
                    Stroke::new(1_f32, rgb(ACC)),
                    StrokeKind::Inside,
                );
            }
            if let Gesture::Drop(k) = self.gesture {
                let rect = Rect::from_center_size(m, k.size() * z);
                match k {
                    Stencil::Shape(kind) => {
                        draw_shape(
                            &painter,
                            kind,
                            rect,
                            rgb(COLORS[self.color].0),
                            Stroke::new(1.5_f32, rgb(ACC)),
                        );
                        painter.text(
                            m,
                            Align2::CENTER_CENTER,
                            k.name(),
                            font(15. * z, false),
                            rgb(INK),
                        );
                    }
                    Stencil::Service(s) => draw_service(&painter, s, rect),
                }
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        }
        if let Some(mm) = mm_rect {
            self.draw_minimap(ui, r, mm, &painter);
        }
    }
    pub(super) fn minimap_rect(&self, viewport: Rect) -> Option<Rect> {
        if !self.minimap
            || self.sheet().nodes.is_empty()
            || viewport.width() < 520.
            || viewport.height() < 320.
        {
            return None;
        }
        Some(Rect::from_min_size(
            pos2(viewport.max.x - 168., viewport.max.y - 116.),
            vec2(156., 104.),
        ))
    }
    fn draw_minimap(&mut self, ui: &mut Ui, viewport: Rect, mm: Rect, painter: &Painter) {
        let sh = self.sheet();
        let view_world = Rect::from_min_max(self.world(viewport.min), self.world(viewport.max));
        let mut world_bounds = view_world;
        for n in &sh.nodes {
            world_bounds = world_bounds.union(n.rect);
        }
        world_bounds = world_bounds.expand(80.);
        let pad = 8.;
        let inner = mm.shrink(pad);
        let scale = (inner.width() / world_bounds.width().max(1.))
            .min(inner.height() / world_bounds.height().max(1.));
        let content_size = world_bounds.size() * scale;
        let offset = inner.min + (inner.size() - content_size) * 0.5;
        let to_mm = |pt: Pos2| offset + (pt - world_bounds.min) * scale;

        painter.rect(
            mm,
            6.,
            Color32::from_rgba_unmultiplied(255, 255, 255, 232),
            Stroke::new(1_f32, rgb(BORDER)),
            StrokeKind::Inside,
        );
        for n in &sh.nodes {
            let nr = Rect::from_min_max(to_mm(n.rect.min), to_mm(n.rect.max));
            let nr = Rect::from_center_size(nr.center(), nr.size().max(vec2(2.5, 2.0)));
            let fill = if n.kind.layer() == 0 {
                Color32::from_rgba_unmultiplied(210, 224, 245, 90)
            } else {
                rgb(n.fill)
            };
            painter.rect(
                nr,
                1.5,
                fill,
                Stroke::new(0.8_f32, rgb(n.stroke)),
                StrokeKind::Inside,
            );
        }
        let vr = Rect::from_min_max(to_mm(view_world.min), to_mm(view_world.max)).intersect(inner);
        if vr.is_positive() {
            painter.rect(
                vr,
                2.,
                Color32::from_rgba_unmultiplied(24, 90, 189, 28),
                Stroke::new(1.25_f32, rgb(VISIO_BLUE)),
                StrokeKind::Inside,
            );
        }

        let mm_resp = ui.interact(mm, eg::Id::new("canvas_minimap"), Sense::click_and_drag());
        if mm_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if (mm_resp.clicked() || mm_resp.dragged()) && !self.help && self.edit.is_none() {
            if let Some(p) = mm_resp.interact_pointer_pos() {
                let target_world = world_bounds.min + (p - offset) / scale.max(1e-4);
                self.follow_page = false;
                self.pan = -target_world.to_vec2() * self.zoom;
            }
        }
    }
}
