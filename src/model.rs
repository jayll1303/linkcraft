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
    Container,
    Class,
    Cloud,
    Document,
    Actor,
    /// A straight line through the middle of its box, along the longer side.
    Line,
    /// Sequence participant: a head box with a vertical life line below it.
    Lifeline,
    /// Sequence participant drawn as a stick figure.
    ActorLifeline,
    /// Thin bar on a life line while the participant is busy.
    Activation,
    /// Sequence block (`loop`, `alt`, `opt`, `par`, ...) around some messages.
    Frame,
    /// Divider inside a [`Kind::Frame`] (`else`, `and`, `option`).
    Section,
}
/// Largest width or height a shape may have, in every format and editor path.
pub const MAX_EXTENT: f32 = 100_000.;
pub const KINDS: [Kind; 23] = [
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
    Kind::Container,
    Kind::Class,
    Kind::Cloud,
    Kind::Document,
    Kind::Actor,
    Kind::Line,
    Kind::Lifeline,
    Kind::ActorLifeline,
    Kind::Activation,
    Kind::Frame,
    Kind::Section,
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
            Self::Container => "Container",
            Self::Class => "Class / Entity",
            Self::Cloud => "Cloud",
            Self::Document => "Document",
            Self::Actor => "Actor",
            Self::Line => "Line",
            Self::Lifeline => "Lifeline",
            Self::ActorLifeline => "Actor lifeline",
            Self::Activation => "Activation",
            Self::Frame => "Sequence block",
            Self::Section => "Block section",
        }
    }
    /// Label a freshly inserted shape starts with.
    fn default_text(self) -> &'static str {
        match self {
            Self::Activation => "",
            Self::Frame => "loop",
            Self::Section => "else",
            _ => self.name(),
        }
    }
    pub fn is_lifeline(self) -> bool {
        matches!(self, Self::Lifeline | Self::ActorLifeline)
    }
    /// Drawing order: 0 behind everything, 1 above that but behind connectors,
    /// 2 on top of connectors.
    pub fn layer(self) -> u8 {
        match self {
            Self::Container | Self::Frame | Self::Section => 0,
            Self::Lifeline | Self::ActorLifeline => 1,
            _ => 2,
        }
    }
    /// Smallest size the editor lets a shape be resized to.
    pub fn min_size(self) -> Vec2 {
        match self {
            Self::Activation => vec2(8., 12.),
            Self::Section => vec2(40., 18.),
            _ => vec2(40., 28.),
        }
    }
    /// Height of the head box at the top of a life line.
    pub fn head_height(self, r: Rect) -> f32 {
        let full: f32 = if self == Self::ActorLifeline {
            64.
        } else {
            40.
        };
        r.height().min(full.min(r.height() * 0.6))
    }
    pub fn size(self) -> Vec2 {
        match self {
            Self::Decision => vec2(156., 104.),
            Self::Terminal => vec2(144., 52.),
            Self::Store => vec2(136., 84.),
            Self::Triangle => vec2(128., 96.),
            Self::Text => vec2(144., 44.),
            Self::Container => vec2(260., 160.),
            Self::Class => vec2(180., 112.),
            Self::Cloud => vec2(168., 96.),
            Self::Document => vec2(156., 84.),
            Self::Actor => vec2(96., 116.),
            Self::Line => vec2(156., 28.),
            Self::Lifeline | Self::ActorLifeline => vec2(140., 320.),
            Self::Activation => vec2(12., 80.),
            Self::Frame => vec2(280., 160.),
            Self::Section => vec2(280., 24.),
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
            Self::Lifeline | Self::ActorLifeline => {
                let head = y + self.head_height(r);
                vec![q(0., 0.), q(1., 0.), p(x + w, head), p(x, head)]
            }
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
            Self::Cloud => vec![
                q(0.18, 0.22),
                q(0.38, 0.04),
                q(0.64, 0.04),
                q(0.84, 0.22),
                q(0.98, 0.48),
                q(0.98, 0.72),
                q(0.86, 0.94),
                q(0.14, 0.94),
                q(0.02, 0.72),
                q(0.02, 0.48),
            ],
            Self::Document => vec![
                q(0., 0.),
                q(1., 0.),
                q(1., 0.82),
                q(0.75, 0.94),
                q(0.42, 1.),
                q(0.16, 0.96),
                q(0., 0.88),
            ],
            Self::Round | Self::Terminal | Self::Actor => {
                let a = if self == Self::Actor {
                    r.height().min(r.width()) * 0.14
                } else {
                    self.radius(r)
                };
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
            Self::Line if r.height() > r.width() => vec![vec![q(0.5, 0.), q(0.5, 1.)]],
            Self::Line => vec![vec![q(0., 0.5), q(1., 0.5)]],
            Self::Step => vec![
                vec![q(0.08, 0.), q(0.08, 1.)],
                vec![q(0.92, 0.), q(0.92, 1.)],
            ],
            Self::Section => vec![vec![q(0., 0.), q(1., 0.)]],
            Self::Lifeline | Self::ActorLifeline => {
                let h = self.head_height(r);
                let cx = r.center().x;
                let mut out = vec![vec![p(cx, r.min.y + h), p(cx, r.max.y)]];
                if self == Self::ActorLifeline {
                    // Stick figure in the upper part of the head, above the name.
                    let u = h / 64.;
                    let at = |dx: f32, dy: f32| p(cx + dx * u, r.min.y + dy * u);
                    out.push(
                        (0..=16)
                            .map(|i| {
                                let t = i as f32 * std::f32::consts::TAU / 16.;
                                at(5. * t.cos(), 10. + 5. * t.sin())
                            })
                            .collect(),
                    );
                    out.push(vec![at(0., 15.), at(0., 28.)]);
                    out.push(vec![at(-9., 19.), at(9., 19.)]);
                    out.push(vec![at(-7., 38.), at(0., 28.), at(7., 38.)]);
                }
                out
            }
            Self::Container => {
                let h = (r.height() * 0.22).min(34.);
                vec![vec![p(r.min.x, r.min.y + h), p(r.max.x, r.min.y + h)]]
            }
            Self::Class => vec![
                vec![q(0., 0.28), q(1., 0.28)],
                vec![q(0., 0.64), q(1., 0.64)],
            ],
            Self::Actor => {
                let head: Vec<Pos2> = (0..=16)
                    .map(|i| {
                        let t = i as f32 * std::f32::consts::TAU / 16.;
                        q(0.5 + 0.13 * t.cos(), 0.22 + 0.11 * t.sin())
                    })
                    .collect();
                vec![
                    head,
                    vec![q(0.5, 0.33), q(0.5, 0.56)],
                    vec![q(0.28, 0.42), q(0.72, 0.42)],
                    vec![q(0.32, 0.72), q(0.5, 0.56), q(0.68, 0.72)],
                ]
            }
            _ => vec![],
        }
    }
    pub fn text_center(self, r: Rect) -> Pos2 {
        match self {
            Self::Container => {
                let h = (r.height() * 0.22).min(34.);
                p(r.center().x, r.min.y + h * 0.5)
            }
            Self::Store => r.center() + vec2(0., r.height() * 0.075),
            Self::Triangle => r.center() + vec2(-r.width() * 0.15, 0.),
            Self::Class => r.center() + vec2(0., -r.height() * 0.36),
            Self::Actor => r.center() + vec2(0., r.height() * 0.35),
            Self::Lifeline => p(r.center().x, r.min.y + self.head_height(r) * 0.5),
            Self::ActorLifeline => p(r.center().x, r.min.y + self.head_height(r) * 0.8),
            Self::Frame => p(r.center().x, r.min.y + (r.height() * 0.5).min(14.)),
            _ => r.center(),
        }
    }
}
/// Placement along one axis. `Middle` is LinkCraft's own default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Middle,
    /// Left or top.
    Start,
    /// Right or bottom.
    End,
}

/// Which side of the shape its label is written on. Below is
/// [`Node::label_below`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelSide {
    #[default]
    Inside,
    Above,
    Left,
    Right,
}

/// Title band of a container as draw.io draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    /// Height of the band, or its width when `left`. Zero draws no band.
    pub size: f32,
    /// The band runs down the left side with its title turned.
    pub left: bool,
    /// Fill below the band; draw.io leaves it empty unless told otherwise.
    pub body: Option<u32>,
}

/// Styling draw.io files use beyond LinkCraft's own look, which is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub no_fill: bool,
    pub no_stroke: bool,
    pub dashed: bool,
    pub italic: bool,
    pub nowrap: bool,
    pub align: Place,
    pub valign: Place,
    pub side: LabelSide,
    /// Space kept free around the label: left, top, right, bottom.
    pub inset: [f32; 4],
    pub lane: Option<Lane>,
    /// Only the strokes inside the shape, such as a stick figure without a card.
    pub bare: bool,
    /// The label inside the shape is turned to read upwards.
    pub sideways: bool,
    /// Sides of a box left without a line: 1 top, 2 left, 4 bottom, 8 right.
    pub open_sides: u8,
    /// Quarter turns clockwise.
    pub turn: u8,
    /// Corner radius that replaces the shape's own.
    pub radius: Option<f32>,
}

/// Where a label goes: an anchor point, how the text sits on it, and whether it
/// is turned to read upwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelSpot {
    pub at: Pos2,
    pub align: Place,
    pub valign: Place,
    pub turned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: Id,
    pub parent: Option<Id>,
    pub kind: Kind,
    pub rect: Rect,
    pub text: String,
    pub fill: u32,
    pub stroke: u32,
    pub ink: u32,
    pub size: f32,
    pub bold: bool,
    pub width: f32,
    pub label_below: bool,
    pub look: Look,
    /// Cloud service this shape stands for, see [`crate::cloud`]. Usually empty.
    pub icon: String,
    /// Stable textual identifier (e.g. the Mermaid node key) used to match nodes
    /// across text round-trips. Empty when the node has no external name.
    pub key: String,
    /// What of a repository this shape stands for, when it was drawn from one; see
    /// [`crate::repo_marks`]. Empty for everything drawn by hand.
    pub mark: String,
}
impl Node {
    pub fn new(id: Id, kind: Kind, pos: Pos2, color: usize) -> Self {
        let (fill, stroke) = COLORS[color];
        Self {
            id,
            parent: None,
            kind,
            rect: Rect::from_center_size(pos, kind.size()),
            text: kind.default_text().to_owned(),
            fill,
            stroke,
            ink: INK,
            size: 16.,
            bold: false,
            width: 1.6,
            label_below: false,
            look: Look::default(),
            icon: String::new(),
            key: String::new(),
            mark: String::new(),
        }
    }
    /// Whether the label is written under the shape.
    pub fn below(&self) -> bool {
        self.label_below || (self.look.bare && self.kind == Kind::Actor)
    }
    /// Drawn as the tile of a cloud service instead of its own shape.
    pub fn is_icon(&self) -> bool {
        !self.icon.is_empty()
    }
    /// Points of a shape drawn in the turned box, brought back into place.
    fn turned(&self, points: impl Fn(Rect) -> Vec<Vec<Pos2>>) -> Vec<Vec<Pos2>> {
        let (r, turn) = (self.rect, self.look.turn % 4);
        if turn == 0 {
            return points(r);
        }
        let c = r.center();
        let size = if turn % 2 == 1 {
            vec2(r.height(), r.width())
        } else {
            r.size()
        };
        let mut out = points(Rect::from_center_size(c, size));
        for v in out.iter_mut().flatten() {
            let d = *v - c;
            *v = c + match turn {
                1 => vec2(-d.y, d.x),
                2 => -d,
                _ => vec2(d.y, -d.x),
            };
        }
        out
    }
    /// A plain box: no title band and no shape of its own.
    pub fn boxy(&self) -> bool {
        if self.is_icon() {
            return false;
        }
        match self.kind {
            Kind::Process | Kind::Round => true,
            Kind::Container => self.look.lane.is_some() && self.band().is_none(),
            _ => false,
        }
    }
    /// The outline this node is drawn, hit and connected with.
    pub fn outline(&self) -> Vec<Pos2> {
        if self.is_icon() {
            let side = self.rect.width().min(self.rect.height());
            return round_rect(self.rect, side * 0.1);
        }
        if let Some(a) = self
            .look
            .radius
            .filter(|_| self.boxy() && self.kind != Kind::Process)
        {
            let half = self.rect.width().min(self.rect.height()) / 2.;
            return round_rect(self.rect, a.clamp(0., half));
        }
        self.turned(|r| vec![self.kind.outline(r)]).remove(0)
    }
    /// Lines along the box when some of its sides are left open.
    pub fn sides(&self) -> Option<Vec<Vec<Pos2>>> {
        if self.look.open_sides & 15 == 0 || !self.boxy() || self.kind == Kind::Round {
            return None;
        }
        let r = self.rect;
        let all = [
            (r.left_top(), r.right_top()),
            (r.left_top(), r.left_bottom()),
            (r.left_bottom(), r.right_bottom()),
            (r.right_top(), r.right_bottom()),
        ];
        Some(
            all.iter()
                .enumerate()
                .filter(|(i, _)| self.look.open_sides & (1 << i) == 0)
                .map(|(_, (a, b))| vec![*a, *b])
                .collect(),
        )
    }
    /// Whether an outline is drawn at all; lines and dividers have none.
    pub fn outlined(&self) -> bool {
        self.is_icon() || !self.look.bare && !matches!(self.kind, Kind::Line | Kind::Section)
    }
    /// Strokes inside the outline. A draw.io container has its own title band.
    pub fn details(&self) -> Vec<Vec<Pos2>> {
        if self.is_icon() {
            return vec![];
        }
        if self.look.bare && self.kind == Kind::Actor {
            return stick_figure(self.rect);
        }
        let Some(lane) = self.look.lane.filter(|_| self.kind == Kind::Container) else {
            return self.turned(|r| self.kind.details(r));
        };
        let r = self.rect;
        match self.band() {
            Some(b) if lane.left => vec![vec![b.right_top(), b.right_bottom()]],
            Some(b) => vec![vec![p(r.min.x, b.max.y), p(r.max.x, b.max.y)]],
            None => vec![],
        }
    }
    /// The filled title band of a draw.io container, if it has one.
    pub fn band(&self) -> Option<Rect> {
        let lane = self
            .look
            .lane
            .filter(|l| self.kind == Kind::Container && l.size > 0.)?;
        let mut b = self.rect;
        if lane.left {
            b.max.x = b.max.x.min(b.min.x + lane.size);
        } else {
            b.max.y = b.max.y.min(b.min.y + lane.size);
        }
        Some(b)
    }
    /// Colour inside the outline, or `None` when nothing is painted there.
    pub fn body_fill(&self) -> Option<u32> {
        match self
            .look
            .lane
            .filter(|l| l.size > 0. && self.kind == Kind::Container)
        {
            Some(lane) => lane.body,
            None => (!self.look.no_fill).then_some(self.fill),
        }
    }
    pub fn label_spot(&self) -> LabelSpot {
        let r = self.rect;
        let c = r.center();
        let look = &self.look;
        let spot = |at, align, valign| LabelSpot {
            at,
            align,
            valign,
            turned: false,
        };
        if self.below() {
            return spot(p(c.x, r.max.y + 4.), Place::Middle, Place::Start);
        }
        match look.side {
            LabelSide::Above => return spot(p(c.x, r.min.y - 4.), Place::Middle, Place::End),
            LabelSide::Left => return spot(p(r.min.x - 4., c.y), Place::End, Place::Middle),
            LabelSide::Right => return spot(p(r.max.x + 4., c.y), Place::Start, Place::Middle),
            LabelSide::Inside => {}
        }
        let band = self.band();
        if let (Some(b), Some(Lane { left: true, .. })) = (band, look.lane) {
            return LabelSpot {
                turned: true,
                ..spot(b.center(), Place::Middle, Place::Middle)
            };
        }
        if look.sideways && band.is_none() {
            return LabelSpot {
                turned: true,
                ..spot(c, Place::Middle, Place::Middle)
            };
        }
        let headless = self.kind == Kind::Container && look.lane.is_some();
        let area = band.unwrap_or(r);
        let middle = if headless
            || self.is_icon()
            || !look.turn.is_multiple_of(4)
            || look.radius.is_some()
        {
            area.center()
        } else {
            self.kind.text_center(r)
        };
        let [left, top, right, bottom] = look.inset;
        let valign = if band.is_some() {
            Place::Middle
        } else {
            look.valign
        };
        spot(
            p(
                match look.align {
                    Place::Middle => middle.x + (left - right) / 2.,
                    Place::Start => area.min.x + left,
                    Place::End => area.max.x - right,
                },
                match valign {
                    Place::Middle => middle.y + (top - bottom) / 2.,
                    Place::Start => area.min.y + top,
                    Place::End => area.max.y - bottom,
                },
            ),
            look.align,
            valign,
        )
    }
    /// A `rect` sequence block is only a coloured background; its label is the colour.
    pub fn label_hidden(&self) -> bool {
        self.kind == Kind::Frame && self.text.split_whitespace().next() == Some("rect")
    }
    pub fn text_anchor(&self) -> Pos2 {
        if self.below() {
            p(self.rect.center().x, self.rect.max.y + 12.)
        } else {
            self.kind.text_center(self.rect)
        }
    }
    pub fn contains(&self, pos: Pos2) -> bool {
        if !self.rect.contains(pos) {
            return false;
        }
        match self.kind {
            // The space beside a life line stays free for messages.
            Kind::Lifeline | Kind::ActorLifeline => {
                return pos.y <= self.rect.min.y + self.kind.head_height(self.rect)
                    || (pos.x - self.rect.center().x).abs() <= 6.;
            }
            // A block is grabbed by its border or title, not by what it encloses.
            Kind::Frame => {
                return !self.rect.shrink(6.).contains(pos) || pos.y <= self.rect.min.y + 26.;
            }
            _ => {}
        }
        let points = self.outline();
        let inside = segments(&points).all(|(a, b)| cross(b - a, pos - a) >= -0.001);
        inside
    }
    pub fn anchor(&self, toward: Pos2) -> Pos2 {
        let c = self.rect.center();
        if self.kind.is_lifeline() {
            let head = self.rect.min.y + self.kind.head_height(self.rect);
            let y = toward.y.clamp(self.rect.min.y, self.rect.max.y);
            return if y > head {
                p(c.x, y)
            } else if toward.x < c.x {
                p(self.rect.min.x, y)
            } else {
                p(self.rect.max.x, y)
            };
        }
        let d = (toward - c).normalized();
        let points = self.outline();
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

/// Marker drawn at one end of a connector. `Auto` keeps the plain arrow that
/// `Link::start_arrow` / `Link::arrow` switch on and off; the other variants are
/// UML class relations and ER (crow's foot) cardinalities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Head {
    #[default]
    Auto,
    /// Hollow triangle: inheritance / realization.
    Triangle,
    /// Hollow diamond: aggregation.
    Diamond,
    /// Filled diamond: composition.
    FilledDiamond,
    /// ER `||`: exactly one.
    One,
    /// ER `|o` / `o|`: zero or one.
    ZeroOrOne,
    /// ER `}|` / `|{`: one or more.
    OneOrMany,
    /// ER `}o` / `o{`: zero or more.
    ZeroOrMany,
    /// Cross: a lost message.
    Cross,
    /// Open arrow: an asynchronous message.
    Open,
}

pub const HEADS: [Head; 10] = [
    Head::Auto,
    Head::Triangle,
    Head::Diamond,
    Head::FilledDiamond,
    Head::One,
    Head::ZeroOrOne,
    Head::OneOrMany,
    Head::ZeroOrMany,
    Head::Cross,
    Head::Open,
];

impl Head {
    pub fn as_str(self) -> &'static str {
        match self {
            Head::Auto => "auto",
            Head::Triangle => "triangle",
            Head::Diamond => "diamond",
            Head::FilledDiamond => "filledDiamond",
            Head::One => "one",
            Head::ZeroOrOne => "zeroOrOne",
            Head::OneOrMany => "oneOrMany",
            Head::ZeroOrMany => "zeroOrMany",
            Head::Cross => "cross",
            Head::Open => "open",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        HEADS
            .into_iter()
            .find(|h| h.as_str().eq_ignore_ascii_case(s))
    }
    pub fn is_er(self) -> bool {
        matches!(
            self,
            Head::One | Head::ZeroOrOne | Head::OneOrMany | Head::ZeroOrMany
        )
    }
    pub fn is_uml(self) -> bool {
        matches!(self, Head::Triangle | Head::Diamond | Head::FilledDiamond)
    }
}

/// One stroke of an end marker: points, whether it is closed, and its fill
/// (`Some(true)` filled with the line colour, `Some(false)` filled white).
pub struct MarkPart {
    pub pts: Vec<Pos2>,
    pub closed: bool,
    pub fill: Option<bool>,
}

/// Geometry of `head` at `tip`, for a line arriving from `from`. `Auto` gives
/// nothing; callers draw their plain arrow for it.
pub fn head_marks(head: Head, tip: Pos2, from: Pos2) -> Vec<MarkPart> {
    let d = (tip - from).normalized();
    if !d.x.is_finite() || !d.y.is_finite() || d == Vec2::ZERO {
        return vec![];
    }
    let n = vec2(-d.y, d.x);
    let at = |back: f32, side: f32| tip - d * back + n * side;
    let bar = |back: f32| MarkPart {
        pts: vec![at(back, 7.), at(back, -7.)],
        closed: false,
        fill: None,
    };
    let circle = |back: f32| MarkPart {
        pts: (0..12)
            .map(|i| {
                let t = i as f32 * std::f32::consts::TAU / 12.;
                tip - d * back + vec2(t.cos(), t.sin()) * 4.5
            })
            .collect(),
        closed: true,
        fill: Some(false),
    };
    let crow = MarkPart {
        pts: vec![at(0., 7.), at(12., 0.), at(0., -7.)],
        closed: false,
        fill: None,
    };
    let foot = MarkPart {
        pts: vec![at(0., 0.), at(12., 0.)],
        closed: false,
        fill: None,
    };
    match head {
        Head::Auto => vec![],
        Head::Triangle => vec![MarkPart {
            pts: vec![tip, at(14., 8.), at(14., -8.)],
            closed: true,
            fill: Some(false),
        }],
        Head::Diamond | Head::FilledDiamond => vec![MarkPart {
            pts: vec![tip, at(9., 6.), at(18., 0.), at(9., -6.)],
            closed: true,
            fill: Some(head == Head::FilledDiamond),
        }],
        Head::One => vec![bar(6.), bar(11.)],
        Head::ZeroOrOne => vec![bar(6.), circle(15.)],
        Head::OneOrMany => vec![crow, foot, bar(16.)],
        Head::ZeroOrMany => vec![crow, foot, circle(19.)],
        Head::Cross => [(13., 3.), (3., 13.)]
            .map(|(a, b)| MarkPart {
                pts: vec![at(a, 5.), at(b, -5.)],
                closed: false,
                fill: None,
            })
            .into(),
        Head::Open => vec![MarkPart {
            pts: vec![at(10., 5.), tip, at(10., -5.)],
            closed: false,
            fill: None,
        }],
    }
}

/// Where to write a multiplicity label (`"1"`, `"*"`) next to a line end.
pub fn end_label_at(tip: Pos2, from: Pos2) -> Pos2 {
    let d = (tip - from).normalized();
    if !d.x.is_finite() || !d.y.is_finite() {
        return tip;
    }
    tip - d * 24. + vec2(-d.y, d.x) * 12.
}

/// Text layout of a UML class / ER entity whose label has member lines:
/// title line(s) centred in a header, then attributes, then methods.
pub struct ClassLayout {
    pub title: Vec<String>,
    pub attrs: Vec<String>,
    pub methods: Vec<String>,
    pub line_h: f32,
    pub header_h: f32,
    /// Y of the divider under the header, and under the attributes (if methods follow).
    pub dividers: Vec<f32>,
}

/// A member is a method when it has parentheses before any `:`, so
/// `+eat(food: Food) bool` is a method and ER `name: varchar(255)` is not.
pub fn is_method(line: &str) -> bool {
    match line.find('(') {
        Some(i) => !line[..i].contains(':') && line[i..].contains(')'),
        None => false,
    }
}

/// `None` for a plain one-line class box, which keeps the classic three-band look.
pub fn class_layout(n: &Node) -> Option<ClassLayout> {
    if n.kind != Kind::Class || !n.text.contains('\n') {
        return None;
    }
    let mut lines = n.text.lines();
    let mut title = Vec::new();
    for l in lines.by_ref() {
        title.push(l.to_string());
        if !l.trim_start().starts_with("<<") {
            break;
        }
    }
    let (methods, attrs): (Vec<String>, Vec<String>) = lines
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .partition(|l| is_method(l));
    let line_h = n.size * 1.3;
    let header_h = title.len() as f32 * line_h + 12.;
    let mut dividers = vec![n.rect.min.y + header_h];
    if !methods.is_empty() {
        dividers.push(n.rect.min.y + header_h + attrs.len().max(1) as f32 * line_h + 8.);
    }
    Some(ClassLayout {
        title,
        attrs,
        methods,
        line_h,
        header_h,
        dividers,
    })
}

/// Size that fits a class / entity label laid out by [`class_layout`].
pub fn class_size(text: &str, font: f32) -> Vec2 {
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(4) as f32;
    let mut lines = text.lines();
    let mut title = 0;
    for l in lines.by_ref() {
        title += 1;
        if !l.trim_start().starts_with("<<") {
            break;
        }
    }
    let (methods, attrs) = lines
        .filter(|l| !l.trim().is_empty())
        .fold(
            (0, 0),
            |(m, a), l| if is_method(l) { (m + 1, a) } else { (m, a + 1) },
        );
    let line_h = font * 1.3;
    let mut h = title as f32 * line_h + 12. + attrs.max(1) as f32 * line_h + 10.;
    if methods > 0 {
        h += 12. + methods as f32 * line_h;
    }
    vec2((longest * font * 0.6 + 28.).clamp(120., 600.), h)
}

/// How one end of a connector is attached.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum End {
    /// Meets the outline of the shape wherever is shortest.
    #[default]
    Auto,
    /// A fixed place on the shape, as a fraction of its size plus an offset.
    /// `snap` moves it to the outline.
    Port { at: Vec2, offset: Vec2, snap: bool },
    /// Attached to nothing; `Link::from` / `Link::to` is then 0.
    Free(Pos2),
}

/// Where a connector's label is, measured from the middle of its path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LabelAt {
    /// -1 at the start of the path, 1 at its end.
    pub along: f32,
    /// Distance beside the path.
    pub across: f32,
    pub offset: Vec2,
}

/// Text style of a connector label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkFont {
    pub size: f32,
    pub bold: bool,
    pub ink: u32,
}
impl Default for LinkFont {
    fn default() -> Self {
        Self {
            size: 14.,
            bold: true,
            ink: INK,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub id: Id,
    pub from: Id,
    pub to: Id,
    pub text: String,
    pub elbow: bool,
    pub start_arrow: bool,
    pub arrow: bool,
    pub dashed: bool,
    pub color: u32,
    pub width: f32,
    pub waypoints: Vec<Pos2>,
    /// Markers at the start and end. Non-`Auto` values replace the plain arrow.
    pub heads: [Head; 2],
    /// Multiplicity text near the start and end (UML `"1" --> "*"`).
    pub end_labels: [String; 2],
    pub ends: [End; 2],
    pub font: LinkFont,
    pub label_at: LabelAt,
    /// Drawn from a repository, not by hand; see [`crate::repo_marks`].
    pub mark: bool,
}
impl Link {
    pub fn new(id: Id, from: Id, to: Id) -> Self {
        Self {
            id,
            from,
            to,
            text: String::new(),
            elbow: true,
            start_arrow: false,
            arrow: true,
            dashed: false,
            color: LINE,
            width: 1.8,
            waypoints: vec![],
            heads: [Head::Auto; 2],
            end_labels: [String::new(), String::new()],
            ends: [End::Auto; 2],
            font: LinkFont::default(),
            label_at: LabelAt::default(),
            mark: false,
        }
    }
    /// Centre of the label on this link's path.
    pub fn label_point(&self, path: &[Pos2]) -> Pos2 {
        let at = self.label_at;
        if at == LabelAt::default() || path.len() < 2 {
            return midpoint(path);
        }
        let total: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut rest = total * (at.along / 2. + 0.5);
        let last = path.len() - 2;
        for (i, w) in path.windows(2).enumerate() {
            let d = w[0].distance(w[1]);
            if rest <= d || i == last {
                let dir = (w[1] - w[0]).normalized();
                return w[0] + dir * rest + vec2(dir.y, -dir.x) * at.across + at.offset;
            }
            rest -= d;
        }
        midpoint(path)
    }
    /// Whether this link goes along when `ids` are copied: every attached end is
    /// on one of them, and at least one end is attached or the link is among them.
    pub fn joins(&self, ids: &[Id]) -> bool {
        let held = |id: Id, end: End| matches!(end, End::Free(_)) || ids.contains(&id);
        let loose = self.ends.iter().all(|e| matches!(e, End::Free(_)));
        held(self.from, self.ends[0])
            && held(self.to, self.ends[1])
            && (!loose || ids.contains(&self.id))
    }
    pub fn path(&self, sheet: &Sheet) -> Vec<Pos2> {
        if self.ends != [End::Auto; 2] {
            return crate::connector::pinned_path(self, sheet);
        }
        let (Some(a), Some(b)) = (sheet.node(self.from), sheet.node(self.to)) else {
            return vec![];
        };
        if let Some(path) = crate::sequence::message_path(self, sheet) {
            return path;
        }
        if !self.waypoints.is_empty() {
            let mut v = Vec::with_capacity(self.waypoints.len() + 2);
            // A right-angled connector meets the shape squarely when it can.
            let meet = |n: &Node, p: Pos2| {
                self.elbow
                    .then(|| crate::connector::square_anchor(n, p))
                    .flatten()
                    .unwrap_or_else(|| n.anchor(p))
            };
            v.push(meet(a, self.waypoints[0]));
            v.extend_from_slice(&self.waypoints);
            v.push(meet(b, self.waypoints[self.waypoints.len() - 1]));
            return v;
        }
        let default = default_elbow(a, b, self.elbow);
        if !self.elbow || !path_hits_obstacle(&default, sheet, self.from, self.to) {
            return default;
        }
        route_orthogonal(a, b, sheet).unwrap_or(default)
    }
}
fn default_elbow(a: &Node, b: &Node, elbow: bool) -> Vec<Pos2> {
    let (x, y) = (a.rect.center(), b.rect.center());
    let dx = (x.x - y.x).abs();
    let dy = (x.y - y.y).abs();
    if !elbow || dx < 0.1 || dy < 0.1 {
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
fn seg_hits_rect(a: Pos2, b: Pos2, r: Rect) -> bool {
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    if max_x < r.min.x || min_x > r.max.x || max_y < r.min.y || min_y > r.max.y {
        return false;
    }
    if (a.x - b.x).abs() < 0.01 || (a.y - b.y).abs() < 0.01 {
        return true;
    }
    r.contains(a) || r.contains(b) || {
        let corners = [
            (r.left_top(), r.right_top()),
            (r.right_top(), r.right_bottom()),
            (r.right_bottom(), r.left_bottom()),
            (r.left_bottom(), r.left_top()),
        ];
        corners.into_iter().any(|(c, d)| segs_intersect(a, b, c, d))
    }
}
fn segs_intersect(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let ab = b - a;
    let cd = d - c;
    let denom = cross(ab, cd);
    if denom.abs() < 1e-6 {
        return false;
    }
    let ac = c - a;
    let t = cross(ac, cd) / denom;
    let u = cross(ac, ab) / denom;
    (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
}
fn is_enclosing(n: &Node, sheet: &Sheet, from: Id, to: Id) -> bool {
    sheet.is_ancestor(n.id, from) || sheet.is_ancestor(n.id, to)
}
fn path_hits_obstacle(pts: &[Pos2], sheet: &Sheet, from: Id, to: Id) -> bool {
    sheet.nodes.iter().any(|n| {
        if n.id == from || n.id == to || is_enclosing(n, sheet, from, to) {
            return false;
        }
        let box_r = n.rect.expand(6.);
        pts.windows(2).any(|w| seg_hits_rect(w[0], w[1], box_r))
    })
}
fn dedup_coords(mut vals: Vec<f32>) -> Vec<f32> {
    vals.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<f32> = Vec::with_capacity(vals.len());
    for v in vals {
        if out.last().is_none_or(|prev| (v - *prev).abs() > 1.0) {
            out.push(v);
        }
    }
    out
}
fn route_orthogonal(a: &Node, b: &Node, sheet: &Sheet) -> Option<Vec<Pos2>> {
    use std::cmp::Ordering;
    use std::collections::BinaryHeap;

    let obstacles: Vec<Rect> = sheet
        .nodes
        .iter()
        .filter(|n| n.id != a.id && n.id != b.id && !is_enclosing(n, sheet, a.id, b.id))
        .map(|n| n.rect.expand(8.))
        .collect();
    let pad = 20.;
    let mut xs = vec![
        a.rect.center().x,
        b.rect.center().x,
        a.rect.min.x - pad,
        a.rect.max.x + pad,
        b.rect.min.x - pad,
        b.rect.max.x + pad,
    ];
    let mut ys = vec![
        a.rect.center().y,
        b.rect.center().y,
        a.rect.min.y - pad,
        a.rect.max.y + pad,
        b.rect.min.y - pad,
        b.rect.max.y + pad,
    ];
    let region = a.rect.union(b.rect).expand(160.);
    for r in &obstacles {
        if r.intersects(region) {
            xs.push(r.min.x - 12.);
            xs.push(r.max.x + 12.);
            ys.push(r.min.y - 12.);
            ys.push(r.max.y + 12.);
        }
    }
    let xs = dedup_coords(xs);
    let ys = dedup_coords(ys);
    let (w, h) = (xs.len(), ys.len());
    if w * h > 4096 {
        return None;
    }

    let nearest = |val: f32, arr: &[f32]| -> usize {
        arr.iter()
            .enumerate()
            .min_by(|(_, u), (_, v)| (**u - val).abs().total_cmp(&(**v - val).abs()))
            .map(|(i, _)| i)
            .unwrap_or(0)
    };
    let port_candidates = |n: &Node| -> Vec<(usize, usize)> {
        let c = n.rect.center();
        let pts = [
            p(n.rect.max.x + pad, c.y),
            p(n.rect.min.x - pad, c.y),
            p(c.x, n.rect.max.y + pad),
            p(c.x, n.rect.min.y - pad),
        ];
        pts.into_iter()
            .map(|pt| (nearest(pt.x, &xs), nearest(pt.y, &ys)))
            .filter(|&(ix, iy)| {
                let pt = p(xs[ix], ys[iy]);
                !obstacles.iter().any(|r| r.contains(pt))
            })
            .collect()
    };
    let starts = port_candidates(a);
    let goals = port_candidates(b);
    if starts.is_empty() || goals.is_empty() {
        return None;
    }

    let a_box = a.rect.expand(4.);
    let b_box = b.rect.expand(4.);
    let blocked = |u: Pos2, v: Pos2| -> bool {
        obstacles.iter().any(|r| seg_hits_rect(u, v, *r))
            || seg_hits_rect(u, v, a_box)
            || seg_hits_rect(u, v, b_box)
    };

    #[derive(Clone, Copy)]
    struct State {
        cost: f32,
        node: usize,
    }
    impl PartialEq for State {
        fn eq(&self, other: &Self) -> bool {
            self.cost.to_bits() == other.cost.to_bits() && self.node == other.node
        }
    }
    impl Eq for State {}
    impl Ord for State {
        fn cmp(&self, other: &Self) -> Ordering {
            other
                .cost
                .total_cmp(&self.cost)
                .then_with(|| self.node.cmp(&other.node))
        }
    }
    impl PartialOrd for State {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    let idx = |ix: usize, iy: usize, dir: usize| -> usize { ((iy * w) + ix) * 2 + dir };
    let total = w * h * 2;
    let mut dist = vec![f32::INFINITY; total];
    let mut prev = vec![usize::MAX; total];
    let mut heap = BinaryHeap::new();
    for &(ix, iy) in &starts {
        let pt = p(xs[ix], ys[iy]);
        let entry_cost = a.anchor(pt).distance(pt);
        for dir in 0..2 {
            let s = idx(ix, iy, dir);
            if entry_cost < dist[s] {
                dist[s] = entry_cost;
                heap.push(State {
                    cost: entry_cost,
                    node: s,
                });
            }
        }
    }

    let mut best_goal = None;
    let mut best_cost = f32::INFINITY;
    while let Some(State { cost, node }) = heap.pop() {
        if cost > dist[node] || cost >= best_cost {
            continue;
        }
        let dir = node % 2;
        let cell = node / 2;
        let ix = cell % w;
        let iy = cell / w;
        let cur = p(xs[ix], ys[iy]);

        if goals.contains(&(ix, iy)) {
            let exit_cost = cur.distance(b.anchor(cur));
            if cost + exit_cost < best_cost {
                best_cost = cost + exit_cost;
                best_goal = Some(node);
            }
            continue;
        }

        let neighbors: [(Option<usize>, Option<usize>, usize); 4] = [
            (ix.checked_sub(1), Some(iy), 0),
            ((ix + 1 < w).then_some(ix + 1), Some(iy), 0),
            (Some(ix), iy.checked_sub(1), 1),
            (Some(ix), (iy + 1 < h).then_some(iy + 1), 1),
        ];
        for (nx, ny, ndir) in neighbors {
            let (Some(nx), Some(ny)) = (nx, ny) else {
                continue;
            };
            let next_pt = p(xs[nx], ys[ny]);
            if blocked(cur, next_pt) {
                continue;
            }
            let bend = if ndir == dir { 0. } else { 28. };
            let next_cost = cost + cur.distance(next_pt) + bend;
            let next_node = idx(nx, ny, ndir);
            if next_cost < dist[next_node] {
                dist[next_node] = next_cost;
                prev[next_node] = node;
                heap.push(State {
                    cost: next_cost,
                    node: next_node,
                });
            }
        }
    }

    let mut cur = best_goal?;
    let mut raw = vec![];
    while cur != usize::MAX {
        let cell = cur / 2;
        raw.push(p(xs[cell % w], ys[cell / w]));
        cur = prev[cur];
    }
    raw.reverse();
    let mut pts = Vec::with_capacity(raw.len() + 2);
    pts.push(a.anchor(raw[0]));
    pts.extend(raw);
    pts.push(b.anchor(*pts.last().unwrap()));

    let mut clean: Vec<Pos2> = Vec::with_capacity(pts.len());
    for pt in pts {
        if clean.len() >= 2 {
            let p1 = clean[clean.len() - 2];
            let p2 = clean[clean.len() - 1];
            if ((p1.x - p2.x).abs() < 0.05 && (p2.x - pt.x).abs() < 0.05)
                || ((p1.y - p2.y).abs() < 0.05 && (p2.y - pt.y).abs() < 0.05)
            {
                clean.pop();
            }
        }
        clean.push(pt);
    }
    Some(clean)
}
pub fn head(pts: &[Pos2]) -> Vec<Pos2> {
    let tip = pts[pts.len() - 1];
    let d = (tip - pts[pts.len() - 2]).normalized();
    let normal = vec2(-d.y, d.x) * 4.6;
    vec![tip, tip - d * 10. + normal, tip - d * 10. - normal]
}
pub fn start_head(pts: &[Pos2]) -> Vec<Pos2> {
    let tip = pts[0];
    let d = (tip - pts[1]).normalized();
    let normal = vec2(-d.y, d.x) * 4.6;
    vec![tip, tip - d * 10. + normal, tip - d * 10. - normal]
}
/// Clockwise box with round corners.
fn round_rect(r: Rect, a: f32) -> Vec<Pos2> {
    use std::f32::consts::FRAC_PI_2;
    let corners = [
        r.right_bottom() + vec2(-a, -a),
        r.left_bottom() + vec2(a, -a),
        r.left_top() + vec2(a, a),
        r.right_top() + vec2(-a, a),
    ];
    let mut pts = vec![];
    for (i, c) in corners.iter().enumerate() {
        for k in 0..=6 {
            let t = (i as f32 + k as f32 / 6.) * FRAC_PI_2;
            pts.push(*c + vec2(t.cos(), t.sin()) * a);
        }
    }
    pts
}
/// draw.io's UML actor: a figure that fills the whole box.
fn stick_figure(r: Rect) -> Vec<Vec<Pos2>> {
    let q = |u: f32, v: f32| p(r.min.x + u * r.width(), r.min.y + v * r.height());
    let head = (0..=16)
        .map(|k| {
            let t = k as f32 / 16. * std::f32::consts::TAU;
            q(0.5 + t.cos() * 0.25, 0.125 + t.sin() * 0.125)
        })
        .collect();
    vec![
        head,
        vec![q(0.5, 0.25), q(0.5, 2. / 3.)],
        vec![q(0., 1. / 3.), q(1., 1. / 3.)],
        vec![q(0., 1.), q(0.5, 2. / 3.), q(1., 1.)],
    ]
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
    /// What was drawn from a repository, if anything was.
    pub repo: Option<Box<crate::repo_marks::Record>>,
}
impl Sheet {
    pub fn blank(name: &str) -> Self {
        Self {
            name: name.into(),
            nodes: vec![],
            links: vec![],
            repo: None,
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
    pub fn children(&self, parent: Id) -> Vec<Id> {
        self.nodes
            .iter()
            .filter(|n| n.parent == Some(parent))
            .map(|n| n.id)
            .collect()
    }
    pub fn descendants(&self, roots: &[Id]) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack: Vec<Id> = roots.to_vec();
        while let Some(id) = stack.pop() {
            if out.contains(&id) {
                continue;
            }
            out.push(id);
            for n in &self.nodes {
                if n.parent == Some(id) && !out.contains(&n.id) {
                    stack.push(n.id);
                }
            }
        }
        out
    }
    pub fn is_ancestor(&self, ancestor: Id, mut node: Id) -> bool {
        for _ in 0..64 {
            let Some(parent) = self.node(node).and_then(|n| n.parent) else {
                return false;
            };
            if parent == ancestor {
                return true;
            }
            node = parent;
        }
        false
    }
    pub fn ensure_parent_order(&mut self) {
        let mut ordered = Vec::with_capacity(self.nodes.len());
        let mut placed = std::collections::HashSet::with_capacity(self.nodes.len());
        let mut remaining: Vec<Node> = std::mem::take(&mut self.nodes);
        let all_ids: std::collections::HashSet<Id> = remaining.iter().map(|n| n.id).collect();
        while !remaining.is_empty() {
            let mut next_remaining = Vec::new();
            let before = ordered.len();
            for n in remaining {
                let ready = match n.parent {
                    Some(pid) if all_ids.contains(&pid) && pid != n.id => placed.contains(&pid),
                    _ => true,
                };
                if ready {
                    placed.insert(n.id);
                    ordered.push(n);
                } else {
                    next_remaining.push(n);
                }
            }
            if ordered.len() == before {
                // Break any unexpected cycle safely.
                ordered.extend(next_remaining);
                break;
            }
            remaining = next_remaining;
        }
        self.nodes = ordered;
    }
    pub fn set_parent(&mut self, child: Id, parent: Option<Id>) -> bool {
        if let Some(pid) = parent {
            if pid == child || self.node(pid).is_none() || self.is_ancestor(child, pid) {
                return false;
            }
        }
        let Some(n) = self.nodes.iter_mut().find(|n| n.id == child) else {
            return false;
        };
        if n.parent == parent {
            return false;
        }
        n.parent = parent;
        self.ensure_parent_order();
        true
    }
    pub fn group_selection(&mut self, ids: &[Id], color: usize) -> Option<Id> {
        let member_ids: Vec<Id> = ids
            .iter()
            .copied()
            .filter(|id| self.node(*id).is_some())
            .collect();
        if member_ids.len() < 2 || self.nodes.len() + self.links.len() >= 3000 {
            return None;
        }
        let all_ids = self.descendants(&member_ids);
        let bounds = self
            .nodes
            .iter()
            .filter(|n| all_ids.contains(&n.id))
            .fold(Rect::NOTHING, |r, n| r.union(n.rect));
        if !bounds.is_finite() {
            return None;
        }
        let top_level: Vec<Id> = member_ids
            .iter()
            .copied()
            .filter(|&id| {
                self.node(id)
                    .and_then(|n| n.parent)
                    .is_none_or(|p| !all_ids.contains(&p))
            })
            .collect();
        let common_parent = top_level
            .first()
            .and_then(|id| self.node(*id).and_then(|n| n.parent))
            .filter(|&p| {
                top_level
                    .iter()
                    .all(|id| self.node(*id).and_then(|n| n.parent) == Some(p))
            });

        let pad_x = 24.;
        let pad_bottom = 24.;
        // Leave enough room above the children for Container's 22% header band.
        let body_h = bounds.height() + pad_bottom + 12.;
        let total_h = (body_h / 0.78).max(bounds.height() + 68.);
        let header_h = total_h - bounds.height() - pad_bottom;
        let rect = Rect::from_min_max(
            p(bounds.min.x - pad_x, bounds.min.y - header_h),
            p(bounds.max.x + pad_x, bounds.max.y + pad_bottom),
        );
        let group_id = self.next();
        let mut container = Node::new(group_id, Kind::Container, rect.center(), color);
        container.rect = rect;
        container.parent = common_parent;
        container.text = "Group".into();
        self.nodes.push(container);
        for n in &mut self.nodes {
            if top_level.contains(&n.id) {
                n.parent = Some(group_id);
            }
        }
        self.ensure_parent_order();
        Some(group_id)
    }
    pub fn ungroup_selection(&mut self, ids: &[Id]) -> Vec<Id> {
        let mut freed = Vec::new();
        let mut remove_containers = Vec::new();
        for &id in ids {
            let kids = self.children(id);
            if !kids.is_empty() {
                let grandparent = self.node(id).and_then(|n| n.parent);
                for n in &mut self.nodes {
                    if n.parent == Some(id) {
                        n.parent = grandparent;
                    }
                }
                freed.extend(kids);
                if self.node(id).is_some_and(|n| n.kind == Kind::Container) {
                    remove_containers.push(id);
                }
            }
        }
        if !remove_containers.is_empty() {
            self.nodes.retain(|n| !remove_containers.contains(&n.id));
            self.links.retain(|e| {
                ![e.id, e.from, e.to]
                    .iter()
                    .any(|k| remove_containers.contains(k))
            });
            return freed;
        }
        if !freed.is_empty() {
            return freed;
        }
        // Otherwise detach selected child nodes from their parent container.
        for n in &mut self.nodes {
            if ids.contains(&n.id) && n.parent.is_some() {
                n.parent = None;
                freed.push(n.id);
            }
        }
        freed
    }
    pub fn remove(&mut self, ids: &[Id]) {
        let all = self.descendants(ids);
        self.nodes.retain(|n| !all.contains(&n.id));
        for n in &mut self.nodes {
            if n.parent.is_some_and(|p| all.contains(&p)) {
                n.parent = None;
            }
        }
        self.links
            .retain(|e| ![e.id, e.from, e.to].iter().any(|k| all.contains(k)));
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
            // A block is grabbed by its border, so its middle belongs to what it encloses.
            assert_eq!(n.contains(p(0., 0.)), k != Kind::Frame, "{k:?}");
            if k == Kind::Frame {
                assert!(n.contains(n.rect.center_top() + vec2(0., 0.5)));
            }
            let edge = n.anchor(p(500., 0.)).x;
            if k.is_lifeline() {
                assert_eq!(edge, 0., "messages meet the line itself");
            } else {
                assert!(edge > k.size().x * 0.25, "{k:?}");
            }
        }
    }
    #[test]
    fn orthogonal_router_avoids_blocking_node() {
        let mut s = Sheet::blank("Route");
        let a = Node::new(2, Kind::Process, p(100., 200.), 1);
        let blocker = Node::new(3, Kind::Process, p(340., 200.), 4);
        let b = Node::new(4, Kind::Process, p(580., 200.), 6);
        let blocker_rect = blocker.rect;
        s.nodes.extend([a, blocker, b]);
        let link = Link::new(5, 2, 4);
        let pts = link.path(&s);
        assert!(pts.len() >= 4, "expected detour bends, got {pts:?}");
        for w in pts.windows(2) {
            assert!(
                !seg_hits_rect(w[0], w[1], blocker_rect),
                "segment {:?} -> {:?} crossed blocker {:?}",
                w[0],
                w[1],
                blocker_rect
            );
        }
    }
    #[test]
    fn manual_waypoints_override_auto_routing() {
        let mut s = Sheet::blank("Waypoints");
        s.nodes.push(Node::new(2, Kind::Process, p(100., 100.), 1));
        s.nodes.push(Node::new(3, Kind::Process, p(400., 100.), 1));
        let mut link = Link::new(4, 2, 3);
        link.waypoints = vec![p(250., 240.)];
        let pts = link.path(&s);
        assert_eq!(pts.len(), 3);
        assert_eq!(pts[1], p(250., 240.));
        assert_eq!(start_head(&pts).len(), 3);
    }
    #[test]
    fn group_ungroup_and_container_routing() {
        let mut s = Sheet::blank("Groups");
        s.nodes.push(Node::new(2, Kind::Process, p(120., 200.), 1));
        s.nodes.push(Node::new(3, Kind::Process, p(360., 200.), 1));
        s.links.push(Link::new(4, 2, 3));

        let gid = s.group_selection(&[2, 3], 0).unwrap();
        assert_eq!(s.node(gid).unwrap().kind, Kind::Container);
        assert_eq!(s.node(2).unwrap().parent, Some(gid));
        assert_eq!(s.node(3).unwrap().parent, Some(gid));
        // Parent must precede its children in draw order.
        let g_pos = s.nodes.iter().position(|n| n.id == gid).unwrap();
        let c_pos = s.nodes.iter().position(|n| n.id == 2).unwrap();
        assert!(g_pos < c_pos);
        // Connector between siblings inside a container should not detour around the container.
        let pts = s.links[0].path(&s);
        assert_eq!(pts.len(), 2);

        // Removing the container removes its descendants too.
        let mut s_del = s.clone();
        s_del.remove(&[gid]);
        assert!(s_del.nodes.is_empty());
        assert!(s_del.links.is_empty());

        // Ungrouping removes the container and keeps children intact.
        let freed = s.ungroup_selection(&[gid]);
        assert_eq!(freed.len(), 2);
        assert!(s.node(gid).is_none());
        assert_eq!(s.node(2).unwrap().parent, None);
        assert_eq!(s.node(3).unwrap().parent, None);
    }
}
