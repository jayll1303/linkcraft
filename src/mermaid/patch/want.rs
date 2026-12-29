//! What the text should say, in terms the diagram type can express.

use super::super::{
    assign_keys, class, clean_label, default_color_for_kind, encode_flowchart, er, flow_syntax,
    format_link, format_node, fresh_key, is_valid_key, keeps_icon, scan,
    source_map::{Stmt, StmtKind},
    style::{self, Props},
    Flavor, Parsed,
};
use crate::{
    cloud,
    layout::Direction,
    model::{Id, Kind, Link, Node, Sheet, COLORS},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
    rc::Rc,
};

pub(super) type Pair = (String, String);

/// One reading of a text.
pub(super) struct View {
    pub text: String,
    pub parsed: Parsed,
    /// A name for every node that is unique in this text: its key, or a stand-in
    /// for nodes that have none.
    pub labels: HashMap<Id, String>,
    pub ids: HashMap<String, Id>,
    /// Nodes and links as an encode/decode trip would give them back.
    pub canon: Option<Sheet>,
    /// Entity names in quotes and class names in backticks, by label.
    pub quoted: HashMap<String, String>,
}

impl View {
    pub fn of(text: &str) -> Self {
        let parsed = scan(text);
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut labels = HashMap::new();
        for n in &parsed.sheet.nodes {
            let count = seen.entry(&n.key).or_default();
            let label = if n.key.is_empty() || *count > 0 {
                format!("{}\0{count}", n.key)
            } else {
                n.key.clone()
            };
            *count += 1;
            labels.insert(n.id, label);
        }
        let ids = labels.iter().map(|(id, l)| (l.clone(), *id)).collect();
        let canon = canonical(&parsed.sheet, parsed.flavor);
        let mut quoted = HashMap::new();
        let quote = match parsed.flavor {
            Flavor::Er => Some('"'),
            Flavor::Class => Some('`'),
            _ => None,
        };
        if let Some(quote) = quote {
            for m in parsed.map.stmts.iter().flat_map(Stmt::mentions) {
                let name = &text[m.key.clone()];
                let label = labels.get(&m.node).filter(|_| name.starts_with(quote));
                if let Some(label) = label.filter(|l| *l != name) {
                    quoted.entry(label.clone()).or_insert(name.to_string());
                }
            }
        }
        Self {
            quoted,
            text: text.to_string(),
            labels,
            ids,
            canon,
            parsed,
        }
    }

    pub fn at(&self, r: &Range<usize>) -> &str {
        &self.text[r.clone()]
    }

    pub fn stmts(&self) -> &[Stmt] {
        &self.parsed.map.stmts
    }

    pub fn stmts_in<'a>(&'a self, line: &Range<usize>) -> impl Iterator<Item = &'a Stmt> {
        let from = self.stmts().partition_point(|s| s.range.start < line.start);
        let end = line.end;
        self.stmts()[from..]
            .iter()
            .take_while(move |s| s.range.start <= end)
    }

    pub fn label(&self, id: Id) -> &str {
        self.labels.get(&id).map_or("", String::as_str)
    }

    /// The node a statement names, in quotes or not.
    pub fn named(&self, written: &str) -> Option<Id> {
        let quoted = || self.quoted.iter().find(|(_, name)| *name == written);
        let id = self.ids.get(written);
        id.or_else(|| self.ids.get(quoted()?.0)).copied()
    }

    pub fn pair(&self, l: &Link) -> Pair {
        (self.label(l.from).into(), self.label(l.to).into())
    }

    /// The id this text gives to each part of `sheet`, written with `keys`.
    pub fn ids_of(&self, sheet: &Sheet, keys: &HashMap<Id, String>) -> HashMap<Id, Id> {
        let mut out: HashMap<Id, Id> = (sheet.nodes.iter())
            .filter_map(|n| Some((n.id, *self.ids.get(keys.get(&n.id)?)?)))
            .collect();
        let mut pairs: HashMap<(Id, Id), VecDeque<Id>> = HashMap::new();
        for l in &self.parsed.sheet.links {
            pairs.entry((l.from, l.to)).or_default().push_back(l.id);
        }
        for l in &sheet.links {
            let ends = out.get(&l.from).copied().zip(out.get(&l.to).copied());
            let id = ends.and_then(|e| pairs.get_mut(&e)?.pop_front());
            out.extend(id.map(|id| (l.id, id)));
        }
        out
    }
}

pub(super) struct WantNode {
    pub key: String,
    pub parent: Option<String>,
    /// Kind and text as the diagram type can express them; position from the canvas.
    pub node: Node,
    pub style: Props,
    /// Cloud service it stands for, or empty.
    pub icon: String,
    pub is_new: bool,
    /// New, and left to the automatic layout.
    pub unplaced: bool,
    /// Placed or resized by hand since the text was read.
    pub moved: bool,
}

pub(super) struct WantLink {
    pub from: String,
    pub to: String,
    pub link: Link,
    pub style: Props,
    /// Id of the same link in the original text.
    pub base: Option<Id>,
    /// The original text has it the other way round.
    pub reversed: bool,
    pub rerouted: bool,
}

pub(super) struct Want {
    pub flavor: Flavor,
    pub nodes: Vec<WantNode>,
    pub by_key: HashMap<String, usize>,
    /// Links of each endpoint pair: those already in the text first, in text order.
    pub pairs: HashMap<Pair, Vec<usize>>,
    pub links: Vec<WantLink>,
    /// Nodes still on the canvas that the diagram type cannot write (a namespace
    /// inside another); their text is left as it is.
    pub kept: HashSet<String>,
    /// Entity names as the text writes them, where that is not the key.
    pub quoted: HashMap<String, String>,
    /// Entities whose new colours Mermaid has no line for.
    pub unstyled: Vec<String>,
    /// Namespaces to rename, old key to new.
    pub renamed: HashMap<String, String>,
    /// The last reading: most stages leave the text as it is.
    last: RefCell<Rc<View>>,
}

impl Want {
    pub fn new(
        base: &Rc<View>,
        before: &Sheet,
        keys: &HashMap<Id, String>,
        now: &Sheet,
        unplaced: &HashSet<Id>,
    ) -> Option<Self> {
        let flavor = base.parsed.flavor;
        let canon = canonical(now, flavor)?;
        let valid = match flavor {
            Flavor::Flowchart => is_valid_key,
            Flavor::Er => er::is_valid_key,
            Flavor::Class => class::is_valid_key,
            Flavor::Sequence => return None,
        };

        // Same node: same id and key as when the text was read, else the same key.
        let mut key_of: HashMap<Id, String> = HashMap::new();
        let mut used: HashSet<&str> = HashSet::new();
        let old: HashMap<Id, &Node> = before.nodes.iter().map(|n| (n.id, n)).collect();
        for n in &canon.nodes {
            let real = now.node(n.id)?;
            let same = old.get(&n.id).is_some_and(|o| o.key == real.key);
            if let Some(k) = keys
                .get(&n.id)
                .filter(|k| same && base.ids.contains_key(*k))
            {
                used.insert(k);
                key_of.insert(n.id, k.clone());
            }
        }
        for n in &canon.nodes {
            let real = now.node(n.id)?;
            if let Some((k, _)) = base.ids.get_key_value(&real.key) {
                if !key_of.contains_key(&n.id) && used.insert(k) {
                    key_of.insert(n.id, k.clone());
                }
            }
        }
        let kept = (now.nodes.iter())
            .filter(|n| canon.node(n.id).is_none())
            .filter_map(|n| keys.get(&n.id).cloned())
            .collect();
        let mut taken: HashSet<String> = base.ids.keys().cloned().collect();
        for s in base.stmts() {
            if let StmtKind::Refs(names) = &s.kind {
                taken.extend(names.iter().map(|r| base.at(r).to_string()));
            }
        }
        let mut fresh = HashSet::new();
        for (i, n) in now.nodes.iter().enumerate() {
            if canon.node(n.id).is_some() && !key_of.contains_key(&n.id) {
                let own = valid(&n.key) && taken.insert(n.key.clone());
                let key = if own {
                    n.key.clone()
                } else {
                    fresh_key(n, i, valid, &mut taken)
                };
                fresh.insert(n.id);
                key_of.insert(n.id, key);
            }
        }

        // A namespace has no title apart from its name.
        let mut renamed = HashMap::new();
        if flavor == Flavor::Class {
            for n in canon.nodes.iter().filter(|n| n.kind == Kind::Container) {
                let (Some(o), Some(real)) = (old.get(&n.id), now.node(n.id)) else {
                    continue;
                };
                let name = real.text.trim();
                if o.text != real.text && valid(name) && taken.insert(name.to_string()) {
                    let k = key_of.insert(n.id, name.to_string())?;
                    renamed.insert(k, name.to_string());
                }
            }
        }

        let mut unstyled = Vec::new();
        let has_kids: HashSet<Id> = canon.nodes.iter().filter_map(|n| n.parent).collect();
        let mut nodes = Vec::new();
        for n in &canon.nodes {
            let real = now.node(n.id)?;
            let is_new = fresh.contains(&n.id);
            let was = old.get(&n.id).filter(|_| !is_new);
            let mut node = n.clone();
            node.rect = real.rect;
            node.key = key_of[&n.id].clone();
            if flavor == Flavor::Class && has_kids.contains(&n.id) || n.kind == Kind::Container {
                node.kind = Kind::Container;
                if flavor == Flavor::Class {
                    node.text = node.key.clone();
                }
            }
            let icon = if keeps_icon(flavor, &node, &real.icon) {
                real.icon.clone()
            } else {
                String::new()
            };
            let props = style::node_props(real);
            let mut style: Props = match was {
                Some(o) if o.icon == real.icon => style::changed(style::node_props(o), props),
                // The editor's default look needs no style line, nor that of a service.
                _ => {
                    let mut d = Node::new(0, n.kind, real.rect.center(), 1);
                    d.bold = real.bold;
                    let look = (real.fill, real.stroke);
                    if look == COLORS[default_color_for_kind(n.kind)] {
                        (d.fill, d.stroke) = look;
                    }
                    if !icon.is_empty() {
                        cloud::dress(&mut d, &icon);
                    }
                    let (new, old) = (style::node_props(&d), was.map(|o| style::node_props(o)));
                    (props.iter().enumerate())
                        .filter(|(i, p)| {
                            **p != new[*i] || old.as_ref().is_some_and(|o| **p != o[*i])
                        })
                        .map(|(_, p)| p.clone())
                        .collect()
                }
            };
            // `style` takes no quotes.
            let name = base.quoted.get(&node.key).map(|q| er::unquoted(q));
            if let Some(name) = name.filter(|name| *name != node.key && !style.is_empty()) {
                unstyled.push(name.to_string());
                style.clear();
            }
            nodes.push(WantNode {
                key: node.key.clone(),
                parent: n.parent.map(|p| key_of[&p].clone()),
                node,
                style,
                icon,
                is_new,
                unplaced: is_new && unplaced.contains(&n.id),
                moved: was.is_some_and(|o| o.rect != real.rect),
            });
        }

        let mut base_links: HashMap<Pair, Vec<&Link>> = HashMap::new();
        for l in &base.parsed.sheet.links {
            base_links.entry(base.pair(l)).or_default().push(l);
        }
        // Links are numbered per endpoint pair, which is stable between the
        // remembered sheet and its text.
        let mut old_links: HashMap<Id, (&Link, Id)> = HashMap::new();
        let mut nth: HashMap<Pair, usize> = HashMap::new();
        for l in &before.links {
            let (Some(a), Some(b)) = (keys.get(&l.from), keys.get(&l.to)) else {
                continue;
            };
            let pair = (a.clone(), b.clone());
            let k = nth.entry(pair.clone()).or_default();
            if let Some(b) = base_links.get(&pair).and_then(|v| v.get(*k)) {
                old_links.insert(l.id, (l, b.id));
            }
            *k += 1;
        }
        let mut links = Vec::new();
        for c in &canon.links {
            let real = now.link(c.id)?;
            let known = old_links.get(&c.id).filter(|(o, _)| {
                (o.from, o.to) == (c.from, c.to) || (o.to, o.from) == (c.from, c.to)
            });
            let mut link = c.clone();
            link.waypoints = real.waypoints.clone();
            let plain = Link::new(0, c.from, c.to);
            let was = known.map_or(&plain, |(o, _)| *o);
            links.push(WantLink {
                from: key_of[&c.from].clone(),
                to: key_of[&c.to].clone(),
                style: if flavor == Flavor::Flowchart {
                    style::changed(style::link_props(was), style::link_props(real))
                } else {
                    vec![]
                },
                base: known.map(|(_, id)| *id),
                reversed: known.is_some_and(|(o, _)| o.from != c.from),
                rerouted: was.waypoints != real.waypoints,
                link,
            });
        }
        // Links without a remembered id take over an unclaimed one of the same pair.
        let mut claimed: HashSet<Id> = links.iter().filter_map(|l| l.base).collect();
        for l in links.iter_mut().filter(|l| l.base.is_none()) {
            let pair = (l.from.clone(), l.to.clone());
            l.base = base_links
                .get(&pair)
                .and_then(|v| v.iter().map(|b| b.id).find(|id| claimed.insert(*id)));
        }
        let mut pairs: HashMap<Pair, Vec<usize>> = HashMap::new();
        for (i, l) in links.iter().enumerate() {
            let pair = (l.from.clone(), l.to.clone());
            pairs.entry(pair).or_default().push(i);
        }
        for list in pairs.values_mut() {
            list.sort_by_key(|&i| links[i].base.unwrap_or(Id::MAX));
        }
        Some(Self {
            flavor,
            by_key: (nodes.iter().enumerate())
                .map(|(i, n)| (n.key.clone(), i))
                .collect(),
            nodes,
            pairs,
            links,
            kept,
            quoted: base.quoted.clone(),
            unstyled,
            renamed,
            last: RefCell::new(base.clone()),
        })
    }

    pub fn read(&self, text: &str) -> Rc<View> {
        let mut last = self.last.borrow_mut();
        if last.text != text {
            *last = Rc::new(View::of(text));
        }
        last.clone()
    }

    pub fn node(&self, key: &str) -> Option<&WantNode> {
        self.by_key.get(key).map(|&i| &self.nodes[i])
    }

    /// The wanted link behind each link of `view`, by link id: links of one pair
    /// of nodes are told apart by their order. Links in `cut` were taken out of the
    /// text.
    pub fn assign(&self, view: &View, cut: &HashSet<Id>) -> HashMap<Id, usize> {
        let mut out = HashMap::new();
        for (pair, texts) in links_by_pair(view) {
            if let Some(wanted) = self.pairs.get(&pair) {
                let there = |i: &usize| !self.links[*i].base.is_some_and(|b| cut.contains(&b));
                out.extend(texts.into_iter().zip(wanted.iter().copied().filter(there)));
            }
        }
        out
    }

    /// Like [`Want::assign`] once statements may have changed places or gone:
    /// where the order does not fit, links that already look right come first.
    pub fn assign_moved(&self, view: &View) -> HashMap<Id, usize> {
        let mut out = HashMap::new();
        for (pair, texts) in links_by_pair(view) {
            let Some(wanted) = self.pairs.get(&pair) else {
                continue;
            };
            let fits = |id: &Id, w: usize| {
                let drawn = view.canon.as_ref().and_then(|c| c.link(*id));
                drawn.is_some_and(|l| same_link(l, &self.links[w].link))
            };
            let mut open = wanted.clone();
            if texts.iter().zip(wanted).any(|(id, w)| !fits(id, *w)) {
                for id in &texts {
                    if let Some(k) = open.iter().position(|w| fits(id, *w)) {
                        out.insert(*id, open.remove(k));
                    }
                }
            }
            let rest: Vec<Id> = (texts.into_iter())
                .filter(|id| !out.contains_key(id))
                .collect();
            out.extend(rest.into_iter().zip(open));
        }
        out
    }

    /// A name as it stands in statements.
    pub fn written<'a>(&'a self, key: &'a str) -> &'a str {
        self.quoted.get(key).map_or(key, String::as_str)
    }

    /// Declaration of a node, one string per line.
    pub fn declare(&self, n: &WantNode) -> Vec<String> {
        match self.flavor {
            Flavor::Flowchart => vec![format_node(&n.key, &n.node)],
            Flavor::Er => er::entity_lines(&n.node, self.written(&n.key)),
            Flavor::Class => class::class_lines(&n.node, self.written(&n.key)),
            Flavor::Sequence => vec![],
        }
    }

    /// First and last line of a container.
    pub fn container(&self, n: &WantNode) -> [String; 2] {
        match self.flavor {
            Flavor::Class => [format!("namespace {} {{", n.key), "}".into()],
            _ => [
                format!("subgraph {}[\"{}\"]", n.key, clean_label(&n.node.text)),
                "end".into(),
            ],
        }
    }

    /// Mention an existing node on a line of its own.
    pub fn bare(&self, mention: &str) -> String {
        match self.flavor {
            Flavor::Class => format!("class {mention}"),
            _ => mention.to_string(),
        }
    }

    pub fn link_text(&self, l: &WantLink) -> String {
        match self.flavor {
            Flavor::Flowchart => format_link(&l.link, &l.from, &l.to),
            Flavor::Er => er::format_link(&l.link, self.written(&l.from), self.written(&l.to)),
            Flavor::Class => {
                class::format_link(&l.link, self.written(&l.from), self.written(&l.to))
            }
            Flavor::Sequence => String::new(),
        }
    }

    /// All nodes and links as new text lines.
    pub fn body(&self) -> Vec<String> {
        fn children(w: &Want, parent: Option<&str>, depth: usize, out: &mut Vec<String>) {
            let indent = "    ".repeat(depth);
            for n in w.nodes.iter().filter(|n| n.parent.as_deref() == parent) {
                if n.node.kind == Kind::Container {
                    let [open, close] = w.container(n);
                    out.push(format!("{indent}{open}"));
                    children(w, Some(&n.key), depth + 1, out);
                    out.push(format!("{indent}{close}"));
                } else {
                    out.extend(w.declare(n).iter().map(|l| format!("{indent}{l}")));
                }
            }
        }
        let mut out = Vec::new();
        children(self, None, 1, &mut out);
        out.extend((self.links.iter()).map(|l| format!("    {}", self.link_text(l))));
        out
    }

    /// Does `text` draw exactly the wanted diagram? Positions are only compared
    /// where the text stores them. Gives the id in `text` of each canvas id.
    pub fn matches(&self, text: &str) -> Option<HashMap<Id, Id>> {
        let view = self.read(text);
        let canon = view.canon.as_ref()?;
        let mut ids = HashMap::new();
        if view.parsed.flavor != self.flavor && !self.nodes.is_empty()
            || canon.nodes.len() != self.nodes.len()
            || canon.links.len() != self.links.len()
        {
            return None;
        }
        for n in &canon.nodes {
            let w = self.node(view.label(n.id))?;
            ids.insert(w.node.id, n.id);
            let container = w.node.kind == Kind::Container;
            let text_ok = n.text == w.node.text || container && self.flavor == Flavor::Class;
            if !text_ok
                || n.kind != w.node.kind
                || n.parent.map(|p| view.label(p)) != w.parent.as_deref()
            {
                return None;
            }
            let real = view.parsed.sheet.node(n.id)?;
            let props = style::node_props(real);
            if real.icon != w.icon || !w.style.iter().all(|s| props.contains(s)) {
                return None;
            }
        }
        let assigned = self.assign_moved(&view);
        for l in &canon.links {
            let real = style::link_props(view.parsed.sheet.link(l.id)?);
            let w = &self.links[*assigned.get(&l.id)?];
            if !same_link(l, &w.link) || !w.style.iter().all(|s| real.contains(s)) {
                return None;
            }
            ids.insert(w.link.id, l.id);
        }
        Some(ids)
    }
}

fn links_by_pair(view: &View) -> HashMap<Pair, Vec<Id>> {
    let mut out: HashMap<Pair, Vec<Id>> = HashMap::new();
    for l in &view.parsed.sheet.links {
        out.entry(view.pair(l)).or_default().push(l.id);
    }
    out
}

/// Equal in everything a statement spells out.
pub(super) fn same_link(a: &Link, b: &Link) -> bool {
    a.text == b.text && same_op(a, b)
}

pub(super) fn same_op(a: &Link, b: &Link) -> bool {
    (a.dashed, a.start_arrow, a.arrow) == (b.dashed, b.start_arrow, b.arrow)
        && a.heads == b.heads
        && a.end_labels == b.end_labels
}

/// Nodes and links as they look after one encode/decode trip, with their
/// original ids. `None` when the trip does not keep the diagram's structure.
fn canonical(sheet: &Sheet, flavor: Flavor) -> Option<Sheet> {
    let mut temp = sheet.clone();
    for (i, n) in temp.nodes.iter_mut().enumerate() {
        n.key = format!("n{i}");
    }
    let mut text = String::new();
    let mut order = Vec::new();
    match flavor {
        // Written in reading order instead of statement by statement.
        Flavor::Sequence => return None,
        Flavor::Flowchart => {
            let keys = assign_keys(&temp, is_valid_key);
            encode_flowchart(&temp, Direction::TopDown, &keys, &mut order, &mut text);
        }
        Flavor::Er => drop(er::encode(&temp, Direction::TopDown, &mut order, &mut text)),
        Flavor::Class => drop(class::encode(
            &temp,
            Direction::TopDown,
            &mut order,
            &mut text,
        )),
    }
    let mut out = scan(&text).sheet;
    let index = |key: &str| key.strip_prefix('n')?.parse::<usize>().ok();
    let mut ids: HashMap<Id, Id> = HashMap::new();
    for n in &out.nodes {
        ids.insert(n.id, sheet.nodes.get(index(&n.key)?)?.id);
    }
    for n in &mut out.nodes {
        n.id = ids[&n.id];
        n.parent = n.parent.map(|p| ids[&p]);
    }
    for l in &mut out.links {
        (l.from, l.to) = (ids[&l.from], ids[&l.to]);
    }
    // Links come back in order, minus those the diagram type cannot draw.
    let mut drawn = out.links.iter_mut().peekable();
    for l in &sheet.links {
        if let Some(d) = drawn.next_if(|d| (d.from, d.to) == (l.from, l.to)) {
            d.id = l.id;
        }
    }
    if drawn.next().is_some() {
        return None;
    }
    Some(out)
}

/// `true` when a mention cannot take a label in place (`A@{ ... }`).
pub(super) fn is_opaque(mention: &str) -> bool {
    flow_syntax::is_attributed(mention)
}
