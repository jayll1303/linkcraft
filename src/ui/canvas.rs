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
fn near(p: Pos2, a: Pos2, b: Pos2, r: f32) -> bool {
    let v = b - a;
    let t = (p - a).dot(v) / v.length_sq().max(0.00001);
    p.distance(a + v * t.clamp(0., 1.)) < r
}
fn path_hit(e: &Link, s: &Sheet, p: Pos2, r: f32) -> bool {
    let pts = e.path(s);
    if pts.len() < 2 {
        return false;
    }
    pts.windows(2).any(|v| near(p, v[0], v[1], r))
        || (!e.text.is_empty() && midpoint(&pts).distance(p) < 17.)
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
        let path = link.path(self.sheet());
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
        let size = Kind::Process.size();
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
        let n = Node::new(id, Kind::Process, center, self.color);
        self.sheet_mut().nodes.push(n);
        self.connect(from, id);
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
                        self.connect(from, id);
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
        if let Some((link_id, idx, is_new)) = self.waypoint_handle(mouse) {
            self.begin();
            let insert_at = if is_new {
                let path = self
                    .sheet()
                    .link(link_id)
                    .map(|l| l.path(self.sheet()))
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
            let orig = self
                .sheet()
                .nodes
                .iter()
                .filter(|n| self.selected.contains(&n.id))
                .map(|n| (n.id, n.rect))
                .collect();
            self.begin();
            self.gesture = Gesture::Move(at, orig);
        } else if let Some(edge) = self
            .sheet()
            .links
            .iter()
            .rev()
            .find(|e| path_hit(e, self.sheet(), at, 7. / self.zoom))
        {
            self.selected = vec![edge.id];
        } else {
            if !add {
                self.selected.clear()
            }
            self.gesture = Gesture::Box(at, self.selected.clone());
        }
    }
    fn drag(&mut self, mouse: Pos2, delta: Vec2, release: bool, unsnap: bool) {
        let at = self.world(mouse);
        let snap = self.snap && !unsnap;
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
                let mut d = at - *start;
                if snap {
                    d = snap_pos(d.to_pos2()).to_vec2()
                }
                for node in &mut self.book.pages[self.book.active].nodes {
                    if let Some((_, r)) = originals.iter().find(|v| v.0 == node.id) {
                        node.rect = r.translate(d)
                    }
                }
            }
            Gesture::Size(id, r, i) => {
                let fixed = corners(*r)[(i + 2) % 4];
                let mut dif = if snap { snap_pos(at) } else { at } - fixed;
                let dir = CORNERS[*i];
                dif.x = (dif.x * dir.x).clamp(40., 5000.) * dir.x;
                dif.y = (dif.y * dir.y).clamp(28., 5000.) * dir.y;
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
                        self.connect(from, to);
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
        let (mouse, pri, middle, down, delta, scroll, mods, space) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_pressed(),
                i.pointer.button_pressed(PointerButton::Middle),
                i.pointer.primary_down() || i.pointer.middle_down(),
                i.pointer.delta(),
                i.raw_scroll_delta.y,
                i.modifiers,
                i.key_down(Key::Space),
            )
        });
        // Button-down and the entire drag can arrive in one frame.
        let origin = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary | PointerButton::Middle,
                    pressed: true,
                    ..
                } => Some(*pos),
                _ => None,
            })
        });
        if let Some(start) = origin.filter(|p| {
            r.contains(*p)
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
            r.contains(*q) && !self.help && self.edit.is_none() && resp.contains_pointer()
        });
        if let Some(m) = hover {
            if scroll != 0. {
                self.zoom_at((scroll * 0.002).exp(), m);
            }

            if resp.clicked() && self.tool == Tool::Select && self.source.is_none() {
                if let Some(id) = self.node_at(self.world(m)).or_else(|| {
                    self.sheet()
                        .links
                        .iter()
                        .find(|l| path_hit(l, self.sheet(), self.world(m), 7. / self.zoom))
                        .map(|e| e.id)
                }) {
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
            self.commit()
        }
        self.paper(ui, outer);
        let z = self.zoom;
        let sh = self.sheet();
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
        for edge in &sh.links {
            let path = edge.path(sh);
            if path.len() < 2 {
                continue;
            }
            let pts: Vec<_> = path.iter().map(|p| self.screen(*p)).collect();
            let selected = self.selected.contains(&edge.id);
            let c = if selected { rgb(ACC) } else { rgb(edge.color) };
            let stroke = Stroke::new((edge.width * z).max(1.), c);
            if selected {
                painter.add(Shape::line(
                    pts.clone(),
                    Stroke::new(8., Color32::from_rgba_unmultiplied(83, 81, 235, 48)),
                ));
            }
            if edge.dashed {
                painter.extend(Shape::dashed_line(&pts, stroke, 6. * z, 6. * z))
            } else {
                painter.add(Shape::line(pts, stroke));
            }
            if edge.start_arrow {
                painter.add(Shape::convex_polygon(
                    start_head(&path).iter().map(|p| self.screen(*p)).collect(),
                    c,
                    Stroke::NONE,
                ));
            }
            if edge.arrow {
                painter.add(Shape::convex_polygon(
                    head(&path).iter().map(|p| self.screen(*p)).collect(),
                    c,
                    Stroke::NONE,
                ));
            }
            if !edge.text.is_empty() && self.edit.as_ref().is_none_or(|v| v.id != edge.id) {
                let at = self.screen(midpoint(&path));
                let galley = painter.layout_no_wrap(edge.text.clone(), font(14. * z, true), c);
                let bounds = Rect::from_center_size(at, galley.size());
                painter.rect_filled(bounds.expand2(vec2(6., 2.)), 4., rgb(0xf8f9fc));
                painter.galley(bounds.min, galley, c);
            }
            if selected && self.selected.len() == 1 && self.tool == Tool::Select {
                for seg in path.windows(2) {
                    if seg[0].distance(seg[1]) * z < 24. {
                        continue;
                    }
                    let mid = self.screen(seg[0].lerp(seg[1], 0.5));
                    painter.circle(
                        mid,
                        3.6,
                        Color32::from_rgba_unmultiplied(83, 81, 235, 160),
                        Stroke::new(1., Color32::WHITE),
                    );
                }
                for wp in &edge.waypoints {
                    painter.circle(
                        self.screen(*wp),
                        5.,
                        Color32::WHITE,
                        Stroke::new(1.8, rgb(ACC)),
                    );
                }
            }
        }
        let hot = hover.and_then(|q| self.node_at(self.world(q)).or_else(|| self.hot_port(q)));
        for n in &sh.nodes {
            let rect = Rect::from_min_max(self.screen(n.rect.min), self.screen(n.rect.max));
            if !rect.expand(15.).intersects(r) {
                continue;
            }
            let sel = self.selected.contains(&n.id);
            let focus = hot == Some(n.id) && self.source.is_some() && self.source != Some(n.id);
            if sel || focus {
                painter.rect_stroke(
                    rect.expand(5.),
                    5.,
                    Stroke::new(1.5, rgb(ACC)),
                    StrokeKind::Outside,
                );
            }
            if n.kind != Kind::Text {
                draw_shape(
                    &painter,
                    n.kind,
                    rect,
                    rgb(n.fill),
                    Stroke::new((n.width * z).max(0.8), rgb(n.stroke)),
                );
            }
            if self.edit.as_ref().is_none_or(|e| e.id != n.id) {
                let text = export::lines(n).join("\n");
                painter.text(
                    n.kind.text_center(rect),
                    Align2::CENTER_CENTER,
                    text,
                    font(n.size * z, n.bold),
                    rgb(n.ink),
                );
            }
            if sel && self.selected.len() == 1 {
                for pt in corners(rect) {
                    painter.rect(
                        Rect::from_center_size(pt, Vec2::splat(8.)),
                        2.,
                        Color32::WHITE,
                        Stroke::new(1.5, rgb(ACC)),
                        StrokeKind::Inside,
                    );
                }
            }
            if (sel || hot == Some(n.id) || self.source == Some(n.id)) && self.tool != Tool::Pan {
                for at in ports(n) {
                    painter.circle(
                        self.screen(at),
                        4.4,
                        rgb(ACC),
                        Stroke::new(1.3, Color32::WHITE),
                    );
                }
            }
        }
        for (at, d) in self.arrows() {
            let hot = hover.is_some_and(|m| m.distance(at) < 10.);
            let a = if hot { 8. } else { 6. };
            let side = vec2(-d.y, d.x) * a;
            painter.add(Shape::convex_polygon(
                vec![at + d * a, at - d * 4. + side, at - d * 4. - side],
                rgb(if hot { 0x004993 } else { 0x2676cb }),
                Stroke::new(1., Color32::WHITE),
            ));
        }
        if let Some(m) = mouse {
            if let Some(start) = self.source.and_then(|i| sh.node(i)) {
                let a = self.screen(start.anchor(self.world(m)));
                if a.distance(m) > 4. {
                    painter.arrow(a, m - a, Stroke::new(2., rgb(ACC)));
                }
            }
            if let Gesture::Box(start, _) = self.gesture {
                painter.rect(
                    Rect::from_two_pos(self.screen(start), m),
                    1.,
                    Color32::from_rgba_unmultiplied(93, 85, 240, 27),
                    Stroke::new(1., rgb(ACC)),
                    StrokeKind::Inside,
                );
            }
            if let Gesture::Drop(k) = self.gesture {
                let rect = Rect::from_center_size(m, k.size() * z);
                draw_shape(
                    &painter,
                    k,
                    rect,
                    rgb(COLORS[self.color].0),
                    Stroke::new(1.5, rgb(ACC)),
                );
                painter.text(
                    m,
                    Align2::CENTER_CENTER,
                    k.name(),
                    font(15. * z, false),
                    rgb(INK),
                );
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        }
    }
}
