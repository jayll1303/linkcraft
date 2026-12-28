//! The stages that turn one text into another. Each stage takes a fresh reading
//! of the text and either edits whole statements ([`Plan`]) or replaces small
//! ranges inside them.

use super::{
    lines::Lines,
    want::{is_opaque, same_link, same_op, View, Want, WantLink, WantNode},
};
use crate::{
    mermaid::{
        class, clean_label, er,
        flow_syntax::split_edge_id,
        format_op,
        source_map::{Hop, Mention, Stmt, StmtKind},
        style, Flavor,
    },
    model::{Id, Kind, Link},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
};

/// Apply every stage. `None` when some change has no local edit.
pub(super) fn minimal(base: &View, want: &Want) -> Option<String> {
    let mut text = rename_namespaces(base, want);
    let cut;
    (text, cut) = remove(&want.read(&text), want)?;
    let view = want.read(&text);
    text = splice(&text, relabel(&view, want, want.assign(&view, &cut))?);
    text = unfold(&want.read(&text), want);
    text = members(&want.read(&text), want)?;
    text = finish(text, base, want)?;
    // Moving statements can let another declaration of the same node win.
    let view = want.read(&text);
    let edits = relabel(&view, want, want.assign_moved(&view))?;
    Some(splice(&text, edits))
}

/// The stages that also complete a rewritten text.
pub(super) fn finish(text: String, base: &View, want: &Want) -> Option<String> {
    let text = add_containers(text, want)?;
    let text = move_containers(text, want)?;
    let mut text = text;
    // An edge that leaves takes its nodes' mentions along, so look again.
    for _ in 0..4 {
        let moved = move_nodes(&want.read(&text), want);
        if moved == text {
            break;
        }
        text = moved;
    }
    let text = add_missing(&want.read(&text), want);
    // A service brings colours and a font size of its own.
    let text = super::layout_lines::sync_icons(text, base, want);
    Some(restyle(text, want))
}

// ---------------------------------------------------------------------------
// Statement-level editing
// ---------------------------------------------------------------------------

/// Text that replaces a statement or becomes a new line, with the old positions
/// (in `linkStyle` order) of the links it draws; `None` marks a new link.
pub(super) struct Piece {
    text: String,
    links: Vec<Option<usize>>,
}

impl Piece {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            links: vec![],
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Place {
    /// After the last node or edge that is outside every container.
    Top,
    /// Last in a container.
    In(Id),
    /// Right after a line.
    After(usize),
}

#[derive(Default)]
pub(super) struct Plan {
    pub replace: HashMap<usize, Vec<Piece>>,
    pub before: BTreeMap<usize, Vec<Piece>>,
    pub after: BTreeMap<usize, Vec<Piece>>,
    /// Whole lines to carry elsewhere.
    pub moves: Vec<(Range<usize>, Place)>,
}

/// Where each statement sits, computed once per reading.
pub(super) struct Index<'a> {
    pub view: &'a View,
    lines: Lines,
    pub line_of: Vec<usize>,
    /// Position of each statement's first link in `linkStyle` order.
    first_link: Vec<usize>,
    pub unit: String,
}

impl<'a> Index<'a> {
    pub fn new(view: &'a View) -> Self {
        let lines = Lines::new(&view.text);
        let line_of: Vec<usize> = (view.stmts().iter())
            .map(|s| lines.lines.partition_point(|l| l.range.end < s.range.start))
            .collect();
        let mut count = 0;
        let first_link = (view.stmts().iter())
            .map(|s| {
                let at = count;
                count += s.hops().iter().map(|h| h.links.len()).sum::<usize>();
                at
            })
            .collect();
        let mut index = Self {
            view,
            lines,
            line_of,
            first_link,
            unit: "    ".into(),
        };
        // Follow the file's own indentation step where one is visible.
        let step = (view.stmts().iter().enumerate())
            .filter(|(_, s)| s.parent.is_none())
            .find_map(|(i, s)| {
                let indent = index.indent(index.line_of[i]);
                (matches!(s.kind, StmtKind::Graph { .. } | StmtKind::Step(_)) && !indent.is_empty())
                    .then_some(indent)
            });
        if let Some(step) = step {
            index.unit = step;
        }
        index
    }

    pub fn indent(&self, line: usize) -> String {
        let text = self.view.at(&self.lines.lines[line].range);
        text[..text.len() - text.trim_start().len()].to_string()
    }

    pub fn is_first(&self, stmt: usize) -> bool {
        stmt == 0 || self.line_of[stmt - 1] != self.line_of[stmt]
    }

    fn is_alone(&self, stmt: usize) -> bool {
        self.is_first(stmt) && self.line_of.get(stmt + 1) != Some(&self.line_of[stmt])
    }

    fn close_of(&self, id: Id) -> Option<usize> {
        self.view
            .stmts()
            .iter()
            .rposition(|s| s.kind == StmtKind::Close(id))
    }

    fn open_of(&self, id: Id) -> Option<usize> {
        let is_open = |s: &Stmt| matches!(&s.kind, StmtKind::Open(m) if m.node == id);
        self.view.stmts().iter().position(is_open)
    }

    /// Where container `id` goes in its new parent `to` so that as few statements
    /// as possible change their order: a node belongs to whoever names it first.
    fn keeping_order(&self, id: Id, to: Option<Id>) -> Place {
        let sheet = &self.view.parsed.sheet;
        let alone = |stmt: Option<usize>| stmt.filter(|s| self.is_alone(*s));
        let after = |stmt: usize| Place::After(self.line_of[stmt]);
        // On the way out: behind the ancestor that stays in `to`.
        let up = std::iter::successors(Some(id), |id| sheet.node(*id)?.parent);
        let stays = (up.skip(1)).find(|a| sheet.node(*a).is_some_and(|n| n.parent == to));
        let place = match (stays, to) {
            (Some(a), _) => alone(self.close_of(a)).map(after),
            (None, Some(to)) => {
                (alone(self.open_of(to)).filter(|o| Some(*o) > self.open_of(id))).map(after)
            }
            (None, None) => None,
        };
        place.unwrap_or(to.map_or(Place::Top, Place::In))
    }

    /// First and last line of the containers that go into the new container `n`
    /// and already stand where it goes.
    fn wrappable(&self, want: &Want, n: &WantNode) -> Vec<Range<usize>> {
        let view = self.view;
        let stmts = view.stmts().iter().enumerate();
        stmts
            .filter_map(|(open, s)| {
                let StmtKind::Open(m) = &s.kind else {
                    return None;
                };
                let inner = want.node(view.label(m.node))?;
                let close = self.close_of(m.node)?;
                (inner.parent.as_ref() == Some(&n.key)
                    && s.parent.map(|p| view.label(p)) == n.parent.as_deref()
                    && self.is_alone(open)
                    && self.is_alone(close))
                .then(|| self.line_of[open]..self.line_of[close])
            })
            .collect()
    }

    /// Line after which top-level statements go, and their indentation.
    fn top(&self) -> (Option<usize>, String) {
        let stmts = self.view.stmts();
        let open_parent: HashMap<Id, Option<Id>> = (stmts.iter())
            .filter_map(|s| match &s.kind {
                StmtKind::Open(m) => Some((m.node, s.parent)),
                _ => None,
            })
            .collect();
        let mut header = None;
        let mut last = None;
        for (i, s) in stmts.iter().enumerate() {
            let outside = match &s.kind {
                StmtKind::Header | StmtKind::Direction if s.parent.is_none() => {
                    header = Some(i);
                    false
                }
                StmtKind::Graph { block: false, .. } | StmtKind::Member { .. } => {
                    s.parent.is_none()
                }
                StmtKind::Close(id) => open_parent.get(id).map_or(s.parent, |p| *p).is_none(),
                _ => false,
            };
            if outside {
                last = Some(i);
            }
        }
        match (last, header) {
            (Some(i), _) => (
                Some(self.line_of[i]),
                match &stmts[i].kind {
                    // A body line is indented one step deeper than its statement.
                    StmtKind::Member { node, .. } if self.close_of(*node).is_some() => {
                        self.unit.clone()
                    }
                    _ => self.indent(self.line_of[i]),
                },
            ),
            (None, Some(i)) => (
                Some(self.line_of[i]),
                match stmts[i].kind {
                    StmtKind::Direction => self.indent(self.line_of[i]),
                    _ => self.indent(self.line_of[i]) + &self.unit,
                },
            ),
            _ => (None, String::new()),
        }
    }

    /// Add new lines at `place`.
    fn put(&self, plan: &mut Plan, place: Place, pieces: Vec<Piece>) {
        let indented = |indent: &str| -> Vec<Piece> {
            (pieces.iter())
                .map(|p| Piece {
                    text: format!("{indent}{}", p.text),
                    links: p.links.clone(),
                })
                .collect()
        };
        if let Place::After(line) = place {
            plan.after.entry(line).or_default().extend(pieces);
            return;
        }
        let Place::In(id) = place else {
            let (line, indent) = self.top();
            let slot = match line {
                Some(line) => plan.after.entry(line).or_default(),
                None => plan.before.entry(0).or_default(),
            };
            slot.extend(indented(&indent));
            return;
        };
        let stmts = self.view.stmts();
        let open = stmts
            .iter()
            .position(|s| matches!(&s.kind, StmtKind::Open(m) if m.node == id));
        let sibling = stmts.iter().rposition(|s| {
            s.parent == Some(id) && matches!(s.kind, StmtKind::Graph { .. } | StmtKind::Open(_))
        });
        let open_line = open.map_or(0, |i| self.line_of[i]);
        let indent = match sibling.filter(|&i| self.is_first(i)) {
            Some(i) => self.indent(self.line_of[i]),
            None => self.indent(open_line) + &self.unit,
        };
        match self.close_of(id) {
            Some(close) if self.is_first(close) => {
                let slot = plan.before.entry(self.line_of[close]).or_default();
                slot.extend(indented(&indent));
            }
            Some(close) => {
                let end = self.view.at(&stmts[close].range);
                let slot = plan
                    .replace
                    .entry(close)
                    .or_insert_with(|| vec![Piece::new(end)]);
                let at = slot.len() - 1;
                slot.splice(at..at, pieces);
            }
            // Never closed: the container runs to the end of the text.
            None => {
                let last = self.line_of.last().copied().unwrap_or(0);
                plan.after
                    .entry(last)
                    .or_default()
                    .extend(indented(&indent));
            }
        }
    }

    /// New text plus, for every link in it, the position it had before.
    pub fn apply(mut self, mut plan: Plan) -> (String, Vec<Option<usize>>) {
        let view = self.view;
        let mut by_line: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, line) in self.line_of.iter().enumerate() {
            by_line.entry(*line).or_default().push(i);
        }
        // Render each line, then arrange them.
        let count = self.lines.lines.len();
        let mut rendered: Vec<Vec<Piece>> = Vec::with_capacity(count);
        for line in 0..count {
            let stmts = by_line.get(&line).map_or(&[][..], Vec::as_slice);
            let mut out = plan.before.remove(&line).unwrap_or_default();
            out.extend(self.render(line, stmts, &mut plan.replace));
            out.extend(plan.after.remove(&line).unwrap_or_default());
            rendered.push(out);
        }
        for (range, place) in std::mem::take(&mut plan.moves) {
            let block: Vec<Piece> = rendered[range]
                .iter_mut()
                .flat_map(std::mem::take)
                .collect();
            let (at, end) = match place {
                Place::In(id) => match self.close_of(id) {
                    Some(close) => (self.line_of[close], false),
                    None => (count.saturating_sub(1), true),
                },
                Place::Top => (self.top().0.unwrap_or(0), true),
                Place::After(line) => (line, true),
            };
            let slot = &mut rendered[at];
            let at = if end { slot.len() } else { 0 };
            slot.splice(at..at, block);
        }
        let mut order = Vec::new();
        for (line, pieces) in rendered.into_iter().enumerate().rev() {
            order.extend(pieces.iter().rev().flat_map(|p| p.links.iter().rev()));
            let old = view.at(&self.lines.lines[line].range);
            if let [only] = &pieces[..] {
                if only.text == old {
                    continue;
                }
            }
            self.lines.lines[line].removed = true;
            let new = pieces.into_iter().map(|p| p.text).collect();
            self.lines.insert(line + 1, new);
        }
        order.reverse();
        let mut text = self.lines.join();
        for (_, extra) in plan.before {
            for p in extra {
                text.push_str(&p.text);
                text.push('\n');
                order.extend(p.links);
            }
        }
        (text, order)
    }

    fn render(
        &self,
        line: usize,
        stmts: &[usize],
        replace: &mut HashMap<usize, Vec<Piece>>,
    ) -> Vec<Piece> {
        let range = self.lines.lines[line].range.clone();
        let own_links = |i: usize| {
            let n: usize = (self.view.stmts()[i].hops().iter())
                .map(|h| h.links.len())
                .sum();
            (0..n).map(move |k| Some(self.first_link[i] + k))
        };
        if !stmts.iter().any(|i| replace.contains_key(i)) {
            return vec![Piece {
                text: self.view.at(&range).to_string(),
                links: stmts.iter().flat_map(|i| own_links(*i)).collect(),
            }];
        }
        let at = |i: usize| self.view.stmts()[i].range.clone();
        let prefix = &self.view.text[range.start..at(stmts[0]).start];
        let suffix = &self.view.text[at(stmts[stmts.len() - 1]).end..range.end];
        let mut out: Vec<Piece> = Vec::new();
        for (k, &i) in stmts.iter().enumerate() {
            let pieces = replace.remove(&i).unwrap_or_else(|| {
                vec![Piece {
                    text: self.view.at(&at(i)).to_string(),
                    links: own_links(i).collect(),
                }]
            });
            if stmts.len() == 1 {
                out = pieces;
                break;
            }
            // Statements that share a line stay on it.
            for (n, piece) in pieces.into_iter().enumerate() {
                match out.last_mut() {
                    None => out.push(piece),
                    Some(joined) => {
                        joined.text.push_str(if n == 0 && k > 0 {
                            &self.view.text[at(stmts[k - 1]).end..at(i).start]
                        } else {
                            "; "
                        });
                        joined.text.push_str(&piece.text);
                        joined.links.extend(piece.links);
                    }
                }
            }
        }
        if out.is_empty() {
            let comment = suffix.trim_start_matches([';', ' ', '\t']);
            if !comment.is_empty() {
                out.push(Piece::new(format!("{prefix}{comment}")));
            }
            return out;
        }
        for p in &mut out {
            p.text.insert_str(0, prefix);
        }
        if let Some(last) = out.last_mut() {
            last.text.push_str(suffix);
        }
        out
    }
}

/// Run a plan and keep `linkStyle` numbers pointing at the same links.
fn run(index: Index, plan: Plan) -> String {
    let (text, order) = index.apply(plan);
    let kept = order.iter().enumerate().all(|(i, o)| *o == Some(i));
    if kept || !text.to_ascii_lowercase().contains("linkstyle") {
        return text;
    }
    let new_of: HashMap<usize, usize> = (order.iter().enumerate())
        .filter_map(|(new, old)| Some(((*old)?, new)))
        .collect();
    let view = View::of(&text);
    let index = Index::new(&view);
    let mut plan = Plan::default();
    for (i, stmt) in view.stmts().iter().enumerate() {
        let StmtKind::LinkRefs(list) = &stmt.kind else {
            continue;
        };
        let old = view.at(list);
        let new: Vec<String> = old
            .split(',')
            .filter_map(|n| match n.trim().parse::<usize>() {
                Ok(n) => new_of.get(&n).map(usize::to_string),
                Err(_) => Some(n.to_string()),
            })
            .collect();
        if new.is_empty() {
            plan.replace.insert(i, vec![]);
        } else if new.join(",") != old {
            let s = &stmt.range;
            plan.replace.insert(
                i,
                vec![Piece::new(format!(
                    "{}{}{}",
                    &view.text[s.start..list.start],
                    new.join(","),
                    &view.text[list.end..s.end]
                ))],
            );
        }
    }
    index.apply(plan).0
}

/// Replace byte ranges, which must not overlap.
pub(super) fn splice(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (r, new) in edits {
        if r.start < at {
            continue;
        }
        out.push_str(&text[at..r.start]);
        out.push_str(&new);
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}

// ---------------------------------------------------------------------------
// Stages
// ---------------------------------------------------------------------------

fn rename_namespaces(base: &View, want: &Want) -> String {
    let edits = (base.stmts().iter())
        .filter_map(|s| match &s.kind {
            StmtKind::Open(m) => {
                let new = want.renamed.get(base.label(m.node))?;
                Some((m.key.clone(), new.clone()))
            }
            _ => None,
        })
        .collect();
    let text = splice(&base.text, edits);
    super::layout_lines::rename(text, &want.renamed)
}

/// Bare leftovers of a broken-up edge: kept only if the node needs them.
struct Leftover {
    stmt: usize,
    piece: usize,
    node: Id,
    parent: Option<Id>,
}

/// Drop leftovers whose node is still mentioned elsewhere in the same place.
fn drop_leftovers(
    plan: &mut Plan,
    leftovers: Vec<Leftover>,
    mut seen: HashMap<Id, Vec<Option<Id>>>,
) {
    for l in &leftovers {
        seen.entry(l.node).or_default().push(l.parent);
    }
    for l in leftovers.iter().rev() {
        let places = seen.entry(l.node).or_default();
        let others = places.iter().filter(|p| **p == l.parent).count();
        let needed = if l.parent.is_none() {
            places.len() == 1
        } else {
            others == 1
        };
        if needed {
            continue;
        }
        if let Some(i) = places.iter().rposition(|p| *p == l.parent) {
            places.remove(i);
        }
        if let Some(pieces) = plan.replace.get_mut(&l.stmt) {
            pieces[l.piece].text.clear();
        }
    }
    for pieces in plan.replace.values_mut() {
        pieces.retain(|p| !p.text.is_empty());
    }
}

/// Take out nodes, links and containers that are gone, and every reference to
/// them. Links that must change but share an operator with others (`A & B --> C`)
/// are taken out too and added back on their own line later; their ids are
/// returned.
fn remove(view: &View, want: &Want) -> Option<(String, HashSet<Id>)> {
    let canon = view.canon.as_ref()?;
    let gone = |id: Id| {
        let key = view.label(id);
        want.node(key).is_none() && !want.kept.contains(key)
    };
    let wanted: HashMap<Id, &WantLink> = (want.links.iter())
        .filter_map(|l| Some((l.base?, l)))
        .collect();
    let canon_links: HashMap<Id, &Link> = canon.links.iter().map(|l| (l.id, l)).collect();
    let index = Index::new(view);
    let mut plan = Plan::default();
    let mut cut = HashSet::new();
    let mut leftovers = Vec::new();
    let mut seen: HashMap<Id, Vec<Option<Id>>> = HashMap::new();
    // Text inside a removed container belongs to the next one that stays.
    let place = |mut parent: Option<Id>| {
        while let Some(p) = parent.filter(|p| gone(*p)) {
            parent = view.parsed.sheet.node(p).and_then(|n| n.parent);
        }
        parent
    };

    for (i, stmt) in view.stmts().iter().enumerate() {
        let parent = place(stmt.parent);
        match &stmt.kind {
            StmtKind::Open(m) if gone(m.node) => {
                plan.replace.insert(i, vec![]);
            }
            StmtKind::Open(m) => seen.entry(m.node).or_default().push(parent),
            StmtKind::Close(id) if gone(*id) => {
                plan.replace.insert(i, vec![]);
            }
            StmtKind::Member { node, .. } => {
                if gone(*node) {
                    plan.replace.insert(i, vec![]);
                } else {
                    seen.entry(*node).or_default().push(parent);
                }
            }
            StmtKind::Direction if stmt.parent.is_some_and(gone) => {
                plan.replace.insert(i, vec![]);
            }
            StmtKind::EdgeRefs { links, .. } => {
                if !links.is_empty() && !links.iter().any(|id| wanted.contains_key(id)) {
                    plan.replace.insert(i, vec![]);
                }
            }
            StmtKind::Refs(names) => {
                let alive: Vec<&str> = (names.iter())
                    .map(|n| view.at(n))
                    .filter(|n| view.named(n).is_none_or(|id| !gone(id)))
                    .collect();
                if alive.is_empty() {
                    plan.replace.insert(i, vec![]);
                } else if alive.len() < names.len() {
                    let (from, to) = (names[0].start, names[names.len() - 1].end);
                    plan.replace.insert(
                        i,
                        vec![Piece::new(format!(
                            "{}{}{}",
                            &view.text[stmt.range.start..from],
                            alive.join(","),
                            &view.text[to..stmt.range.end]
                        ))],
                    );
                }
            }
            StmtKind::Graph { groups, hops, .. } => {
                let product = |h: &Hop| h.links.len() > 1;
                let dies = |h: &Hop, id: Option<Id>| {
                    let Some(id) = id else { return false };
                    match (wanted.get(&id), canon_links.get(&id)) {
                        (Some(w), Some(c)) => w.reversed || product(h) && !same_link(c, &w.link),
                        _ => true,
                    }
                };
                let swapped = match (&groups[..], &hops[..]) {
                    ([a], []) if a.len() == 1 => false,
                    ([a, b], [h]) => {
                        a.len() == 1
                            && b.len() == 1
                            && h.links[0]
                                .id
                                .and_then(|id| wanted.get(&id))
                                .is_some_and(|w| w.reversed)
                    }
                    _ => false,
                };
                let hit = stmt.mentions().any(|m| gone(m.node))
                    || hops.iter().any(|h| h.links.iter().any(|l| dies(h, l.id)));
                if !hit {
                    for m in stmt.mentions() {
                        seen.entry(m.node).or_default().push(parent);
                    }
                    continue;
                }
                if swapped {
                    let (a, b) = (&groups[0][0].range, &groups[1][0].range);
                    let tail = &view.text[b.end..stmt.range.end];
                    let (first, edge_id) = split_edge_id(view.at(a));
                    plan.replace.insert(
                        i,
                        vec![Piece {
                            text: format!(
                                "{}{edge_id}{}{first}{tail}",
                                view.at(b),
                                &view.text[a.end..b.start],
                            ),
                            links: vec![Some(index.first_link[i])],
                        }],
                    );
                    for m in stmt.mentions() {
                        seen.entry(m.node).or_default().push(parent);
                    }
                    continue;
                }
                for h in hops {
                    let ids = h.links.iter().filter(|l| dies(h, l.id));
                    cut.extend(ids.filter_map(|l| l.id));
                }
                let (pieces, singles) =
                    break_up(view, want, stmt, index.first_link[i], &gone, &dies)?;
                for (k, piece) in pieces.iter().enumerate() {
                    let is_bare =
                        |m: &Mention| m.shape.is_none() && piece.text == want.bare(view.at(&m.key));
                    match singles.iter().find(|(at, _)| *at == k) {
                        Some((_, m)) if is_bare(m) => leftovers.push(Leftover {
                            stmt: i,
                            piece: k,
                            node: m.node,
                            parent,
                        }),
                        Some((_, m)) => seen.entry(m.node).or_default().push(parent),
                        None => {}
                    }
                }
                for m in stmt.mentions().filter(|m| !gone(m.node)) {
                    if !singles.iter().any(|(_, s)| s.range == m.range) {
                        seen.entry(m.node).or_default().push(parent);
                    }
                }
                plan.replace.insert(i, pieces);
            }
            _ => {}
        }
    }
    drop_leftovers(&mut plan, leftovers, seen);
    let text = if plan.replace.is_empty() {
        view.text.clone()
    } else {
        run(index, plan)
    };
    Some((text, cut))
}

/// The pieces, and which of them name a single node.
type Parts<'a> = (Vec<Piece>, Vec<(usize, &'a Mention)>);

/// Cut a chain at links and nodes that go away. The parts keep their exact text.
/// Also returns which parts are a lone node. `None` when an edge id would have to
/// be split up as well.
fn break_up<'a>(
    view: &View,
    want: &Want,
    stmt: &'a Stmt,
    first_link: usize,
    gone: &dyn Fn(Id) -> bool,
    dies: &dyn Fn(&Hop, Option<Id>) -> bool,
) -> Option<Parts<'a>> {
    let StmtKind::Graph { groups, hops, .. } = &stmt.kind else {
        return Some((vec![], vec![]));
    };
    let alive: Vec<Vec<&Mention>> = (groups.iter())
        .map(|g| g.iter().filter(|m| !gone(m.node)).collect())
        .collect();
    // How many links of each hop stay, of those between nodes that stay.
    let left: Vec<(usize, usize)> = (hops.iter())
        .map(|hop| {
            let there = (hop.links.iter()).filter(|l| !gone(l.from) && !gone(l.to));
            let live = there.clone().filter(|l| !dies(hop, l.id)).count();
            (live, there.count())
        })
        .collect();
    let edge_id = |g: usize| {
        let last = groups[g].last().filter(|_| g < hops.len());
        last.map_or("", |m| split_edge_id(view.at(&m.range)).1)
    };
    if (0..hops.len()).any(|h| !edge_id(h).is_empty() && left[h].0 > 0 && left[h] != whole(hops, h))
    {
        return None;
    }
    // A name goes with its edge.
    let mention = |g: usize, m: &Mention| {
        let text = view.at(&m.range);
        let named = g < hops.len() && left[g].0 == 0;
        if named { split_edge_id(text).0 } else { text }.to_string()
    };
    let group_text = |g: usize| {
        let own = !edge_id(g).is_empty() && left[g].0 == 0;
        if alive[g].len() == groups[g].len() && !own {
            view.text[groups[g][0].range.start..groups[g][groups[g].len() - 1].range.end]
                .to_string()
        } else {
            let parts: Vec<String> = alive[g].iter().map(|m| mention(g, m)).collect();
            parts.join(" & ")
        }
    };
    let between = |h: usize| {
        let end = groups[h][groups[h].len() - 1].range.end;
        &view.text[end..groups[h + 1][0].range.start]
    };

    let mut runs: Vec<(Vec<usize>, Piece)> = Vec::new();
    let mut extras = Vec::new();
    let mut ordinal = first_link;
    if !alive[0].is_empty() {
        runs.push((vec![0], Piece::new(group_text(0))));
    }
    for (h, hop) in hops.iter().enumerate() {
        let numbered: Vec<_> = (hop.links.iter().enumerate())
            .map(|(k, l)| (ordinal + k, l))
            .filter(|(_, l)| !gone(l.from) && !gone(l.to))
            .collect();
        ordinal += hop.links.len();
        let live: Vec<_> = (numbered.iter())
            .filter(|(_, l)| !dies(hop, l.id))
            .collect();
        let intact = !live.is_empty() && live.len() == numbered.len();
        if intact {
            if let Some((run, piece)) = runs.last_mut().filter(|(run, _)| run.last() == Some(&h)) {
                run.push(h + 1);
                piece.text.push_str(between(h));
                piece.text.push_str(&group_text(h + 1));
                piece.links.extend(live.iter().map(|(n, _)| Some(*n)));
                continue;
            }
        }
        for (n, l) in live {
            let key = |g: &[Mention], id: Id| {
                g.iter()
                    .find(|m| m.node == id)
                    .map_or("", |m| view.at(&m.key))
                    .to_string()
            };
            extras.push(Piece {
                text: format!(
                    "{}{}{}",
                    key(&groups[h], l.from),
                    between(h),
                    key(&groups[h + 1], l.to)
                ),
                links: vec![Some(*n)],
            });
        }
        if !alive[h + 1].is_empty() {
            runs.push((vec![h + 1], Piece::new(group_text(h + 1))));
        }
    }

    let mut pieces = Vec::new();
    let mut singles = Vec::new();
    for (run, piece) in runs {
        if let [g] = run[..] {
            // Nothing is connected any more: list the nodes one by one.
            for m in &alive[g] {
                singles.push((pieces.len(), *m));
                pieces.push(Piece::new(want.bare(&mention(g, m))));
            }
        } else {
            pieces.push(piece);
        }
    }
    if hops.is_empty() && pieces.len() > 1 {
        // `A & B & C` without edges stays one statement.
        let text = group_text(0);
        return Some((vec![Piece::new(text)], vec![]));
    }
    pieces.extend(extras);
    Some((pieces, singles))
}

/// All links of hop `h`, as a count of those that stay and those between nodes.
fn whole(hops: &[Hop], h: usize) -> (usize, usize) {
    (hops[h].links.len(), hops[h].links.len())
}

/// Quote `text` for a label, or leave it bare if the old one was and it is safe.
fn quote(old: &str, text: &str, flavor: Flavor) -> String {
    let clean = clean_label(text);
    let plain = |c: char| {
        c.is_alphanumeric()
            || "_.,?!'".contains(c)
            || (flavor == Flavor::Flowchart && " +*=".contains(c))
    };
    let safe = !clean.is_empty()
        && clean.chars().all(plain)
        && !clean
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.eq_ignore_ascii_case("end"));
    if safe && !old.is_empty() && !old.starts_with('"') {
        clean
    } else {
        format!("\"{clean}\"")
    }
}

/// Title and member lines of a class or entity label.
fn split_title(text: &str) -> (Vec<&str>, &str, Vec<&str>) {
    let mut lines = text.lines().peekable();
    let mut notes = Vec::new();
    while let Some(l) = lines.next_if(|l| l.starts_with("<<") && l.ends_with(">>")) {
        notes.push(l);
    }
    (notes, lines.next().unwrap_or(""), lines.collect())
}

/// The mention that decides a node's label.
fn defining(view: &View, id: Id, flavor: Flavor) -> Option<&Mention> {
    let own = || {
        view.stmts()
            .iter()
            .flat_map(|s| s.mentions().map(move |m| (s, m)))
            .filter(|(_, m)| m.node == id)
    };
    let declares = |s: &Stmt| s.hops().is_empty();
    own()
        .filter(|(_, m)| m.shape.is_some())
        .last()
        .or_else(|| own().find(|(s, _)| declares(s)))
        .or_else(|| own().next().filter(|_| flavor == Flavor::Flowchart))
        .map(|(_, m)| m)
        .filter(|m| !is_opaque(view.at(&m.range)))
}

type Edits = Vec<(Range<usize>, String)>;

/// Change labels, shapes and operators where they are written.
fn relabel(view: &View, want: &Want, assigned: HashMap<Id, usize>) -> Option<Edits> {
    let canon = view.canon.as_ref()?;
    let mut edits = Edits::new();
    for n in &canon.nodes {
        let w = want.node(view.label(n.id))?;
        let container = n.kind == Kind::Container;
        if container != (w.node.kind == Kind::Container) {
            return None;
        }
        if want.flavor == Flavor::Flowchart {
            if (&n.text, n.kind) == (&w.node.text, w.node.kind) {
                continue;
            }
            let Some(m) = defining(view, n.id, want.flavor) else {
                continue;
            };
            let old = m.label.as_ref().map_or("", |l| view.at(l));
            let label = if n.text == w.node.text && !old.is_empty() && old.starts_with('"') {
                old.to_string()
            } else {
                quote(old, &w.node.text, want.flavor)
            };
            edits.push(match (&m.shape, &m.label) {
                (Some(_), Some(l)) if n.kind == w.node.kind && !old.is_empty() => {
                    (l.clone(), label)
                }
                (Some(shape), _) if !container => (shape.clone(), shape_text(&w.node.kind, &label)),
                (shape, _) => {
                    let new = if container {
                        format!("{}[{label}]", w.key)
                    } else {
                        w.key.clone() + &shape_text(&w.node.kind, &label)
                    };
                    let end = shape.as_ref().map_or(m.key.end, |s| s.end);
                    (m.key.start..end, new)
                }
            });
        } else if !container {
            let (title, new) = (split_title(&n.text).1, split_title(&w.node.text).1);
            if title == new {
                continue;
            }
            if let Some(m) = defining(view, n.id, want.flavor) {
                edits.push(match &m.label {
                    Some(l) if !l.is_empty() => (l.clone(), quote(view.at(l), new, want.flavor)),
                    _ => {
                        let end = m.shape.as_ref().map_or(m.key.end, |s| s.end);
                        (m.key.start..end, head(want, w))
                    }
                });
            }
        }
    }

    let canon_links: HashMap<Id, &Link> = canon.links.iter().map(|l| (l.id, l)).collect();
    for stmt in view.stmts() {
        for hop in stmt.hops() {
            let Some(id) = hop.links[0].id.filter(|_| hop.links.len() == 1) else {
                continue;
            };
            let w = &want.links[*assigned.get(&id)?].link;
            let now = canon_links.get(&id)?;
            let end = stmt.range.end;
            match want.flavor {
                Flavor::Flowchart => relink(view, hop, now, w, &mut edits),
                flavor => {
                    if !same_op(now, w) {
                        let op = match flavor {
                            Flavor::Er => er::format_op(w),
                            _ => class::format_op(w),
                        };
                        edits.push((hop.op.clone(), op));
                    }
                    if now.text != w.text {
                        let label = match flavor {
                            Flavor::Er => quote(
                                hop.label.as_ref().map_or("", |l| view.at(l)),
                                &w.text,
                                flavor,
                            ),
                            _ => clean_label(&w.text),
                        };
                        let last = stmt.mentions().last().map_or(end, |m| m.range.end);
                        edits.push(match &hop.label {
                            _ if label.is_empty() => (last..end, String::new()),
                            Some(l) => (l.clone(), label),
                            None => (last..end, format!(" : {label}")),
                        });
                    }
                }
            }
        }
    }
    Some(edits)
}

/// Operator and label of a flowchart edge.
fn relink(view: &View, hop: &Hop, now: &Link, w: &Link, edits: &mut Edits) {
    if same_link(now, w) {
        return;
    }
    let quoted = |old: &str| quote(old, &w.text.replace('|', "/"), Flavor::Flowchart);
    let inline = hop.label.is_some() && hop.op == hop.range;
    let same = same_op(now, w);
    if inline && (!same || w.text.is_empty()) {
        // `-- text -->` spells label and operator together.
        let label = if w.text.is_empty() {
            String::new()
        } else {
            format!("|{}|", quoted(""))
        };
        edits.push((hop.range.clone(), format!("{}{label}", format_op(w))));
        return;
    }
    let op = if same {
        view.at(&hop.op).to_string()
    } else {
        format_op(w).to_string()
    };
    if now.text == w.text {
        edits.push((hop.op.clone(), op));
        return;
    }
    match &hop.label {
        Some(l) if !w.text.is_empty() && !l.is_empty() => {
            if !same {
                edits.push((hop.op.clone(), op));
            }
            edits.push((l.clone(), quoted(view.at(l))));
        }
        _ if w.text.is_empty() => edits.push((hop.range.clone(), op)),
        _ => edits.push((hop.range.clone(), format!("{op}|{}|", quoted("")))),
    }
}

fn shape_text(kind: &Kind, label: &str) -> String {
    let (open, close) = match kind {
        Kind::Terminal => ("([", "])"),
        Kind::Round => ("(", ")"),
        Kind::Decision => ("{", "}"),
        Kind::Store => ("[(", ")]"),
        Kind::Hexagon => ("{{", "}}"),
        Kind::Data => ("[/", "/]"),
        Kind::Ellipse => ("((", "))"),
        Kind::Step => ("[[", "]]"),
        _ => ("[", "]"),
    };
    // Only some brackets take every plain label; quotes are safe in all of them.
    let quoted = label.starts_with('"');
    if quoted || matches!(kind, Kind::Process | Kind::Round | Kind::Decision) {
        format!("{open}{label}{close}")
    } else {
        format!("{open}\"{label}\"{close}")
    }
}

/// `NAME`, `NAME["Title"]` or `NAME~T~` as the diagram type writes it.
fn head(want: &Want, w: &WantNode) -> String {
    let first = want.declare(w).swap_remove(0);
    let first = first.strip_suffix(" {").unwrap_or(&first);
    match want.flavor {
        Flavor::Class => first.strip_prefix("class ").unwrap_or(first).to_string(),
        _ => first.to_string(),
    }
}

/// Give the body of a class that is on one line (`class A { +run() }`) lines of its
/// own when other members have to go in.
fn unfold(view: &View, want: &Want) -> String {
    let Some(canon) = &view.canon else {
        return view.text.clone();
    };
    let index = Index::new(view);
    let eol = if view.text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut edits = Edits::new();
    for n in &canon.nodes {
        let count = |text: &str| text.lines().count();
        let other = |w: &WantNode| count(&w.node.text) != count(&n.text);
        if !want.node(view.label(n.id)).is_some_and(other) {
            continue;
        }
        let stmts = view.stmts();
        for (i, pair) in stmts.windows(2).enumerate() {
            let line = index.line_of[i];
            let inside = match &pair[0].kind {
                StmtKind::Graph {
                    groups,
                    block: true,
                    ..
                } => groups[0][0].node == n.id,
                StmtKind::Member { node, .. } => *node == n.id,
                _ => false,
            };
            if !inside || index.line_of[i + 1] != line {
                continue;
            }
            let indent = index.indent(line);
            let unit = match pair[1].kind {
                StmtKind::Member { .. } => &index.unit,
                _ => "",
            };
            edits.push((
                pair[0].range.end..pair[1].range.start,
                format!("{eol}{indent}{unit}"),
            ));
        }
    }
    splice(&view.text, edits)
}

/// Bring class members and entity attributes in line, one text line each, and
/// declare nodes whose label has no place yet.
fn members(view: &View, want: &Want) -> Option<String> {
    let canon = view.canon.as_ref()?;
    let index = Index::new(view);
    let mut plan = Plan::default();
    let mut lines_of: HashMap<Id, Vec<usize>> = HashMap::new();
    for (i, s) in view.stmts().iter().enumerate() {
        if let StmtKind::Member { node, .. } = s.kind {
            lines_of.entry(node).or_default().push(i);
        }
    }
    for n in canon.nodes.iter().filter(|n| n.kind != Kind::Container) {
        let w = want.node(view.label(n.id))?;
        if (&n.text, n.kind) == (&w.node.text, w.node.kind) {
            continue;
        }
        let declared = defining(view, n.id, want.flavor).is_some();
        if want.flavor == Flavor::Flowchart {
            if declared {
                return None;
            }
            let pieces = want.declare(w).into_iter().map(Piece::new).collect();
            index.put(&mut plan, Place::Top, pieces);
            continue;
        }
        let (old_notes, old_title, old) = split_title(&n.text);
        let (new_notes, new_title, new) = split_title(&w.node.text);
        let stmts = lines_of.remove(&n.id).unwrap_or_default();
        if stmts.is_empty() {
            declare_body(view, want, &index, &mut plan, n.id, w);
            continue;
        }
        if !declared && old_title != new_title {
            let decl = want.bare(&head(want, w));
            index.put(&mut plan, Place::Top, vec![Piece::new(decl)]);
        }
        let is_note = |i: &usize| match &view.stmts()[*i].kind {
            StmtKind::Member { text, .. } => {
                want.flavor == Flavor::Class && view.at(text).starts_with("<<")
            }
            _ => false,
        };
        let (notes, body): (Vec<usize>, Vec<usize>) = stmts.iter().partition(|i| is_note(i));
        if notes.len() != old_notes.len() || body.len() != old.len() {
            return None;
        }
        let ctx = Members {
            view,
            index: &index,
            flavor: want.flavor,
            key: want.written(&w.key),
        };
        ctx.sync(&mut plan, &notes, &old_notes, &new_notes, body.first());
        ctx.sync(&mut plan, &body, &old, &new, notes.last());
    }
    Some(run(index, plan))
}

/// Give a node without member lines its body.
fn declare_body(view: &View, want: &Want, index: &Index, plan: &mut Plan, id: Id, w: &WantNode) {
    let declared = want.declare(w);
    let decl = view.stmts().iter().position(|s| {
        matches!(&s.kind, StmtKind::Graph { hops, .. } if hops.is_empty())
            && s.mentions().any(|m| m.node == id)
    });
    let Some(at) = decl else {
        let pieces = declared.into_iter().map(Piece::new).collect();
        index.put(plan, Place::Top, pieces);
        return;
    };
    let inner = &declared[1.min(declared.len())..declared.len().saturating_sub(1).max(1)];
    if inner.is_empty() {
        return;
    }
    let line = index.line_of[at];
    let indent = index.indent(line);
    let mut new: Vec<Piece> = (inner.iter())
        .map(|l| Piece::new(format!("{indent}{}{}", index.unit, l.trim_start())))
        .collect();
    let block = matches!(view.stmts()[at].kind, StmtKind::Graph { block: true, .. });
    if !block {
        let name = view.stmts()[at]
            .mentions()
            .next()
            .map_or("", |m| view.at(&m.range));
        let open = format!("{} {{", want.bare(name));
        plan.replace.insert(at, vec![Piece::new(open)]);
        new.push(Piece::new(format!("{indent}}}")));
    }
    plan.after.entry(line).or_default().splice(0..0, new);
}

struct Members<'a> {
    view: &'a View,
    index: &'a Index<'a>,
    flavor: Flavor,
    key: &'a str,
}

impl Members<'_> {
    fn member_range(&self, stmt: usize) -> Range<usize> {
        match &self.view.stmts()[stmt].kind {
            StmtKind::Member { text, .. } => text.clone(),
            _ => self.view.stmts()[stmt].range.clone(),
        }
    }

    fn in_block(&self, stmt: usize) -> bool {
        self.member_range(stmt) == self.view.stmts()[stmt].range
    }

    /// A member statement in the same form as its neighbour.
    fn write(&self, like: usize, member: &str) -> String {
        let member = match self.flavor {
            Flavor::Er => er::attribute_to_mermaid(member),
            _ => member.to_string(),
        };
        if self.in_block(like) {
            member
        } else if member.starts_with("<<") {
            format!("{member} {}", self.key)
        } else {
            format!("{} : {member}", self.key)
        }
    }

    /// Edit the member lines `stmts` (saying `old`) until they say `new`.
    /// `near` is a line to write next to when there are none yet.
    fn sync(
        &self,
        plan: &mut Plan,
        stmts: &[usize],
        old: &[&str],
        new: &[&str],
        near: Option<&usize>,
    ) {
        let mut done = 0;
        let mut last: Option<usize> = None;
        let kept = common(old, new);
        let ends = [(old.len(), new.len())];
        for (i, j) in kept.into_iter().chain(ends) {
            let gap_old = &stmts[(last.map_or(0, |l| l + 1))..i];
            let gap_new = &new[done..j];
            for (k, &stmt) in gap_old.iter().enumerate() {
                let piece = gap_new.get(k).map(|text| {
                    let (s, m) = (&self.view.stmts()[stmt].range, self.member_range(stmt));
                    let member = match self.flavor {
                        Flavor::Er => er::attribute_to_mermaid(text),
                        _ => text.to_string(),
                    };
                    Piece::new(format!(
                        "{}{member}{}",
                        &self.view.text[s.start..m.start],
                        &self.view.text[m.end..s.end]
                    ))
                });
                plan.replace.insert(stmt, piece.into_iter().collect());
            }
            let extra = gap_new.get(gap_old.len()..).unwrap_or(&[]);
            if !extra.is_empty() {
                // After the previous member, or before the next one.
                let (anchor, after) = match (i.checked_sub(1).map(|p| stmts[p]), stmts.first()) {
                    (Some(p), _) => (p, true),
                    (None, Some(&f)) => (f, false),
                    (None, None) => match near {
                        Some(&n) => (n, extra[0].starts_with("<<") == new.is_empty()),
                        None => return,
                    },
                };
                let after = after || stmts.is_empty() && !extra[0].starts_with("<<");
                let line = self.index.line_of[anchor];
                let indent = self.index.indent(line);
                let lines = (extra.iter())
                    .map(|t| Piece::new(format!("{indent}{}", self.write(anchor, t))));
                let slot = if after {
                    &mut plan.after
                } else {
                    &mut plan.before
                };
                slot.entry(line).or_default().extend(lines);
            }
            last = Some(i);
            done = j + 1;
        }
    }
}

/// Longest common subsequence as index pairs.
fn common(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let mut len = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            len[i][j] = if a[i] == b[j] {
                len[i + 1][j + 1] + 1
            } else {
                len[i + 1][j].max(len[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if len[i + 1][j] >= len[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// `None` when the parent is not in the text (yet).
fn place_of(view: &View, parent: Option<&str>) -> Option<Place> {
    match parent {
        None => Some(Place::Top),
        Some(p) => view.ids.get(p).map(|id| Place::In(*id)),
    }
}

fn add_containers(mut text: String, want: &Want) -> Option<String> {
    for _ in 0..=want.nodes.len() {
        let view = want.read(&text);
        let missing: Vec<(&WantNode, Place)> = (want.nodes.iter())
            .filter(|n| n.node.kind == Kind::Container && !view.ids.contains_key(&n.key))
            .filter_map(|n| Some((n, place_of(&view, n.parent.as_deref())?)))
            .collect();
        if missing.is_empty() {
            return Some(text);
        }
        let index = Index::new(&view);
        let mut plan = Plan::default();
        let mut wrapped = HashSet::new();
        for (n, place) in missing {
            // Around a container it takes over, nothing has to move.
            let inner = (index.wrappable(want, n))
                .into_iter()
                .find(|lines| wrapped.insert(lines.start));
            if let Some(lines) = inner {
                let indent = index.indent(lines.start);
                let [open, close] = want
                    .container(n)
                    .map(|l| Piece::new(format!("{indent}{l}")));
                plan.before.entry(lines.start).or_default().push(open);
                plan.after.entry(lines.end).or_default().push(close);
                continue;
            }
            let lines = want.container(n).map(Piece::new).into_iter().collect();
            index.put(&mut plan, place, lines);
        }
        text = run(index, plan);
    }
    // A name that cannot be read back.
    None
}

/// Carry a container with everything inside it to its new parent, one at a time.
fn move_containers(mut text: String, want: &Want) -> Option<String> {
    for _ in 0..=want.nodes.len() {
        let view = want.read(&text);
        let canon = view.canon.as_ref()?;
        let parent = |id: Option<Id>| id.map(|p| view.label(p));
        let moved = canon.nodes.iter().find_map(|n| {
            let w = want.node(view.label(n.id))?;
            let to = w.parent.as_ref().and_then(|p| view.ids.get(p).copied());
            // To turn nesting inside out, the inner container has to leave first.
            let mut above = std::iter::successors(to, |id| view.parsed.sheet.node(*id)?.parent);
            let wrong = n.kind == Kind::Container
                && parent(n.parent) != w.parent.as_deref()
                && above.all(|id| id != n.id);
            wrong.then_some((n.id, w))
        });
        let Some((id, w)) = moved else {
            return Some(text);
        };
        let index = Index::new(&view);
        let open = (view.stmts().iter())
            .position(|s| matches!(&s.kind, StmtKind::Open(m) if m.node == id))?;
        let close = index.close_of(id)?;
        if !index.is_alone(open) || !index.is_alone(close) {
            return None;
        }
        let place = match place_of(&view, w.parent.as_deref())? {
            Place::In(to) => index.keeping_order(id, Some(to)),
            _ => index.keeping_order(id, None),
        };
        let mut plan = Plan::default();
        let lines = index.line_of[open]..index.line_of[close] + 1;
        plan.moves.push((lines, place));
        text = run(index, plan);
    }
    None
}

/// A node belongs to the first container that mentions it, so moving one means
/// taking its mentions out of the old container and adding one to the new.
fn move_nodes(view: &View, want: &Want) -> String {
    let Some(canon) = &view.canon else {
        return view.text.clone();
    };
    // Node -> wanted container.
    let moving: HashMap<Id, Option<Id>> = (canon.nodes.iter())
        .filter(|n| n.kind != Kind::Container)
        .filter_map(|n| {
            let w = want.node(view.label(n.id))?;
            let to = w.parent.as_ref().and_then(|p| view.ids.get(p).copied());
            (n.parent != to).then_some((n.id, to))
        })
        .collect();
    if moving.is_empty() {
        return view.text.clone();
    }
    let index = Index::new(view);
    let mut plan = Plan::default();
    let mut arrived: HashSet<Id> = HashSet::new();
    let mut leftovers = Vec::new();
    let mut seen: HashMap<Id, Vec<Option<Id>>> = HashMap::new();
    let place = |to: Option<Id>| to.map_or(Place::Top, Place::In);
    // First statement that names a node where it belongs; later ones elsewhere
    // no longer matter.
    let mut at_home: HashMap<Id, usize> = HashMap::new();
    for (i, stmt) in view.stmts().iter().enumerate() {
        for m in stmt.mentions().filter(|_| stmt.parent.is_some()) {
            if moving.get(&m.node) == Some(&stmt.parent) {
                at_home.entry(m.node).or_insert(i);
            }
        }
    }
    for (i, stmt) in view.stmts().iter().enumerate() {
        let wrong = |m: &Mention| {
            stmt.parent.is_some()
                && moving.get(&m.node).is_some_and(|to| *to != stmt.parent)
                && at_home.get(&m.node).is_none_or(|home| i < *home)
        };
        let StmtKind::Graph {
            groups,
            hops,
            block,
        } = &stmt.kind
        else {
            continue;
        };
        if !stmt.mentions().any(wrong) {
            for m in stmt.mentions() {
                seen.entry(m.node).or_default().push(stmt.parent);
            }
            continue;
        }
        if *block {
            let m = &groups[0][0];
            if let Some(close) = index.close_of(m.node) {
                let lines = index.line_of[i]..index.line_of[close] + 1;
                plan.moves.push((lines, place(moving[&m.node])));
                arrived.insert(m.node);
            }
            continue;
        }
        if hops.is_empty() {
            let (go, stay): (Vec<&Mention>, Vec<&Mention>) =
                stmt.mentions().partition(|m| wrong(m));
            for m in go {
                let text = want.bare(view.at(&m.range));
                index.put(&mut plan, place(moving[&m.node]), vec![Piece::new(text)]);
                arrived.insert(m.node);
            }
            let rest: Vec<&str> = stay.iter().map(|m| view.at(&m.range)).collect();
            let rest = (!rest.is_empty()).then(|| Piece::new(rest.join(" & ")));
            plan.replace.insert(i, rest.into_iter().collect());
            for m in stay {
                seen.entry(m.node).or_default().push(stmt.parent);
            }
            continue;
        }
        // The edge leaves the container; nodes that stay leave their name behind.
        let first = moving
            .iter()
            .find(|(n, _)| stmt.mentions().any(|m| m.node == **n));
        let target = first
            .and_then(|(_, to)| *to)
            .filter(|to| (stmt.mentions()).all(|m| moving.get(&m.node) == Some(&Some(*to))));
        let count: usize = hops.iter().map(|h| h.links.len()).sum();
        let at = index.first_link[i];
        let whole = Piece {
            text: view.at(&stmt.range).to_string(),
            links: (at..at + count).map(Some).collect(),
        };
        index.put(&mut plan, place(target), vec![whole]);
        let mut names = Vec::new();
        for m in stmt.mentions() {
            seen.entry(m.node).or_default().push(target);
            if target.is_some() {
                arrived.insert(m.node);
            } else if !moving.contains_key(&m.node) {
                leftovers.push(Leftover {
                    stmt: i,
                    piece: names.len(),
                    node: m.node,
                    parent: stmt.parent,
                });
                names.push(Piece::new(want.bare(view.at(&m.key))));
            }
        }
        plan.replace.insert(i, names);
    }
    let seen_in = seen.clone();
    drop_leftovers(&mut plan, leftovers, seen);
    for n in &canon.nodes {
        if let Some(Some(to)) = moving.get(&n.id) {
            let named = seen_in.get(&n.id).is_some_and(|p| p.contains(&Some(*to)));
            if !arrived.contains(&n.id) && !named {
                let name = Piece::new(want.bare(want.written(&n_key(view, n.id))));
                index.put(&mut plan, Place::In(*to), vec![name]);
            }
        }
    }
    run(index, plan)
}

fn n_key(view: &View, id: Id) -> String {
    view.parsed
        .sheet
        .node(id)
        .map_or(String::new(), |n| n.key.clone())
}

/// Declare new nodes and draw new links.
fn add_missing(view: &View, want: &Want) -> String {
    let index = Index::new(view);
    let mut plan = Plan::default();
    for n in &want.nodes {
        if view.ids.contains_key(&n.key) {
            continue;
        }
        let Some(place) = place_of(view, n.parent.as_deref()) else {
            continue;
        };
        let lines = want.declare(n).into_iter().map(Piece::new).collect();
        index.put(&mut plan, place, lines);
    }
    let drawn: HashSet<usize> = want.assign_moved(view).into_values().collect();
    let new: Vec<Piece> = (want.links.iter().enumerate())
        .filter(|(i, _)| !drawn.contains(i))
        .map(|(_, l)| Piece {
            text: want.link_text(l),
            links: vec![None],
        })
        .collect();
    if !new.is_empty() {
        index.put(&mut plan, Place::Top, new);
    }
    run(index, plan)
}

/// Set colours, widths and fonts that were changed on the canvas.
fn restyle(text: String, want: &Want) -> String {
    let styled = want.nodes.iter().any(|n| !n.style.is_empty())
        || want.links.iter().any(|l| !l.style.is_empty());
    if !styled {
        return text;
    }
    let view = want.read(&text);
    let index = Index::new(&view);
    let mut plan = Plan::default();
    let mut new = Vec::new();
    let stmts = view.stmts();
    let missing = |want: &style::Props, now: style::Props| -> style::Props {
        want.iter().filter(|p| !now.contains(p)).cloned().collect()
    };
    let mut set = |own: Option<usize>, start: String, props: style::Props| {
        if props.is_empty() {
            return;
        }
        match own {
            Some(i) => {
                let text = style::with_props(view.at(&stmts[i].range), &props);
                plan.replace.insert(i, vec![Piece::new(text)]);
            }
            None => new.push(Piece::new(style::with_props(&start, &props))),
        }
    };
    for n in &view.parsed.sheet.nodes {
        let Some(w) = want.node(view.label(n.id)) else {
            continue;
        };
        let own = stmts.iter().rposition(|s| match &s.kind {
            StmtKind::Refs(names) => {
                names.len() == 1
                    && view.at(&names[0]) == n.key
                    && style::is_style(view.at(&s.range))
            }
            _ => false,
        });
        let props = missing(&w.style, style::node_props(n));
        set(own, format!("style {}", n.key), props);
    }
    let assigned = want.assign_moved(&view);
    let numbers: HashMap<Id, usize> = (view.parsed.map.links().enumerate())
        .filter_map(|(i, l)| Some((l.id?, i)))
        .collect();
    for l in &view.parsed.sheet.links {
        let (Some(&w), Some(number)) = (assigned.get(&l.id), numbers.get(&l.id)) else {
            continue;
        };
        let number = number.to_string();
        let own = stmts
            .iter()
            .rposition(|s| matches!(&s.kind, StmtKind::LinkRefs(list) if view.at(list) == number));
        let props = missing(&want.links[w].style, style::link_props(l));
        set(own, format!("linkStyle {number}"), props);
    }
    if !new.is_empty() {
        // Next to the other style lines, if there are any at the top level.
        let last = stmts.iter().rposition(|s| {
            s.parent.is_none() && matches!(s.kind, StmtKind::Refs(_) | StmtKind::LinkRefs(_))
        });
        match last {
            Some(i) => {
                let line = index.line_of[i];
                let indent = index.indent(line);
                let lines = new.into_iter().map(|p| Piece {
                    text: format!("{indent}{}", p.text),
                    links: p.links,
                });
                plan.after.entry(line).or_default().extend(lines);
            }
            None => index.put(&mut plan, Place::Top, new),
        }
    }
    index.apply(plan).0
}
