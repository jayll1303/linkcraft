//! PlantUML sequence diagrams. The order of the text is the order on the page,
//! see [`crate::sequence`] for the geometry.

use super::syntax::*;
use crate::{
    model::{Head, Id, Kind, Link, Node, Sheet},
    sequence::{self, Event, Place},
    text_import::{Import, MAX_ITEMS},
};
use std::collections::{HashMap, HashSet};

const PARTICIPANTS: [&str; 8] = [
    "participant",
    "actor",
    "boundary",
    "control",
    "entity",
    "database",
    "collections",
    "queue",
];

/// Where a note goes. Columns are only known at the end of the text.
enum Side {
    Left(Vec<Id>),
    Right(Vec<Id>),
    Over(Vec<Id>),
    All,
}

struct Block {
    id: Id,
    word: &'static str,
    line: usize,
}

struct Parser {
    src: Source,
    sheet: Sheet,
    next: Id,
    by_name: HashMap<String, Id>,
    keys: HashSet<String>,
    /// Position of each participant in `sheet.nodes`, and its `order`.
    people: HashMap<Id, (usize, i64)>,
    steps: Vec<Event>,
    sides: Vec<(Id, Side)>,
    /// Open bars by participant.
    active: HashMap<Id, Vec<Id>>,
    /// Messages that started a bar, for `return`.
    calls: Vec<(Id, Id)>,
    last: Option<(Id, Id)>,
    blocks: Vec<Block>,
    auto: bool,
}

pub(super) fn read(src: Source) -> Res<Import> {
    let mut p = Parser {
        src,
        sheet: Sheet::blank("PlantUML Diagram"),
        next: 2,
        by_name: HashMap::new(),
        keys: HashSet::new(),
        people: HashMap::new(),
        steps: vec![],
        sides: vec![],
        active: HashMap::new(),
        calls: vec![],
        last: None,
        blocks: vec![],
        auto: false,
    };
    while let Some((line, text)) = p.src.next(|_| false)? {
        p.statement(line, &text)?;
        if p.sheet.nodes.len() + p.sheet.links.len() > MAX_ITEMS {
            return super::too_many(line);
        }
    }
    p.finish()
}

/// `->`, `<<--x` and so on.
struct Arrow {
    /// Sent from right to left.
    back: bool,
    both: bool,
    dashed: bool,
    head: Head,
    style: LineStyle,
}

impl Parser {
    fn id(&mut self) -> Id {
        self.next += 1;
        self.next - 1
    }
    fn node(&mut self, kind: Kind, text: String, color: usize) -> Id {
        let id = self.id();
        let mut n = Node::new(id, kind, Default::default(), color);
        n.text = text;
        n.size = if kind.is_lifeline() { 15. } else { 13. };
        n.bold = kind != Kind::Note;
        self.sheet.nodes.push(n);
        id
    }
    fn note(&mut self, line: usize, what: &str) {
        self.src.notes.add(line, what);
    }

    fn person(&mut self, name: &str) -> Id {
        if let Some(&id) = self.by_name.get(name) {
            return id;
        }
        let id = self.node(Kind::Lifeline, plain(name), 1);
        let slot = self.sheet.nodes.len() - 1;
        self.people.insert(id, (slot, 0));
        self.sheet.nodes[slot].key = super::unique(&mut self.keys, name);
        self.by_name.insert(name.to_string(), id);
        id
    }
    fn person_node(&mut self, id: Id) -> &mut Node {
        &mut self.sheet.nodes[self.people[&id].0]
    }

    /// `A`, `"Long name"`, `"Long name" as A` or `A as "Long name"`.
    fn named<'a>(&mut self, text: &'a str) -> Option<(Id, &'a str)> {
        let (first, rest) = name(text)?;
        let Some((second, after)) = after(rest, "as").and_then(name) else {
            return Some((self.person(first), rest));
        };
        let second_is_label = !text.starts_with('"') && after_as_is_quoted(rest);
        let (key, label) = match second_is_label {
            true => (first, second),
            false => (second, first),
        };
        let id = self.person(key);
        self.person_node(id).text = plain(label);
        Some((id, after))
    }

    fn declare(&mut self, line: usize, text: &str, word: &str, rest: &str) -> Res<()> {
        // A shape with `{ }` is a component.
        if text.ends_with('{') {
            return unknown(line, text);
        }
        let Some((id, mut rest)) = self.named(rest) else {
            return unknown(line, text);
        };
        let mut marks = Marks::default();
        loop {
            rest = marks.take(rest, line, &mut self.src.notes);
            let Some(order) = after(rest, "order") else {
                break;
            };
            let end = order.find(char::is_whitespace).unwrap_or(order.len());
            let Ok(n) = order[..end].parse::<i64>() else {
                return unknown(line, text);
            };
            if let Some(p) = self.people.get_mut(&id) {
                p.1 = n;
            }
            rest = &order[end..];
        }
        if rest == "[" {
            let label = plain(&self.src.text_until(line, ']')?);
            self.person_node(id).text = label;
        } else if !rest.is_empty() {
            return unknown(line, text);
        }
        if !marks.stereotypes.is_empty() {
            self.note(line, "a stereotype is left out");
        }
        let n = self.person_node(id);
        if word == "actor" {
            n.kind = Kind::ActorLifeline;
        }
        super::paint_node(n, &marks);
        Ok(())
    }

    fn activate(&mut self, who: Id, fill: Option<u32>) {
        let id = self.node(Kind::Activation, String::new(), 0);
        if let Some(n) = self.sheet.nodes.last_mut() {
            n.parent = Some(who);
            n.fill = fill.unwrap_or(n.fill);
        }
        self.active.entry(who).or_default().push(id);
        self.steps.push(Event::Activate(id));
        if let Some(call) = self.last.filter(|(a, b)| *a == who || *b == who) {
            self.calls.push(call);
        }
    }
    fn deactivate(&mut self, who: Id, line: usize) {
        if self.last.is_some_and(|(a, b)| a == who || b == who) {
            self.calls.pop();
        }
        match self.active.get_mut(&who).and_then(Vec::pop) {
            Some(bar) => self.steps.push(Event::Deactivate(bar)),
            None => self.note(line, "an end without an `activate` is left out"),
        }
    }
    fn destroy(&mut self, who: Id, line: usize) {
        self.note(line, "the cross where a life line ends is left out");
        if self.active.get(&who).is_some_and(|bars| !bars.is_empty()) {
            self.deactivate(who, line);
        }
    }

    fn message(&mut self, line: usize, text: &str) -> Res<()> {
        let edge = |c: char| matches!(c, '[' | ']' | '?');
        let to_edge = "a message from or to the edge of the page is not supported";
        // After the edge there is only a label: `[Web]` is a component.
        let ends_there = |rest: &str| {
            let rest = rest.trim_start_matches(['+', '-', '*', '!']).trim_start();
            let rest = rest.strip_prefix('#').map_or(rest, |r| first_word(r).1);
            rest.is_empty() || rest.starts_with(':')
        };
        if let Some(rest) = text.strip_prefix(edge) {
            let target = self.arrow(line, rest).and_then(|(_, target)| name(target));
            if target.is_some_and(|(_, rest)| ends_there(rest)) {
                return refuse(line, to_edge);
            }
        }
        // Nothing is added before the whole line is understood.
        let ends = name(text).map(|(_, rest)| match after(rest, "as").and_then(name) {
            Some((_, rest)) => rest,
            None => rest,
        });
        let Some((arrow, target)) = ends.and_then(|rest| self.arrow(line, rest)) else {
            return unknown(line, text);
        };
        if let Some(rest) = target.strip_prefix(edge) {
            return match ends_there(rest.trim_start()) {
                true => refuse(line, to_edge),
                false => unknown(line, text),
            };
        }
        if name(target).is_none() {
            return unknown(line, text);
        }
        let (Some((left, _)), Some((right, mut rest))) = (self.named(text), self.named(target))
        else {
            return unknown(line, text);
        };
        let marks_of = ["--++", "++--", "++", "--", "**", "!!"];
        let spec = marks_of.iter().find(|s| rest.starts_with(**s));
        if let Some(spec) = spec {
            rest = &rest[spec.len()..];
        }
        let mut marks = Marks::default();
        rest = marks.take(rest, line, &mut self.src.notes);
        if rest.starts_with('&') {
            return refuse(line, "a message to several participants is not supported");
        }
        if !rest.is_empty() && !rest.starts_with(':') {
            return unknown(line, text);
        }
        let label = plain(rest.strip_prefix(':').unwrap_or(""));
        if arrow.style.hidden {
            self.note(line, "a hidden message is left out");
            return Ok(());
        }
        let (from, to) = match arrow.back {
            true => (right, left),
            false => (left, right),
        };
        self.send(from, to, label, &arrow);
        match spec.copied() {
            Some("++") => self.activate(to, marks.fill),
            Some("--") => self.deactivate(from, line),
            Some("--++") => {
                self.deactivate(from, line);
                self.activate(to, marks.fill);
            }
            Some("++--") => {
                self.activate(to, marks.fill);
                self.deactivate(from, line);
            }
            Some("!!") => self.destroy(to, line),
            Some(_) => self.create(line),
            None if self.auto && arrow.head != Head::Cross => match arrow.dashed {
                true => self.deactivate(from, line),
                false => self.activate(to, None),
            },
            None => {}
        }
        Ok(())
    }
    fn create(&mut self, line: usize) {
        let what = "`create` is left out; every life line starts at the top";
        self.note(line, what);
    }

    fn send(&mut self, from: Id, to: Id, text: String, arrow: &Arrow) {
        let id = self.id();
        let mut l = Link::new(id, from, to);
        l.text = text;
        l.dashed = arrow.dashed || arrow.style.dashed;
        l.elbow = false;
        l.start_arrow = arrow.both;
        l.arrow = arrow.head == Head::Auto;
        l.heads[1] = arrow.head;
        l.color = arrow.style.color.unwrap_or(l.color);
        l.width = arrow.style.width.unwrap_or(l.width);
        self.sheet.links.push(l);
        self.steps.push(Event::Message(id));
        self.last = Some((from, to));
    }

    /// Read an arrow at the start of `text`; the target comes back with it.
    fn arrow<'a>(&mut self, line: usize, text: &'a str) -> Option<(Arrow, &'a str)> {
        let mut rest = text;
        let mut eat = |options: &[&'static str]| {
            let found = options.iter().find(|o| rest.starts_with(**o))?;
            rest = &rest[found.len()..];
            Some(*found)
        };
        let round = eat(&["o", "x"]);
        let start = eat(&["<<", "<", "//", "/", "\\\\", "\\"]).unwrap_or("");
        let mut dashes = rest.len();
        rest = rest.trim_start_matches('-');
        dashes -= rest.len();
        let mut style = LineStyle::default();
        // Notes about the style only count when the line is a message.
        let mut notes = crate::text_import::Notes::default();
        rest = style.take(rest, line, &mut notes);
        dashes += rest.len();
        rest = rest.trim_start_matches('-');
        dashes -= rest.len();
        if dashes == 0 {
            return None;
        }
        let ends = [">>", ">", "//", "/", "\\\\", "\\"];
        let end = ends.iter().find(|e| rest.starts_with(**e)).unwrap_or(&"");
        rest = &rest[end.len()..];
        let mut slope = false;
        if let Some((n, after)) = rest.strip_prefix('(').and_then(|r| r.split_once(')')) {
            if !end.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
                (rest, slope) = (after, true);
            }
        }
        // `->order` goes to `order`, `->o rder` has a circle.
        let after_mark = rest.strip_prefix(['o', 'x']);
        let alone = after_mark.is_some_and(|r| r.starts_with([' ', '\t', '"', ']', '?']));
        let mark = rest.chars().next().filter(|_| alone);
        if mark.is_some() {
            rest = &rest[1..];
        }
        let cross = [round == Some("x"), mark == Some('x')];
        let back = match (start, *end) {
            (_, e) if !e.is_empty() => false,
            _ if cross == [true; 2] => false,
            (s, _) if !s.is_empty() => true,
            _ if cross != [false; 2] => false,
            _ => return None,
        };
        let (tip, at_tip, at_tail) = match back {
            true => (start, cross[0], cross[1]),
            false => (*end, cross[1], cross[0]),
        };
        let both = !start.is_empty() && !end.is_empty();
        let head = match tip {
            _ if both => Head::Auto,
            _ if at_tip => Head::Cross,
            // Only the tail has a mark: `A x- B`.
            "" => Head::Cross,
            t if t.len() == 2 => Head::Open,
            _ => Head::Auto,
        };
        self.src.notes.join(notes);
        if [start, *end].iter().any(|s| s.contains(['/', '\\'])) {
            self.note(line, "half of an arrow head is drawn as a whole one");
        }
        if round == Some("o") || mark == Some('o') {
            self.note(line, "the circle at an arrow is left out");
        }
        if at_tail && !tip.is_empty() || both && cross != [false; 2] {
            self.note(line, "the cross at the other end of an arrow is left out");
        }
        if slope {
            self.note(line, "the slope of an arrow is left out");
        }
        let arrow = Arrow {
            back,
            both,
            dashed: dashes > 1,
            head,
            style,
        };
        Some((arrow, rest.trim_start()))
    }

    fn give_back(&mut self, line: usize, label: &str) -> Res<()> {
        let call = self.calls.last().copied();
        let Some((from, to)) = call.or(self.last) else {
            return refuse(line, "there is no message to `return` from");
        };
        let mut marks = Marks::default();
        let label = match label.starts_with('#') {
            true => marks.take(label, line, &mut self.src.notes),
            false => label,
        };
        let style = LineStyle {
            color: marks.fill,
            ..Default::default()
        };
        let arrow = Arrow {
            back: false,
            both: false,
            dashed: true,
            head: Head::Auto,
            style,
        };
        self.send(to, from, plain(label), &arrow);
        if call.is_some() {
            self.deactivate(to, line);
        }
        Ok(())
    }

    /// `A, "B C"` and what follows.
    fn list<'a>(&mut self, text: &'a str) -> Option<(Vec<Id>, &'a str)> {
        let mut out = vec![];
        let mut rest = text;
        loop {
            let (found, after) = name(rest)?;
            out.push(self.person(found));
            match after.strip_prefix(',') {
                Some(more) => rest = more.trim_start(),
                None => return Some((out, after)),
            }
        }
    }

    fn remark(&mut self, line: usize, text: &str, rest: &str) -> Res<()> {
        let (word, rest) = first_word(rest);
        let (side, rest) = match (word.to_ascii_lowercase().as_str(), self.last) {
            ("across", _) => (Side::All, rest),
            ("over", _) => match self.list(rest) {
                Some((who, rest)) => (Side::Over(who), rest),
                None => return unknown(line, text),
            },
            (word @ ("left" | "right"), last) => {
                let who = after(rest, "of").unwrap_or(rest);
                let (who, rest) = match (name(who), last) {
                    (Some((who, rest)), _) => (vec![self.person(who)], rest),
                    (None, Some((a, b))) => (vec![a, b], rest),
                    (None, None) => return unknown(line, text),
                };
                match word {
                    "left" => (Side::Left(who), rest),
                    _ => (Side::Right(who), rest),
                }
            }
            _ => return unknown(line, text),
        };
        self.text_box(
            line,
            text,
            rest,
            side,
            "",
            &["endnote", "endhnote", "endrnote"],
        )
    }

    /// A note whose text follows a `:` or goes up to one of `ends`.
    fn text_box(
        &mut self,
        line: usize,
        text: &str,
        rest: &str,
        side: Side,
        before: &str,
        ends: &[&str],
    ) -> Res<()> {
        let mut marks = Marks::default();
        let rest = marks.take(rest, line, &mut self.src.notes);
        let body = match rest.strip_prefix(':') {
            Some(body) => body.to_string(),
            None if rest.is_empty() => self.src.block(line, ends)?.join("\n"),
            None => return unknown(line, text),
        };
        self.add_note(side, format!("{before}{}", plain(&body)), &marks);
        Ok(())
    }
    fn add_note(&mut self, side: Side, text: String, marks: &Marks) {
        let id = self.node(Kind::Note, text, 5);
        if let Some(n) = self.sheet.nodes.last_mut() {
            super::paint_node(n, marks);
        }
        self.steps.push(Event::Note(id));
        self.sides.push((id, side));
    }

    fn block(&mut self, line: usize, word: &'static str, name: &str, rest: &str) -> Res<()> {
        if self.blocks.len() == MAX_DEPTH {
            return refuse(
                line,
                format!("blocks are nested more than {MAX_DEPTH} deep"),
            );
        }
        // The first colour is that of the title, the second that of the block.
        let mut rest = rest;
        let mut fill = None;
        for _ in 0..2 {
            let Some((color, after)) = rest.strip_prefix('#').map(first_word) else {
                break;
            };
            fill = paint(color, line, &mut self.src.notes);
            rest = after;
        }
        let text = plain(rest).replace('\n', " ");
        let text = format!("{name} {text}");
        let text = match text.trim() {
            "" => "group",
            t => t,
        };
        let id = self.node(Kind::Frame, text.to_string(), 0);
        if let (Some(n), Some(fill)) = (self.sheet.nodes.last_mut(), fill) {
            n.fill = fill;
        }
        self.steps.push(Event::Frame(id));
        self.blocks.push(Block { id, word, line });
        Ok(())
    }

    fn section(&mut self, line: usize, said: &str, rest: &str) -> Res<()> {
        let Some(open) = self.blocks.last() else {
            return refuse(line, format!("`{said}` is used outside of a block"));
        };
        let Some(word) = sequence::section_word(open.word) else {
            let what = format!("`{said}` in `{}` is not supported", open.word);
            return refuse(line, what);
        };
        let parent = open.id;
        let text = format!("{word} {}", plain(rest).replace('\n', " "));
        let id = self.node(Kind::Section, text.trim().to_string(), 0);
        if let Some(n) = self.sheet.nodes.last_mut() {
            n.parent = Some(parent);
        }
        self.steps.push(Event::Section(id));
        Ok(())
    }

    fn statement(&mut self, line: usize, whole: &str) -> Res<()> {
        let mut text = whole;
        if let Some(rest) = text.strip_prefix('&') {
            self.note(line, "`&` is left out; the lines follow each other");
            text = rest.trim_start();
        }
        if let Some(rest) = text.strip_prefix("==").and_then(|t| t.strip_suffix("==")) {
            let title = plain(rest.trim_matches('='));
            self.add_note(Side::All, title, &Marks::default());
            return Ok(());
        }
        if let Some(rest) = text.strip_prefix("...").or(text.strip_prefix('…')) {
            match plain(rest.trim_end_matches(['.', '…'])) {
                label if label.is_empty() => self.note(line, "a delay (`...`) is left out"),
                label => self.add_note(Side::All, label, &Marks::default()),
            }
            return Ok(());
        }
        if text.starts_with("||") && text.ends_with('|') {
            self.note(line, "a space (`|||`) is left out");
            return Ok(());
        }
        // `/ note` puts a note at the height of the last one.
        let (first, rest) = first_word(text.strip_prefix('/').unwrap_or(text).trim_start());
        let word = first.to_ascii_lowercase();
        // A participant can have the name of a command.
        let is_arrow = ["->", "--", "-[", "<-", "<<-"]
            .iter()
            .any(|a| rest.starts_with(a));
        if is_arrow || text.starts_with('"') {
            return self.message(line, text);
        }
        match word.as_str() {
            w if PARTICIPANTS.contains(&w) => return self.declare(line, text, w, rest),
            "create" => {
                self.create(line);
                let (word, name) = first_word(rest);
                let word = word.to_ascii_lowercase();
                return match PARTICIPANTS.contains(&word.as_str()) {
                    true => self.declare(line, text, &word, name),
                    false => self.declare(line, text, "", rest),
                };
            }
            "activate" | "deactivate" | "destroy" => {
                let Some((who, rest)) = self.named(rest) else {
                    return unknown(line, text);
                };
                let mut marks = Marks::default();
                if !marks.take(rest, line, &mut self.src.notes).is_empty() {
                    return unknown(line, text);
                }
                match word.as_str() {
                    "activate" => self.activate(who, marks.fill),
                    "deactivate" => self.deactivate(who, line),
                    _ => self.destroy(who, line),
                }
            }
            "return" => return self.give_back(line, rest),
            "note" | "hnote" | "rnote" => return self.remark(line, text, rest),
            "ref" => {
                let mut marks = Marks::default();
                let rest = marks.take(rest, line, &mut self.src.notes);
                let who = after(rest, "over").and_then(|r| self.list(r));
                let Some((who, rest)) = who else {
                    return unknown(line, text);
                };
                return self.text_box(line, text, rest, Side::Over(who), "ref\n", &["endref"]);
            }
            "end" | "endbox" if word == "endbox" || rest.eq_ignore_ascii_case("box") => {}
            "box" => self.note(line, "`box` is left out"),
            "autonumber" | "newpage" => self.note(line, &format!("`{word}` is left out")),
            "autoactivate" => self.auto = rest.eq_ignore_ascii_case("on"),
            "alt" => return self.block(line, "alt", "alt", rest),
            "opt" => return self.block(line, "opt", "opt", rest),
            "loop" => return self.block(line, "loop", "loop", rest),
            "par" | "par2" => return self.block(line, "par", "par", rest),
            "break" => return self.block(line, "break", "break", rest),
            "critical" => return self.block(line, "critical", "critical", rest),
            "group" => return self.block(line, "group", "", rest),
            "partition" if !rest.ends_with('{') => return self.block(line, "group", "", rest),
            "else" | "also" => return self.section(line, &word, rest),
            "end" => match self.blocks.pop() {
                Some(open) => self.steps.push(Event::End(open.id)),
                None => return refuse(line, "`end` is used outside of a block"),
            },
            _ => return self.message(line, text),
        }
        Ok(())
    }

    fn finish(mut self) -> Res<Import> {
        if let Some(open) = self.blocks.last() {
            return refuse(open.line, format!("this `{}` has no `end`", open.word));
        }
        let mut order: Vec<Id> = self.people.keys().copied().collect();
        if order.is_empty() {
            return super::nothing();
        }
        order.sort_by_key(|id| (self.people[id].1, *id));
        // Bars that are still open end with the page.
        for who in &order {
            while let Some(bar) = self.active.get_mut(who).and_then(Vec::pop) {
                self.steps.push(Event::Deactivate(bar));
            }
        }
        let column: HashMap<Id, usize> = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let place = |side: &Side| {
            let ends = |who: &[Id]| {
                let columns = who.iter().map(|id| column[id]);
                let (first, last) = (columns.clone().min(), columns.max());
                (order[first.unwrap_or(0)], order[last.unwrap_or(0)])
            };
            match side {
                Side::Left(who) => Place::LeftOf(ends(who).0),
                Side::Right(who) => Place::RightOf(ends(who).1),
                Side::Over(who) => Place::Over(ends(who).0, ends(who).1),
                Side::All => Place::Over(order[0], order[order.len() - 1]),
            }
        };
        let places = self.sides.iter().map(|(id, s)| (*id, place(s))).collect();
        sequence::layout(
            &mut self.sheet,
            &order,
            &self.steps,
            &places,
            &HashMap::new(),
        );
        self.sheet.ensure_parent_order();
        Ok(super::done(self.sheet, self.src))
    }
}

/// Is the word behind `as` in quotes?
fn after_as_is_quoted(text: &str) -> bool {
    after(text, "as").is_some_and(|t| t.starts_with('"'))
}
