//! What a text written anew would no longer say.
//!
//! A canvas shows only part of a Mermaid text: no `:::class`, no `click`, no
//! `~~~` link, and `==>` looks like `-->`. Before such a text replaces the old one,
//! everything the old one says about shapes that are still there is looked up.

use super::{want::same_op, want::View, Patched};
use crate::{
    mermaid::{
        flow_syntax::brackets,
        source_map::{Hop, HopLink, Mention, Stmt, StmtKind},
        style, Flavor,
    },
    model::{Id, Kind, Link, Sheet},
};
use std::collections::{HashMap, HashSet};

/// Compare `old` with `new.text`. `ids` gives the id in `old` of each part of
/// `now`, the edited `before`. Every entry of the result can be read by the user.
pub(super) fn between(
    old: &View,
    ids: &HashMap<Id, Id>,
    before: &Sheet,
    new: &Patched,
    now: &Sheet,
) -> Vec<String> {
    let to: HashMap<Id, Id> = (ids.iter())
        .filter_map(|(canvas, id)| Some((*id, *new.ids.get(canvas)?)))
        .collect();
    let canvas: HashMap<Id, Id> = ids.iter().map(|(canvas, id)| (*id, *canvas)).collect();
    let new = View::of(&new.text);
    let ctx = Loss {
        old,
        new: &new,
        to,
        canvas,
        before,
        now,
    };
    let mut out = Vec::new();
    ctx.names(&mut out);
    ctx.mentions(&mut out);
    ctx.links(&mut out);
    ctx.references(&mut out);
    ctx.others(&mut out);
    ctx.steps(&mut out);
    let mut seen = HashSet::new();
    out.retain(|l| seen.insert(l.clone()));
    out
}

struct Loss<'a> {
    old: &'a View,
    new: &'a View,
    /// Id in the old text to id in the new one, for what both have.
    to: HashMap<Id, Id>,
    /// Id in the old text to id on the canvas.
    canvas: HashMap<Id, Id>,
    before: &'a Sheet,
    now: &'a Sheet,
}

fn squeezed(s: &str) -> String {
    s.split_whitespace().collect()
}

/// What stands around the name and the brackets: `:::css`, `@{ ... }`, ` e1@`.
fn extra(view: &View, m: &Mention) -> String {
    let end = m.shape.as_ref().map_or(m.key.end, |s| s.end);
    let (from, to) = (m.range.start.min(m.key.start), m.range.end.max(end));
    squeezed(&format!(
        "{}{}",
        view.at(&(from..m.key.start)),
        view.at(&(end..to))
    ))
}

/// The arrow alone: `==>` for `== text ==>`.
fn arrow(view: &View, hop: &Hop) -> String {
    let op = view.at(&hop.op);
    match &hop.label {
        Some(l) if hop.op.contains(&l.start) => {
            let close = view.at(&(l.end..hop.op.end));
            let close = close.trim_start_matches('"').trim();
            let start = op.starts_with(['<', 'x', 'o']).then(|| &op[..1]);
            let dash = if close.starts_with('.') { "-" } else { "" };
            format!("{}{dash}{close}", start.unwrap_or(""))
        }
        _ => squeezed(op),
    }
}

/// The words of a `style`, `class`, `click` or `linkStyle` line that say what it
/// does, without the names it is for. Style properties count one by one; those
/// the canvas shows are only their name, since it can have changed the value.
fn says(view: &View, s: &Stmt, names: &std::ops::Range<usize>) -> Vec<String> {
    let head = view.at(&(s.range.start..names.start));
    let word = head.split_whitespace().next().unwrap_or("");
    let rest = view.at(&(names.end..s.range.end)).trim();
    let styles = ["style", "linkstyle"];
    if !styles.iter().any(|w| word.eq_ignore_ascii_case(w)) {
        return vec![squeezed(&format!("{head}{rest}"))];
    }
    let shown = style::shown(matches!(s.kind, StmtKind::LinkRefs(_)));
    rest.split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| match p.split_once(':') {
            Some((k, _)) if shown.contains(&k.trim()) => k.trim().to_string(),
            _ => squeezed(p),
        })
        .collect()
}

impl Loss<'_> {
    fn name(&self, id: Id) -> &str {
        let key = self.old.label(id);
        self.old.quoted.get(key).map_or(key, String::as_str)
    }

    /// Is the shape `id` of the old text still on the canvas?
    fn alive(&self, id: Id) -> bool {
        self.canvas.contains_key(&id)
    }

    fn names(&self, out: &mut Vec<String>) {
        for n in &self.old.parsed.sheet.nodes {
            // A namespace has no title apart from its name, and notes have none.
            let titled = self.old.parsed.flavor == Flavor::Class && n.kind == Kind::Container;
            if !self.alive(n.id) || titled || n.key.is_empty() {
                continue;
            }
            let written = |view: &View, id: Id| {
                let key = view.label(id);
                view.quoted.get(key).cloned().unwrap_or(key.to_string())
            };
            let new = self.to.get(&n.id).map(|id| written(self.new, *id));
            if new.as_deref() != Some(self.name(n.id)) {
                out.push(format!("the name {}", self.name(n.id)));
            }
        }
    }

    fn mentions(&self, out: &mut Vec<String>) {
        let flow = self.old.parsed.flavor == Flavor::Flowchart;
        let mut has: HashSet<(Id, String)> = HashSet::new();
        let mut shapes: HashMap<Id, &str> = HashMap::new();
        for m in self.new.stmts().iter().flat_map(Stmt::mentions) {
            has.insert((m.node, extra(self.new, m)));
            if let Some(s) = &m.shape {
                shapes.insert(m.node, self.new.at(s));
            }
        }
        for stmt in self.old.stmts() {
            for m in stmt.mentions().filter(|m| self.alive(m.node)) {
                let Some(to) = self.to.get(&m.node) else {
                    continue;
                };
                // The words `subgraph` and `namespace` are around the name as well.
                let open = matches!(stmt.kind, StmtKind::Open(_));
                let extra = extra(self.old, m);
                if !open && !extra.is_empty() && !has.contains(&(*to, extra.clone())) {
                    out.push(format!("{extra} on {}", self.name(m.node)));
                }
                // Brackets that look like others on the canvas.
                let (Some(shape), true) = (&m.shape, flow && !open) else {
                    continue;
                };
                let kind = |view: &View, id: Id| view.parsed.sheet.node(id).map(|n| n.kind);
                let was = brackets(self.old.at(shape));
                let is = shapes.get(to).map(|s| brackets(s));
                if is != Some(was) && kind(self.old, m.node) == kind(self.new, *to) {
                    out.push(format!("the shape {}{}{}", self.name(m.node), was.0, was.1));
                }
            }
        }
    }

    /// Did the canvas leave the operator of this link alone?
    fn same_op(&self, id: Id) -> bool {
        let link = |s: &'_ Sheet| -> Option<Link> { s.link(*self.canvas.get(&id)?).cloned() };
        let (Some(a), Some(b)) = (link(self.before), link(self.now)) else {
            return false;
        };
        (a.from, a.to) == (b.from, b.to) && same_op(&a, &b)
    }

    fn links(&self, out: &mut Vec<String>) {
        // An entity relation is drawn in full, in words or in symbols.
        let er = self.old.parsed.flavor == Flavor::Er;
        let mut has: HashMap<(Id, Id, String), usize> = HashMap::new();
        for stmt in self.new.stmts() {
            for hop in stmt.hops() {
                for l in &hop.links {
                    let op = if er {
                        String::new()
                    } else {
                        arrow(self.new, hop)
                    };
                    *has.entry((l.from, l.to, op)).or_default() += 1;
                }
            }
        }
        let mut check = |l: &HopLink, hop: &Hop| {
            let gone = !self.alive(l.from) || !self.alive(l.to);
            if gone || l.id.is_some_and(|id| !self.same_op(id)) {
                return;
            }
            let op = arrow(self.old, hop);
            let ends = self.to.get(&l.from).zip(self.to.get(&l.to));
            let slot = ends.and_then(|(a, b)| {
                let op = if er { String::new() } else { op.clone() };
                has.get_mut(&(*a, *b, op)).filter(|n| **n > 0)
            });
            match slot {
                Some(n) => *n -= 1,
                None => out.push(format!(
                    "the link {} {op} {}",
                    self.name(l.from),
                    self.name(l.to)
                )),
            }
        };
        for hop in self.old.stmts().iter().flat_map(|s| s.hops()) {
            for l in &hop.links {
                check(l, hop);
            }
        }
    }

    fn references(&self, out: &mut Vec<String>) {
        let mut names: HashSet<(String, String)> = HashSet::new();
        let mut links: HashSet<String> = HashSet::new();
        for s in self.new.stmts() {
            match &s.kind {
                StmtKind::Refs(list) => {
                    let span = list[0].start..list[list.len() - 1].end;
                    for what in says(self.new, s, &span) {
                        for n in list {
                            names.insert((self.new.at(n).to_string(), what.clone()));
                        }
                    }
                }
                StmtKind::LinkRefs(list) => links.extend(says(self.new, s, list)),
                _ => {}
            }
        }
        let order: Vec<&HopLink> = self.old.parsed.map.links().collect();
        for s in self.old.stmts() {
            let kept = match &s.kind {
                StmtKind::Refs(list) => {
                    let span = list[0].start..list[list.len() - 1].end;
                    let what = says(self.old, s, &span);
                    let mut list = (list.iter())
                        .map(|n| self.old.at(n))
                        .filter(|n| self.old.ids.get(*n).is_none_or(|id| self.alive(*id)));
                    list.all(|n| {
                        what.iter()
                            .all(|w| names.contains(&(n.to_string(), w.clone())))
                    })
                }
                StmtKind::LinkRefs(list) => {
                    let mut numbers = (self.old.at(list).split(','))
                        .filter_map(|n| order.get(n.trim().parse::<usize>().ok()?));
                    let used = numbers.any(|l| match l.id {
                        Some(id) => self.alive(id),
                        None => self.alive(l.from) && self.alive(l.to),
                    });
                    !used || says(self.old, s, list).iter().all(|w| links.contains(w))
                }
                _ => continue,
            };
            if !kept {
                out.push(format!("the line \"{}\"", self.old.at(&s.range)));
            }
        }
    }

    /// The direction of the diagram, and lines nobody here understands.
    fn others(&self, out: &mut Vec<String>) {
        let line = |view: &View, s: &Stmt| -> Option<(Option<String>, String)> {
            let text = view.at(&s.range);
            let parent = s.parent.map(|p| view.label(p).to_string());
            let turn = |word: Option<&str>| {
                let word = word?.trim_end_matches(';').to_ascii_uppercase();
                let word = if word == "TD" { "TB".into() } else { word };
                Some((parent.clone(), format!("direction {word}")))
            };
            match s.kind {
                StmtKind::Header if view.parsed.flavor == Flavor::Flowchart => {
                    turn(text.split_whitespace().nth(1))
                }
                StmtKind::Direction => turn(text.split_whitespace().nth(1)),
                StmtKind::Other => Some((None, squeezed(text))),
                _ => None,
            }
        };
        let mut has: HashMap<_, usize> = HashMap::new();
        for l in self.new.stmts().iter().filter_map(|s| line(self.new, s)) {
            *has.entry(l).or_default() += 1;
        }
        for s in self.old.stmts() {
            if s.parent.is_some_and(|p| !self.alive(p)) && s.kind == StmtKind::Direction {
                continue;
            }
            let Some(l) = line(self.old, s) else {
                continue;
            };
            match has.get_mut(&l).filter(|n| **n > 0) {
                Some(n) => *n -= 1,
                None => out.push(format!("the line \"{}\"", self.old.at(&s.range))),
            }
        }
    }

    /// Arrows of a sequence diagram.
    fn steps(&self, out: &mut Vec<String>) {
        let words = |view: &View| -> HashMap<Id, String> {
            (view.stmts().iter())
                .filter_map(|s| match &s.kind {
                    StmtKind::Step(step) => {
                        Some((step.events.first()?.id(), view.at(&step.word).to_string()))
                    }
                    _ => None,
                })
                .collect()
        };
        let (old, new) = (words(self.old), words(self.new));
        for l in &self.old.parsed.sheet.links {
            let Some(word) = old.get(&l.id).filter(|_| self.same_op(l.id)) else {
                continue;
            };
            if self.to.get(&l.id).and_then(|id| new.get(id)) != Some(word) {
                out.push(format!("the arrow {word} of \"{}\"", l.text));
            }
        }
    }
}
