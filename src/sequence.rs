//! Geometry of sequence diagrams.
//!
//! A sequence diagram is an ordinary [`Sheet`]: participants are life lines
//! ([`Kind::Lifeline`] / [`Kind::ActorLifeline`]), messages are links between
//! them whose first waypoint gives their height, and activations, notes and
//! blocks are shapes. Reading the sheet from top to bottom gives the order of
//! events ([`events`]); [`arrange`] is the matching auto-layout.

use crate::model::{Head, Id, Kind, Link, Node, Sheet};
use eframe::egui::{pos2, vec2, Pos2, Rect};
use std::collections::{HashMap, HashSet};

/// How far from a life line an activation bar may sit and still belong to it.
const REACH: f32 = 24.;
const TOP: f32 = 60.;
const LEFT: f32 = 60.;
const NOTE_GAP: f32 = 14.;

/// One step of a sequence diagram, in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    Message(Id),
    Activate(Id),
    Deactivate(Id),
    Note(Id),
    /// A block opens; everything up to its `End` is inside it.
    Frame(Id),
    Section(Id),
    End(Id),
}

impl Event {
    /// The shape or connector it is about.
    pub fn id(&self) -> Id {
        match *self {
            Event::Message(id)
            | Event::Activate(id)
            | Event::Deactivate(id)
            | Event::Note(id)
            | Event::Frame(id)
            | Event::Section(id)
            | Event::End(id) => id,
        }
    }
}

/// Where a note sits relative to the participants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    LeftOf(Id),
    RightOf(Id),
    Over(Id, Id),
}

/// Does a sequence diagram have a place for this shape?
pub fn is_part(k: Kind) -> bool {
    use Kind::{Activation, Frame, Note, Section};
    k.is_lifeline() || matches!(k, Activation | Frame | Section | Note)
}

/// True when every shape and connector has a place in a sequence diagram.
pub fn is_sequence(sheet: &Sheet) -> bool {
    if !sheet.nodes.iter().any(|n| n.kind.is_lifeline()) {
        return false;
    }
    let index = Index::new(sheet);
    sheet.nodes.iter().all(|n| is_part(n.kind))
        && sheet
            .links
            .iter()
            .all(|l| index.owner(l.from).is_some() && index.owner(l.to).is_some())
}

/// `sheet` without the shapes and connectors a sequence diagram has no place for.
pub fn supported(sheet: &Sheet) -> Sheet {
    let mut out = sheet.clone();
    out.nodes.retain(|n| is_part(n.kind));
    let ids: HashSet<Id> = out.nodes.iter().map(|n| n.id).collect();
    for n in &mut out.nodes {
        n.parent = n.parent.filter(|p| ids.contains(p));
    }
    let index = Index::new(&out);
    let joined = |id: Id| index.owner(id).is_some();
    let links: HashSet<Id> = (out.links.iter())
        .filter(|l| joined(l.from) && joined(l.to))
        .map(|l| l.id)
        .collect();
    out.links.retain(|l| links.contains(&l.id));
    out
}

/// Carry over what a sequence diagram has no place for from `old` to `new`, where
/// participants with the same key stand for each other.
pub fn keep_others(old: &Sheet, new: &mut Sheet) {
    if participants(old).is_empty() || participants(new).is_empty() {
        return;
    }
    let by_key: HashMap<&str, Id> = (participants(new).iter())
        .map(|n| (n.key.as_str(), n.id))
        .collect();
    let mut ids: HashMap<Id, Id> = (participants(old).iter())
        .filter_map(|n| Some((n.id, *by_key.get(n.key.as_str())?)))
        .collect();
    let mut next = new.next();
    let mut nodes = Vec::new();
    for n in old.nodes.iter().filter(|n| !is_part(n.kind)) {
        ids.insert(n.id, next);
        let mut n = n.clone();
        n.id = next;
        nodes.push(n);
        next += 1;
    }
    for n in &mut nodes {
        n.parent = n.parent.and_then(|p| ids.get(&p).copied());
    }
    let kept = supported(old);
    for l in old.links.iter().filter(|l| kept.link(l.id).is_none()) {
        if let (Some(a), Some(b)) = (ids.get(&l.from), ids.get(&l.to)) {
            let mut l = l.clone();
            (l.id, l.from, l.to) = (next, *a, *b);
            new.links.push(l);
            next += 1;
        }
    }
    new.nodes.extend(nodes);
}

/// Participants from left to right.
pub fn participants(sheet: &Sheet) -> Vec<&Node> {
    let mut v: Vec<&Node> = sheet
        .nodes
        .iter()
        .filter(|n| n.kind.is_lifeline())
        .collect();
    v.sort_by(|a, b| a.rect.center().x.total_cmp(&b.rect.center().x));
    v
}

fn owner_among<'a>(
    n: &'a Node,
    parent: Option<&'a Node>,
    lifelines: impl Iterator<Item = &'a Node>,
) -> Option<&'a Node> {
    if n.kind.is_lifeline() {
        return Some(n);
    }
    if n.kind != Kind::Activation {
        return None;
    }
    if let Some(p) = parent.filter(|p| p.kind.is_lifeline()) {
        return Some(p);
    }
    let dx = |l: &Node| (l.rect.center().x - n.rect.center().x).abs();
    lifelines
        .filter(|l| dx(l) <= REACH)
        .min_by(|a, b| dx(a).total_cmp(&dx(b)))
}

/// The life line a connector end belongs to: the shape itself, or the life line
/// under an activation bar.
pub fn lifeline_of(sheet: &Sheet, id: Id) -> Option<&Node> {
    let n = sheet.node(id)?;
    if !n.kind.is_lifeline() && n.kind != Kind::Activation {
        return None;
    }
    owner_among(
        n,
        n.parent.and_then(|p| sheet.node(p)),
        sheet.nodes.iter().filter(|l| l.kind.is_lifeline()),
    )
}

/// Node lookup for whole-sheet passes.
struct Index<'a> {
    nodes: HashMap<Id, &'a Node>,
    lifelines: Vec<&'a Node>,
}

impl<'a> Index<'a> {
    fn new(sheet: &'a Sheet) -> Self {
        Self {
            nodes: sheet.nodes.iter().map(|n| (n.id, n)).collect(),
            lifelines: participants(sheet),
        }
    }
    fn owner(&self, id: Id) -> Option<&'a Node> {
        let n = *self.nodes.get(&id)?;
        let parent = n.parent.and_then(|p| self.nodes.get(&p).copied());
        owner_among(n, parent, self.lifelines.iter().copied())
    }
}

/// Height of a message. Without a waypoint it follows the activation bars it
/// joins, or sits just under the heads.
fn message_y(l: &Link, from: &Node, to: &Node, a: &Node, b: &Node) -> f32 {
    if let Some(p) = l.waypoints.first() {
        return p.y;
    }
    match (from.kind, to.kind) {
        (Kind::Activation, Kind::Activation) if to.rect.min.y < from.rect.min.y => {
            from.rect.max.y.min(to.rect.max.y)
        }
        (_, Kind::Activation) => to.rect.min.y,
        (Kind::Activation, _) => from.rect.max.y,
        _ => {
            let head = |n: &Node| n.rect.min.y + n.kind.head_height(n.rect);
            head(a).max(head(b)) + 30.
        }
    }
}

/// Path of a message, or `None` when `link` does not join two life lines.
/// Messages are horizontal and stop at the edge of an activation bar.
pub fn message_path(link: &Link, sheet: &Sheet) -> Option<Vec<Pos2>> {
    let (from, to) = (sheet.node(link.from)?, sheet.node(link.to)?);
    let a = lifeline_of(sheet, link.from)?;
    let b = lifeline_of(sheet, link.to)?;
    let y = message_y(link, from, to, a, b);
    let tip = |l: &Node, y: f32, right: bool| {
        let c = l.rect.center().x;
        let edge = sheet
            .nodes
            .iter()
            .filter(|n| {
                n.kind == Kind::Activation
                    && (n.rect.center().x - c).abs() <= REACH
                    && n.rect.min.y - 0.5 <= y
                    && y <= n.rect.max.y + 0.5
            })
            .map(|n| if right { n.rect.max.x } else { n.rect.min.x });
        pos2(
            if right {
                edge.fold(c, f32::max)
            } else {
                edge.fold(c, f32::min)
            },
            y,
        )
    };
    let (ca, cb) = (a.rect.center().x, b.rect.center().x);
    if a.id == b.id {
        let out = link.waypoints.first().map_or(ca + 60., |p| p.x);
        let y2 = link.waypoints.get(1).map_or(y + 24., |p| p.y).max(y + 8.);
        let right = out >= ca;
        return Some(vec![
            tip(a, y, right),
            pos2(out, y),
            pos2(out, y2),
            tip(a, y2, right),
        ]);
    }
    let right = cb >= ca;
    Some(vec![tip(a, y, right), tip(b, y, !right)])
}

/// Waypoints for a message drawn on the canvas between two life lines, at the
/// height the pointer was released or below the last message. `None` when the
/// ends are not life lines.
pub fn new_message_route(
    sheet: &Sheet,
    from: Id,
    to: Id,
    pointer_y: Option<f32>,
) -> Option<Vec<Pos2>> {
    let a = lifeline_of(sheet, from)?;
    let b = lifeline_of(sheet, to)?;
    let head = |n: &Node| n.rect.min.y + n.kind.head_height(n.rect);
    let first = head(a).max(head(b)) + 20.;
    let last = sheet
        .links
        .iter()
        .filter_map(|l| message_path(l, sheet))
        .map(|p| p[p.len() - 1].y + 40.)
        .fold(first, f32::max);
    let y = pointer_y.filter(|y| *y >= first - 10.).unwrap_or(last);
    Some(vec![pos2(
        (a.rect.center().x + b.rect.center().x) / 2.,
        y.round(),
    )])
}

/// Position in tenths, the precision Mermaid layout comments keep, so a sheet
/// and its text form always read in the same order.
pub fn tenths(v: f32) -> i64 {
    (v * 10.).round() as i64
}

/// Keyword and remaining text of a block label (`alt is sick`).
pub fn block_label(text: &str) -> (&'static str, &str) {
    let text = text.trim();
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    match BLOCKS.iter().find(|b| b.eq_ignore_ascii_case(word)) {
        Some(b) => (b, rest.trim()),
        None => ("opt", text),
    }
}
pub const BLOCKS: [&str; 8] = [
    "loop", "alt", "opt", "par", "par_over", "critical", "break", "rect",
];

/// Keyword that starts a new section inside a block, if it can have any.
pub fn section_word(block: &str) -> Option<&'static str> {
    match block {
        "alt" => Some("else"),
        "par" | "par_over" => Some("and"),
        "critical" => Some("option"),
        _ => None,
    }
}

/// Read the sheet from top to bottom. Blocks always come out properly nested:
/// one that only partly overlaps another is closed early.
pub fn events(sheet: &Sheet) -> Vec<Event> {
    let index = Index::new(sheet);
    let column: HashMap<Id, i64> = index
        .lifelines
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id, i as i64))
        .collect();
    // Positions in twentieths of a pixel so the centre of a note is exact.
    let top = |r: Rect| 2 * tenths(r.min.y);
    let bottom = |r: Rect| 2 * (tenths(r.min.y) + tenths(r.height()));
    let middle = |r: Rect| 2 * tenths(r.min.y) + tenths(r.height());
    // (position, rank, tie-break, event)
    type Row = (i64, u8, [i64; 2], Event);
    let mut rows: Vec<Row> = Vec::new();
    for (i, l) in sheet.links.iter().enumerate() {
        let (Some(a), Some(b)) = (index.owner(l.from), index.owner(l.to)) else {
            continue;
        };
        let y = message_y(l, index.nodes[&l.from], index.nodes[&l.to], a, b);
        rows.push((2 * tenths(y), 1, [i as i64, 0], Event::Message(l.id)));
    }
    for (i, n) in sheet.nodes.iter().enumerate() {
        let r = n.rect;
        match n.kind {
            Kind::Activation => {
                let Some(col) = index.owner(n.id).map(|o| column[&o.id]) else {
                    continue;
                };
                let (t, b) = (top(r), bottom(r));
                rows.push((b, 2, [col, -t], Event::Deactivate(n.id)));
                rows.push((t, 3, [col, -b], Event::Activate(n.id)));
            }
            Kind::Note => rows.push((middle(r), 4, [tenths(r.min.x), i as i64], Event::Note(n.id))),
            Kind::Section => rows.push((top(r), 5, [i as i64, 0], Event::Section(n.id))),
            Kind::Frame => {
                rows.push((top(r), 6, [-bottom(r), i as i64], Event::Frame(n.id)));
                rows.push((bottom(r), 0, [0, 0], Event::End(n.id)));
            }
            _ => {}
        }
    }
    rows.sort_by_key(|r| (r.0, r.1, r.2));
    // Things within a pixel of each other happen at the same moment.
    let mut moment = 0;
    let mut start = i64::MIN / 2;
    let mut keyed: Vec<(usize, Row)> = Vec::with_capacity(rows.len());
    for r in rows {
        if r.0 - start > 20 {
            moment += 1;
            start = r.0;
        }
        keyed.push((moment, r));
    }
    keyed.sort_by_key(|(m, r)| (*m, r.1, r.0, r.2));

    let mut out = Vec::with_capacity(keyed.len());
    let mut stack: Vec<(Id, &'static str)> = Vec::new();
    let mut open: HashSet<Id> = HashSet::new();
    let mut ended: HashSet<Id> = HashSet::new();
    fn close_above(
        id: Id,
        stack: &mut Vec<(Id, &'static str)>,
        open: &mut HashSet<Id>,
        out: &mut Vec<Event>,
    ) {
        while let Some(&(top, _)) = stack.last().filter(|t| t.0 != id) {
            out.push(Event::End(top));
            open.remove(&top);
            stack.pop();
        }
    }
    for (_, (_, _, _, e)) in keyed {
        match e {
            Event::Message(_) | Event::Note(_) => out.push(e),
            Event::Activate(id) => {
                out.push(e);
                if ended.contains(&id) {
                    out.push(Event::Deactivate(id));
                } else {
                    open.insert(id);
                }
            }
            Event::Deactivate(id) => {
                if open.remove(&id) {
                    out.push(e);
                } else {
                    ended.insert(id);
                }
            }
            Event::Frame(id) => {
                out.push(e);
                if ended.contains(&id) {
                    out.push(Event::End(id));
                } else {
                    open.insert(id);
                    stack.push((id, block_label(&index.nodes[&id].text).0));
                }
            }
            Event::End(id) => {
                if open.contains(&id) {
                    close_above(id, &mut stack, &mut open, &mut out);
                    stack.pop();
                    open.remove(&id);
                    out.push(e);
                } else {
                    ended.insert(id);
                }
            }
            Event::Section(id) => {
                let parent = index.nodes[&id].parent;
                let block = stack
                    .iter()
                    .rev()
                    .find(|(f, _)| parent == Some(*f))
                    .or(stack.last())
                    .copied();
                if let Some((f, _)) = block.filter(|(_, word)| section_word(word).is_some()) {
                    close_above(f, &mut stack, &mut open, &mut out);
                    out.push(e);
                }
            }
        }
    }
    out.extend(stack.iter().rev().map(|(id, _)| Event::End(*id)));
    out
}

/// Which participants a note belongs to, judged by where it is.
pub fn note_place(note: &Node, lifelines: &[&Node]) -> Option<Place> {
    let (x0, x1) = (tenths(note.rect.min.x), {
        tenths(note.rect.min.x) + tenths(note.rect.width())
    });
    let at = |n: &Node| tenths(n.rect.center().x);
    let mut covered = lifelines.iter().filter(|n| (x0..=x1).contains(&at(n)));
    if let Some(first) = covered.next() {
        let last = covered.next_back().unwrap_or(first);
        return Some(Place::Over(first.id, last.id));
    }
    let left = lifelines.iter().rev().find(|n| at(n) < x0);
    let right = lifelines.iter().find(|n| at(n) > x1);
    match (left, right) {
        (Some(l), Some(r)) if at(r) - x1 < x0 - at(l) => Some(Place::LeftOf(r.id)),
        (Some(l), _) => Some(Place::RightOf(l.id)),
        (None, r) => r.map(|r| Place::LeftOf(r.id)),
    }
}

/// Auto-layout for a sequence sheet: even columns, one row per event.
pub fn arrange(sheet: &mut Sheet) {
    let order: Vec<Id> = participants(sheet).iter().map(|n| n.id).collect();
    let steps = events(sheet);
    let places = {
        let lifelines = participants(sheet);
        sheet
            .nodes
            .iter()
            .filter(|n| n.kind == Kind::Note)
            .filter_map(|n| Some((n.id, note_place(n, &lifelines)?)))
            .collect()
    };
    layout(sheet, &order, &steps, &places, &HashMap::new());
}

fn text_width(text: &str, size: f32) -> f32 {
    text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * size * 0.58
}

/// Room a message label takes on the connector.
fn label_size(text: &str) -> (f32, f32) {
    if text.is_empty() {
        return (0., 0.);
    }
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
    (longest * 8. + 14., text.lines().count() as f32 * 17. + 4.)
}

/// How far a self message reaches out so its label clears the life line.
fn loop_reach(text: &str) -> f32 {
    (label_size(text).0 / 2. + 14.).max(44.)
}

/// Place everything. `order` is the participants from left to right, `steps`
/// the events from top to bottom. Participants in `saved` keep their column
/// unless a note or a neighbour needs the room.
pub fn layout(
    sheet: &mut Sheet,
    order: &[Id],
    steps: &[Event],
    places: &HashMap<Id, Place>,
    saved: &HashMap<Id, Rect>,
) {
    if order.is_empty() {
        return;
    }
    let col: HashMap<Id, usize> = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let node_at: HashMap<Id, usize> = sheet
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id, i))
        .collect();
    // Owners are resolved before anything moves.
    let index = Index::new(sheet);
    let link_cols: HashMap<Id, (usize, usize)> = sheet
        .links
        .iter()
        .filter_map(|l| {
            Some((
                l.id,
                (
                    *col.get(&index.owner(l.from)?.id)?,
                    *col.get(&index.owner(l.to)?.id)?,
                ),
            ))
        })
        .collect();
    let bar_cols: HashMap<Id, usize> = sheet
        .nodes
        .iter()
        .filter(|n| n.kind == Kind::Activation)
        .filter_map(|n| Some((n.id, *col.get(&index.owner(n.id)?.id)?)))
        .collect();
    drop(index);
    let text_of: HashMap<Id, String> = sheet.links.iter().map(|l| (l.id, l.text.clone())).collect();

    // --- Columns -----------------------------------------------------------
    let count = order.len();
    let mut widths = vec![0f32; count];
    for (i, id) in order.iter().enumerate() {
        let n = &sheet.nodes[node_at[id]];
        widths[i] = match saved.get(id) {
            Some(r) => r.width(),
            None => (text_width(&n.text, n.size) + 28.)
                .clamp(110., 240.)
                .round(),
        };
    }
    // `hard` gaps keep notes readable as left / right of the right participant.
    let mut hard: Vec<f32> = (1..count)
        .map(|i| ((widths[i - 1] + widths[i]) / 2. + 10.).max(110.))
        .collect();
    let mut soft: Vec<f32> = hard.iter().map(|g| g + 24.).collect();
    let mut left_room = widths[0] / 2.;
    fn need(v: &mut [f32], i: usize, w: f32) {
        if let Some(g) = v.get_mut(i) {
            *g = g.max(w);
        }
    }
    for n in sheet.nodes.iter().filter(|n| n.kind == Kind::Note) {
        let w = note_width(n);
        match places.get(&n.id) {
            Some(Place::RightOf(a)) => need(&mut hard, col[a], w + 3. * NOTE_GAP),
            Some(Place::LeftOf(a)) => match col[a] {
                0 => left_room = left_room.max(w + NOTE_GAP),
                i => need(&mut hard, i - 1, w + 3. * NOTE_GAP),
            },
            Some(Place::Over(a, b)) if a == b => {
                need(&mut hard, col[a], w / 2. + 20.);
                match col[a] {
                    0 => left_room = left_room.max(w / 2.),
                    i => need(&mut hard, i - 1, w / 2. + 20.),
                }
            }
            _ => {}
        }
    }
    let mut spans = Vec::new();
    for l in &sheet.links {
        let Some(&(a, b)) = link_cols.get(&l.id) else {
            continue;
        };
        let w = label_size(&l.text).0;
        if a == b {
            need(&mut soft, a, loop_reach(&l.text) + w / 2. + 24.);
        } else if a.abs_diff(b) == 1 {
            need(&mut soft, a.min(b), w + 50.);
        } else {
            spans.push((a.min(b), a.max(b), w + 50.));
        }
    }
    for (s, h) in soft.iter_mut().zip(&hard) {
        *s = s.max(*h);
    }
    spans.sort_by_key(|s| s.1 - s.0);
    spans.truncate(4096);
    for (a, b, w) in spans {
        let have: f32 = soft[a..b].iter().sum();
        if have < w {
            soft[b - 1] += w - have;
        }
    }
    let mut xs = vec![0f32; count];
    let first_saved = order.iter().position(|id| saved.contains_key(id));
    for i in 0..count {
        let auto = match (i, first_saved) {
            (0, Some(k)) if k > 0 => saved[&order[k]].center().x - soft[..k].iter().sum::<f32>(),
            (0, _) => LEFT + left_room,
            _ => xs[i - 1] + soft[i - 1],
        };
        let want = saved.get(&order[i]).map_or(auto.round(), |r| r.center().x);
        xs[i] = if i == 0 {
            want
        } else {
            want.max(xs[i - 1] + hard[i - 1])
        };
    }

    // --- Rows --------------------------------------------------------------
    let top = saved
        .values()
        .map(|r| r.min.y)
        .fold(f32::INFINITY, f32::min);
    let top = if top.is_finite() { top } else { TOP };
    let head = order
        .iter()
        .map(|id| match sheet.nodes[node_at[id]].kind {
            Kind::ActorLifeline => 64.,
            _ => 40.,
        })
        .fold(40., f32::max);
    let mut cursor = top + head + 18.;
    // Height of the last message, which an activation can start or end at.
    let mut tie: Option<f32> = None;
    // Whether a bar starts there: bars ending at that height are read before it.
    let mut starts = false;
    let mut routes: HashMap<Id, Vec<Pos2>> = HashMap::new();
    let mut started: HashMap<Id, (f32, usize)> = HashMap::new();
    let mut level = vec![0usize; count];
    struct Open {
        id: Id,
        top: f32,
        lo: f32,
        hi: f32,
        sections: Vec<Id>,
    }
    let mut stack: Vec<Open> = Vec::new();
    let grow = |stack: &mut Vec<Open>, lo: f32, hi: f32| {
        if let Some(o) = stack.last_mut() {
            o.lo = o.lo.min(lo);
            o.hi = o.hi.max(hi);
        }
    };
    for e in steps {
        match *e {
            Event::Message(id) => {
                let Some(&(a, b)) = link_cols.get(&id) else {
                    continue;
                };
                let text = text_of.get(&id).map_or("", String::as_str);
                let (w, h) = label_size(text);
                if a == b {
                    let y = (cursor + 6.).round();
                    let y2 = y + h.max(24.);
                    let x = xs[a] + loop_reach(text);
                    routes.insert(id, vec![pos2(x, y), pos2(x, y2)]);
                    grow(&mut stack, xs[a] - 40., x + w / 2.);
                    tie = Some(y);
                    starts = false;
                    cursor = y2 + 18.;
                } else {
                    let y = (cursor + h / 2.).round();
                    routes.insert(id, vec![pos2(((xs[a] + xs[b]) / 2.).round(), y)]);
                    grow(&mut stack, xs[a].min(xs[b]) - 40., xs[a].max(xs[b]) + 40.);
                    tie = Some(y);
                    starts = false;
                    cursor = y + h / 2. + 20.;
                }
            }
            Event::Activate(id) => {
                let Some(&c) = bar_cols.get(&id) else {
                    continue;
                };
                let y = tie.unwrap_or_else(|| {
                    let y = (cursor + 6.).round();
                    cursor = y + 12.;
                    y
                });
                tie = Some(y);
                starts = true;
                started.insert(id, (y, level[c]));
                level[c] += 1;
                grow(&mut stack, xs[c] - 40., xs[c] + 40.);
            }
            Event::Deactivate(id) => {
                let (Some(&c), Some(&(from, depth))) = (bar_cols.get(&id), started.get(&id)) else {
                    continue;
                };
                let y = tie
                    .filter(|y| !starts && y - from >= 14.)
                    .unwrap_or_else(|| {
                        let y = cursor.max(from + 16.).round();
                        cursor = y + 12.;
                        y
                    });
                tie = Some(y);
                starts = false;
                level[c] = level[c].saturating_sub(1);
                let x = xs[c] + depth.min(3) as f32 * 5.;
                sheet.nodes[node_at[&id]].rect =
                    Rect::from_min_max(pos2(x - 6., from), pos2(x + 6., y));
                grow(&mut stack, xs[c] - 40., xs[c] + 40.);
            }
            Event::Note(id) => {
                let n = &mut sheet.nodes[node_at[&id]];
                let w = note_width(n);
                let (x0, x1) = match places.get(&id) {
                    Some(Place::RightOf(a)) => {
                        let x = xs[col[a]] + NOTE_GAP;
                        (x, x + w)
                    }
                    Some(Place::LeftOf(a)) => {
                        let x = xs[col[a]] - NOTE_GAP;
                        (x - w, x)
                    }
                    Some(Place::Over(a, b)) if a != b => (
                        xs[col[a]].min(xs[col[b]]) - 40.,
                        xs[col[a]].max(xs[col[b]]) + 40.,
                    ),
                    Some(Place::Over(a, _)) => (xs[col[a]] - w / 2., xs[col[a]] + w / 2.),
                    None => continue,
                };
                let y = (cursor + 2.).round();
                n.rect = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 30.));
                let rows = crate::export::lines(n).len() as f32;
                n.rect.max.y = y + (rows * n.size * 1.22 + 14.).ceil();
                cursor = n.rect.max.y + 14.;
                tie = None;
                let (lo, hi) = match places.get(&id) {
                    Some(Place::RightOf(a)) => (xs[col[a]] - 20., x1),
                    Some(Place::LeftOf(a)) => (x0, xs[col[a]] + 20.),
                    _ => (x0, x1),
                };
                grow(&mut stack, lo, hi);
            }
            Event::Frame(id) => {
                let y = (cursor + 4.).round();
                stack.push(Open {
                    id,
                    top: y,
                    lo: f32::INFINITY,
                    hi: f32::NEG_INFINITY,
                    sections: vec![],
                });
                cursor = y + 34.;
                tie = None;
            }
            Event::Section(id) => {
                let y = (cursor + 2.).round();
                if let Some(o) = stack.last_mut() {
                    o.sections.push(id);
                    sheet.nodes[node_at[&id]].rect =
                        Rect::from_min_size(pos2(o.lo, y), vec2(100., 24.));
                }
                cursor = y + 30.;
                tie = None;
            }
            Event::End(_) => {
                let Some(mut o) = stack.pop() else { continue };
                if o.lo > o.hi {
                    o.lo = xs[0] - 40.;
                    o.hi = xs[count - 1] + 40.;
                }
                let (x0, mut x1) = ((o.lo - 12.).round(), (o.hi + 12.).round());
                for id in o.sections.iter().chain([&o.id]) {
                    let n = &sheet.nodes[node_at[id]];
                    x1 = x1.max(x0 + (text_width(&n.text, n.size) * 1.1 + 24.).ceil());
                }
                let y = (cursor + 2.).round();
                sheet.nodes[node_at[&o.id]].rect = Rect::from_min_max(pos2(x0, o.top), pos2(x1, y));
                for id in &o.sections {
                    let r = &mut sheet.nodes[node_at[id]].rect;
                    *r = Rect::from_min_max(pos2(x0, r.min.y), pos2(x1, r.max.y));
                }
                grow(&mut stack, x0, x1);
                cursor = y + 12.;
                tie = None;
            }
        }
    }
    let bottom = (cursor + 14.).max(top + head + 60.).round();
    for (i, id) in order.iter().enumerate() {
        sheet.nodes[node_at[id]].rect = Rect::from_min_max(
            pos2(xs[i] - widths[i] / 2., top),
            pos2(xs[i] + widths[i] / 2., bottom),
        );
    }
    for l in &mut sheet.links {
        if let Some(r) = routes.remove(&l.id) {
            l.waypoints = r;
            l.elbow = false;
        }
    }
}

fn note_width(n: &Node) -> f32 {
    // Even, so a centred note has whole-pixel edges.
    ((text_width(&n.text, n.size) * 1.1 + 24.) / 2.)
        .ceil()
        .clamp(50., 110.)
        * 2.
}

/// Sender, receiver, whether the arrow points both ways, and the head: `None`
/// without one, `Auto` for the normal filled arrow.
pub fn message_ends(l: &Link) -> (Id, Id, bool, Option<Head>) {
    let on = |i: usize, flag: bool| match l.heads[i] {
        Head::Auto => flag.then_some(Head::Auto),
        h => Some(h),
    };
    let (start, end) = (on(0, l.start_arrow), on(1, l.arrow));
    match (start, end) {
        // Drawn backwards: the arrow is what says who sends.
        (Some(h), None) => (l.to, l.from, false, Some(h)),
        (Some(_), Some(_)) => (l.from, l.to, true, Some(Head::Auto)),
        (None, h) => (l.from, l.to, false, h),
    }
}
