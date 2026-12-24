//! Property tests: encode/decode round-trips for Mermaid and `.drawio`,
//! auto-layout invariants, and layout-preserving Mermaid re-import.

mod support;

use eframe::egui::Rect;
use linkcraft::{
    cloud, drawio, export,
    layout::{self, validate_sheet, Direction},
    mcp::{self, Json},
    mermaid::{self, Flavor},
    model::{End, Head, Id, Kind, LabelAt, Sheet},
};
use proptest::prelude::*;
use std::collections::HashMap;
use support::*;

fn config() -> ProptestConfig {
    ProptestConfig {
        // PROPTEST_CASES overrides the default for longer local runs.
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(192),
        // Failures found here get a named regression test in the source module instead.
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

/// What a node label looks like after one trip through Mermaid text: Mermaid
/// trims labels, has no escape for `"`, and spells a line break `<br>`.
fn mermaid_label(s: &str) -> String {
    s.replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace('"', "'")
        .trim()
        .to_string()
}

/// Link labels additionally cannot contain the `|` delimiter.
fn mermaid_link_label(s: &str) -> String {
    mermaid_label(&s.replace('|', "/"))
}

fn mermaid_kind(sheet: &Sheet, id: Id) -> Kind {
    let n = sheet.node(id).unwrap();
    let has_kids = sheet.nodes.iter().any(|c| c.parent == Some(id));
    match n.kind {
        _ if has_kids => Kind::Container,
        Kind::Terminal
        | Kind::Round
        | Kind::Decision
        | Kind::Store
        | Kind::Hexagon
        | Kind::Data
        | Kind::Ellipse
        | Kind::Step
        | Kind::Process
        | Kind::Container => n.kind,
        _ => Kind::Process,
    }
}

/// The arrow/dash combinations Mermaid flowcharts can spell.
fn mermaid_flags(dashed: bool, start: bool, end: bool) -> (bool, bool, bool) {
    match (start, dashed, end) {
        (true, d, true) => (d, true, true),
        (false, d, e) => (d, false, e),
        (true, d, false) => (d, false, true),
    }
}

/// Nodes in the order `encode` writes them: top-level nodes in sheet order,
/// each container followed by its children.
fn text_order(s: &Sheet) -> Vec<&linkcraft::model::Node> {
    fn visit<'a>(
        s: &'a Sheet,
        n: &'a linkcraft::model::Node,
        out: &mut Vec<&'a linkcraft::model::Node>,
    ) {
        out.push(n);
        for c in s.nodes.iter().filter(|c| c.parent == Some(n.id)) {
            visit(s, c, out);
        }
    }
    let mut out = Vec::new();
    for n in s.nodes.iter().filter(|n| n.parent.is_none()) {
        visit(s, n, &mut out);
    }
    out
}

/// Mermaid key `encode` gave each node, read back from its `%% @pos` lines
/// (written in text order).
fn encoded_keys(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.strip_prefix("%% @pos "))
        .map(|l| l.split_whitespace().next().unwrap().to_string())
        .collect()
}

fn check_mermaid_round_trip(s: &Sheet) -> Result<(), TestCaseError> {
    // Random sheets can be all class boxes; this property is about flowcharts.
    let text = mermaid::encode_as(s, Flavor::Flowchart);
    let back = mermaid::decode(&text).map_err(|e| TestCaseError::fail(format!("{e}\n{text}")))?;
    prop_assert_eq!(back.nodes.len(), s.nodes.len(), "{}", text);
    let keys = encoded_keys(&text);
    prop_assert_eq!(keys.len(), s.nodes.len());
    let by_key: HashMap<&str, Id> = back.nodes.iter().map(|n| (n.key.as_str(), n.id)).collect();
    let mut map: HashMap<Id, Id> = HashMap::new();
    for (n, k) in text_order(s).into_iter().zip(&keys) {
        let id = *by_key
            .get(k.as_str())
            .ok_or_else(|| TestCaseError::fail(format!("key {k} lost\n{text}")))?;
        map.insert(n.id, id);
    }
    for n in &s.nodes {
        let m = back.node(map[&n.id]).unwrap();
        prop_assert_eq!(
            &m.text,
            &mermaid_label(&n.text),
            "label of {}\n{}",
            m.key,
            text
        );
        prop_assert_eq!(m.kind, mermaid_kind(s, n.id), "kind of {}", m.key);
        prop_assert_eq!(m.parent, n.parent.map(|p| map[&p]), "parent of {}", m.key);
        prop_assert!(
            rect_close(m.rect, n.rect),
            "rect of {}: {:?} vs {:?}\n{}",
            m.key,
            m.rect,
            n.rect,
            text
        );
    }
    prop_assert_eq!(back.links.len(), s.links.len(), "{}", text);
    for (a, b) in s.links.iter().zip(&back.links) {
        prop_assert_eq!(b.from, map[&a.from]);
        prop_assert_eq!(b.to, map[&a.to]);
        prop_assert_eq!(&b.text, &mermaid_link_label(&a.text));
        prop_assert_eq!(
            (b.dashed, b.start_arrow, b.arrow),
            mermaid_flags(a.dashed, a.start_arrow, a.arrow)
        );
        prop_assert!(
            pts_close(&a.waypoints, &b.waypoints),
            "waypoints {:?} vs {:?}",
            a.waypoints,
            b.waypoints
        );
    }
    // Encoding is a fixed point after one trip.
    prop_assert_eq!(mermaid::encode_as(&back, Flavor::Flowchart), text);
    Ok(())
}

/// ER and class sheets: every box, member line, relation end and position
/// survives `decode(encode(s))`, and encoding is then a fixed point.
fn check_typed_round_trip(s: &Sheet, flavor: Flavor) -> Result<(), TestCaseError> {
    // Bare entities with no attributes or relationships read just as well as classes.
    let ambiguous = flavor == Flavor::Er
        && s.links.is_empty()
        && s.nodes.iter().all(|n| !n.text.contains('\n'));
    if !ambiguous {
        prop_assert_eq!(mermaid::flavor_of(s), flavor);
    }
    let text = mermaid::encode_as(s, flavor);
    let back = mermaid::decode(&text).map_err(|e| TestCaseError::fail(format!("{e}\n{text}")))?;
    prop_assert_eq!(back.nodes.len(), s.nodes.len(), "{}", text);
    let by_key: HashMap<&str, &linkcraft::model::Node> =
        back.nodes.iter().map(|n| (n.key.as_str(), n)).collect();
    let mut map: HashMap<Id, Id> = HashMap::new();
    for n in &s.nodes {
        let m = by_key
            .get(n.key.as_str())
            .ok_or_else(|| TestCaseError::fail(format!("key {} lost\n{text}", n.key)))?;
        map.insert(n.id, m.id);
    }
    for n in &s.nodes {
        let m = back.node(map[&n.id]).unwrap();
        // Only the title line is free text; member lines are written verbatim.
        let mut lines = n.text.split('\n');
        let mut want: Vec<String> = Vec::new();
        for l in lines.by_ref() {
            if l.starts_with("<<") {
                want.push(l.to_string());
            } else {
                want.push(mermaid_label(l));
                break;
            }
        }
        want.extend(lines.map(str::to_string));
        prop_assert_eq!(&m.text, &want.join("\n"), "text of {}\n{}", n.key, text);
        prop_assert_eq!(m.kind, n.kind);
        prop_assert_eq!(m.parent, n.parent.map(|p| map[&p]), "parent of {}", n.key);
        prop_assert!(
            rect_close(m.rect, n.rect),
            "rect of {}: {:?} vs {:?}\n{}",
            n.key,
            m.rect,
            n.rect,
            text
        );
    }
    prop_assert_eq!(back.links.len(), s.links.len(), "{}", text);
    for (a, b) in s.links.iter().zip(&back.links) {
        prop_assert_eq!((b.from, b.to), (map[&a.from], map[&a.to]));
        prop_assert_eq!(&b.text, &mermaid_label(&a.text), "{}", text);
        prop_assert_eq!(
            (b.heads, b.dashed, b.start_arrow, b.arrow),
            (a.heads, a.dashed, a.start_arrow, a.arrow),
            "{}",
            text
        );
        prop_assert_eq!(&b.end_labels, &a.end_labels, "{}", text);
    }
    prop_assert_eq!(mermaid::encode_as(&back, flavor), text);
    Ok(())
}

fn check_drawio_round_trip(pages: &[Sheet]) -> Result<(), TestCaseError> {
    let xml = drawio::encode(pages);
    let back = drawio::decode(&xml).map_err(TestCaseError::fail)?;
    prop_assert!(!back.imported);
    prop_assert_eq!(back.pages.len(), pages.len());
    for (s, b) in pages.iter().zip(&back.pages) {
        prop_assert_eq!(&b.name, &s.name);
        prop_assert_eq!(b.nodes.len(), s.nodes.len());
        let by_id: HashMap<Id, &linkcraft::model::Node> =
            b.nodes.iter().map(|n| (n.id, n)).collect();
        for n in &s.nodes {
            let m = by_id
                .get(&n.id)
                .ok_or_else(|| TestCaseError::fail(format!("node {} lost", n.id)))?;
            prop_assert_eq!(&m.text, &n.text);
            prop_assert_eq!(&m.key, &n.key);
            prop_assert_eq!(m.kind, n.kind);
            prop_assert_eq!(m.parent, n.parent);
            prop_assert_eq!(m.look, n.look);
            prop_assert_eq!(&m.icon, &n.icon);
            prop_assert!(rect_close(m.rect, n.rect), "{:?} vs {:?}", m.rect, n.rect);
        }
        prop_assert_eq!(b.links.len(), s.links.len());
        for (a, l) in s.links.iter().zip(&b.links) {
            prop_assert_eq!((l.id, l.from, l.to), (a.id, a.from, a.to));
            prop_assert_eq!(&l.text, &a.text);
            prop_assert_eq!((l.ends, l.font, l.label_at), (a.ends, a.font, a.label_at));
            prop_assert_eq!(
                (l.dashed, l.start_arrow, l.arrow),
                (a.dashed, a.start_arrow, a.arrow)
            );
            prop_assert!(pts_close(&a.waypoints, &l.waypoints));
            prop_assert_eq!(l.heads, a.heads);
            prop_assert_eq!(&l.end_labels, &a.end_labels);
        }
    }
    Ok(())
}

fn check_layout(mut s: Sheet, dir: Direction) -> Result<(), TestCaseError> {
    layout::apply(&mut s, dir);
    let report = validate_sheet(&s);
    prop_assert!(
        report.overlapping_pairs.is_empty(),
        "overlaps {:?}",
        report.overlapping_pairs
    );
    for n in &s.nodes {
        prop_assert!(n.rect.is_finite() && n.rect.width() > 0. && n.rect.height() > 0.);
        if let Some(p) = n.parent.and_then(|p| s.node(p)) {
            prop_assert!(
                p.rect.contains_rect(n.rect),
                "container {} {:?} does not enclose {} {:?}",
                p.id,
                p.rect,
                n.id,
                n.rect
            );
        }
    }
    Ok(())
}

/// Mermaid text without the layout comments, as an AI agent might rewrite it.
fn strip_layout(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("%%"))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The statements of a sequence diagram, without its layout comments.
fn sequence_statements(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("%%"))
        .map(str::to_string)
        .collect()
}

/// Statement order with the ones Mermaid treats as simultaneous sorted:
/// activation changes right after each other may come in any order.
fn sequence_shape(source: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut run: Vec<String> = vec![];
    for l in sequence_statements(source) {
        if l.starts_with("activate") || l.starts_with("deactivate") {
            run.push(l);
            continue;
        }
        run.sort();
        out.append(&mut run);
        // Labels are compared separately; keep the kind of statement and its ends.
        let head = match l.split_once(':') {
            Some((a, _)) if !l.starts_with("participant") && !l.starts_with("actor") => {
                a.to_string()
            }
            _ => l.split_whitespace().take(2).collect::<Vec<_>>().join(" "),
        };
        out.push(head);
    }
    run.sort();
    out.append(&mut run);
    out
}

fn check_sequence_round_trip(source: &str) -> Result<(), TestCaseError> {
    let fail = |e: String| TestCaseError::fail(format!("{e}\n{source}"));
    let first = mermaid::decode(source).map_err(fail)?;
    prop_assert_eq!(mermaid::flavor_of(&first), Flavor::Sequence);
    let text = mermaid::encode(&first);
    prop_assert!(text.starts_with("sequenceDiagram\n"));
    // Move the drawing by hand without changing its reading order.
    let mut moved = first.clone();
    let columns: Vec<f32> = linkcraft::sequence::participants(&moved)
        .iter()
        .map(|n| n.rect.center().x)
        .collect();
    let shift = |x: f32, y: f32| eframe::egui::pos2(x + 33.3, y * 1.5 + 7.7);
    prop_assert!(columns.windows(2).all(|w| w[0] < w[1]));
    for n in &mut moved.nodes {
        n.rect = Rect::from_min_max(
            shift(n.rect.min.x, n.rect.min.y),
            shift(n.rect.max.x, n.rect.max.y),
        );
    }
    for l in &mut moved.links {
        for p in &mut l.waypoints {
            *p = shift(p.x, p.y);
        }
    }
    let moved_text = mermaid::encode(&moved);
    prop_assert_eq!(sequence_statements(&moved_text), sequence_statements(&text));
    let back = mermaid::decode(&moved_text).map_err(fail)?;
    prop_assert_eq!(
        &mermaid::encode(&back),
        &moved_text,
        "encoding must be stable"
    );
    prop_assert_eq!(back.nodes.len(), moved.nodes.len());
    prop_assert_eq!(back.links.len(), moved.links.len());
    for (a, b) in moved.links.iter().zip(&back.links) {
        prop_assert_eq!(&a.text, &b.text);
        prop_assert_eq!(
            (a.dashed, a.heads, a.start_arrow, a.arrow),
            (b.dashed, b.heads, b.start_arrow, b.arrow)
        );
        prop_assert!(
            pts_close(&a.waypoints, &b.waypoints),
            "{:?} {:?}",
            a.waypoints,
            b.waypoints
        );
    }
    // The text says the same as the source did.
    prop_assert_eq!(sequence_shape(&text), sequence_shape(&canonical(source)));
    // The .drawio form keeps all of it too.
    let xml = drawio::encode(std::slice::from_ref(&moved));
    let loaded = drawio::decode(&xml).map_err(TestCaseError::fail)?;
    prop_assert!(!loaded.imported);
    prop_assert_eq!(&mermaid::encode(&loaded.pages[0]), &moved_text);
    Ok(())
}

/// Source text in the spelling `encode` uses: `over A,A` is `over A`, reversed
/// `over` pairs are ordered, and open activations end at the end.
fn canonical(source: &str) -> String {
    let mut open: Vec<String> = vec![];
    let mut out = String::new();
    for l in sequence_statements(source) {
        let l = if let Some(rest) = l.strip_prefix("Note over ") {
            let (who, text) = rest.split_once(':').unwrap();
            let (a, b) = who.split_once(',').unwrap();
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            if a == b {
                format!("Note over {a}:{text}")
            } else {
                format!("Note over {a},{b}:{text}")
            }
        } else {
            l
        };
        if let Some(p) = l.strip_prefix("activate ") {
            open.push(p.to_string());
        } else if let Some(p) = l.strip_prefix("deactivate ") {
            let i = open.iter().rposition(|o| o == p).unwrap();
            open.remove(i);
        }
        out.push_str(&l);
        out.push('\n');
    }
    for p in open {
        out.push_str(&format!("deactivate {p}\n"));
    }
    out
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn sequence_diagrams_round_trip(source in sequence_source()) {
        check_sequence_round_trip(&source)?;
    }

    #[test]
    fn sequence_edits_keep_columns_and_text_order(
        source in sequence_source(),
        extra in any::<usize>(),
    ) {
        let mut prior = mermaid::decode(&source).unwrap();
        for n in &mut prior.nodes {
            n.rect = n.rect.translate(eframe::egui::vec2(250., 90.));
        }
        for l in &mut prior.links {
            for p in &mut l.waypoints {
                *p += eframe::egui::vec2(250., 90.);
            }
        }
        // Unchanged text keeps every position; an added message keeps the columns.
        let text = strip_layout(&mermaid::encode(&prior));
        let same = mermaid::decode_with_prior(&text, Some(&prior)).unwrap();
        prop_assert_eq!(mermaid::encode(&same), mermaid::encode(&prior));
        let mut lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().rposition(|l| l.trim().starts_with("participant") || l.trim().starts_with("actor")).unwrap() + 1;
        let at = at + extra % (lines.len() - at + 1);
        lines.insert(at, "P0->>NEW: added");
        let edited = lines.join("\n");
        let next = mermaid::decode_with_prior(&edited, Some(&prior)).unwrap();
        prop_assert_eq!(next.links.len(), prior.links.len() + 1);
        for n in prior.nodes.iter().filter(|n| n.kind.is_lifeline()) {
            let m = next.nodes.iter().find(|m| m.key == n.key).unwrap();
            prop_assert!(close(m.rect.center().x, n.rect.center().x), "{} moved", n.key);
        }
        prop_assert!(validate_sheet(&next).overlapping_pairs.is_empty());
    }

    #[test]
    fn mermaid_encode_decode_round_trips(s in sheet()) {
        check_mermaid_round_trip(&s)?;
    }

    #[test]
    fn er_diagrams_round_trip(s in er_sheet()) {
        check_typed_round_trip(&s, Flavor::Er)?;
    }

    #[test]
    fn class_diagrams_round_trip(s in class_sheet()) {
        check_typed_round_trip(&s, Flavor::Class)?;
    }

    #[test]
    fn er_and_class_text_without_layout_imports_without_overlaps(
        er in er_sheet(),
        class in class_sheet(),
    ) {
        for s in [er, class] {
            let text = strip_layout(&mermaid::encode(&s));
            let back = mermaid::decode(&text).map_err(TestCaseError::fail)?;
            let report = validate_sheet(&back);
            prop_assert!(report.overlapping_pairs.is_empty(), "{:?}\n{}", report.overlapping_pairs, text);
        }
    }

    #[test]
    fn drawio_keeps_link_ends(
        s in sheet(),
        ends in prop::collection::vec((link_end(), link_end()), 50),
    ) {
        let mut s = s;
        for (l, ((h0, e0), (h1, e1))) in s.links.iter_mut().zip(ends) {
            l.heads = [h0, h1];
            l.end_labels = [e0, e1];
            // A marker replaces the plain arrow at its end.
            l.start_arrow &= h0 == Head::Auto;
            l.arrow &= h1 == Head::Auto;
        }
        check_drawio_round_trip(&[s])?;
    }

    #[test]
    fn drawio_encode_decode_round_trips(a in sheet(), b in sheet()) {
        let mut b = b;
        b.name = "Trang 2 <&\"'>".into();
        check_drawio_round_trip(&[a, b])?;
    }

    #[test]
    fn drawio_styling_round_trips(
        s in sheet(),
        looks in prop::collection::vec(look(), 1..12),
        ends in prop::collection::vec([end(), end()], 1..12),
        fonts in prop::collection::vec(link_font(), 1..6),
        icons in prop::collection::vec(prop::option::of(any::<prop::sample::Index>()), 1..6),
    ) {
        let mut s = s;
        let parents: Vec<_> = s.nodes.iter().filter_map(|n| n.parent).collect();
        for ((n, look), icon) in s.nodes.iter_mut().zip(looks.iter().cycle()).zip(icons.iter().cycle()) {
            n.look = *look;
            if let Some(i) = icon.filter(|_| !parents.contains(&n.id)) {
                i.get(cloud::services()).apply(n);
            }
        }
        for (i, l) in s.links.iter_mut().enumerate() {
            l.ends = ends[i % ends.len()];
            l.font = fonts[i % fonts.len()];
            if let End::Port { at, offset, .. } = l.ends[0] {
                l.label_at = LabelAt {
                    along: at.x * 2. - 1.,
                    across: offset.x,
                    offset,
                };
            }
            if matches!(l.ends[0], End::Free(_)) {
                l.from = 0;
            }
            if matches!(l.ends[1], End::Free(_)) {
                l.to = 0;
            }
        }
        check_drawio_round_trip(std::slice::from_ref(&s))?;
        let svg = export::svg(&s).map_err(TestCaseError::fail)?;
        prop_assert!(roxmltree::Document::parse(&svg).is_ok());
    }

    #[test]
    fn auto_layout_never_overlaps_and_encloses_children(s in sheet(), lr in any::<bool>()) {
        let dir = if lr { Direction::LeftRight } else { Direction::TopDown };
        check_layout(s, dir)?;
    }

    #[test]
    fn reimport_keeps_known_nodes_and_places_new_ones_clear(
        s in sheet(),
        extra in prop::collection::vec((any::<usize>(), any::<bool>()), 1..6),
    ) {
        // The diagram on screen, as last imported from text.
        let prior = mermaid::decode(&mermaid::encode(&s)).unwrap();
        let keys = encoded_keys(&mermaid::encode(&prior));
        // An agent adds steps and drops the layout comments.
        let mut text = strip_layout(&mermaid::encode(&prior));
        for (i, (pick, outgoing)) in extra.iter().enumerate() {
            let k = &keys[pick % keys.len()];
            if *outgoing {
                text.push_str(&format!("    {k} --> NEW_{i}[\"New {i}\"]\n"));
            } else {
                text.push_str(&format!("    NEW_{i}[\"New {i}\"] --> {k}\n"));
            }
        }
        let next = mermaid::decode_with_prior(&text, Some(&prior))
            .map_err(TestCaseError::fail)?;
        let old: HashMap<&str, Rect> = prior.nodes.iter().map(|n| (n.key.as_str(), n.rect)).collect();
        for n in &next.nodes {
            if let Some(r) = old.get(n.key.as_str()) {
                if n.kind == Kind::Container {
                    prop_assert!(n.rect.contains_rect(*r), "container {} shrank", n.key);
                } else {
                    prop_assert_eq!(n.rect, *r, "{} moved", &n.key);
                }
            }
        }
        for n in next.nodes.iter().filter(|n| n.key.starts_with("NEW_")) {
            for o in next.nodes.iter().filter(|o| o.id != n.id) {
                prop_assert!(
                    !n.rect.intersects(o.rect),
                    "new node {} {:?} overlaps {} {:?}",
                    n.key, n.rect, o.key, o.rect
                );
            }
        }
    }

    #[test]
    fn auto_layout_is_deterministic_and_stable(s in sheet(), lr in any::<bool>()) {
        let dir = if lr { Direction::LeftRight } else { Direction::TopDown };
        let (mut a, mut b) = (s.clone(), s);
        layout::apply(&mut a, dir);
        layout::apply(&mut b, dir);
        prop_assert_eq!(&a, &b);
        // Laying out an already laid-out sheet stays clean.
        check_layout(a, dir)?;
    }

    #[test]
    fn reimporting_unchanged_text_changes_nothing(s in sheet()) {
        let text = mermaid::encode(&s);
        let first = mermaid::decode(&text).unwrap();
        let again = mermaid::decode_with_prior(&text, Some(&first)).unwrap();
        prop_assert_eq!(again, first);
    }

    #[test]
    fn mermaid_without_layout_comments_imports_without_overlaps(s in sheet()) {
        let text = strip_layout(&mermaid::encode(&s));
        let back = mermaid::decode(&text).unwrap();
        prop_assert_eq!(back.nodes.len(), s.nodes.len());
        let report = validate_sheet(&back);
        prop_assert!(report.overlapping_pairs.is_empty(), "{:?}\n{}", report.overlapping_pairs, text);
    }

    #[test]
    fn compressed_drawio_pages_decode_like_plain_ones(s in sheet()) {
        use std::io::Write;
        let plain = drawio::encode(std::slice::from_ref(&s));
        let model_start = plain.find("<mxGraphModel").unwrap();
        let model_end = plain.find("</mxGraphModel>").unwrap() + "</mxGraphModel>".len();
        let model = &plain[model_start..model_end];
        let quoted = percent_encode(model);
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(quoted.as_bytes()).unwrap();
        let packed = base64_encode(&z.finish().unwrap());
        let wrapped = format!(
            "<mxfile host=\"LinkCraft\"><diagram name=\"{}\" id=\"p\">{packed}</diagram></mxfile>",
            drawio::escape(&s.name)
        );
        let a = drawio::decode(&plain).unwrap();
        let b = drawio::decode(&wrapped).unwrap();
        prop_assert_eq!(a.pages, b.pages);
    }

    #[test]
    fn svg_export_is_well_formed_xml(s in sheet()) {
        let svg = export::svg(&s).map_err(TestCaseError::fail)?;
        let doc = roxmltree::Document::parse(&svg)
            .map_err(|e| TestCaseError::fail(format!("{e}")))?;
        prop_assert!(doc.root_element().has_tag_name("svg"));
    }

    #[test]
    fn json_stringify_parse_round_trips(v in json()) {
        let text = v.stringify();
        let back = mcp::parse_json(&text).map_err(TestCaseError::fail)?;
        prop_assert_eq!(&back, &v, "{}", text);
        prop_assert_eq!(back.stringify(), text);
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn json() -> impl Strategy<Value = Json> {
    let leaf = prop_oneof![
        Just(Json::Null),
        any::<bool>().prop_map(Json::Bool),
        (-1_000_000i64..1_000_000).prop_map(|n| Json::Num(n as f64)),
        (-1e6f64..1e6).prop_map(|n| Json::Num((n * 1000.).round() / 1000.)),
        "\\PC{0,12}".prop_map(Json::Str),
        Just(Json::Str("\"\\\n\t\u{1}\u{7f}é🚀".into())),
    ];
    leaf.prop_recursive(4, 48, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Json::Arr),
            prop::collection::btree_map("[a-z\"é]{0,5}", inner, 0..6).prop_map(Json::Obj),
        ]
    })
}
