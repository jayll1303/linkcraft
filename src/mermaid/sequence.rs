//! Mermaid `sequenceDiagram`.
//!
//! Participants become life lines, messages become links between them, and
//! activations, notes and blocks (`loop`, `alt`, `opt`, `par`, `critical`,
//! `break`, `rect`) become shapes; see [`crate::sequence`] for the geometry.
//!
//! The order of the text is the vertical order on the canvas. Saved positions
//! are therefore only used when they still read in the same order as the text;
//! after an edit the columns stay and the rows are laid out again.

use super::{
    fmt_num,
    source_map::{SourceMap, Step, StmtKind},
    SavedLayout, LAYOUT_NOTE,
};
use crate::{
    model::{Head, Id, Kind, Link, Node, Sheet},
    sequence::{self, Event, Place},
};
use eframe::egui::{pos2, Pos2, Rect};
use std::collections::{HashMap, HashSet, VecDeque};

const KEYWORDS: &[&str] = &[
    "participant",
    "actor",
    "create",
    "destroy",
    "box",
    "end",
    "loop",
    "alt",
    "else",
    "opt",
    "par",
    "par_over",
    "and",
    "critical",
    "option",
    "break",
    "rect",
    "note",
    "over",
    "left",
    "right",
    "activate",
    "deactivate",
    "title",
    "autonumber",
    "link",
    "links",
    "properties",
    "details",
    "acctitle",
    "accdescr",
    "sequencediagram",
    "as",
    "off",
];

/// Statements Mermaid knows and LinkCraft does not draw.
const UNSUPPORTED: &[&str] = &[
    "autonumber",
    "box",
    "create",
    "destroy",
    "title",
    "acctitle",
    "accdescr",
    "link",
    "links",
    "properties",
    "details",
];

/// Arrows, longest first so a prefix never wins: (token, dashed, both ends, head).
const ARROWS: &[(&str, bool, bool, Option<Head>)] = &[
    ("<<-->>", true, true, Some(Head::Auto)),
    ("<<->>", false, true, Some(Head::Auto)),
    ("-->>", true, false, Some(Head::Auto)),
    ("->>", false, false, Some(Head::Auto)),
    ("-->", true, false, None),
    ("--x", true, false, Some(Head::Cross)),
    ("--)", true, false, Some(Head::Open)),
    ("->", false, false, None),
    ("-x", false, false, Some(Head::Cross)),
    ("-)", false, false, Some(Head::Open)),
];

pub(super) fn is_valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !KEYWORDS.contains(&k.to_lowercase().as_str())
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

/// Mermaid treats `;` as a line end and `#` as the start of an entity.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.replace("\r\n", "\n").trim().chars() {
        match c {
            '\n' | '\r' => out.push_str("<br>"),
            '#' => out.push_str("#35;"),
            ';' => out.push_str("#59;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    // `%%` would start a comment.
    out.replace("%%", "#37;#37;")
}

/// `#59;` / `#quot;`: the character and the length of the entity.
fn entity(s: &str) -> Option<(char, usize)> {
    let body = s.strip_prefix('#')?;
    let end = body.char_indices().take(10).find(|(_, c)| *c == ';')?.0;
    let name = &body[..end];
    let c = match name {
        "quot" => '"',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "nbsp" => ' ',
        "colon" => ':',
        "semi" => ';',
        "num" => '#',
        _ => char::from_u32(name.parse().ok()?).filter(|c| !c.is_control() || *c == '\n')?,
    };
    Some((c, end + 2))
}

pub(super) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let (c, len) = entity(rest).unwrap_or((c, c.len_utf8()));
        out.push(c);
        rest = &rest[len..];
    }
    out.replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .trim()
        .to_string()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `(line number, statement)` for every statement, without front matter and comments.
fn statements(source: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let text = source.trim_start_matches('\u{feff}');
    let mut lines = text.lines().enumerate().peekable();
    if lines.peek().is_some_and(|(_, l)| l.trim() == "---") {
        lines.next();
        for (_, l) in lines.by_ref() {
            if l.trim() == "---" {
                break;
            }
        }
    }
    for (i, line) in lines {
        let mut line = line.split("%%").next().unwrap_or("");
        let mut at = 0;
        // Split at `;`, but not at the one that ends an entity.
        while let Some(c) = line[at..].chars().next() {
            if let Some((_, len)) = entity(&line[at..]) {
                at += len;
            } else if c == ';' {
                out.push((i + 1, line[..at].trim()));
                line = &line[at + 1..];
                at = 0;
            } else {
                at += c.len_utf8();
            }
        }
        out.push((i + 1, line.trim()));
    }
    out.retain(|(_, s)| !s.is_empty());
    out
}

/// First word (up to a space or `:`) and the rest.
fn split_word(s: &str) -> (&str, &str) {
    match s.find(|c: char| c.is_whitespace() || c == ':') {
        Some(i) => (&s[..i], s[i..].trim_start()),
        None => (s, ""),
    }
}

fn strip_word<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let (w, rest) = split_word(s);
    w.eq_ignore_ascii_case(word).then_some(rest)
}

type Arrow = &'static (&'static str, bool, bool, Option<Head>);

fn find_arrow(s: &str) -> Option<(usize, Arrow)> {
    s.char_indices()
        .filter(|(_, c)| matches!(c, '-' | '<'))
        .find_map(|(i, _)| Some((i, ARROWS.iter().find(|a| s[i..].starts_with(a.0))?)))
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// What happens in a text, for [`arrange`].
#[derive(Default)]
pub(super) struct Rows {
    /// Participants in column order.
    order: Vec<Id>,
    steps: Vec<Event>,
    places: HashMap<Id, Place>,
    /// Why the text cannot be read.
    pub error: Option<String>,
}

impl Rows {
    pub fn columns(&self) -> &[Id] {
        &self.order
    }
}

struct Parser<'a> {
    map: &'a mut SourceMap,
    sheet: Sheet,
    next: Id,
    by_name: HashMap<String, Id>,
    keys: HashSet<String>,
    /// Participants in column order.
    order: Vec<Id>,
    /// Position of each participant in `sheet.nodes`.
    slot: HashMap<Id, usize>,
    steps: Vec<Event>,
    places: HashMap<Id, Place>,
    active: HashMap<Id, Vec<Id>>,
    blocks: Vec<(Id, &'static str, usize)>,
}

impl<'a> Parser<'a> {
    fn new(map: &'a mut SourceMap) -> Self {
        Self {
            map,
            sheet: Sheet::blank("Mermaid Diagram"),
            next: 2,
            by_name: HashMap::new(),
            keys: HashSet::new(),
            order: vec![],
            slot: HashMap::new(),
            steps: vec![],
            places: HashMap::new(),
            active: HashMap::new(),
            blocks: vec![],
        }
    }

    fn node(&mut self, kind: Kind, text: String, color: usize) -> Id {
        let id = self.next;
        self.next += 1;
        let mut n = Node::new(id, kind, pos2(0., 0.), color);
        n.text = text;
        n.size = if kind.is_lifeline() { 15. } else { 13. };
        n.bold = kind != Kind::Note;
        self.sheet.nodes.push(n);
        id
    }

    fn participant(&mut self, name: &str) -> Result<Id, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a participant name is missing".into());
        }
        if name.contains("()") {
            return Err("central connections `()` are not supported".into());
        }
        if name.contains("@{") {
            return Err("participant types `@{ ... }` are not supported".into());
        }
        if let Some(&id) = self.by_name.get(name) {
            return Ok(id);
        }
        // Layout comments need a key without spaces; the full name stays as the label.
        let slug: String = unescape(name)
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join("_");
        let base = if is_valid_key(&slug) {
            slug
        } else {
            format!("P{}", self.order.len() + 1)
        };
        let mut key = base.clone();
        let mut i = 2;
        while !self.keys.insert(key.clone()) {
            key = format!("{base}_{i}");
            i += 1;
        }
        let id = self.node(Kind::Lifeline, unescape(name), 1);
        self.slot.insert(id, self.sheet.nodes.len() - 1);
        self.sheet.nodes[self.slot[&id]].key = key;
        self.by_name.insert(name.to_string(), id);
        self.order.push(id);
        Ok(id)
    }

    /// Record a statement that names `who`.
    fn record(
        &mut self,
        stmt: &str,
        events: Vec<Event>,
        who: &[(Id, &str)],
        word: &str,
        mark: Option<&str>,
        label: Option<&str>,
    ) {
        let step = Step {
            events,
            who: (who.iter())
                .map(|(id, name)| (*id, self.map.span(name.trim())))
                .collect(),
            word: self.map.span(word.trim()),
            mark: mark.map(|m| self.map.span(m)),
            label: label.map(|l| self.map.span(l.trim())),
        };
        let parent = self.blocks.last().map(|b| b.0);
        self.map.push(stmt, parent, StmtKind::Step(step));
    }

    /// The event of the statement being read.
    fn last_event(&self) -> Vec<Event> {
        self.steps.last().copied().into_iter().collect()
    }

    fn declare(&mut self, stmt: &str, kind: Kind) -> Result<(), String> {
        let (word, rest) = split_word(stmt);
        let lower = rest.to_ascii_lowercase();
        let (name, alias) = match lower.find(" as ") {
            Some(i) => (&rest[..i], Some(&rest[i + 4..])),
            // `A as` without a name after it: the label is empty.
            None if lower.ends_with(" as") => (&rest[..rest.len() - 3], None),
            None => (rest, None),
        };
        let id = self.participant(name)?;
        self.record(stmt, vec![], &[(id, name)], word, None, alias);
        let n = &mut self.sheet.nodes[self.slot[&id]];
        n.kind = kind;
        if let Some(label) = alias.map(unescape).filter(|l| !l.is_empty()) {
            n.text = label;
        }
        Ok(())
    }

    fn activate(&mut self, who: Id) {
        let id = self.node(Kind::Activation, String::new(), 0);
        if let Some(n) = self.sheet.nodes.last_mut() {
            n.parent = Some(who);
        }
        self.active.entry(who).or_default().push(id);
        self.steps.push(Event::Activate(id));
    }

    fn deactivate(&mut self, who: Id) -> Result<(), String> {
        let bar = self.active.get_mut(&who).and_then(Vec::pop);
        let id = bar.ok_or_else(|| {
            let name = one_line(&self.sheet.nodes[self.slot[&who]].text);
            format!("`{name}` is deactivated but was not active")
        })?;
        self.steps.push(Event::Deactivate(id));
        Ok(())
    }

    fn note(&mut self, stmt: &str, rest: &str) -> Result<(), String> {
        const HELP: &str = "a note needs `right of A: text`, `left of A: text` or `over A,B: text`";
        let (head, text) = rest.split_once(':').ok_or(HELP)?;
        let of = |s| strip_word(s, "of");
        let mut names = vec![];
        let place = if let Some(who) = strip_word(head, "right").and_then(of) {
            names.push((self.participant(who)?, who));
            Place::RightOf(names[0].0)
        } else if let Some(who) = strip_word(head, "left").and_then(of) {
            names.push((self.participant(who)?, who));
            Place::LeftOf(names[0].0)
        } else if let Some(who) = strip_word(head, "over") {
            for name in who.splitn(2, ',') {
                names.push((self.participant(name)?, name));
            }
            Place::Over(names[0].0, names[names.len() - 1].0)
        } else {
            return Err(HELP.into());
        };
        let id = self.node(Kind::Note, unescape(strip_wrap(text)), 5);
        self.places.insert(id, place);
        self.steps.push(Event::Note(id));
        let text = Some(strip_wrap(text));
        self.record(stmt, vec![Event::Note(id)], &names, head, None, text);
        Ok(())
    }

    fn message(&mut self, stmt: &str) -> Result<(), String> {
        let (ends, label) = match stmt.split_once(':') {
            Some((ends, text)) => (ends, Some(strip_wrap(text))),
            None => (stmt, None),
        };
        let Some((at, arrow)) = find_arrow(ends) else {
            if ["|\\", "|/", "\\\\", "//"].iter().any(|h| ends.contains(h)) && ends.contains('-') {
                return Err("half arrows are not supported; use `->>` or `-->>`".into());
            }
            return Err("this is not a sequence diagram statement LinkCraft knows".into());
        };
        let (op, dashed, both, head) = *arrow;
        let arrow = &ends[at..at + op.len()];
        let target = ends[at + op.len()..].trim();
        let (mark, target) = match target.starts_with(['+', '-']) {
            true => (Some(&target[..1]), target[1..].trim()),
            false => (None, target),
        };
        if find_arrow(target).is_some() {
            return Err("a message joins two participants; write one message per line".into());
        }
        if target.starts_with(['|', '\\', '/']) {
            return Err("half arrows are not supported; use `->>` or `-->>`".into());
        }
        let from = self.participant(&ends[..at])?;
        let to = self.participant(target)?;
        let id = self.next;
        self.next += 1;
        let mut l = Link::new(id, from, to);
        l.text = label.map(unescape).unwrap_or_default();
        l.dashed = dashed;
        l.elbow = false;
        l.start_arrow = both;
        l.arrow = head == Some(Head::Auto);
        l.heads[1] = head.unwrap_or_default();
        self.sheet.links.push(l);
        self.steps.push(Event::Message(id));
        let mut events = self.last_event();
        match mark {
            Some("+") => self.activate(to),
            Some(_) => self.deactivate(from)?,
            None => {}
        }
        if mark.is_some() {
            events.extend(self.last_event());
        }
        let who = [(from, &ends[..at]), (to, target)];
        self.record(stmt, events, &who, arrow, mark, label);
        Ok(())
    }

    fn block(&mut self, stmt: &str, word: &'static str, line: usize) {
        let (first, rest) = split_word(stmt);
        let label = Some(rest).filter(|r| !r.is_empty());
        let rest = one_line(&unescape(rest));
        let text = format!("{word} {rest}").trim_end().to_string();
        let id = self.node(Kind::Frame, text, 0);
        if word == "rect" {
            if let (Some(c), Some(n)) = (parse_color(&rest), self.sheet.nodes.last_mut()) {
                n.fill = c;
            }
        }
        self.steps.push(Event::Frame(id));
        self.record(stmt, self.last_event(), &[], first, None, label);
        self.blocks.push((id, word, line));
    }

    fn section(&mut self, stmt: &str, word: &str) -> Result<(), String> {
        let (first, rest) = split_word(stmt);
        let label = Some(rest).filter(|r| !r.is_empty());
        let open = self.blocks.last();
        let Some(&(frame, ..)) =
            open.filter(|(_, block, _)| sequence::section_word(block) == Some(word))
        else {
            let block = match word {
                "else" => "alt",
                "and" => "par",
                _ => "critical",
            };
            return Err(format!("`{word}` only works directly inside `{block}`"));
        };
        let rest = one_line(&unescape(rest));
        let id = self.node(
            Kind::Section,
            format!("{word} {rest}").trim_end().to_string(),
            0,
        );
        if let Some(n) = self.sheet.nodes.last_mut() {
            n.parent = Some(frame);
        }
        self.steps.push(Event::Section(id));
        self.record(stmt, self.last_event(), &[], first, None, label);
        Ok(())
    }

    fn statement(&mut self, stmt: &str, line: usize) -> Result<(), String> {
        let (first, rest) = split_word(stmt);
        let word = first.to_ascii_lowercase();
        if let Some(block) = sequence::BLOCKS.iter().find(|b| **b == word) {
            self.block(stmt, block, line);
            return Ok(());
        }
        match word.as_str() {
            "participant" => self.declare(stmt, Kind::Lifeline),
            "actor" => self.declare(stmt, Kind::ActorLifeline),
            "note" => self.note(stmt, rest),
            "activate" => {
                let id = self.participant(rest)?;
                self.activate(id);
                self.record(stmt, self.last_event(), &[(id, rest)], first, None, None);
                Ok(())
            }
            "deactivate" => {
                let id = self.participant(rest)?;
                self.deactivate(id)?;
                self.record(stmt, self.last_event(), &[(id, rest)], first, None, None);
                Ok(())
            }
            "else" | "and" | "option" => self.section(stmt, &word),
            "end" if rest.is_empty() => {
                let (id, ..) = self.blocks.pop().ok_or("`end` without an open block")?;
                self.steps.push(Event::End(id));
                self.record(stmt, self.last_event(), &[], first, None, None);
                Ok(())
            }
            w if UNSUPPORTED.contains(&w) => Err(format!(
                "`{first}` is not supported in sequence diagrams yet; remove it to import the rest"
            )),
            _ => self.message(stmt),
        }
    }
}

/// `:wrap:` / `:nowrap:` only hint at line breaking, which LinkCraft does itself.
fn strip_wrap(text: &str) -> &str {
    ["wrap:", "nowrap:"]
        .iter()
        .find_map(|p| text.strip_prefix(p))
        .unwrap_or(text)
}

/// `rgb(1, 2, 3)`, `rgba(1, 2, 3, 0.5)` (blended with white) or `#aabbcc`.
fn parse_color(s: &str) -> Option<u32> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#').filter(|h| h.len() == 6) {
        return u32::from_str_radix(hex, 16).ok();
    }
    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let v: Vec<f32> = inner
        .split(',')
        .map(|p| p.trim().parse::<f32>().ok().filter(|v| v.is_finite()))
        .collect::<Option<_>>()?;
    let alpha = v.get(3).copied().unwrap_or(1.).clamp(0., 1.);
    let [r, g, b] = [*v.first()?, *v.get(1)?, *v.get(2)?]
        .map(|c| (255. + (c.clamp(0., 255.) - 255.) * alpha).round() as u32);
    Some(r << 16 | g << 8 | b)
}

/// Read a text, recording its statements in `map`. Nothing is laid out yet.
pub(super) fn parse(source: &str, map: &mut SourceMap) -> (Sheet, Rows) {
    let mut p = Parser::new(map);
    let error = p.read(source).err();
    let rows = Rows {
        order: p.order,
        steps: p.steps,
        places: p.places,
        error,
    };
    (p.sheet, rows)
}

impl Parser<'_> {
    fn read(&mut self, source: &str) -> Result<(), String> {
        for (line, stmt) in statements(source) {
            if strip_word(stmt, "sequenceDiagram").is_some() {
                self.map.push(stmt, None, StmtKind::Header);
                continue;
            }
            self.statement(stmt, line).map_err(|e| {
                let shown: String = stmt.chars().take(60).collect();
                format!("Line {line}: {e}.\n    {shown}")
            })?;
        }
        if let Some((_, word, line)) = self.blocks.last() {
            return Err(format!("Line {line}: this `{word}` block has no `end`."));
        }
        for who in self.order.clone() {
            while self.active.get(&who).is_some_and(|v| !v.is_empty()) {
                self.deactivate(who)?;
            }
        }
        Ok(())
    }
}

/// Lay a sheet out in text order, keeping what `saved` and `prior` remember.
pub(super) fn arrange(
    mut sheet: Sheet,
    rows: &Rows,
    saved: SavedLayout,
    prior: Option<&Sheet>,
) -> Sheet {
    let saved = with_prior(saved, prior);
    let columns: HashMap<Id, Rect> = (sheet.nodes.iter())
        .filter(|n| n.kind.is_lifeline())
        .filter_map(|n| Some((n.id, *saved.pos.get(&n.key)?)))
        .collect();
    sequence::layout(&mut sheet, &rows.order, &rows.steps, &rows.places, &columns);
    if let Some(restored) = restore(&sheet, saved) {
        // Same text from the saved positions: nothing has moved out of order.
        if write_body(&restored).0 == write_body(&sheet).0 {
            sheet = restored;
        }
    }
    sheet.ensure_parent_order();
    sheet
}

/// Fill in what the text does not say from the diagram already on screen.
fn with_prior(mut saved: SavedLayout, prior: Option<&Sheet>) -> SavedLayout {
    let Some(prior) = prior.map(sequence::supported) else {
        return saved;
    };
    if sequence::participants(&prior).is_empty() {
        return saved;
    }
    let mut old = SavedLayout::default();
    for line in encode(&prior).0.lines() {
        if let Some(d) = line.strip_prefix("%%") {
            old.parse_line(d.trim());
        }
    }
    for (k, r) in old.pos {
        saved.pos.entry(k).or_insert(r);
    }
    if saved.routes.is_empty() {
        saved.routes = old.routes;
    }
    saved
}

/// The statements for `sheet`, without layout comments.
pub(super) fn encode_body(sheet: &Sheet) -> String {
    write_body(sheet).0
}

/// `sheet` with every saved position applied, or `None` when one is missing.
fn restore(sheet: &Sheet, saved: SavedLayout) -> Option<Sheet> {
    let mut out = sheet.clone();
    let (_, names) = write_body(sheet);
    for n in &mut out.nodes {
        n.rect = *saved.pos.get(names.get(&n.id)?)?;
    }
    let mut routes: HashMap<(String, String), VecDeque<Vec<Pos2>>> = HashMap::new();
    for (a, b, pts) in saved.routes {
        routes.entry((a, b)).or_default().push_back(pts);
    }
    for l in &mut out.links {
        let pair = (names.get(&l.from)?.clone(), names.get(&l.to)?.clone());
        l.waypoints = routes
            .get_mut(&pair)?
            .pop_front()
            .filter(|p| !p.is_empty())?;
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// One statement as LinkCraft writes it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub event: Event,
    /// Keyword, arrow, or place of a note.
    pub word: &'static str,
    /// The life lines it names.
    pub who: Vec<Id>,
    /// Its text, escaped.
    pub rest: String,
    /// How many blocks are around it.
    level: usize,
}

impl Line {
    pub fn show(&self, names: &HashMap<Id, String>) -> String {
        let name = |i: usize| names[&self.who[i]].as_str();
        let Self { word, rest, .. } = self;
        let text = match self.event {
            Event::Message(_) => format!("{}{word}{}: {rest}", name(0), name(1)),
            Event::Activate(_) | Event::Deactivate(_) => format!("{word} {}", name(0)),
            Event::Note(_) => format!("Note {}: {rest}", self.place(names)),
            Event::Frame(_) | Event::Section(_) | Event::End(_) => format!("{word} {rest}"),
        };
        text.trim_end().to_string()
    }

    /// `right of A`, `over A,B`.
    pub fn place(&self, names: &HashMap<Id, String>) -> String {
        let who: Vec<&str> = self.who.iter().map(|id| names[id].as_str()).collect();
        format!("{} {}", self.word, who.join(","))
    }
}

/// The statements after the participants, in reading order.
pub(super) fn body(sheet: &Sheet) -> Vec<Line> {
    let lifelines = sequence::participants(sheet);
    let nodes: HashMap<Id, &Node> = sheet.nodes.iter().map(|n| (n.id, n)).collect();
    let links: HashMap<Id, &Link> = sheet.links.iter().map(|l| (l.id, l)).collect();
    let owner: HashMap<Id, Id> = sheet
        .nodes
        .iter()
        .filter(|n| n.kind.is_lifeline() || n.kind == Kind::Activation)
        .filter_map(|n| Some((n.id, sequence::lifeline_of(sheet, n.id)?.id)))
        .collect();
    let mut blocks: Vec<&'static str> = Vec::new();
    let mut out = Vec::new();
    for event in sequence::events(sheet) {
        let mut level = blocks.len();
        let (word, who, rest) = match event {
            Event::Message(id) => {
                let l = links[&id];
                let (from, to, both, head) = sequence::message_ends(l);
                let who = vec![owner[&from], owner[&to]];
                (arrow_for(l.dashed, both, head), who, escape(&l.text))
            }
            Event::Activate(id) => ("activate", vec![owner[&id]], String::new()),
            Event::Deactivate(id) => ("deactivate", vec![owner[&id]], String::new()),
            Event::Note(id) => {
                let Some(place) = sequence::note_place(nodes[&id], &lifelines) else {
                    continue;
                };
                let (word, who) = match place {
                    Place::LeftOf(a) => ("left of", vec![a]),
                    Place::RightOf(a) => ("right of", vec![a]),
                    Place::Over(a, b) if a == b => ("over", vec![a]),
                    Place::Over(a, b) => ("over", vec![a, b]),
                };
                (word, who, escape(&nodes[&id].text))
            }
            Event::Frame(id) => {
                let label = one_line(&nodes[&id].text);
                let (word, rest) = sequence::block_label(&label);
                blocks.push(word);
                (word, vec![], escape(rest))
            }
            Event::Section(id) => {
                level = level.saturating_sub(1);
                let word = blocks
                    .last()
                    .and_then(|b| sequence::section_word(b))
                    .unwrap_or("else");
                let label = one_line(&nodes[&id].text);
                // The keyword may still be that of the block's former kind.
                let rest = ([word, "else", "and", "option"].iter())
                    .find_map(|w| strip_word(&label, w))
                    .unwrap_or(&label);
                (word, vec![], escape(rest))
            }
            Event::End(_) => {
                blocks.pop();
                level = blocks.len();
                ("end", vec![], String::new())
            }
        };
        out.push(Line {
            event,
            word,
            who,
            rest,
            level,
        });
    }
    // Bars that start (or end) one after the other do so at the same moment in
    // the text: the order between participants is that of their columns.
    let column: HashMap<Id, usize> = (lifelines.iter().enumerate())
        .map(|(i, n)| (n.id, i))
        .collect();
    let bars = |l: &Line| match l.event {
        Event::Activate(_) => 1,
        Event::Deactivate(_) => 2,
        _ => 0,
    };
    for run in out.chunk_by_mut(|a, b| bars(a) > 0 && bars(a) == bars(b)) {
        run.sort_by_key(|l| l.who.first().map(|id| column[id]));
    }
    out
}

/// `participant A as Label`.
pub(super) fn declare(n: &Node, name: &str) -> String {
    let word = declare_word(n.kind);
    let label = escape(&n.text);
    if label.is_empty() || label == name {
        format!("{word} {name}")
    } else {
        format!("{word} {name} as {label}")
    }
}

pub(super) fn declare_word(kind: Kind) -> &'static str {
    match kind {
        Kind::ActorLifeline => "actor",
        _ => "participant",
    }
}

/// Statements for the sheet, plus the name each written shape has in the layout
/// comments: the participant key, or its number among shapes of that kind.
fn write_body(sheet: &Sheet) -> (String, HashMap<Id, String>) {
    let mut people = Sheet::blank("");
    people.nodes = (sequence::participants(sheet).into_iter().cloned()).collect();
    let mut names = super::assign_keys(&people, is_valid_key);
    let mut out = String::from("sequenceDiagram\n");
    for n in &people.nodes {
        out.push_str(&format!("    {}\n", declare(n, &names[&n.id])));
    }
    let mut counts = [0usize; 4];
    for line in body(sheet) {
        let numbered = match line.event {
            Event::Activate(id) => Some((id, 0, "bar")),
            Event::Note(id) => Some((id, 1, "note")),
            Event::Frame(id) => Some((id, 2, "block")),
            Event::Section(id) => Some((id, 3, "section")),
            _ => None,
        };
        out.push_str(&"    ".repeat((line.level + 1).min(12)));
        out.push_str(&line.show(&names));
        out.push('\n');
        if let Some((id, slot, prefix)) = numbered {
            counts[slot] += 1;
            names.insert(id, format!("{prefix}.{}", counts[slot]));
        }
    }
    (out, names)
}

fn arrow_for(dashed: bool, both: bool, head: Option<Head>) -> &'static str {
    let head = head.map(|h| match h {
        Head::Cross | Head::Open => h,
        _ => Head::Auto,
    });
    ARROWS
        .iter()
        .find(|a| (a.1, a.2, a.3) == (dashed, both, head))
        .map_or("->>", |a| a.0)
}

/// Write a sheet as `sequenceDiagram` followed by its layout comments, and give
/// the name each shape has in them.
pub(super) fn encode(sheet: &Sheet) -> (String, HashMap<Id, String>) {
    let (mut out, names) = write_body(sheet);
    if names.is_empty() {
        return (out, names);
    }
    out.push_str(&format!("\n{LAYOUT_NOTE}\n%% @type sequence\n"));
    let mut rows: Vec<(&String, Rect)> = sheet
        .nodes
        .iter()
        .filter_map(|n| Some((names.get(&n.id)?, n.rect)))
        .collect();
    // Participants by column, then the numbered shapes in reading order.
    rows.sort_by_key(|(name, r)| match name.split_once('.') {
        Some((kind, n)) => (1, kind, n.parse::<usize>().unwrap_or(0), 0),
        None => (0, "", 0, sequence::tenths(r.center().x)),
    });
    for (name, r) in rows {
        out.push_str(&format!(
            "%% @pos {name} {} {} {} {}\n",
            fmt_num(r.min.x),
            fmt_num(r.min.y),
            fmt_num(r.width()),
            fmt_num(r.height())
        ));
    }
    let links: HashMap<Id, &Link> = sheet.links.iter().map(|l| (l.id, l)).collect();
    for e in sequence::events(sheet) {
        let Event::Message(id) = e else { continue };
        let l = links[&id];
        let (from, to, ..) = sequence::message_ends(l);
        let ends = (
            sequence::lifeline_of(sheet, from),
            sequence::lifeline_of(sheet, to),
        );
        let ((Some(a), Some(b)), Some(path)) = (ends, sequence::message_path(l, sheet)) else {
            continue;
        };
        let pts = match (a.id == b.id, l.waypoints.first()) {
            (true, _) => vec![path[1], path[2]],
            (false, Some(p)) => vec![*p],
            (false, None) => vec![path[0].lerp(path[1], 0.5)],
        };
        out.push_str(&format!("%% @route {} {}", names[&a.id], names[&b.id]));
        for p in pts {
            out.push_str(&format!(" {},{}", fmt_num(p.x), fmt_num(p.y)));
        }
        out.push('\n');
    }
    (out, names)
}

#[cfg(test)]
mod tests {
    use super::super::{decode, decode_with_prior, encode, flavor_of, Flavor};
    use crate::{drawio, export, layout, model::*, sequence};
    use eframe::egui::vec2;

    const CHECKOUT: &str = include_str!("../../fuzz/seeds/mermaid_decode/sequence_checkout.mmd");

    fn person<'a>(s: &'a Sheet, key: &str) -> &'a Node {
        s.nodes.iter().find(|n| n.key == key).unwrap()
    }
    fn message<'a>(s: &'a Sheet, text: &str) -> &'a Link {
        s.links.iter().find(|l| l.text == text).unwrap()
    }
    fn of_kind(s: &Sheet, k: Kind) -> Vec<&Node> {
        s.nodes.iter().filter(|n| n.kind == k).collect()
    }

    #[test]
    fn parses_participants_messages_activations_notes_and_blocks() {
        let s = decode(CHECKOUT).unwrap();
        assert_eq!(flavor_of(&s), Flavor::Sequence);
        assert_eq!(person(&s, "U").kind, Kind::ActorLifeline);
        assert_eq!(person(&s, "U").text, "Khách hàng");
        assert_eq!(person(&s, "Shop").kind, Kind::Lifeline);
        // First mention creates a participant; spaces stay in the label.
        assert_eq!(person(&s, "Audit_log").text, "Audit log");

        let order = message(&s, "Place order");
        assert!(order.arrow && !order.dashed);
        let reply = message(&s, "Receipt; thanks #1");
        assert!(reply.arrow && reply.dashed);
        assert_eq!(message(&s, "lost").heads[1], Head::Cross);
        assert_eq!(message(&s, "event").heads[1], Head::Open);
        let own = message(&s, "Check stock");
        assert_eq!(own.from, own.to);

        assert_eq!(of_kind(&s, Kind::Activation).len(), 2);
        assert_eq!(of_kind(&s, Kind::Note).len(), 3);
        let frames: Vec<&str> = of_kind(&s, Kind::Frame)
            .iter()
            .map(|n| n.text.as_str())
            .collect();
        assert_eq!(
            frames,
            [
                "loop Every item",
                "alt paid",
                "par",
                "critical Save",
                "rect rgb(200, 220, 255)",
                "opt"
            ]
        );
        let sections: Vec<&str> = of_kind(&s, Kind::Section)
            .iter()
            .map(|n| n.text.as_str())
            .collect();
        assert_eq!(sections, ["else declined", "and", "option Timeout"]);
        // Messages run down the page in text order.
        let ys: Vec<f32> = s.links.iter().map(|l| l.path(&s)[0].y).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
        assert!(
            layout::validate_sheet(&s).is_clean(),
            "{:?}",
            layout::validate_sheet(&s)
        );
    }

    #[test]
    fn blocks_enclose_their_messages() {
        let s = decode(CHECKOUT).unwrap();
        let alt = of_kind(&s, Kind::Frame)[1];
        for text in ["Receipt; thanks #1", "Card declined"] {
            for p in message(&s, text).path(&s) {
                assert!(alt.rect.contains(p), "{text}: {p:?} outside {:?}", alt.rect);
            }
        }
        assert!(!alt.rect.contains(message(&s, "Place order").path(&s)[0]));
    }

    #[test]
    fn export_gives_back_a_sequence_diagram_with_the_layout_kept() {
        let mut s = decode(CHECKOUT).unwrap();
        // Spread the columns and move one message by hand.
        let shop = person(&s, "Shop").id;
        for id in s.descendants(&[shop]) {
            let n = s.nodes.iter_mut().find(|n| n.id == id).unwrap();
            n.rect = n.rect.translate(vec2(31.5, 0.));
        }
        s.links[0].waypoints[0].y += 3.2;
        let text = encode(&s);
        assert!(text.starts_with("sequenceDiagram\n"));
        assert!(text.contains("    actor U as Khách hàng\n"));
        assert!(text.contains("Shop->>Shop: Check stock\n"));
        assert!(text.contains("Shop-->>U: Receipt#59; thanks #35;1\n"));
        assert!(text.contains("%% @type sequence\n"));
        let back = decode(&text).unwrap();
        assert_eq!(encode(&back), text);
        assert_eq!(person(&back, "Shop").rect, person(&s, "Shop").rect);
        assert!((back.links[0].waypoints[0].y - s.links[0].waypoints[0].y).abs() < 0.11);

        // The same drawing survives a .drawio file, in draw.io's own shapes.
        let xml = drawio::encode(std::slice::from_ref(&s));
        for native in [
            "shape=umlLifeline",
            "participant=umlActor",
            "shape=umlFrame",
            "endArrow=cross",
        ] {
            assert!(xml.contains(native), "{native}");
        }
        let loaded = drawio::decode(&xml).unwrap();
        assert_eq!(loaded.skipped, 0);
        assert_eq!(loaded.pages[0], s);
    }

    #[test]
    fn editing_the_text_keeps_columns_and_relays_rows() {
        let mut s = decode("sequenceDiagram\n A->>B: one\n B-->>A: two\n").unwrap();
        for n in &mut s.nodes {
            n.rect = n.rect.translate(vec2(400., 50.));
        }
        for l in &mut s.links {
            l.waypoints[0] += vec2(400., 50.);
        }
        let next = decode_with_prior(
            "sequenceDiagram\n A->>B: one\n Note over B: new\n B-->>A: two\n",
            Some(&s),
        )
        .unwrap();
        assert_eq!(person(&next, "A").rect.min, person(&s, "A").rect.min);
        assert_eq!(person(&next, "B").rect.min, person(&s, "B").rect.min);
        let (one, two) = (message(&next, "one"), message(&next, "two"));
        let note = of_kind(&next, Kind::Note)[0].rect;
        assert!(one.waypoints[0].y < note.min.y && note.max.y < two.waypoints[0].y);
        // Nothing changed: nothing moves.
        let same = decode_with_prior("sequenceDiagram\n A->>B: one\n B-->>A: two\n", Some(&s));
        assert_eq!(encode(&same.unwrap()), encode(&s));
    }

    #[test]
    fn plus_and_minus_match_activate_and_deactivate() {
        let short = decode("sequenceDiagram\n A->>+B: go\n B-->>-A: done").unwrap();
        let long = decode("sequenceDiagram\n A->>B: go\n activate B\n B-->>A: done\n deactivate B")
            .unwrap();
        assert_eq!(encode(&short), encode(&long));
        let bar = of_kind(&short, Kind::Activation)[0].rect;
        assert_eq!(bar.min.y, short.links[0].waypoints[0].y);
        assert_eq!(bar.max.y, short.links[1].waypoints[0].y);
        // The arrow stops at the edge of the bar.
        assert_eq!(short.links[0].path(&short)[1].x, bar.min.x);
    }

    #[test]
    fn unsupported_syntax_names_the_line_and_the_reason() {
        for (body, want) in [
            ("autonumber", "`autonumber` is not supported"),
            (
                "box Aqua Team\n participant A\n end",
                "`box` is not supported",
            ),
            ("create participant B", "`create` is not supported"),
            ("destroy A", "`destroy` is not supported"),
            ("title: Checkout", "`title` is not supported"),
            ("A-|\\B: half", "half arrows"),
            ("A->>()B: x", "central connections"),
            ("participant A@{ \"type\": \"queue\" }", "participant types"),
            ("hello there", "not a sequence diagram statement"),
            ("else no", "only works directly inside `alt`"),
            ("end", "`end` without an open block"),
            ("deactivate A", "was not active"),
            ("Note A: hm", "a note needs"),
            ("A->>: nobody", "participant name is missing"),
        ] {
            let err = decode(&format!("sequenceDiagram\n A->>B: hi\n {body}\n")).unwrap_err();
            assert!(err.starts_with("Line 3: "), "{body}: {err}");
            assert!(err.contains(want), "{body}: {err}");
        }
        let open = decode("sequenceDiagram\n loop x\n A->>B: hi\n").unwrap_err();
        assert_eq!(open, "Line 2: this `loop` block has no `end`.");
        assert!(decode("sequenceDiagram\n")
            .unwrap_err()
            .contains("No Mermaid sequenceDiagram"));
    }

    #[test]
    fn auto_layout_and_partly_overlapping_blocks_stay_valid() {
        let mut s =
            decode("sequenceDiagram\n loop a\n A->>B: 1\n end\n opt b\n B->>A: 2\n end\n").unwrap();
        // Drag the first block down so it half covers the second one.
        let id = of_kind(&s, Kind::Frame)[0].id;
        s.nodes.iter_mut().find(|n| n.id == id).unwrap().rect.max.y += 40.;
        let text = encode(&s);
        assert!(decode(&text).is_ok(), "{text}");
        let before: Vec<String> = text
            .lines()
            .take_while(|l| !l.is_empty())
            .map(String::from)
            .collect();
        layout::apply(&mut s, layout::Direction::TopDown);
        let after = encode(&s);
        assert!(after.starts_with(&before.join("\n")), "{text}\n{after}");
        assert!(sequence::is_sequence(&s));
    }

    #[test]
    fn svg_export_draws_life_lines_blocks_and_labels() {
        let svg = export::svg(&decode(CHECKOUT).unwrap()).unwrap();
        for text in [
            "Khách hàng",
            "loop Every item",
            "else declined",
            "Place order",
        ] {
            assert!(svg.contains(text), "{text}");
        }
        // The colour of a `rect` block is a fill, not a caption.
        assert!(svg.contains("#c8dcff") && !svg.contains("rect rgb"));
        assert!(export::png(&svg).is_ok());
    }
}
