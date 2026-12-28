//! Structural diff between two versions of a diagram page, for reviewing
//! diagram changes in pull requests (`linkcraft diff`, `diff_diagrams`).
//!
//! Nodes drawn from a repository are matched by their mark, which says what they
//! stand for. The others are matched by `Node.key` first, then by `.drawio` cell id
//! (only for nodes without a key, since Mermaid ids are not stable, or for shapes
//! of a repository diagram that share a key), then by identical label when that
//! label is unique on both sides. Label matches are flagged as low confidence. Links are matched by their matched endpoints plus their
//! position among the links joining the same pair.

use crate::{
    export::{self, Decor},
    mcp::Json,
    model::{End, Id, Link, Node, Sheet},
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub const ADDED: u32 = 0x1A7F37;
pub const CHANGED: u32 = 0xBF8700;
pub const REMOVED: u32 = 0xCF222E;

/// Positions closer than this (in diagram units) count as unchanged.
const MOVE_EPS: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchedBy {
    /// What a box stands for in a repository.
    Mark,
    Key,
    Id,
    Label,
}

impl MatchedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchedBy::Mark => "mark",
            MatchedBy::Key => "key",
            MatchedBy::Id => "id",
            MatchedBy::Label => "label",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeChange {
    pub old: Id,
    pub new: Id,
    pub matched_by: MatchedBy,
    /// Subset of `moved`, `resized`, `relabelled`, `restyled`, `reparented`.
    pub fields: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkChange {
    pub old: Id,
    pub new: Id,
    /// Subset of `relabelled`, `restyled`, `rerouted`.
    pub fields: Vec<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetDiff {
    pub added_nodes: Vec<Id>,
    pub removed_nodes: Vec<Id>,
    pub changed_nodes: Vec<NodeChange>,
    pub unchanged_nodes: Vec<(Id, Id)>,
    pub added_links: Vec<Id>,
    pub removed_links: Vec<Id>,
    pub changed_links: Vec<LinkChange>,
    pub unchanged_links: Vec<(Id, Id)>,
    /// Old → new pairs matched only by label.
    pub low_confidence: Vec<(Id, Id)>,
}

impl SheetDiff {
    pub fn is_empty(&self) -> bool {
        self.added_nodes.is_empty()
            && self.removed_nodes.is_empty()
            && self.changed_nodes.is_empty()
            && self.added_links.is_empty()
            && self.removed_links.is_empty()
            && self.changed_links.is_empty()
    }
}

pub fn diff(old: &Sheet, new: &Sheet) -> SheetDiff {
    let pairs = match_nodes(old, new);
    let mut out = SheetDiff::default();
    let old_to_new: HashMap<Id, Id> = pairs.iter().map(|&(o, n, _)| (o, n)).collect();
    let new_matched: HashSet<Id> = pairs.iter().map(|&(_, n, _)| n).collect();

    for n in &old.nodes {
        if !old_to_new.contains_key(&n.id) {
            out.removed_nodes.push(n.id);
        }
    }
    for n in &new.nodes {
        if !new_matched.contains(&n.id) {
            out.added_nodes.push(n.id);
        }
    }
    for &(o, n, by) in &pairs {
        let (a, b) = (old.node(o).unwrap(), new.node(n).unwrap());
        if by == MatchedBy::Label {
            out.low_confidence.push((o, n));
        }
        let fields = node_fields(a, b, &old_to_new);
        if fields.is_empty() {
            out.unchanged_nodes.push((o, n));
        } else {
            out.changed_nodes.push(NodeChange {
                old: o,
                new: n,
                matched_by: by,
                fields,
            });
        }
    }

    // Links: group new links by endpoints, then pair old links in order. Links with
    // a loose end first look for one that has it at the same place, since many of
    // them share the same endpoints.
    let mut new_by_ends: HashMap<(Id, Id), VecDeque<&Link>> = HashMap::new();
    let mut new_by_place: HashMap<_, VecDeque<&Link>> = HashMap::new();
    for l in &new.links {
        let ends = (l.from, l.to);
        new_by_ends.entry(ends).or_default().push_back(l);
        if let Some(place) = loose_ends(l) {
            let same = new_by_place.entry((ends, place, l.text.as_str()));
            same.or_default().push_back(l);
        }
    }
    // Both ends of an old link on the new sheet; a loose end is attached to 0.
    let on_new = |l: &Link| {
        let end = |i: usize, id: Id| match l.ends[i] {
            End::Free(_) => Some(0),
            _ => old_to_new.get(&id).copied(),
        };
        end(0, l.from).zip(end(1, l.to))
    };
    let mut taken: HashSet<Id> = HashSet::new();
    let mut paired: HashMap<Id, &Link> = HashMap::new();
    for l in &old.links {
        let Some((ends, place)) = on_new(l).zip(loose_ends(l)) else {
            continue;
        };
        let same = new_by_place.get_mut(&(ends, place, l.text.as_str()));
        if let Some(m) = same.and_then(VecDeque::pop_front) {
            taken.insert(m.id);
            paired.insert(l.id, m);
        }
    }
    for l in &old.links {
        let hit = paired.get(&l.id).copied().or_else(|| {
            let left = new_by_ends.get_mut(&on_new(l)?)?;
            std::iter::from_fn(|| left.pop_front()).find(|m| !taken.contains(&m.id))
        });
        match hit {
            Some(m) => {
                taken.insert(m.id);
                let fields = link_fields(l, m);
                if fields.is_empty() {
                    out.unchanged_links.push((l.id, m.id));
                } else {
                    out.changed_links.push(LinkChange {
                        old: l.id,
                        new: m.id,
                        fields,
                    });
                }
            }
            None => out.removed_links.push(l.id),
        }
    }
    for l in &new.links {
        if !taken.contains(&l.id) {
            out.added_links.push(l.id);
        }
    }
    out
}

fn match_nodes(old: &Sheet, new: &Sheet) -> Vec<(Id, Id, MatchedBy)> {
    let mut pairs = Vec::new();
    let mut used_old: HashSet<Id> = HashSet::new();
    let mut used_new: HashSet<Id> = HashSet::new();

    // 0. What boxes of a repository stand for. Copies of a box have its mark too; the
    // first one is meant.
    let old_marks = first_by_mark(&old.nodes);
    let new_marks = first_by_mark(&new.nodes);
    for n in &old.nodes {
        if old_marks.get(&n.mark[..]) != Some(&n.id) {
            continue;
        }
        if let Some(&m) = new_marks.get(&n.mark[..]) {
            pairs.push((n.id, m, MatchedBy::Mark));
            used_old.insert(n.id);
            used_new.insert(m);
        }
    }
    // 1. Stable keys, when unique on both sides.
    let keyed = |n: &Node| (!n.key.is_empty()).then(|| n.key.clone());
    let old_keys = unique_by(
        old.nodes.iter().filter(|n| !used_old.contains(&n.id)),
        keyed,
    );
    let new_keys = unique_by(
        new.nodes.iter().filter(|n| !used_new.contains(&n.id)),
        keyed,
    );
    for n in &old.nodes {
        if old_keys.get(&n.key) != Some(&n.id) {
            continue;
        }
        if let Some(&m) = new_keys.get(&n.key) {
            pairs.push((n.id, m, MatchedBy::Key));
            used_old.insert(n.id);
            used_new.insert(m);
        }
    }
    // 2. Cell ids, only for keyless nodes (Mermaid-derived ids are not stable).
    for n in old.nodes.iter().filter(|n| n.key.is_empty()) {
        if used_old.contains(&n.id) {
            continue;
        }
        if let Some(m) = new.node(n.id).filter(|m| m.key.is_empty()) {
            if !used_new.contains(&m.id) {
                pairs.push((n.id, m.id, MatchedBy::Id));
                used_old.insert(n.id);
                used_new.insert(m.id);
            }
        }
    }
    // Shapes of a repository diagram can share their key, such as a copy of a box. The
    // cell tells them apart.
    if !old_marks.is_empty() && !new_marks.is_empty() {
        for n in old.nodes.iter().filter(|n| !n.key.is_empty()) {
            let same = new.node(n.id).filter(|m| m.key == n.key);
            if let Some(m) = same.filter(|m| !used_new.contains(&m.id)) {
                if used_old.insert(n.id) {
                    pairs.push((n.id, m.id, MatchedBy::Id));
                    used_new.insert(m.id);
                }
            }
        }
    }
    // 3. Identical, non-empty labels that are unique among what is left.
    let rest_old: Vec<&Node> = old
        .nodes
        .iter()
        .filter(|n| !used_old.contains(&n.id))
        .collect();
    let rest_new: Vec<&Node> = new
        .nodes
        .iter()
        .filter(|n| !used_new.contains(&n.id))
        .collect();
    let label = |n: &Node| {
        let t = n.text.trim();
        (!t.is_empty()).then(|| t.to_string())
    };
    let old_labels = unique_by(rest_old.iter().copied(), label);
    let new_labels = unique_by(rest_new.iter().copied(), label);
    for n in &rest_old {
        if let Some(t) = label(n) {
            if let (Some(_), Some(&m)) = (old_labels.get(&t), new_labels.get(&t)) {
                pairs.push((n.id, m, MatchedBy::Label));
            }
        }
    }
    pairs
}

/// The first node with each repository mark.
fn first_by_mark(nodes: &[Node]) -> HashMap<&str, Id> {
    let mut out: HashMap<&str, Id> = HashMap::new();
    for n in nodes.iter().filter(|n| !n.mark.is_empty()) {
        let id = out.entry(&n.mark).or_insert(n.id);
        *id = (*id).min(n.id);
    }
    out
}

/// Map each value that occurs exactly once to its node id.
fn unique_by<'a, T: std::hash::Hash + Eq>(
    nodes: impl IntoIterator<Item = &'a Node>,
    f: impl Fn(&Node) -> Option<T>,
) -> HashMap<T, Id> {
    let mut seen: HashMap<T, Option<Id>> = HashMap::new();
    for n in nodes {
        if let Some(v) = f(n) {
            seen.entry(v)
                .and_modify(|e| *e = None)
                .or_insert(Some(n.id));
        }
    }
    seen.into_iter()
        .filter_map(|(k, v)| v.map(|id| (k, id)))
        .collect()
}

fn node_fields(a: &Node, b: &Node, old_to_new: &HashMap<Id, Id>) -> Vec<&'static str> {
    let mut f = Vec::new();
    if (a.rect.min - b.rect.min).length() > MOVE_EPS {
        f.push("moved");
    }
    if (a.rect.size() - b.rect.size()).length() > MOVE_EPS {
        f.push("resized");
    }
    if a.text != b.text {
        f.push("relabelled");
    }
    if a.kind != b.kind
        || a.fill != b.fill
        || a.stroke != b.stroke
        || a.ink != b.ink
        || a.size != b.size
        || a.bold != b.bold
        || a.width != b.width
        || a.label_below != b.label_below
        || a.look != b.look
        || a.icon != b.icon
    {
        f.push("restyled");
    }
    let mapped_parent = a.parent.map(|p| old_to_new.get(&p).copied());
    let same_parent = match (mapped_parent, b.parent) {
        (None, None) => true,
        (Some(Some(p)), Some(q)) => p == q,
        _ => false,
    };
    if !same_parent {
        f.push("reparented");
    }
    f
}

/// Where the ends of a link that are attached to nothing are, if it has any.
fn loose_ends(l: &Link) -> Option<[Option<[i32; 2]>; 2]> {
    let places = l.ends.map(|end| match end {
        End::Free(p) => Some([p.x, p.y].map(|v| v.round() as i32)),
        _ => None,
    });
    places.iter().any(Option::is_some).then_some(places)
}

fn link_fields(a: &Link, b: &Link) -> Vec<&'static str> {
    let mut f = Vec::new();
    if a.text != b.text || a.end_labels != b.end_labels {
        f.push("relabelled");
    }
    if a.dashed != b.dashed
        || a.arrow != b.arrow
        || a.start_arrow != b.start_arrow
        || a.heads != b.heads
        || a.elbow != b.elbow
        || a.color != b.color
        || a.width != b.width
    {
        f.push("restyled");
    }
    let same_route = a.waypoints.len() == b.waypoints.len()
        && a.waypoints
            .iter()
            .zip(&b.waypoints)
            .all(|(p, q)| (*p - *q).length() <= MOVE_EPS);
    let same_ends = a.ends.iter().zip(&b.ends).all(|ends| match ends {
        (End::Free(p), End::Free(q)) => (*p - *q).length() <= MOVE_EPS,
        _ => true,
    });
    if !same_route || !same_ends {
        f.push("rerouted");
    }
    f
}

/// The marks that show `d` on the new sheet: added items green, changed ones amber,
/// and removed ones as dashed red ghosts at their old position, plus a legend.
pub fn decor(old: &Sheet, d: &SheetDiff) -> Decor {
    let mut decor = Decor::default();
    for &id in &d.added_nodes {
        decor.node_marks.insert(id, ("added", ADDED));
    }
    for c in &d.changed_nodes {
        decor.node_marks.insert(c.new, ("changed", CHANGED));
    }
    for &id in &d.added_links {
        decor.link_marks.insert(id, ("added", ADDED));
    }
    for c in &d.changed_links {
        decor.link_marks.insert(c.new, ("changed", CHANGED));
    }
    for &id in &d.removed_nodes {
        if let Some(n) = old.node(id) {
            decor.ghost_nodes.push(n.clone());
        }
    }
    if !d.removed_links.is_empty() {
        let paths = crate::routing::routes(old).into_iter();
        let gone = (old.links.iter().zip(paths)).filter(|(l, _)| d.removed_links.contains(&l.id));
        decor
            .ghost_links
            .extend(gone.map(|(_, p)| p).filter(|p| p.len() >= 2));
    }
    decor.ghost_color = REMOVED;
    decor.legend = vec![
        (
            ADDED,
            format!("Added ({})", d.added_nodes.len() + d.added_links.len()),
        ),
        (
            CHANGED,
            format!(
                "Changed ({})",
                d.changed_nodes.len() + d.changed_links.len()
            ),
        ),
        (
            REMOVED,
            format!(
                "Removed ({})",
                d.removed_nodes.len() + d.removed_links.len()
            ),
        ),
    ];
    decor
}

/// Draw the new sheet with the marks of [`decor`].
pub fn render_svg(old: &Sheet, new: &Sheet, d: &SheetDiff) -> Result<String, String> {
    export::svg_decorated(new, &decor(old, d))
}

fn name_of(s: &Sheet, id: Id) -> String {
    s.node(id)
        .map(|n| {
            let t = n.text.trim().replace('\n', " ");
            match (t.is_empty(), n.key.is_empty()) {
                (false, _) => t,
                (true, false) => n.key.clone(),
                (true, true) => format!("#{id}"),
            }
        })
        .unwrap_or_else(|| format!("#{id}"))
}

fn link_name(s: &Sheet, id: Id) -> String {
    s.link(id)
        .map(|l| {
            let base = format!("{} → {}", name_of(s, l.from), name_of(s, l.to));
            if l.text.trim().is_empty() {
                base
            } else {
                format!("{base} ({})", l.text.trim().replace('\n', " "))
            }
        })
        .unwrap_or_else(|| format!("#{id}"))
}

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect::<BTreeMap<_, _>>(),
    )
}

fn strs(v: &[&str]) -> Json {
    Json::Arr(v.iter().map(|s| Json::Str((*s).into())).collect())
}

/// Machine-readable summary, for agents checking their own edits.
pub fn to_json(old: &Sheet, new: &Sheet, d: &SheetDiff) -> Json {
    let node = |s: &Sheet, id: Id| {
        let n = s.node(id);
        obj(vec![
            ("id", Json::Num(id as f64)),
            ("label", Json::Str(name_of(s, id))),
            (
                "key",
                Json::Str(n.map(|n| n.key.clone()).unwrap_or_default()),
            ),
        ])
    };
    let link = |s: &Sheet, id: Id| {
        obj(vec![
            ("id", Json::Num(id as f64)),
            ("label", Json::Str(link_name(s, id))),
        ])
    };
    let low: HashSet<(Id, Id)> = d.low_confidence.iter().copied().collect();
    obj(vec![
        ("identical", Json::Bool(d.is_empty())),
        (
            "counts",
            obj(vec![
                ("nodes_added", Json::Num(d.added_nodes.len() as f64)),
                ("nodes_removed", Json::Num(d.removed_nodes.len() as f64)),
                ("nodes_changed", Json::Num(d.changed_nodes.len() as f64)),
                ("nodes_unchanged", Json::Num(d.unchanged_nodes.len() as f64)),
                ("links_added", Json::Num(d.added_links.len() as f64)),
                ("links_removed", Json::Num(d.removed_links.len() as f64)),
                ("links_changed", Json::Num(d.changed_links.len() as f64)),
                ("links_unchanged", Json::Num(d.unchanged_links.len() as f64)),
            ]),
        ),
        (
            "nodes",
            obj(vec![
                (
                    "added",
                    Json::Arr(d.added_nodes.iter().map(|&i| node(new, i)).collect()),
                ),
                (
                    "removed",
                    Json::Arr(d.removed_nodes.iter().map(|&i| node(old, i)).collect()),
                ),
                (
                    "changed",
                    Json::Arr(
                        d.changed_nodes
                            .iter()
                            .map(|c| {
                                obj(vec![
                                    ("old_id", Json::Num(c.old as f64)),
                                    ("new_id", Json::Num(c.new as f64)),
                                    ("label", Json::Str(name_of(new, c.new))),
                                    ("fields", strs(&c.fields)),
                                    ("matched_by", Json::Str(c.matched_by.as_str().into())),
                                    ("low_confidence", Json::Bool(low.contains(&(c.old, c.new)))),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ]),
        ),
        (
            "links",
            obj(vec![
                (
                    "added",
                    Json::Arr(d.added_links.iter().map(|&i| link(new, i)).collect()),
                ),
                (
                    "removed",
                    Json::Arr(d.removed_links.iter().map(|&i| link(old, i)).collect()),
                ),
                (
                    "changed",
                    Json::Arr(
                        d.changed_links
                            .iter()
                            .map(|c| {
                                obj(vec![
                                    ("old_id", Json::Num(c.old as f64)),
                                    ("new_id", Json::Num(c.new as f64)),
                                    ("label", Json::Str(link_name(new, c.new))),
                                    ("fields", strs(&c.fields)),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ]),
        ),
        (
            "low_confidence_matches",
            Json::Arr(
                d.low_confidence
                    .iter()
                    .map(|&(o, n)| {
                        obj(vec![
                            ("old_id", Json::Num(o as f64)),
                            ("new_id", Json::Num(n as f64)),
                            ("label", Json::Str(name_of(new, n))),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

pub(crate) fn md_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#' | '!'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Human summary: a count table plus the names of what changed.
pub fn to_markdown(old: &Sheet, new: &Sheet, d: &SheetDiff) -> String {
    let mut s = String::new();
    if d.is_empty() {
        s.push_str("No structural changes.\n");
        return s;
    }
    s.push_str("| | Added | Removed | Changed | Unchanged |\n|---|---:|---:|---:|---:|\n");
    s.push_str(&format!(
        "| Nodes | {} | {} | {} | {} |\n| Links | {} | {} | {} | {} |\n",
        d.added_nodes.len(),
        d.removed_nodes.len(),
        d.changed_nodes.len(),
        d.unchanged_nodes.len(),
        d.added_links.len(),
        d.removed_links.len(),
        d.changed_links.len(),
        d.unchanged_links.len()
    ));
    let mut list = |title: &str, items: Vec<String>| {
        if !items.is_empty() {
            s.push_str(&format!("\n**{title}:** {}\n", items.join(", ")));
        }
    };
    list(
        "Added nodes",
        d.added_nodes
            .iter()
            .map(|&i| md_escape(&name_of(new, i)))
            .collect(),
    );
    list(
        "Removed nodes",
        d.removed_nodes
            .iter()
            .map(|&i| md_escape(&name_of(old, i)))
            .collect(),
    );
    list(
        "Changed nodes",
        d.changed_nodes
            .iter()
            .map(|c| {
                format!(
                    "{} ({})",
                    md_escape(&name_of(new, c.new)),
                    c.fields.join(", ")
                )
            })
            .collect(),
    );
    list(
        "Added links",
        d.added_links
            .iter()
            .map(|&i| md_escape(&link_name(new, i)))
            .collect(),
    );
    list(
        "Removed links",
        d.removed_links
            .iter()
            .map(|&i| md_escape(&link_name(old, i)))
            .collect(),
    );
    list(
        "Changed links",
        d.changed_links
            .iter()
            .map(|c| {
                format!(
                    "{} ({})",
                    md_escape(&link_name(new, c.new)),
                    c.fields.join(", ")
                )
            })
            .collect(),
    );
    if !d.low_confidence.is_empty() {
        s.push_str(&format!(
            "\n_{} node(s) were matched by label only and may be paired wrongly._\n",
            d.low_confidence.len()
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;
    use eframe::egui::{pos2, vec2};

    fn node(id: Id, key: &str, text: &str, x: f32) -> Node {
        let mut n = Node::new(id, Kind::Process, pos2(x, 100.), 1);
        n.key = key.into();
        n.text = text.into();
        n
    }

    fn base() -> Sheet {
        let mut s = Sheet::blank("P");
        s.nodes = vec![
            node(1, "A", "Start", 100.),
            node(2, "B", "Build", 400.),
            node(3, "C", "Ship", 700.),
        ];
        s.links = vec![Link::new(10, 1, 2), Link::new(11, 2, 3)];
        s
    }

    #[test]
    fn identical_sheets_have_no_differences() {
        let d = diff(&base(), &base());
        assert!(d.is_empty());
        assert_eq!(d.unchanged_nodes.len(), 3);
        assert_eq!(d.unchanged_links.len(), 2);
        assert_eq!(
            to_markdown(&base(), &base(), &d),
            "No structural changes.\n"
        );
    }

    #[test]
    fn reordering_and_renumbering_is_not_a_change() {
        let mut s = base();
        s.nodes.reverse();
        s.links.reverse();
        // New ids as a Mermaid re-import would assign; keys stay the same.
        for n in &mut s.nodes {
            n.id += 100;
        }
        for l in &mut s.links {
            l.from += 100;
            l.to += 100;
            l.id += 100;
        }
        assert!(diff(&base(), &s).is_empty());
    }

    #[test]
    fn arrow_heads_and_labels_at_the_ends_are_compared() {
        let sheet = |text: &str| crate::mermaid::decode(text).unwrap();
        for (old, new, field) in [
            (
                "erDiagram\nA ||--o{ B : x",
                "erDiagram\nA ||--|{ B : x",
                "restyled",
            ),
            (
                "classDiagram\nA <|-- B",
                "classDiagram\nA *-- B",
                "restyled",
            ),
            (
                "classDiagram\nA \"1\" --> \"2\" B",
                "classDiagram\nA \"99\" --> \"2\" B",
                "relabelled",
            ),
        ] {
            let d = diff(&sheet(old), &sheet(new));
            assert_eq!(d.changed_links.len(), 1, "{new}");
            assert_eq!(d.changed_links[0].fields, [field], "{new}");
        }
    }

    #[test]
    fn links_with_loose_ends_are_paired() {
        let loose = |id: Id, x: f32| {
            let mut l = Link::new(id, 0, 0);
            l.ends = [End::Free(pos2(x, 0.)), End::Free(pos2(x, 50.))];
            l
        };
        let mut old = base();
        old.links
            .extend([loose(20, 0.), loose(21, 100.), loose(22, 200.)]);
        assert!(diff(&old, &old).is_empty());
        // One is gone and one has moved; the ids are new.
        let mut new = base();
        new.links.extend([loose(30, 100.), loose(31, 230.)]);
        let d = diff(&old, &new);
        assert_eq!(d.unchanged_links.last(), Some(&(21, 30)));
        assert_eq!(d.changed_links.len(), 1);
        assert_eq!(d.changed_links[0].new, 31);
        assert_eq!(d.changed_links[0].fields, ["rerouted"]);
        assert_eq!((d.added_links.len(), d.removed_links.len()), (0, 1));
    }

    #[test]
    fn a_file_has_no_differences_with_itself() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/drawio-files");
        let mut seen = 0;
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|e| e != "drawio") {
                continue;
            }
            for page in crate::drawio::load(&path).unwrap().pages {
                assert!(diff(&page, &page).is_empty(), "{path:?} {}", page.name);
            }
            seen += 1;
        }
        assert!(seen > 3);
    }

    #[test]
    fn added_removed_moved_and_relabelled_nodes() {
        let old = base();
        let mut new = base();
        new.nodes.retain(|n| n.key != "C");
        new.links.retain(|l| l.to != 3);
        new.nodes.push(node(4, "D", "Deploy", 1000.));
        new.links.push(Link::new(12, 2, 4));
        new.nodes[0].rect = new.nodes[0].rect.translate(vec2(0., 80.));
        new.nodes[1].text = "Compile".into();
        let d = diff(&old, &new);
        assert_eq!(d.added_nodes, vec![4]);
        assert_eq!(d.removed_nodes, vec![3]);
        assert_eq!(d.added_links, vec![12]);
        assert_eq!(d.removed_links, vec![11]);
        let fields: Vec<_> = d
            .changed_nodes
            .iter()
            .map(|c| (c.new, c.fields.clone()))
            .collect();
        assert_eq!(fields, vec![(1, vec!["moved"]), (2, vec!["relabelled"])]);
    }

    #[test]
    fn reparent_and_resize_are_reported() {
        let mut old = base();
        let mut group = node(5, "G", "Group", 400.);
        group.kind = Kind::Container;
        group.rect = group.rect.expand(200.);
        old.nodes.insert(0, group);
        let mut new = old.clone();
        new.nodes.iter_mut().find(|n| n.key == "B").unwrap().parent = Some(5);
        let c = new.nodes.iter_mut().find(|n| n.key == "C").unwrap();
        c.rect = c.rect.expand2(vec2(20., 0.));
        let d = diff(&old, &new);
        let got: Vec<_> = d
            .changed_nodes
            .iter()
            .map(|c| (c.new, c.fields.clone()))
            .collect();
        assert_eq!(
            got,
            vec![(2, vec!["reparented"]), (3, vec!["moved", "resized"])]
        );
    }

    #[test]
    fn link_style_label_and_route_changes() {
        let old = base();
        let mut new = base();
        new.links[0].dashed = true;
        new.links[1].text = "on green".into();
        new.links[1].waypoints = vec![pos2(500., 300.)];
        let d = diff(&old, &new);
        assert!(d.added_links.is_empty() && d.removed_links.is_empty());
        let got: Vec<_> = d
            .changed_links
            .iter()
            .map(|c| (c.new, c.fields.clone()))
            .collect();
        assert_eq!(
            got,
            vec![(10, vec!["restyled"]), (11, vec!["relabelled", "rerouted"])]
        );
    }

    #[test]
    fn reversed_link_is_a_removal_plus_an_addition() {
        let old = base();
        let mut new = base();
        new.links[0] = Link::new(10, 2, 1);
        let d = diff(&old, &new);
        assert_eq!((d.added_links.len(), d.removed_links.len()), (1, 1));
    }

    #[test]
    fn matching_prefers_key_then_id_then_unique_label() {
        let mut old = Sheet::blank("P");
        old.nodes = vec![
            node(1, "", "Alpha", 0.),
            node(2, "", "Beta", 300.),
            node(3, "", "Same", 600.),
            node(4, "", "Same", 900.),
            node(5, "K", "Keyed", 1200.),
        ];
        let mut new = Sheet::blank("P");
        new.nodes = vec![
            // Same id, keyless: matched by id even though the label changed.
            node(1, "", "Alpha 2", 0.),
            // Different id, unique label: matched by label, low confidence.
            node(20, "", "Beta", 300.),
            // Duplicate labels: never guessed.
            node(30, "", "Same", 600.),
            node(40, "", "Same", 900.),
            // Key wins over a different id.
            node(50, "K", "Keyed", 1200.),
        ];
        let d = diff(&old, &new);
        let by: HashMap<Id, MatchedBy> = match_nodes(&old, &new)
            .into_iter()
            .map(|(o, _, b)| (o, b))
            .collect();
        assert_eq!(by.get(&1), Some(&MatchedBy::Id));
        assert_eq!(by.get(&2), Some(&MatchedBy::Label));
        assert_eq!(by.get(&5), Some(&MatchedBy::Key));
        assert!(!by.contains_key(&3) && !by.contains_key(&4));
        assert_eq!(d.low_confidence, vec![(2, 20)]);
        assert_eq!(d.added_nodes, vec![30, 40]);
        assert_eq!(d.removed_nodes, vec![3, 4]);
        let json = to_json(&old, &new, &d).stringify();
        assert!(json.contains("\"low_confidence_matches\":[{"), "{json}");
    }

    #[test]
    fn keyed_nodes_are_not_paired_by_recycled_ids() {
        // Mermaid assigns ids by position, so a removed node's id can come back
        // on an unrelated new node; keys must keep them apart.
        let mut old = Sheet::blank("P");
        old.nodes = vec![node(2, "Old", "Old step", 0.)];
        let mut new = Sheet::blank("P");
        new.nodes = vec![node(2, "New", "New step", 0.)];
        let d = diff(&old, &new);
        assert_eq!((d.added_nodes.len(), d.removed_nodes.len()), (1, 1));
    }

    #[test]
    fn svg_marks_every_change_once() {
        let old = base();
        let mut new = base();
        new.nodes.retain(|n| n.key != "C");
        new.links.retain(|l| l.to != 3);
        new.nodes.push(node(4, "D", "Deploy", 1000.));
        new.links.push(Link::new(12, 2, 4));
        new.nodes[0].text = "Begin".into();
        let d = diff(&old, &new);
        let svg = render_svg(&old, &new, &d).unwrap();
        let count = |tag: &str| svg.matches(&format!("data-diff=\"{tag}\"")).count();
        assert_eq!(count("added"), 2);
        assert_eq!(count("removed"), 2);
        assert_eq!(count("changed"), 1);
        assert!(svg.contains("Added (2)") && svg.contains("Removed (2)"));
        roxmltree::Document::parse(&svg).unwrap();
    }

    #[test]
    fn deleted_file_renders_only_ghosts() {
        let d = diff(&base(), &Sheet::blank("P"));
        assert_eq!(d.removed_nodes.len(), 3);
        let svg = render_svg(&base(), &Sheet::blank("P"), &d).unwrap();
        assert_eq!(svg.matches("data-diff=\"removed\"").count(), 5);
    }

    #[test]
    fn markdown_escapes_labels() {
        let old = Sheet::blank("P");
        let mut new = Sheet::blank("P");
        new.nodes = vec![node(1, "", "a|b <script>", 0.)];
        let md = to_markdown(&old, &new, &diff(&old, &new));
        assert!(md.contains("a\\|b \\<script\\>"), "{md}");
    }
}
