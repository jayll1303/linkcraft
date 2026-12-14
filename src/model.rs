use eframe::egui::{pos2 as p, vec2, Color32, Pos2, Rect, Vec2};

pub type Id = u64;
pub const INK: u32 = 0x1D2943;
pub const LINE: u32 = 0x63728C;
pub const COLORS: [(u32, u32); 8] = [
    (0xffffff, 0x73819c),
    (0xe1edff, 0x487fda),
    (0xede7ff, 0x8663db),
    (0xfce5f1, 0xce5f9b),
    (0xffe6de, 0xe06e50),
    (0xfff0c7, 0xd39a24),
    (0xd9f5ea, 0x2b9b78),
    (0xd9f3fa, 0x3395b4),
];
pub fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Process,
    Round,
    Decision,
    Terminal,
    Data,
    Store,
    Ellipse,
    Triangle,
    Hexagon,
    Note,
    Step,
    Text,
}
pub const KINDS: [Kind; 12] = [
    Kind::Process,
    Kind::Round,
    Kind::Decision,
    Kind::Terminal,
    Kind::Data,
    Kind::Store,
    Kind::Ellipse,
    Kind::Triangle,
    Kind::Hexagon,
    Kind::Note,
    Kind::Step,
    Kind::Text,
];
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Process => "Process",
            Self::Round => "Rounded",
            Self::Decision => "Decision",
            Self::Terminal => "Start / End",
            Self::Data => "Input / Output",
            Self::Store => "Database",
            Self::Ellipse => "Ellipse",
            Self::Triangle => "Triangle",
            Self::Hexagon => "Hexagon",
            Self::Note => "Note",
            Self::Step => "Subprocess",
            Self::Text => "Text",
        }
    }
    pub fn size(self) -> Vec2 {
        match self {
            Self::Decision => vec2(156., 104.),
            Self::Terminal => vec2(144., 52.),
            Self::Store => vec2(136., 84.),
            Self::Triangle => vec2(128., 96.),
            Self::Text => vec2(144., 44.),
            _ => vec2(156., 68.),
        }
    }
    pub fn radius(self, r: Rect) -> f32 {
        match self {
            Self::Terminal => r.height().min(r.width()) / 2.,
            Self::Round => r.height().min(r.width()) * 0.16,
            _ => 0.,
        }
    }
    // Outlines are shared by drawing, hit testing, connection placement and export.
    pub fn outline(self, r: Rect) -> Vec<Pos2> {
        let (x, y, w, h) = (r.left(), r.top(), r.width(), r.height());
        let q = |u: f32, v: f32| p(x + u * w, y + v * h);
        match self {
            Self::Decision => vec![q(0.5, 0.), q(1., 0.5), q(0.5, 1.), q(0., 0.5)],
            Self::Data => vec![q(0.18, 0.), q(1., 0.), q(0.82, 1.), q(0., 1.)],
            Self::Triangle => vec![q(0., 0.), q(1., 0.5), q(0., 1.)],
            Self::Hexagon => vec![
                q(0.15, 0.),
                q(0.85, 0.),
                q(1., 0.5),
                q(0.85, 1.),
                q(0.15, 1.),
                q(0., 0.5),
            ],
            Self::Note => vec![q(0., 0.), q(0.83, 0.), q(1., 0.23), q(1., 1.), q(0., 1.)],
            Self::Ellipse => (0..64)
                .map(|i| {
                    let t = i as f32 * std::f32::consts::TAU / 64.;
                    q(0.5 + 0.5 * t.cos(), 0.5 + 0.5 * t.sin())
                })
                .collect(),
            Self::Store => (0..=24)
                .map(|i| {
                    let t = i as f32 * std::f32::consts::PI / 24.;
                    q(0.5 - 0.5 * t.cos(), 0.14 - 0.14 * t.sin())
                })
                .chain((0..=24).map(|i| {
                    let t = i as f32 * std::f32::consts::PI / 24.;
                    q(0.5 + 0.5 * t.cos(), 0.86 + 0.14 * t.sin())
                }))
                .collect(),
            Self::Round | Self::Terminal => {
                let a = self.radius(r);
                let mut pts = vec![];
                for (i, ctr) in [
                    r.right_bottom() + vec2(-a, -a),
                    r.left_bottom() + vec2(a, -a),
                    r.left_top() + vec2(a, a),
                    r.right_top() + vec2(-a, a),
                ]
                .iter()
                .enumerate()
                {
                    for j in 0..=12 {
                        let t = (i * 12 + j) as f32 * std::f32::consts::TAU / 48.;
                        pts.push(*ctr + vec2(t.cos(), t.sin()) * a);
                    }
                }
                pts.dedup_by(|a, b| a.distance(*b) < 0.01);
                pts
            }
            _ => vec![q(0., 0.), q(1., 0.), q(1., 1.), q(0., 1.)],
        }
    }
    pub fn details(self, r: Rect) -> Vec<Vec<Pos2>> {
        let q = |u: f32, v: f32| r.min + vec2(r.width() * u, r.height() * v);
        match self {
            Self::Store => vec![(0..=24)
                .map(|i| {
                    let t = i as f32 * std::f32::consts::PI / 24.;
                    q(0.5 - 0.5 * t.cos(), 0.14 + 0.14 * t.sin())
                })
                .collect()],
            Self::Note => vec![vec![q(0.83, 0.), q(0.83, 0.23), q(1., 0.23)]],
            Self::Step => vec![
                vec![q(0.08, 0.), q(0.08, 1.)],
                vec![q(0.92, 0.), q(0.92, 1.)],
            ],
            _ => vec![],
        }
    }
    pub fn text_center(self, r: Rect) -> Pos2 {
        r.center()
            + match self {
                Self::Store => vec2(0., r.height() * 0.075),
                Self::Triangle => vec2(-r.width() * 0.15, 0.),
                _ => Vec2::ZERO,
            }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: Id,
    pub kind: Kind,
    pub rect: Rect,
    pub text: String,
    pub fill: u32,
    pub stroke: u32,
    pub ink: u32,
    pub size: f32,
    pub bold: bool,
    pub width: f32,
}
impl Node {
    pub fn new(id: Id, kind: Kind, pos: Pos2, color: usize) -> Self {
        let (fill, stroke) = COLORS[color];
        Self {
            id,
            kind,
            rect: Rect::from_center_size(pos, kind.size()),
            text: kind.name().to_owned(),
            fill,
            stroke,
            ink: INK,
            size: 16.,
            bold: false,
            width: 1.6,
        }
    }
    pub fn contains(&self, pos: Pos2) -> bool {
        if !self.rect.contains(pos) {
            return false;
        }
        let points = self.kind.outline(self.rect);
        let inside = segments(&points).all(|(a, b)| cross(b - a, pos - a) >= -0.001);
        inside
    }
    pub fn anchor(&self, toward: Pos2) -> Pos2 {
        let c = self.rect.center();
        let d = (toward - c).normalized();
        let points = self.kind.outline(self.rect);
        let mut t = f32::INFINITY;
        for (a, b) in segments(&points) {
            let s = b - a;
            let denom = cross(d, s);
            if denom.abs() < 1e-5 {
                continue;
            }
            let (u, v) = (cross(a - c, s) / denom, cross(a - c, d) / denom);
            if u >= 0. && (-0.001..=1.001).contains(&v) {
                t = t.min(u)
            }
        }
        if t.is_finite() {
            c + d * t
        } else {
            c
        }
    }
}
fn segments(pts: &[Pos2]) -> impl Iterator<Item = (Pos2, Pos2)> + '_ {
    pts.iter().copied().zip(pts.iter().copied().cycle().skip(1))
}
fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub id: Id,
    pub from: Id,
    pub to: Id,
    pub text: String,
    pub elbow: bool,
    pub arrow: bool,
    pub dashed: bool,
    pub color: u32,
    pub width: f32,
}
impl Link {
    pub fn new(id: Id, from: Id, to: Id) -> Self {
        Self {
            id,
            from,
            to,
            text: String::new(),
            elbow: true,
            arrow: true,
            dashed: false,
            color: LINE,
            width: 1.8,
        }
    }
    pub fn path(&self, sheet: &Sheet) -> Vec<Pos2> {
        let (Some(a), Some(b)) = (sheet.node(self.from), sheet.node(self.to)) else {
            return vec![];
        };
        let (x, y) = (a.rect.center(), b.rect.center());
        let dx = (x.x - y.x).abs();
        let dy = (x.y - y.y).abs();
        if !self.elbow || dx < 0.1 || dy < 0.1 {
            return vec![a.anchor(y), b.anchor(x)];
        }
        let wide = dx > (a.rect.width() + b.rect.width()) * 0.5 + 16.;
        let tall = dy > (a.rect.height() + b.rect.height()) * 0.5 + 16.;
        let mut v = if wide && tall {
            vec![p(x.x, y.y)]
        } else if wide || (!tall && dx > dy) {
            let mid = (a.anchor(p(y.x, x.y)).x + b.anchor(p(x.x, y.y)).x) / 2.;
            vec![p(mid, x.y), p(mid, y.y)]
        } else {
            let mid = (a.anchor(p(x.x, y.y)).y + b.anchor(p(y.x, x.y)).y) / 2.;
            vec![p(x.x, mid), p(y.x, mid)]
        };
        v.insert(0, a.anchor(v[0]));
        v.push(b.anchor(v[v.len() - 1]));
        v
    }
}
pub fn head(pts: &[Pos2]) -> Vec<Pos2> {
    let tip = pts[pts.len() - 1];
    let d = (tip - pts[pts.len() - 2]).normalized();
    let normal = vec2(-d.y, d.x) * 4.6;
    vec![tip, tip - d * 10. + normal, tip - d * 10. - normal]
}
pub fn midpoint(pts: &[Pos2]) -> Pos2 {
    let mut rest = pts.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() / 2.;
    for w in pts.windows(2) {
        let d = w[0].distance(w[1]);
        if rest <= d {
            return w[0] + (w[1] - w[0]).normalized() * rest;
        }
        rest -= d
    }
    pts[0]
}
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}
impl Sheet {
    pub fn blank(name: &str) -> Self {
        Self {
            name: name.into(),
            nodes: vec![],
            links: vec![],
        }
    }
    pub fn next(&self) -> Id {
        self.nodes
            .iter()
            .map(|v| v.id)
            .chain(self.links.iter().map(|v| v.id))
            .max()
            .unwrap_or(1)
            + 1
    }
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|v| v.id == id)
    }
    pub fn link(&self, id: Id) -> Option<&Link> {
        self.links.iter().find(|v| v.id == id)
    }
    pub fn bounds(&self) -> Rect {
        self.nodes
            .iter()
            .fold(Rect::NOTHING, |r, n| r.union(n.rect))
    }
    pub fn remove(&mut self, ids: &[Id]) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.links
            .retain(|e| ![e.id, e.from, e.to].iter().any(|k| ids.contains(k)));
    }
    pub fn demo() -> Self {
        use Kind::*;
        let mut s = Self::blank("Page 1");
        for (kind, x, y, color, label) in [
            (Terminal, 96., 75., 2, "Draft created"),
            (Round, 350., 75., 1, "Editorial review"),
            (Decision, 350., 240., 5, "Approved?"),
            (Round, 604., 240., 4, "Revise draft"),
            (Store, 96., 405., 7, "Asset library"),
            (Round, 350., 405., 1, "Schedule post"),
            (Terminal, 604., 405., 6, "Published"),
        ] {
            let mut n = Node::new(s.next(), kind, p(x, y), color);
            n.text = label.into();
            n.bold = true;
            s.nodes.push(n);
        }
        for (a, b, label) in [
            (2, 3, ""),
            (3, 4, ""),
            (4, 5, "No"),
            (5, 3, ""),
            (4, 7, "Yes"),
            (6, 7, ""),
            (7, 8, ""),
        ] {
            let mut link = Link::new(s.next(), a, b);
            link.text = label.into();
            link.dashed = a == 6;
            s.links.push(link);
        }
        s
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchors_follow_moved_nodes() {
        let mut s = Sheet::demo();
        let before = s.links[0].path(&s);
        s.nodes[0].rect = s.nodes[0].rect.translate(vec2(-20., 0.));
        let after = s.links[0].path(&s);
        assert!((before[0].x - after[0].x - 20.).abs() < 0.01);
        assert_eq!(before[1], after[1]);
        s.remove(&[3]);
        assert!(s.links.iter().all(|e| e.from != 3 && e.to != 3));
    }
    #[test]
    fn all_shapes_have_visible_center_and_a_boundary() {
        for k in KINDS {
            let n = Node::new(2, k, p(0., 0.), 0);
            assert!(n.contains(p(0., 0.)), "{k:?}");
            assert!(n.anchor(p(500., 0.)).x > 40.);
        }
    }
}
