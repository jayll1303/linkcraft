//! Canvas edits written back into a `sequenceDiagram`.
//!
//! Order is meaning here, so the statements are lined up with what happens on the
//! canvas from top to bottom. Whatever still comes in the same order keeps its
//! line; the rest is taken out, or put in where it now happens.

use super::{
    edit::{Index, Piece, Plan},
    layout_lines,
    want::View,
    Patched, Scope,
};
use crate::{
    mermaid::{
        fresh_key,
        sequence::{self as text, Line},
        source_map::{Step, Stmt, StmtKind},
    },
    model::{Id, Node, Sheet},
    sequence::{is_part, participants, supported, Event},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
};

type Names = HashMap<Id, String>;

/// The text for `now`. `before` is what `base` drew, and `ids` the id in the text
/// of each of its shapes. `None` when no local edit gives the wanted diagram.
pub(super) fn patch(
    base: &View,
    before: &Sheet,
    ids: &HashMap<Id, Id>,
    now: &Sheet,
    unplaced: &HashSet<Id>,
) -> Option<Patched> {
    if is_other(now) {
        return None;
    }
    let known = |id: Id| ids.get(&id).copied();
    let before = renumber(&supported(before), &known)?;
    let (mut now, ids) = adopt(base, &before, ids, &supported(now))?;
    let names = names(base, &now);
    // A participant without a label shows its name.
    let nameless = |n: &&mut Node| n.kind.is_lifeline() && text::escape(&n.text).is_empty();
    for n in now.nodes.iter_mut().filter(nameless) {
        n.text = text::unescape(&names[&n.id]);
    }
    let text = steps(base, &before, &now, &names)?;
    let text = columns(text, &now, &names)?;
    let text = labels(text, &now, &names)?;
    let new = |id: &Id| ids.get(id).copied();
    let unplaced: HashSet<Id> = unplaced.iter().filter_map(new).collect();
    let mut text = layout(text, base, &before, &now, &unplaced)?;
    // A stage that saw a single line could not tell how lines end here.
    if base.text.contains("\r\n") && !text.contains("\r\n") {
        text = text.replace('\n', "\r\n");
    }
    let found = ids_in(&text, &now)?;
    let ids = (ids.into_iter())
        .filter_map(|(canvas, id)| Some((canvas, *found.get(&id)?)))
        .collect();
    let scope = if text == base.text {
        Scope::Unchanged
    } else {
        Scope::Minimal
    };
    Some(Patched { text, scope, ids })
}

/// Has the page become a diagram of another type?
pub(super) fn is_other(sheet: &Sheet) -> bool {
    participants(sheet).is_empty() && sheet.nodes.iter().any(|n| !is_part(n.kind))
}

/// The id in `text` of every shape and message of `sheet`, if it draws the same.
pub(super) fn ids_in(text: &str, sheet: &Sheet) -> Option<HashMap<Id, Id>> {
    let sheet = supported(sheet);
    if participants(&sheet).is_empty() {
        // Blocks may be left; without participants they are not a diagram yet.
        let view = read(text)?;
        return participants(&view.parsed.sheet)
            .is_empty()
            .then(HashMap::new);
    }
    let drawn = crate::mermaid::decode(text).ok()?;
    let (a, b) = (numbered(&sheet), numbered(&drawn));
    if text::encode_body(&a) != text::encode_body(&b) {
        return None;
    }
    let people = participants(&a).into_iter().zip(participants(&b));
    let mut out: HashMap<Id, Id> = people.map(|(a, b)| (a.id, b.id)).collect();
    let events = text::body(&a).into_iter().zip(text::body(&b));
    out.extend(events.map(|(a, b)| (a.event.id(), b.event.id())));
    Some(out)
}

/// `sheet` with keys that only depend on the order of its participants.
fn numbered(sheet: &Sheet) -> Sheet {
    let order: Vec<Id> = participants(sheet).iter().map(|n| n.id).collect();
    let mut out = sheet.clone();
    for n in &mut out.nodes {
        if let Some(i) = order.iter().position(|id| *id == n.id) {
            if text::escape(&n.text).is_empty() {
                n.text.clone_from(&n.key);
            }
            n.key = format!("p{i}");
        }
    }
    out
}

fn renumber(sheet: &Sheet, new: &dyn Fn(Id) -> Option<Id>) -> Option<Sheet> {
    let mut out = sheet.clone();
    for n in &mut out.nodes {
        n.id = new(n.id)?;
        n.parent = n.parent.and_then(new);
    }
    for l in &mut out.links {
        (l.id, l.from, l.to) = (new(l.id)?, new(l.from)?, new(l.to)?);
    }
    Some(out)
}

/// `now` with the ids of the text for everything that was in it, and new ids for
/// the rest. Also gives the new id of each canvas id.
fn adopt(
    base: &View,
    before: &Sheet,
    ids: &HashMap<Id, Id>,
    now: &Sheet,
) -> Option<(Sheet, HashMap<Id, Id>)> {
    let old: HashMap<Id, &Node> = before.nodes.iter().map(|n| (n.id, n)).collect();
    let old_links: HashSet<Id> = before.links.iter().map(|l| l.id).collect();
    let mut out: HashMap<Id, Id> = HashMap::new();
    let mut used: HashSet<Id> = HashSet::new();
    let kind = |n: &Node| (!n.kind.is_lifeline()).then_some(n.kind);
    for n in &now.nodes {
        let Some(id) = ids.get(&n.id) else { continue };
        let same = |o: &&Node| kind(o) == kind(n) && o.key == n.key;
        if old.get(id).is_some_and(same) && used.insert(*id) {
            out.insert(n.id, *id);
        }
    }
    for n in now.nodes.iter().filter(|n| n.kind.is_lifeline()) {
        if let Some(id) = base.ids.get(&n.key).filter(|_| !out.contains_key(&n.id)) {
            if used.insert(*id) {
                out.insert(n.id, *id);
            }
        }
    }
    for l in &now.links {
        if let Some(id) = ids.get(&l.id).filter(|id| old_links.contains(id)) {
            out.insert(l.id, *id);
        }
    }
    let all = before.nodes.iter().map(|n| n.id);
    let all = all.chain(before.links.iter().map(|l| l.id));
    let mut next = all.max().unwrap_or(1);
    let items = now.nodes.iter().map(|n| n.id);
    for id in items.chain(now.links.iter().map(|l| l.id)) {
        out.entry(id).or_insert_with(|| {
            next += 1;
            next
        });
    }
    let sheet = renumber(now, &|id| out.get(&id).copied())?;
    Some((sheet, out))
}

/// What each participant of `now` is called in the text.
fn names(base: &View, now: &Sheet) -> Names {
    let mut out: Names = HashMap::new();
    for (id, name) in named(base) {
        out.entry(id).or_insert_with(|| name.to_string());
    }
    let mut taken: HashSet<String> = out.values().cloned().collect();
    taken.extend(base.parsed.sheet.nodes.iter().map(|n| n.key.clone()));
    for (i, n) in participants(now).into_iter().enumerate() {
        if !out.contains_key(&n.id) {
            let own = text::is_valid_key(&n.key) && taken.insert(n.key.clone());
            let name = if own {
                n.key.clone()
            } else {
                fresh_key(n, i, text::is_valid_key, &mut taken)
            };
            out.insert(n.id, name);
        }
    }
    out
}

fn step(s: &Stmt) -> Option<&Step> {
    match &s.kind {
        StmtKind::Step(step) => Some(step),
        _ => None,
    }
}

/// Every participant as it is named, in reading order.
fn named(view: &View) -> impl Iterator<Item = (Id, &str)> {
    let steps = view.stmts().iter().filter_map(step);
    steps.flat_map(|s| s.who.iter().map(|(id, r)| (*id, view.at(r))))
}

fn read(text: &str) -> Option<View> {
    let view = View::of(text);
    let rows = view.parsed.rows.as_ref()?;
    rows.error.is_none().then_some(view)
}

/// The longest run of `items` whose positions only grow.
fn in_order(items: &[Option<usize>]) -> HashSet<usize> {
    // For each length, the item a run of that length ends with at the earliest.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; items.len()];
    for (i, at) in items.iter().enumerate() {
        let Some(at) = at else { continue };
        let len = ends.partition_point(|e| items[*e].is_some_and(|p| p < *at));
        before[i] = len.checked_sub(1).map(|l| ends[l]);
        if len == ends.len() {
            ends.push(i);
        } else {
            ends[len] = i;
        }
    }
    std::iter::successors(ends.last().copied(), |i| before[*i]).collect()
}

// ---------------------------------------------------------------------------
// Messages, activations, notes and blocks
// ---------------------------------------------------------------------------

/// The statements of a sheet. `deactivate` always ends the bar that was started
/// last, so bars of one participant that overlap trade their ends.
fn script(sheet: &Sheet) -> Vec<Line> {
    let mut open: HashMap<Id, Vec<Id>> = HashMap::new();
    let mut out = text::body(sheet);
    for line in &mut out {
        match line.event {
            Event::Activate(id) => open.entry(line.who[0]).or_default().push(id),
            Event::Deactivate(_) => {
                if let Some(id) = open.get_mut(&line.who[0]).and_then(Vec::pop) {
                    line.event = Event::Deactivate(id);
                }
            }
            _ => {}
        }
    }
    out
}

/// Can `mark` (`+` or `-`) after a message stand for `bar`?
fn fits_mark(message: &Line, bar: &Line) -> bool {
    match bar.event {
        Event::Activate(_) => bar.who[0] == message.who[1],
        _ => bar.who[0] == message.who[0],
    }
}

/// A statement with new content; everything that did not change keeps its bytes.
fn reword(view: &View, i: usize, old: &Line, new: &Line, names: &Names, mark: bool) -> String {
    let stmt = &view.stmts()[i];
    let Some(step) = step(stmt) else {
        return view.at(&stmt.range).to_string();
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    match new.event {
        Event::Note(_) => {
            let set = |l: &Line| l.who.iter().copied().collect::<HashSet<Id>>();
            if old.word != new.word || set(old) != set(new) {
                edits.push((step.word.clone(), new.place(names)));
            }
        }
        _ => {
            for (k, (_, range)) in step.who.iter().enumerate() {
                if old.who.get(k) != new.who.get(k) {
                    edits.push((range.clone(), names[&new.who[k]].clone()));
                }
            }
            if old.word != new.word {
                edits.push((step.word.clone(), new.word.to_string()));
            }
        }
    }
    if let Some(range) = step.mark.clone().filter(|_| !mark) {
        edits.push((range, String::new()));
    }
    if old.rest != new.rest {
        edits.push(match &step.label {
            Some(range) if new.rest.is_empty() => {
                let gap = view.text[stmt.range.start..range.start].trim_end().len();
                (stmt.range.start + gap..range.end, String::new())
            }
            Some(range) => (range.clone(), new.rest.clone()),
            None => {
                let colon = match new.event {
                    Event::Message(_) => ":",
                    _ => "",
                };
                let end = stmt.range.end;
                (end..end, format!("{colon} {}", new.rest))
            }
        });
    }
    splice_in(view, &stmt.range, edits)
}

fn splice_in(view: &View, stmt: &Range<usize>, edits: Vec<(Range<usize>, String)>) -> String {
    let edits = (edits.into_iter())
        .map(|(r, new)| (r.start - stmt.start..r.end - stmt.start, new))
        .collect();
    super::edit::splice(view.at(stmt), edits)
}

/// New lines by the statement they follow; `None` is the start of the text.
type Added = BTreeMap<Option<usize>, Vec<(String, String)>>;

/// Put changed statements (`None` takes one out) and new lines into the text.
fn write(index: Index, mut changed: HashMap<usize, Option<String>>, added: Added) -> String {
    let mut plan = Plan::default();
    for (anchor, new) in added {
        let Some(i) = anchor else {
            let lines = new.into_iter().map(|(_, t)| Piece::new(t)).collect();
            plan.before.insert(0, lines);
            continue;
        };
        let line = index.line_of[i];
        if index.line_of.get(i + 1) != Some(&line) {
            let lines = new.into_iter().map(|(indent, t)| Piece::new(indent + &t));
            plan.after.entry(line).or_default().extend(lines);
            continue;
        }
        // Statements that share a line stay on it.
        let own = changed
            .remove(&i)
            .unwrap_or_else(|| Some(index.view.at(&index.view.stmts()[i].range).to_string()));
        let texts = own.into_iter().chain(new.into_iter().map(|(_, t)| t));
        plan.replace.insert(i, texts.map(Piece::new).collect());
    }
    for (i, new) in changed {
        plan.replace
            .insert(i, new.into_iter().map(Piece::new).collect());
    }
    index.apply(plan).0
}

/// Indentation of lines outside every block.
fn outer_indent(index: &Index) -> String {
    let stmts = index.view.stmts();
    let own = |i: usize| index.indent(index.line_of[i]);
    let outside = |i: &usize| stmts[*i].parent.is_none() && index.is_first(*i);
    let step_at = |i: &usize| step(&stmts[*i]).is_some();
    if let Some(i) = (0..stmts.len()).filter(outside).find(step_at) {
        return own(i);
    }
    let header = stmts.iter().position(|s| s.kind == StmtKind::Header);
    header.map_or(String::new(), |i| own(i) + "    ")
}

fn steps(base: &View, before: &Sheet, now: &Sheet, names: &Names) -> Option<String> {
    let index = Index::new(base);
    let stmts = base.stmts();
    let (old, new) = (script(before), script(now));
    let old_at: HashMap<Event, usize> = (old.iter().enumerate())
        .map(|(i, l)| (l.event, i))
        .collect();
    let new_at: HashMap<Event, usize> = (new.iter().enumerate())
        .map(|(i, l)| (l.event, i))
        .collect();
    let mut stmt_of: HashMap<Event, usize> = HashMap::new();
    for (i, s) in stmts.iter().enumerate() {
        for e in step(s).iter().flat_map(|s| &s.events) {
            old_at.get(e)?;
            stmt_of.insert(*e, i);
        }
    }

    // What keeps its place.
    let places: Vec<Option<usize>> = new.iter().map(|l| old_at.get(&l.event).copied()).collect();
    let mut stays = in_order(&places);
    // Bars still open at the end of the text have no `deactivate` of their own.
    let mut at_end = true;
    for i in (0..new.len()).rev() {
        at_end &= stays.contains(&i) && matches!(new[i].event, Event::Deactivate(_));
        if !at_end && !stmt_of.contains_key(&new[i].event) {
            stays.remove(&i);
        }
    }
    // `->>+` only works while nothing comes between message and bar.
    let pairs: Vec<(Option<usize>, Option<usize>)> = (stmts.iter())
        .filter_map(|s| match step(s)?.events[..] {
            [message, bar] => Some((new_at.get(&message).copied(), new_at.get(&bar).copied())),
            _ => None,
        })
        .collect();
    loop {
        let count = stays.len();
        for (message, bar) in &pairs {
            let (Some(m), Some(b)) = (*message, *bar) else {
                continue;
            };
            let both = stays.contains(&m) && stays.contains(&b);
            let close = m < b && (m..b).all(|i| stays.contains(&i));
            if both && !(close && fits_mark(&new[m], &new[b])) {
                stays.remove(&b);
            }
        }
        // Things of the same moment may be written in any order, but not with
        // something new between them.
        let (mut passed, mut last) = (None, None);
        for (i, line) in new.iter().enumerate() {
            let at = stmt_of.get(&line.event).copied();
            if stays.contains(&i) && (at.is_none() || at >= passed) {
                last = last.max(at);
            } else {
                stays.remove(&i);
                passed = last;
            }
        }
        if stays.len() == count {
            break;
        }
    }

    let first = stmts
        .iter()
        .position(|s| step(s).is_some_and(|s| !s.events.is_empty()));
    let top = first.unwrap_or(stmts.len()).checked_sub(1);
    let outer = outer_indent(&index);
    let mut anchor = top;
    let mut added = Added::new();
    let mut changed: HashMap<usize, Option<String>> = HashMap::new();
    let mut with_message: HashSet<usize> = HashSet::new();
    // Indentation of each open block and of what is in it.
    let mut open: Vec<(String, String)> = Vec::new();
    for (i, line) in new.iter().enumerate() {
        let own = stmt_of.get(&line.event).copied();
        let within = open.last().map_or(&outer, |o| &o.1).clone();
        let indent = match line.event {
            Event::Section(_) => open.last().map_or(&outer, |o| &o.0).clone(),
            Event::End(_) => open.pop().map_or(outer.clone(), |o| o.0),
            _ => within,
        };
        let kept = own.filter(|_| stays.contains(&i));
        if let Event::Frame(id) = line.event {
            let own = kept.map_or(indent.clone(), |s| index.indent(index.line_of[s]));
            let child = kept.and_then(|_| {
                let inside = |s: &usize| {
                    let section = |s: &Step| matches!(s.events[..], [Event::Section(_)]);
                    stmts[*s].parent == Some(id)
                        && index.is_first(*s)
                        && step(&stmts[*s]).is_some_and(|s| !section(s))
                };
                let child = (0..stmts.len()).find(inside)?;
                Some(index.indent(index.line_of[child]))
            });
            let child = child.unwrap_or_else(|| format!("{own}{}", index.unit));
            open.push((own, child));
        }
        if stays.contains(&i) {
            anchor = anchor.max(kept);
            continue;
        }
        if with_message.contains(&i) {
            continue;
        }
        // Moved or new. A moved line takes its own spelling along.
        let mut text = line.show(names);
        if let (Some(s), Some(old_at)) = (own, old_at.get(&line.event)) {
            let events = &step(&stmts[s])?.events;
            if events[0] == line.event {
                let next = new.get(i + 1).filter(|n| {
                    events.get(1) == Some(&n.event)
                        && !stays.contains(&(i + 1))
                        && fits_mark(line, n)
                });
                if next.is_some() {
                    with_message.insert(i + 1);
                }
                text = reword(base, s, &old[*old_at], line, names, next.is_some());
            }
        }
        added.entry(anchor).or_default().push((indent, text));
    }

    for (i, s) in stmts.iter().enumerate() {
        let Some(step) = step(s) else { continue };
        if step.events.is_empty() {
            // A declaration goes with its participant.
            if now.node(step.who[0].0).is_none() {
                changed.insert(i, None);
            }
            continue;
        }
        let stay = |e: &Event| new_at.get(e).copied().filter(|i| stays.contains(i));
        let text = match (stay(&step.events[0]), step.events.get(1).and_then(stay)) {
            (Some(m), bar) => {
                let old = &old[old_at[&step.events[0]]];
                Some(reword(base, i, old, &new[m], names, bar.is_some()))
            }
            (None, Some(bar)) => Some(new[bar].show(names)),
            (None, None) => None,
        };
        if text.as_deref() != Some(base.at(&s.range)) {
            changed.insert(i, text);
        }
    }
    Some(write(index, changed, added))
}

// ---------------------------------------------------------------------------
// Participants
// ---------------------------------------------------------------------------

/// Where the participants of a text come from.
struct People<'a> {
    /// Name and statement of the first mention, in column order.
    order: Vec<(&'a str, usize)>,
    /// Declarations of each name.
    declared: HashMap<&'a str, Vec<usize>>,
    /// Names declared before anything happens, in order.
    top: Vec<&'a str>,
}

impl<'a> People<'a> {
    fn of(view: &'a View) -> Self {
        let mut out = Self {
            order: vec![],
            declared: HashMap::new(),
            top: vec![],
        };
        let mut seen = HashSet::new();
        let mut started = false;
        for (i, s) in view.stmts().iter().enumerate() {
            let Some(step) = step(s) else { continue };
            started |= !step.events.is_empty();
            for (_, r) in &step.who {
                let name = view.at(r);
                if step.events.is_empty() {
                    out.declared.entry(name).or_default().push(i);
                }
                if seen.insert(name) {
                    out.order.push((name, i));
                    if !started {
                        out.top.push(name);
                    }
                }
            }
        }
        out
    }

    fn is(&self, wanted: &[&str]) -> bool {
        self.order
            .iter()
            .map(|(n, _)| *n)
            .eq(wanted.iter().copied())
    }
}

/// Make the participants of the text those of the canvas, from left to right.
fn columns(text: String, now: &Sheet, names: &Names) -> Option<String> {
    let nodes = participants(now);
    let wanted: Vec<&str> = nodes.iter().map(|n| names[&n.id].as_str()).collect();
    let view = read(&text)?;
    let people = People::of(&view);
    if people.is(&wanted) {
        return Some(text);
    }
    // Declare only what is out of place, where it belongs.
    let at: HashMap<&str, usize> = (people.order.iter().enumerate())
        .map(|(i, (n, _))| (*n, i))
        .collect();
    let places: Vec<_> = wanted.iter().map(|n| at.get(n).copied()).collect();
    let keep = in_order(&places);
    let near = declare(&view, &people, &nodes, names, |i| keep.contains(&i), false);
    if near
        .as_deref()
        .and_then(read)
        .is_some_and(|v| People::of(&v).is(&wanted))
    {
        return near;
    }
    // Otherwise declare the first ones before anything happens.
    let rest_fits = |from: usize| {
        let rest = &wanted[from..];
        let found = people.order.iter().map(|(n, _)| *n);
        found.filter(|n| rest.contains(n)).eq(rest.iter().copied())
    };
    let count = (0..=wanted.len()).find(|n| rest_fits(*n))?;
    let block: Vec<&Node> = (nodes.iter().enumerate())
        .filter(|(i, n)| *i < count || people.top.contains(&names[&n.id].as_str()))
        .map(|(_, n)| *n)
        .collect();
    let places: Vec<_> = (block.iter())
        .map(|n| people.top.iter().position(|t| *t == names[&n.id]))
        .collect();
    let keep = in_order(&places);
    let new = declare(&view, &people, &block, names, |i| keep.contains(&i), true)?;
    People::of(&read(&new)?).is(&wanted).then_some(new)
}

/// Declare every node of `list` that is not kept right after the one before it;
/// `first_of_all` when that has to be in front of every message.
fn declare(
    view: &View,
    people: &People,
    list: &[&Node],
    names: &Names,
    keep: impl Fn(usize) -> bool,
    first_of_all: bool,
) -> Option<String> {
    let index = Index::new(view);
    let header = view.stmts().iter().position(|s| s.kind == StmtKind::Header);
    let outer = outer_indent(&index);
    let first: HashMap<&str, usize> = people.order.iter().copied().collect();
    let mut anchor = header;
    let mut added = Added::new();
    let mut changed = HashMap::new();
    for (i, n) in list.iter().enumerate() {
        let name = names[&n.id].as_str();
        if keep(i) {
            anchor = first.get(name).copied();
            continue;
        }
        let mut text = text::declare(n, name);
        // Move the declaration that places it; one further down still gives its label.
        if let Some(d) = people.declared.get(name).map(|d| d[0]) {
            if first.get(name) == Some(&d) {
                text = view.at(&view.stmts()[d].range).to_string();
                changed.insert(d, None);
            } else {
                text = format!("{} {name}", text::declare_word(n.kind));
            }
        }
        // Go behind the whole line unless a later participant is first named there.
        let next = (i + 1..list.len()).find(|k| keep(*k));
        let next = next.and_then(|k| first.get(names[&list[k].id].as_str()).copied());
        let line_end = anchor.map(|a| {
            let same = index.line_of[a..]
                .iter()
                .take_while(|l| **l == index.line_of[a]);
            a + same.count() - 1
        });
        let anchor = line_end
            .filter(|e| !first_of_all && next.is_none_or(|n| n > *e))
            .or(anchor);
        let inside = anchor.filter(|a| view.stmts()[*a].parent.is_some());
        let indent = inside.map_or(outer.clone(), |a| index.indent(index.line_of[a]));
        added.entry(anchor).or_default().push((indent, text));
    }
    Some(write(index, changed, added))
}

/// Names and kinds of the participants.
fn labels(text: String, now: &Sheet, names: &Names) -> Option<String> {
    let view = read(&text)?;
    let people = People::of(&view);
    let ids: HashMap<&str, Id> = named(&view).map(|(id, name)| (name, id)).collect();
    let index = Index::new(&view);
    let mut changed = HashMap::new();
    let mut added = Added::new();
    let mut before: BTreeMap<usize, Vec<Piece>> = BTreeMap::new();
    for n in participants(now) {
        let name = names[&n.id].as_str();
        let shown = view.parsed.sheet.node(*ids.get(name)?)?;
        let plain = text::unescape(name);
        let label = text::escape(&n.text);
        let relabel = label != text::escape(&shown.text);
        if !relabel && n.kind == shown.kind {
            continue;
        }
        let declared = people.declared.get(name);
        if let Some(i) = declared.and_then(|d| d.last()) {
            // An earlier label would show again if this one went.
            let only = declared.is_some_and(|d| d.len() == 1);
            let stmt = &view.stmts()[*i];
            let step = step(stmt)?;
            let mut edits = Vec::new();
            if n.kind != shown.kind {
                edits.push((step.word.clone(), text::declare_word(n.kind).to_string()));
            }
            if relabel {
                let end = step.who[0].1.end;
                edits.push(match &step.label {
                    Some(r) if label == text::escape(&plain) && only => (end..r.end, String::new()),
                    Some(r) => (r.clone(), label),
                    None => (end..end, format!(" as {label}")),
                });
            }
            changed.insert(*i, Some(splice_in(&view, &stmt.range, edits)));
            continue;
        }
        let first = people.order.iter().find(|(p, _)| *p == name)?.1;
        let leads = people.order.iter().find(|(_, s)| *s == first)?.0 == name;
        let line = index.line_of[first];
        let indent = index.indent(line);
        let new = text::declare(n, name);
        if leads && index.is_first(first) {
            let slot = before.entry(line).or_default();
            slot.push(Piece::new(indent + &new));
        } else {
            added.entry(Some(first)).or_default().push((indent, new));
        }
    }
    if changed.is_empty() && added.is_empty() && before.is_empty() {
        return Some(text);
    }
    if before.is_empty() {
        return Some(write(index, changed, added));
    }
    // Lines in front go in last, so that statement numbers stay valid.
    let plan = Plan {
        before,
        ..Plan::default()
    };
    let text = index.apply(plan).0;
    if changed.is_empty() && added.is_empty() {
        return Some(text);
    }
    labels(text, now, names)
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

/// Bring the layout comments up to date. They only count when all are there.
fn layout(
    text: String,
    base: &View,
    before: &Sheet,
    now: &Sheet,
    unplaced: &HashSet<Id>,
) -> Option<String> {
    let nodes: HashMap<Id, &Node> = before.nodes.iter().map(|n| (n.id, n)).collect();
    let routes: HashMap<Id, _> = before.links.iter().map(|l| (l.id, &l.waypoints)).collect();
    let placed = now.nodes.iter().any(|n| match nodes.get(&n.id) {
        Some(o) => o.rect != n.rect,
        None => !unplaced.contains(&n.id),
    }) || (now.links.iter())
        .any(|l| routes.get(&l.id).is_some_and(|r| **r != l.waypoints));
    let order = |s: &Sheet| -> (Vec<Id>, Vec<(Event, Vec<Id>)>) {
        (
            participants(s).iter().map(|n| n.id).collect(),
            script(s).into_iter().map(|l| (l.event, l.who)).collect(),
        )
    };
    let stored = layout_lines::has_positions(&text);
    if !placed && (!stored || order(before) == order(now)) {
        return Some(text);
    }
    // The comments use the keys the finished text gives.
    let mut keyed = now.clone();
    let view = read(&text)?;
    let read: Vec<&Node> = {
        let ids = view.parsed.rows.as_ref()?.columns();
        ids.iter()
            .filter_map(|id| view.parsed.sheet.node(*id))
            .collect()
    };
    let keys: HashMap<Id, String> = (participants(now).iter().zip(read))
        .map(|(n, r)| (n.id, r.key.clone()))
        .collect();
    for n in &mut keyed.nodes {
        if let Some(k) = keys.get(&n.id) {
            n.key.clone_from(k);
        }
    }
    let full = text::encode(&keyed).0;
    let is_known = |name: &str| {
        let numbered = ["bar.", "note.", "block.", "section."];
        base.ids.contains_key(name) || numbered.iter().any(|p| name.starts_with(p))
    };
    Some(layout_lines::replace(text, &full, &is_known))
}
