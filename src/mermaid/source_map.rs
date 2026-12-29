//! Which bytes of a Mermaid text belong to which shape.
//!
//! Parsers record every statement they understand while they read it, so the map
//! can never disagree with the diagram. The minimal-diff writer ([`super::patch`])
//! edits these ranges, and an editor can look up the lines of a shape or the shape
//! under the cursor.
//!
//! To support another diagram type, call [`SourceMap::push`] from its parser with
//! slices of the source text; nothing else is needed for lookups.

use crate::{
    model::{Id, Sheet},
    sequence::Event,
};
use std::{collections::HashMap, ops::Range};

/// One appearance of a node in the text: `A`, `A[Label]`, `A[Label]:::css`.
#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    pub node: Id,
    pub range: Range<usize>,
    /// The identifier itself.
    pub key: Range<usize>,
    /// Brackets and label (`[Label]`), when the mention declares them.
    pub shape: Option<Range<usize>>,
    /// Text between the brackets, quotes included.
    pub label: Option<Range<usize>>,
}

/// The connector between two neighbouring groups of a statement. `A & B --> C`
/// draws two links with one hop.
#[derive(Clone, Debug, PartialEq)]
pub struct Hop {
    /// Operator plus its label.
    pub range: Range<usize>,
    /// Operator alone; contains the label when it is written inline (`-- text -->`).
    pub op: Range<usize>,
    /// Raw label text, quotes included.
    pub label: Option<Range<usize>>,
    pub links: Vec<HopLink>,
}

/// `id` is `None` when the text draws a link that has no canvas counterpart
/// (a self-loop or an invisible `~~~` link); it still counts for `linkStyle`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HopLink {
    pub id: Option<Id>,
    pub from: Id,
    pub to: Id,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    /// `flowchart LR`, `erDiagram`, ...
    Header,
    /// Node declarations and edges: groups of nodes joined by hops. `block` marks
    /// a declaration that opens a `{ ... }` body.
    Graph {
        groups: Vec<Vec<Mention>>,
        hops: Vec<Hop>,
        block: bool,
    },
    /// `subgraph ...` / `namespace ... {`.
    Open(Mention),
    /// `end` / `}` of a container or of a declaration body.
    Close(Id),
    /// An attribute, method or annotation line of `node`; `text` is the member alone.
    Member { node: Id, text: Range<usize> },
    /// `style`, `class`, `click`, `note for`, ... : names the nodes it applies to.
    Refs(Vec<Range<usize>>),
    /// `e1@{ animate: true }`: the name of an edge, and the links it draws.
    EdgeRefs { name: Range<usize>, links: Vec<Id> },
    /// `linkStyle 0,1 ...`: the index list.
    LinkRefs(Range<usize>),
    /// `direction LR`.
    Direction,
    /// A line of a sequence diagram.
    Step(Step),
    /// Anything the parser skips.
    Other,
}

/// A statement of a `sequenceDiagram`. Order matters there, so it says what
/// happens; a participant declaration has no event.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// `A->>+B: hi` sends a message and starts an activation.
    pub events: Vec<Event>,
    /// Participants, as they are named here.
    pub who: Vec<(Id, Range<usize>)>,
    /// Keyword, arrow, or place of a note (`right of A`).
    pub word: Range<usize>,
    /// The `+` or `-` after an arrow.
    pub mark: Option<Range<usize>>,
    /// Text after `:`, `as` or the keyword of a block.
    pub label: Option<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    /// The statement without indentation, separators or trailing comment.
    pub range: Range<usize>,
    /// Innermost container the statement is written in.
    pub parent: Option<Id>,
    pub kind: StmtKind,
}

impl Stmt {
    pub fn mentions(&self) -> impl Iterator<Item = &Mention> {
        let (groups, open): (&[Vec<Mention>], Option<&Mention>) = match &self.kind {
            StmtKind::Graph { groups, .. } => (groups, None),
            StmtKind::Open(m) => (&[], Some(m)),
            _ => (&[], None),
        };
        groups.iter().flatten().chain(open)
    }
    pub fn hops(&self) -> &[Hop] {
        match &self.kind {
            StmtKind::Graph { hops, .. } => hops,
            _ => &[],
        }
    }
}

/// Statements of one Mermaid text, in reading order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceMap {
    pub stmts: Vec<Stmt>,
    base: usize,
    len: usize,
}

impl SourceMap {
    pub(super) fn new(source: &str) -> Self {
        Self {
            stmts: Vec::new(),
            base: source.as_ptr() as usize,
            len: source.len(),
        }
    }

    /// Byte range of `part`, which must be a slice of the source text.
    pub(super) fn span(&self, part: &str) -> Range<usize> {
        let start = (part.as_ptr() as usize).wrapping_sub(self.base);
        debug_assert!(start <= self.len && start + part.len() <= self.len);
        start..start + part.len()
    }

    pub(super) fn push(&mut self, stmt: &str, parent: Option<Id>, kind: StmtKind) {
        let range = self.span(stmt);
        self.stmts.push(Stmt {
            range,
            parent,
            kind,
        });
    }

    pub(super) fn mention(
        &self,
        node: Id,
        expr: &str,
        key: &str,
        shape: Option<&str>,
        label: Option<&str>,
    ) -> Mention {
        Mention {
            node,
            range: self.span(expr),
            key: self.span(key),
            shape: shape.map(|s| self.span(s)),
            label: label.map(|s| self.span(s)),
        }
    }

    /// A container header whose name part is `rest`: `K["Title"]` or a bare title.
    pub(super) fn header_mention(&self, node: Id, stmt: &str, rest: &str) -> Mention {
        let Some(at) = rest.find('[') else {
            return self.mention(node, stmt, rest, None, None);
        };
        let shape = &rest[at..];
        let label = shape[1..].trim_end_matches(']').trim();
        self.mention(node, stmt, rest[..at].trim(), Some(shape), Some(label))
    }

    /// An entity or class name: `NAME`, `NAME["Label"]`, `NAME~T~`, `NAME:::css`.
    pub(super) fn name_mention(&self, node: Id, expr: &str) -> Mention {
        let (name, shape) = split_name(expr);
        let label = shape.map(|s| s[1..].trim_end_matches(']').trim());
        self.mention(node, expr, name, shape, label)
    }

    /// A declaration of one name, optionally opening a `{ ... }` body.
    pub(super) fn push_decl(
        &mut self,
        stmt: &str,
        parent: Option<Id>,
        node: Id,
        expr: &str,
        block: bool,
    ) {
        let groups = vec![vec![self.name_mention(node, expr)]];
        self.push(
            stmt,
            parent,
            StmtKind::Graph {
                groups,
                hops: vec![],
                block,
            },
        );
    }

    /// A relation between two names; `label` is the text after `:`.
    pub(super) fn push_relation(
        &mut self,
        stmt: &str,
        parent: Option<Id>,
        ends: [(Id, &str); 2],
        op: &str,
        label: Option<&str>,
        id: Option<Id>,
    ) {
        let [(from, a), (to, b)] = ends;
        let groups = vec![
            vec![self.name_mention(from, a)],
            vec![self.name_mention(to, b)],
        ];
        let hops = vec![self.hop(op, op, label, vec![HopLink { id, from, to }])];
        self.push(
            stmt,
            parent,
            StmtKind::Graph {
                groups,
                hops,
                block: false,
            },
        );
    }

    pub(super) fn hop(
        &self,
        token: &str,
        op: &str,
        label: Option<&str>,
        links: Vec<HopLink>,
    ) -> Hop {
        Hop {
            range: self.span(token),
            op: self.span(op),
            label: label.map(|l| self.span(l)),
            links,
        }
    }

    /// Every link the text draws, in the order `linkStyle` counts them.
    pub fn links(&self) -> impl Iterator<Item = &HopLink> {
        self.stmts
            .iter()
            .flat_map(|s| s.hops())
            .flat_map(|h| &h.links)
    }
}

/// The name in `NAME["Label"]:::css` as it is written, and its `["Label"]`. A
/// name in quotes or backticks can hold anything.
pub(super) fn split_name(expr: &str) -> (&str, Option<&str>) {
    let expr = expr.trim();
    let quoted = ['"', '`']
        .iter()
        .find_map(|q| expr.strip_prefix(*q)?.find(*q));
    let from = quoted.map_or(0, |end| end + 2);
    let core = match expr[from..].find(":::") {
        Some(at) => expr[..from + at].trim(),
        None => expr,
    };
    match core[from.min(core.len())..].find('[') {
        Some(at) => (core[..from + at].trim(), Some(&core[from + at..])),
        None => (core, None),
    }
}

/// Kind of a styling or interaction statement (`style A ...`, `class A,B hot`,
/// `click A ...`, `note for A ...`, `linkStyle 0 ...`), or `None` for others.
pub(super) fn reference_kind(map: &SourceMap, stmt: &str) -> Option<StmtKind> {
    let mut words = stmt.split_whitespace();
    let first = words.next()?;
    let word = first.to_ascii_lowercase();
    // The first word of `rest`, or a name in backticks.
    let name = |rest: &'_ str| -> usize {
        let quoted = rest.strip_prefix('`').and_then(|r| r.find('`'));
        quoted.map_or_else(
            || rest.find(char::is_whitespace).unwrap_or(rest.len()),
            |end| end + 2,
        )
    };
    let after = stmt[first.len()..].trim_start();
    let names = match word.as_str() {
        "style" | "class" | "click" | "callback" | "link" => &after[..name(after)],
        "cssclass" => words.next()?.trim_matches('"'),
        "note" if words.next()?.eq_ignore_ascii_case("for") => {
            let after = after[3..].trim_start();
            after[..name(after)].split('"').next().unwrap_or("")
        }
        "linkstyle" => {
            let list = words.next()?;
            return list
                .starts_with(|c: char| c.is_ascii_digit())
                .then(|| StmtKind::LinkRefs(map.span(list)));
        }
        _ => return None,
    };
    let names: Vec<_> = names
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| map.span(n))
        .collect();
    (!names.is_empty()).then_some(StmtKind::Refs(names))
}

/// A piece of text that stands for one shape or connector.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: Id,
    /// The name, label or arrow itself.
    pub token: Range<usize>,
    /// The statement around it.
    pub stmt: Range<usize>,
}

impl SourceMap {
    /// Everything in `source` that stands for something in `sheet`, both read from
    /// it by [`super::locate`]. Within a statement nodes come before connectors.
    pub fn marks(&self, source: &str, sheet: &Sheet) -> Vec<Mark> {
        let mut by_key: HashMap<&str, Id> =
            sheet.nodes.iter().map(|n| (n.key.as_str(), n.id)).collect();
        // A name in quotes is not its key.
        for m in self.stmts.iter().flat_map(Stmt::mentions) {
            by_key.entry(&source[m.key.clone()]).or_insert(m.node);
        }
        let links: Vec<&HopLink> = self.links().collect();
        let mut out = vec![];
        for s in &self.stmts {
            let mut add = |id: Id, token: &Range<usize>| {
                out.push(Mark {
                    id,
                    token: token.clone(),
                    stmt: s.range.clone(),
                })
            };
            match &s.kind {
                StmtKind::Graph { groups, hops, .. } => {
                    for m in groups.iter().flatten() {
                        add(m.node, &m.range);
                    }
                    for h in hops {
                        for id in h.links.iter().filter_map(|l| l.id) {
                            add(id, &h.range);
                            if let Some(label) = &h.label {
                                add(id, label);
                            }
                        }
                    }
                }
                StmtKind::Open(m) => add(m.node, &s.range),
                StmtKind::Close(id) | StmtKind::Member { node: id, .. } => add(*id, &s.range),
                StmtKind::Refs(names) => {
                    for r in names {
                        if let Some(id) = by_key.get(&source[r.clone()]) {
                            add(*id, r);
                        }
                    }
                }
                StmtKind::EdgeRefs { name, links } => {
                    for id in links {
                        add(*id, name);
                    }
                }
                StmtKind::LinkRefs(list) => {
                    let mut at = list.start;
                    for part in source[list.clone()].split(',') {
                        let link = part.trim().parse().ok().and_then(|i: usize| links.get(i));
                        if let Some(id) = link.and_then(|l| l.id) {
                            add(id, &(at..at + part.len()));
                        }
                        at += part.len() + 1;
                    }
                }
                StmtKind::Step(step) => {
                    for (id, name) in &step.who {
                        add(*id, name);
                    }
                    // A declaration is about its participant.
                    let own = step.events.first().map(Event::id);
                    if let Some(id) = own.or(step.who.first().map(|w| w.0)) {
                        add(id, &step.word);
                        if let Some(label) = &step.label {
                            add(id, label);
                        }
                    }
                    if let (Some(e), Some(mark)) = (step.events.get(1), &step.mark) {
                        add(e.id(), mark);
                    }
                }
                StmtKind::Header | StmtKind::Direction | StmtKind::Other => {}
            }
        }
        out
    }
}
