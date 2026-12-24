use crate::model::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{pos2, vec2, Rect};
use flate2::read::DeflateDecoder;
use roxmltree::{Document, Node as Xml};
use std::{collections::HashMap, fmt::Write, io::Read, path::Path};

const LIMIT: usize = 16 * 1024 * 1024;
pub fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(*c, '\n' | '\t' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
        .replace('\t', "&#9;")
}
fn style(k: Kind) -> &'static str {
    match k {
        Kind::Process => "rounded=0",
        Kind::Round => "rounded=1;arcSize=16",
        Kind::Terminal => "rounded=1;arcSize=50",
        Kind::Decision => "rhombus",
        Kind::Data => "shape=parallelogram;perimeter=parallelogramPerimeter;size=0.18",
        Kind::Store => "shape=cylinder3;size=14;boundedLbl=1;backgroundOutline=1",
        Kind::Ellipse => "ellipse",
        Kind::Triangle => "triangle",
        Kind::Hexagon => "shape=hexagon;perimeter=hexagonPerimeter2",
        Kind::Note => "shape=note;size=18",
        Kind::Step => "shape=process",
        Kind::Text => "text",
        Kind::Container => "swimlane;startSize=32",
        Kind::Class => "shape=table;startSize=30",
        Kind::Cloud => "ellipse;shape=cloud",
        Kind::Document => "shape=document;boundedLbl=1",
        Kind::Actor => "shape=umlActor;verticalLabelPosition=bottom;verticalAlign=top",
        Kind::Lifeline => "shape=umlLifeline;perimeter=lifelinePerimeter;container=1;collapsible=0;recursiveResize=0;outlineConnect=0;size=40",
        Kind::ActorLifeline => "shape=umlLifeline;participant=umlActor;perimeter=lifelinePerimeter;container=1;collapsible=0;recursiveResize=0;outlineConnect=0;size=64",
        Kind::Activation => "perimeter=orthogonalPerimeter;outlineConnect=0;targetShapes=umlLifeline",
        Kind::Frame => "shape=umlFrame;pointerEvents=0;height=26",
        Kind::Section => "lcKind=section;shape=partialRectangle;top=1;left=0;right=0;bottom=0;dashed=1",
    }
}
pub fn encode(pages: &[Sheet]) -> String {
    let mut s = String::from("<mxfile host=\"LinkCraft\" compressed=\"false\">\n");
    for (ix, page) in pages.iter().enumerate() {
        writeln!(s,r#"<diagram name="{}" id="page{}"><mxGraphModel grid="1" gridSize="10"><root><mxCell id="0"/><mxCell id="1" parent="0"/>"#,escape(&page.name),ix+1).unwrap();
        for n in &page.nodes {
            let r = n.rect;
            let (parent_id, gx, gy) = match n.parent.and_then(|pid| page.node(pid)) {
                Some(p) => (p.id, r.min.x - p.rect.min.x, r.min.y - p.rect.min.y),
                None => (1, r.min.x, r.min.y),
            };
            let paint = if n.kind == Kind::Text {
                format!(
                    "strokeColor=none;fillColor=none;lcFill={:06x};lcStroke={:06x}",
                    n.fill, n.stroke
                )
            } else if n.kind == Kind::Section {
                // Only a divider: a filled strip would hide the life lines in draw.io.
                format!(
                    "strokeColor=#{:06x};fillColor=none;lcFill={:06x}",
                    n.stroke, n.fill
                )
            } else {
                format!("strokeColor=#{:06x};fillColor=#{:06x}", n.stroke, n.fill)
            };
            let below = if n.label_below && n.kind != Kind::Actor {
                "verticalLabelPosition=bottom;verticalAlign=top;"
            } else {
                ""
            };
            // draw.io writes a block's label into a corner tab of this width.
            let tab = if n.kind == Kind::Frame {
                let chars = n.text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
                format!(
                    "width={};",
                    (chars as f32 * n.size * 0.6 + 24.).ceil().min(r.width())
                )
            } else {
                String::new()
            };
            // Only persist keys that cannot break the `k=v;` style syntax.
            let key = if n.key.is_empty() {
                String::new()
            } else {
                format!("lcKey={};", encode_key(&n.key))
            };
            writeln!(s,r##"<mxCell id="{}" parent="{}" vertex="1" value="{}" style="{};{}{}{}whiteSpace=wrap;html=0;{};strokeWidth={};fontFamily=Segoe UI;fontColor=#{:06x};fontSize={};fontStyle={};"><mxGeometry x="{}" y="{}" width="{}" height="{}" as="geometry"/></mxCell>"##,n.id,parent_id,escape(&n.text),style(n.kind),tab,key,below,paint,n.width,n.ink,n.size,n.bold as u8,gx,gy,r.width(),r.height()).unwrap();
        }
        for e in &page.links {
            let marker = |head: Head, on: bool| match native_head(head) {
                Some((name, fill)) => format!("{name};{{}}Fill={}", fill as u8),
                None if on => "block".to_string(),
                None => "none".to_string(),
            };
            // `{}` above is filled with `start` / `end` so the fill flag names its end.
            let start = marker(e.heads[0], e.start_arrow).replace("{}", "start");
            let end = marker(e.heads[1], e.arrow).replace("{}", "end");
            let mut extra = String::new();
            if e.heads != [Head::Auto; 2] {
                write!(
                    extra,
                    "lcHead={},{};",
                    e.heads[0].as_str(),
                    e.heads[1].as_str()
                )
                .unwrap();
            }
            if e.end_labels.iter().any(|l| !l.is_empty()) {
                write!(
                    extra,
                    "lcEnds={},{};",
                    encode_key(&e.end_labels[0]),
                    encode_key(&e.end_labels[1])
                )
                .unwrap();
            }
            let end = format!("{end};{extra}");
            let end = end.trim_end_matches(';');
            if e.waypoints.is_empty() {
                writeln!(s,r##"<mxCell id="{}" parent="1" edge="1" source="{}" target="{}" value="{}" style="edgeStyle={};rounded=0;html=0;startArrow={};endArrow={};dashed={};strokeColor=#{:06x};strokeWidth={};fontSize=14;labelBackgroundColor=#ffffff;"><mxGeometry relative="1" as="geometry"/></mxCell>"##,e.id,e.from,e.to,escape(&e.text),if e.elbow{"orthogonalEdgeStyle"}else{"none"},start,end,e.dashed as u8,e.color,e.width).unwrap();
            } else {
                write!(s,r##"<mxCell id="{}" parent="1" edge="1" source="{}" target="{}" value="{}" style="edgeStyle={};rounded=0;html=0;startArrow={};endArrow={};dashed={};strokeColor=#{:06x};strokeWidth={};fontSize=14;labelBackgroundColor=#ffffff;"><mxGeometry relative="1" as="geometry"><Array as="points">"##,e.id,e.from,e.to,escape(&e.text),if e.elbow{"orthogonalEdgeStyle"}else{"none"},start,end,e.dashed as u8,e.color,e.width).unwrap();
                for pt in &e.waypoints {
                    write!(s, r#"<mxPoint x="{}" y="{}"/>"#, pt.x, pt.y).unwrap();
                }
                writeln!(s, "</Array></mxGeometry></mxCell>").unwrap();
            }
        }
        s.push_str("</root></mxGraphModel></diagram>\n");
    }
    s.push_str("</mxfile>\n");
    s
}
/// draw.io's own marker for a head, so other editors draw it too: (name, filled).
fn native_head(head: Head) -> Option<(&'static str, bool)> {
    Some(match head {
        Head::Auto => return None,
        Head::Triangle => ("block", false),
        Head::Diamond => ("diamond", false),
        Head::FilledDiamond => ("diamond", true),
        Head::One => ("ERmandOne", false),
        Head::ZeroOrOne => ("ERzeroToOne", false),
        Head::OneOrMany => ("ERoneToMany", false),
        Head::ZeroOrMany => ("ERzeroToMany", false),
        Head::Cross => ("cross", false),
        Head::Open => ("open", false),
    })
}
fn head_from_native(name: Option<&str>, fill: Option<&str>) -> Head {
    match (name, fill) {
        (Some("ERmandOne" | "ERone"), _) => Head::One,
        (Some("ERzeroToOne"), _) => Head::ZeroOrOne,
        (Some("ERoneToMany" | "ERmany"), _) => Head::OneOrMany,
        (Some("ERzeroToMany"), _) => Head::ZeroOrMany,
        (Some("cross"), _) => Head::Cross,
        (Some("open" | "openThin" | "openAsync"), _) => Head::Open,
        (Some("diamond" | "diamondThin"), Some("1")) => Head::FilledDiamond,
        (Some("diamond" | "diamondThin"), _) => Head::Diamond,
        (Some("block" | "blockThin"), Some("0")) => Head::Triangle,
        _ => Head::Auto,
    }
}
fn link_heads(s: &str) -> [Head; 2] {
    if let Some((a, b)) = val(s, "lcHead").and_then(|v| v.split_once(',')) {
        return [
            Head::parse(a).unwrap_or_default(),
            Head::parse(b).unwrap_or_default(),
        ];
    }
    [
        head_from_native(val(s, "startArrow"), val(s, "startFill")),
        head_from_native(val(s, "endArrow"), val(s, "endFill")),
    ]
}
fn link_end_labels(s: &str) -> [String; 2] {
    // Split before decoding: `encode_key` turns every comma inside a label
    // into `%2C`, so the only raw comma is the separator.
    match val(s, "lcEnds") {
        Some(v) => {
            let (a, b) = v.split_once(',').unwrap_or((v, ""));
            [decode_key(a), decode_key(b)]
        }
        None => [String::new(), String::new()],
    }
}
/// Percent-encode a node key for the `style` attribute, leaving letters, digits,
/// `_` and `-` readable so ordinary keys look the same as before.
fn encode_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for c in key.chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                write!(out, "%{b:02X}").unwrap();
            }
        }
    }
    out
}
fn decode_key(raw: &str) -> String {
    percent_encoding::percent_decode_str(raw)
        .decode_utf8_lossy()
        .into_owned()
}
fn val<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    s.split(';')
        .filter_map(|t| t.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}
fn number(v: Option<&str>, def: f32) -> f32 {
    v.and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite() && v.abs() <= 1e6)
        .unwrap_or(def)
}
fn color(v: Option<&str>, def: u32) -> u32 {
    let raw = v.map(|s| {
        let s = s.trim();
        if let Some(inner) = s
            .strip_prefix("light-dark(")
            .and_then(|r| r.strip_suffix(')'))
        {
            inner.split(',').next().unwrap_or(s).trim()
        } else {
            s
        }
    });
    raw.map(|v| v.trim_start_matches('#'))
        .filter(|v| v.len() == 6)
        .and_then(|v| u32::from_str_radix(v, 16).ok())
        .unwrap_or(def)
}
fn kind(s: &str) -> Kind {
    if val(s, "lcKind") == Some("section") {
        return Kind::Section;
    }
    if val(s, "shape").is_none() && val(s, "targetShapes") == Some("umlLifeline") {
        return Kind::Activation;
    }
    let shape = val(s, "shape").unwrap_or_else(|| s.split(';').next().unwrap_or(""));
    match shape {
        "text" => Kind::Text,
        "ellipse" | "mxgraph.bpmn.event" => Kind::Ellipse,
        "rhombus" | "mxgraph.bpmn.gateway2" => Kind::Decision,
        "triangle" => Kind::Triangle,
        "cylinder" | "cylinder3" | "database" => Kind::Store,
        "process" => Kind::Step,
        "note" => Kind::Note,
        "hexagon" => Kind::Hexagon,
        "parallelogram" => Kind::Data,
        "swimlane" | "mxgraph.aws4.group" | "mxgraph.gcp2.group" => Kind::Container,
        "table" | "umlClass" => Kind::Class,
        "cloud" => Kind::Cloud,
        "document" | "mxgraph.flowchart.document" => Kind::Document,
        "umlActor" | "actor" => Kind::Actor,
        "umlLifeline" if val(s, "participant") == Some("umlActor") => Kind::ActorLifeline,
        "umlLifeline" => Kind::Lifeline,
        "umlFrame" => Kind::Frame,
        "terminator" | "mxgraph.flowchart.terminator" => Kind::Terminal,
        "mxgraph.bpmn.task2" => Kind::Round,
        _ if shape.starts_with("mxgraph.aws4.")
            || shape.starts_with("mxgraph.gcp2.")
            || shape.starts_with("mxgraph.azure.") =>
        {
            let icon = val(s, "resIcon").unwrap_or(shape).to_lowercase();
            if icon.contains("dynamo")
                || icon.contains("rds")
                || icon.contains("sql")
                || icon.contains("database")
                || icon.contains("s3")
                || icon.contains("storage")
            {
                Kind::Store
            } else if icon.contains("user") || icon.contains("actor") {
                Kind::Actor
            } else {
                Kind::Round
            }
        }
        _ if val(s, "container") == Some("1") => Kind::Container,
        _ if val(s, "rounded") == Some("1") => {
            if number(val(s, "arcSize"), 0.) >= 50. {
                Kind::Terminal
            } else {
                Kind::Round
            }
        }
        _ => Kind::Process,
    }
}
fn label(c: Xml<'_, '_>, style: &str) -> String {
    let v = c
        .attribute("value")
        .or_else(|| c.parent().and_then(|p| p.attribute("label")))
        .unwrap_or("");
    if val(style, "html") != Some("1") {
        return v.into();
    }
    let src = v
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</div>", "\n");
    let mut out = String::new();
    let mut tag = false;
    for ch in src.chars() {
        match ch {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(ch),
            _ => {}
        }
    }
    out.trim_end()
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}
pub struct Loaded {
    pub pages: Vec<Sheet>,
    pub imported: bool,
    pub skipped: usize,
}
fn page(model: Xml<'_, '_>, name: &str, doc: &mut Loaded) -> Result<(), String> {
    let mut sheet = Sheet::blank(name);
    let mut ids = HashMap::new();
    let mut used = std::collections::HashSet::new();
    let mut next = 2;
    let mut cells = vec![];
    for c in model.descendants().filter(|n| n.has_tag_name("mxCell")) {
        if c.attribute("vertex") != Some("1") && c.attribute("edge") != Some("1") {
            continue;
        }
        if cells.len() >= 3000 {
            return Err("This page exceeds the 3,000 object limit.".into());
        }
        let key = c
            .attribute("id")
            .or_else(|| c.parent().and_then(|p| p.attribute("id")))
            .ok_or("A cell has no ID.")?;
        if ids.contains_key(key) {
            return Err("Duplicate cell ID.".into());
        }
        let id = match key.parse::<u64>() {
            Ok(k) if (2..=1_000_000_000).contains(&k) && !used.contains(&k) => k,
            _ => {
                while used.contains(&next) {
                    next += 1
                }
                next
            }
        };
        used.insert(id);
        ids.insert(key, id);
        cells.push((c, id));
    }
    let mut parent_meta: HashMap<&str, (Option<&str>, f32, f32)> = HashMap::new();
    for (c, _) in &cells {
        if c.attribute("vertex") != Some("1") {
            continue;
        }
        let Some(key) = c
            .attribute("id")
            .or_else(|| c.parent().and_then(|p| p.attribute("id")))
        else {
            continue;
        };
        if let Some(g) = c.children().find(|v| v.has_tag_name("mxGeometry")) {
            parent_meta.insert(
                key,
                (
                    c.attribute("parent"),
                    number(g.attribute("x"), 0.),
                    number(g.attribute("y"), 0.),
                ),
            );
        }
    }
    let resolve_offset = |pid: Option<&str>| -> (f32, f32) {
        let (mut ox, mut oy) = (0., 0.);
        let mut cur = pid;
        let mut depth = 0;
        while let Some(k) = cur {
            if depth >= 32 {
                break;
            }
            let Some(&(next_p, x, y)) = parent_meta.get(k) else {
                break;
            };
            ox += x;
            oy += y;
            cur = next_p;
            depth += 1;
        }
        (ox, oy)
    };
    let mut valid = std::collections::HashSet::new();
    for (c, id) in &cells {
        if c.attribute("vertex") != Some("1") {
            continue;
        }
        let Some(g) = c.children().find(|v| v.has_tag_name("mxGeometry")) else {
            doc.skipped += 1;
            continue;
        };
        let s = c.attribute("style").unwrap_or("");
        let text = label(*c, s);
        if s.split(';').any(|t| t == "group") && text.is_empty() {
            continue;
        }
        let (ox, oy) = resolve_offset(c.attribute("parent"));
        let k = kind(s);
        let origin = pos2(
            ox + number(g.attribute("x"), 0.),
            oy + number(g.attribute("y"), 0.),
        );
        let size = vec2(
            number(g.attribute("width"), 140.).clamp(5., MAX_EXTENT),
            number(g.attribute("height"), 60.).clamp(5., MAX_EXTENT),
        );
        let parent_id = c
            .attribute("parent")
            .and_then(|k| ids.get(k).copied())
            .filter(|pid| *pid != *id);
        sheet.nodes.push(Node {
            id: *id,
            parent: parent_id,
            kind: k,
            rect: Rect::from_min_size(origin, size),
            text,
            fill: color(val(s, "lcFill").or(val(s, "fillColor")), 0xffffff),
            stroke: color(val(s, "lcStroke").or(val(s, "strokeColor")), 0x303946),
            ink: color(val(s, "fontColor"), INK),
            size: number(val(s, "fontSize"), 14.).clamp(6., 96.),
            bold: number(val(s, "fontStyle"), 0.) as i32 & 1 != 0,
            width: number(val(s, "strokeWidth"), 1.5).clamp(0.25, 16.),
            label_below: val(s, "verticalLabelPosition") == Some("bottom") && k != Kind::Actor,
            key: val(s, "lcKey").map(decode_key).unwrap_or_default(),
        });
        valid.insert(*id);
    }
    for n in &mut sheet.nodes {
        if n.parent.is_some_and(|pid| !valid.contains(&pid)) {
            n.parent = None;
        }
    }
    let parent_ids: std::collections::HashSet<Id> =
        sheet.nodes.iter().filter_map(|n| n.parent).collect();
    for n in &mut sheet.nodes {
        if parent_ids.contains(&n.id) && matches!(n.kind, Kind::Process | Kind::Round) {
            n.kind = Kind::Container;
        }
    }
    // Older draw.io files draw an activation as a plain thin box on the life line.
    let lifelines: std::collections::HashSet<Id> = sheet
        .nodes
        .iter()
        .filter(|n| n.kind.is_lifeline())
        .map(|n| n.id)
        .collect();
    for n in &mut sheet.nodes {
        if n.kind == Kind::Process
            && n.rect.width() <= 24.
            && n.parent.is_some_and(|p| lifelines.contains(&p))
        {
            n.kind = Kind::Activation;
        }
    }
    sheet.ensure_parent_order();
    for (c, id) in cells {
        if c.attribute("edge") != Some("1") {
            continue;
        }
        // A cell marked both vertex and edge already became a shape; reusing its
        // ID for a connector would write two cells with the same ID.
        if valid.contains(&id) {
            doc.skipped += 1;
            continue;
        }
        let get = |key: &str| {
            c.attribute(key)
                .and_then(|k| ids.get(k))
                .copied()
                .filter(|i| valid.contains(i))
        };
        let (Some(a), Some(b)) = (get("source"), get("target")) else {
            doc.skipped += 1;
            continue;
        };
        // Only a sequence participant can send a message to itself.
        let sequence = |id: Id| {
            sheet
                .node(id)
                .is_some_and(|n| n.kind.is_lifeline() || n.kind == Kind::Activation)
        };
        if a == b && !sequence(a) {
            doc.skipped += 1;
            continue;
        }
        let s = c.attribute("style").unwrap_or("");
        let (ox, oy) = resolve_offset(c.attribute("parent"));
        let waypoints = c
            .children()
            .find(|v| v.has_tag_name("mxGeometry"))
            .and_then(|g| {
                g.children()
                    .find(|v| v.has_tag_name("Array") && v.attribute("as") == Some("points"))
            })
            .map(|arr| {
                arr.children()
                    .filter(|v| v.has_tag_name("mxPoint"))
                    .filter_map(|pt| {
                        let x = pt.attribute("x")?.parse::<f32>().ok()?;
                        let y = pt.attribute("y")?.parse::<f32>().ok()?;
                        (x.is_finite() && y.is_finite()).then_some(pos2(ox + x, oy + y))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // A UML / ER marker replaces the plain arrow, so it never also sets the flag.
        let heads = link_heads(s);
        sheet.links.push(Link {
            id,
            from: a,
            to: b,
            text: label(c, s),
            elbow: val(s, "edgeStyle").is_some_and(|v| v != "none"),
            start_arrow: heads[0] == Head::Auto
                && val(s, "startArrow").is_some_and(|v| v != "none"),
            arrow: heads[1] == Head::Auto && val(s, "endArrow") != Some("none"),
            dashed: val(s, "dashed") == Some("1"),
            color: color(val(s, "strokeColor"), LINE),
            width: number(val(s, "strokeWidth"), 1.5).clamp(0.25, 16.),
            waypoints,
            heads,
            end_labels: link_end_labels(s),
        });
    }
    if sheet.nodes.is_empty() && !ids.is_empty() {
        return Err("No supported shapes on this page. The original file was left intact.".into());
    }
    doc.pages.push(sheet);
    Ok(())
}
pub fn decode(xml: &str) -> Result<Loaded, String> {
    if xml.len() > LIMIT {
        return Err("This file is larger than 16 MiB.".into());
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    let mut out = Loaded {
        pages: vec![],
        imported: root.attribute("host") != Some("LinkCraft"),
        skipped: 0,
    };
    let mut remaining = LIMIT;
    if root.has_tag_name("mxGraphModel") {
        page(root, "Page 1", &mut out)?
    }
    if root.has_tag_name("mxfile") {
        for d in root.children().filter(|v| v.has_tag_name("diagram")) {
            if out.pages.len() >= 64 {
                return Err("This file has over 64 pages.".into());
            }
            let name = d.attribute("name").unwrap_or("Page");
            if let Some(m) = d.children().find(|v| v.has_tag_name("mxGraphModel")) {
                page(m, name, &mut out)?
            } else {
                let raw = STANDARD
                    .decode(d.text().unwrap_or("").trim())
                    .map_err(|e| e.to_string())?;
                let mut buf = Vec::new();
                DeflateDecoder::new(&raw[..])
                    .take(remaining as u64 + 1)
                    .read_to_end(&mut buf)
                    .map_err(|e| e.to_string())?;
                remaining = remaining
                    .checked_sub(buf.len())
                    .ok_or("Expanded file exceeds 16 MiB.")?;
                let raw = percent_encoding::percent_decode(&buf)
                    .decode_utf8()
                    .map_err(|e| e.to_string())?;
                let sub = Document::parse(&raw).map_err(|e| e.to_string())?;
                if !sub.root_element().has_tag_name("mxGraphModel") {
                    return Err("Invalid diagram page.".into());
                }
                page(sub.root_element(), name, &mut out)?;
            }
        }
    }
    if out.pages.is_empty() {
        return Err("No draw.io diagram found.".into());
    }
    if out.skipped > 0 {
        out.imported = true
    }
    Ok(out)
}
pub fn load(path: &Path) -> Result<Loaded, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut s = String::new();
    file.take(LIMIT as u64 + 1)
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    decode(&s)
}
#[cfg(not(target_arch = "wasm32"))]
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))
        .map_err(|e| e.to_string())?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(target_arch = "wasm32")]
pub fn write(_path: &Path, _bytes: &[u8]) -> Result<(), String> {
    Err("Direct filesystem write is not supported in WebAssembly".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_round_trip() {
        let mut a = Sheet::demo();
        a.nodes[0].text = "Tiếng Việt & <Nội dung>\n\"Đã duyệt\"".into();
        a.links[1].text = "Gửi lại".into();
        let mut b = Sheet::blank("Phần 2");
        for k in KINDS {
            b.nodes.push(Node::new(b.next(), k, pos2(50., 10.), 3))
        }
        let doc = vec![a, b];
        let raw = encode(&doc);
        let got = decode(&raw).unwrap();
        assert!(!got.imported);
        assert_eq!(got.pages, doc);
    }
    #[test]
    fn compressed_external_page() {
        use std::io::Write;
        let raw = r#"<mxGraphModel><root><mxCell id="a-x" vertex="1" value="Hi&lt;br&gt;there" style="ellipse;html=1;"><mxGeometry width="80" height="50"/></mxCell></root></mxGraphModel>"#;
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        z.write_all(
            percent_encoding::utf8_percent_encode(raw, percent_encoding::NON_ALPHANUMERIC)
                .to_string()
                .as_bytes(),
        )
        .unwrap();
        let doc = decode(&format!(
            "<mxfile><diagram>{}</diagram></mxfile>",
            STANDARD.encode(z.finish().unwrap())
        ))
        .unwrap();
        assert!(doc.imported);
        assert_eq!(doc.pages[0].nodes[0].text, "Hi\nthere");
    }
    #[test]
    fn rejects_broken_files() {
        for raw in [
            "<fake/>",
            "<mxfile><diagram>aaa!</diagram></mxfile>",
            "<mxfile>",
        ] {
            assert!(decode(raw).is_err());
        }
    }
    #[test]
    fn waypoints_and_start_arrow_round_trip() {
        let mut s = Sheet::demo();
        s.links[0].start_arrow = true;
        s.links[0].waypoints = vec![pos2(210., 140.), pos2(280., 140.)];
        let raw = encode(&[s.clone()]);
        assert!(raw.contains("startArrow=block"));
        assert!(raw.contains("<Array as=\"points\">"));
        let got = decode(&raw).unwrap();
        assert!(!got.imported);
        assert_eq!(got.pages, vec![s]);
    }
    #[test]
    fn resolves_nested_group_children_coordinates() {
        let xml = r#"<mxfile><diagram name="Nested"><mxGraphModel><root>
            <mxCell id="0"/>
            <mxCell id="1" parent="0"/>
            <mxCell id="grp" value="" style="group" vertex="1" connectable="0" parent="1">
                <mxGeometry x="200" y="100" width="300" height="200" as="geometry"/>
            </mxCell>
            <mxCell id="child1" value="Inside A" style="rounded=1;" vertex="1" parent="grp">
                <mxGeometry x="20" y="30" width="120" height="60" as="geometry"/>
            </mxCell>
            <mxCell id="child2" value="Inside B" style="rhombus;" vertex="1" parent="grp">
                <mxGeometry x="160" y="30" width="100" height="60" as="geometry"/>
            </mxCell>
            <mxCell id="edge1" edge="1" source="child1" target="child2" parent="grp" style="edgeStyle=orthogonalEdgeStyle;startArrow=classic;endArrow=block;">
                <mxGeometry relative="1" as="geometry">
                    <Array as="points"><mxPoint x="150" y="10"/></Array>
                </mxGeometry>
            </mxCell>
        </root></mxGraphModel></diagram></mxfile>"#;
        let got = decode(xml).unwrap();
        let page = &got.pages[0];
        assert_eq!(page.nodes.len(), 2);
        assert_eq!(page.nodes[0].text, "Inside A");
        assert_eq!(page.nodes[0].rect.min, pos2(220., 130.));
        assert_eq!(page.nodes[1].rect.min, pos2(360., 130.));
        assert_eq!(page.links.len(), 1);
        assert!(page.links[0].start_arrow);
        assert_eq!(page.links[0].waypoints, vec![pos2(350., 110.)]);
    }
    #[test]
    fn container_parent_round_trip() {
        let mut s = Sheet::blank("Containers");
        s.nodes
            .push(Node::new(2, Kind::Process, pos2(140., 160.), 1));
        s.nodes
            .push(Node::new(3, Kind::Decision, pos2(360., 160.), 5));
        let gid = s.group_selection(&[2, 3], 0).unwrap();
        let raw = encode(&[s.clone()]);
        assert!(raw.contains(&format!("parent=\"{gid}\"")));
        let got = decode(&raw).unwrap();
        assert!(!got.imported);
        assert_eq!(got.pages, vec![s]);
    }
    #[test]
    fn imports_drawio_ai_kit_bpmn_cloud_and_light_dark_colors() {
        let xml = r#"<mxfile><diagram name="Kit"><mxGraphModel><root>
            <mxCell id="0"/><mxCell id="1" parent="0"/>
            <mxCell id="pool" value="Order Flow" style="rounded=0;fillColor=#FFFFFF;strokeColor=#232F3E;" vertex="1" parent="1">
                <mxGeometry x="20" y="20" width="600" height="240" as="geometry"/>
            </mxCell>
            <mxCell id="s1" value="Start" style="shape=mxgraph.bpmn.event;verticalLabelPosition=bottom;verticalAlign=top;fillColor=#FFFFFF;strokeColor=#232F3E;" vertex="1" parent="pool">
                <mxGeometry x="40" y="80" width="40" height="40" as="geometry"/>
            </mxCell>
            <mxCell id="g1" value="OK?" style="shape=mxgraph.bpmn.gateway2;fillColor=#FFFFFF;strokeColor=#232F3E;" vertex="1" parent="pool">
                <mxGeometry x="160" y="75" width="50" height="50" as="geometry"/>
            </mxCell>
            <mxCell id="db" value="DynamoDB" style="shape=mxgraph.aws4.resourceIcon;resIcon=mxgraph.aws4.dynamodb;fillColor=#C925D1;strokeColor=#ffffff;" vertex="1" parent="pool">
                <mxGeometry x="300" y="70" width="60" height="60" as="geometry"/>
            </mxCell>
            <mxCell id="e1" value="go" edge="1" source="s1" target="g1" parent="1" style="edgeStyle=orthogonalEdgeStyle;strokeColor=light-dark(#1A1A1A,#E0E0E0);fontColor=light-dark(#1B2733,#CFE0F0);">
                <mxGeometry relative="1" as="geometry"/>
            </mxCell>
        </root></mxGraphModel></diagram></mxfile>"#;
        let got = decode(xml).unwrap();
        let p = &got.pages[0];
        assert_eq!(p.nodes[0].kind, Kind::Container);
        assert_eq!(p.nodes[1].kind, Kind::Ellipse);
        assert!(p.nodes[1].label_below);
        assert_eq!(p.nodes[2].kind, Kind::Decision);
        assert!(!p.nodes[2].label_below);
        assert_eq!(p.nodes[3].kind, Kind::Store);
        assert_eq!(p.links[0].color, 0x1A1A1A);
        let re = decode(&encode(&got.pages)).unwrap();
        assert_eq!(re.pages, got.pages);
    }

    #[test]
    fn node_keys_with_style_delimiters_survive() {
        let mut s = Sheet::blank("P");
        for (i, k) in ["plain_Key-1", "Đăng", "we;ird=k\"&<%", ""]
            .iter()
            .enumerate()
        {
            let mut n = Node::new(i as Id + 1, Kind::Process, pos2(100. * i as f32, 0.), 1);
            n.key = (*k).into();
            s.nodes.push(n);
        }
        let xml = encode(std::slice::from_ref(&s));
        assert!(
            xml.contains("lcKey=plain_Key-1;"),
            "readable keys stay readable"
        );
        assert!(xml.contains("lcKey=Đăng;"));
        let got = decode(&xml).unwrap();
        let keys: Vec<&str> = got.pages[0].nodes.iter().map(|n| n.key.as_str()).collect();
        assert_eq!(keys, ["plain_Key-1", "Đăng", "we;ird=k\"&<%", ""]);
    }

    #[test]
    fn link_heads_and_end_labels_survive_a_drawio_round_trip() {
        let mut s = Sheet::blank("P");
        for i in 0..2 {
            s.nodes
                .push(Node::new(i + 1, Kind::Class, pos2(300. * i as f32, 0.), 1));
        }
        let cases = [
            ([Head::One, Head::ZeroOrMany], ["", ""]),
            ([Head::Triangle, Head::Auto], ["1", "0..*"]),
            ([Head::FilledDiamond, Head::Diamond], ["a,b", "50%;x=\"y\""]),
            ([Head::Auto, Head::OneOrMany], ["", "*"]),
            ([Head::ZeroOrOne, Head::Auto], ["", ""]),
        ];
        for (i, (heads, ends)) in cases.iter().enumerate() {
            let mut l = Link::new(10 + i as Id, 1, 2);
            l.heads = *heads;
            l.end_labels = ends.map(String::from);
            l.arrow = i == 1;
            s.links.push(l);
        }
        let xml = encode(std::slice::from_ref(&s));
        // Native markers so draw.io itself shows crow's feet and UML ends.
        assert!(xml.contains("startArrow=ERmandOne;"));
        assert!(xml.contains("endArrow=ERzeroToMany;"));
        assert!(xml.contains("startArrow=diamond;startFill=1;"));
        assert!(xml.contains("lcHead=triangle,auto;"));
        let got = decode(&xml).unwrap();
        let links = &got.pages[0].links;
        assert_eq!(links.len(), cases.len());
        for (l, (heads, ends)) in links.iter().zip(&cases) {
            assert_eq!(l.heads, *heads);
            assert_eq!(l.end_labels, ends.map(String::from));
        }
        assert!(links[1].arrow && !links[3].arrow);
        // Plain links keep their old style: no LinkCraft-only keys.
        let mut plain = Sheet::blank("Q");
        plain.nodes = s.nodes.clone();
        plain.links.push(Link::new(20, 1, 2));
        let xml = encode(std::slice::from_ref(&plain));
        assert!(!xml.contains("lcHead") && !xml.contains("lcEnds"));
        assert_eq!(
            decode(&xml).unwrap().pages[0].links[0].heads,
            [Head::Auto; 2]
        );
    }

    #[test]
    fn native_drawio_er_markers_import_as_heads() {
        let xml = r#"<mxfile><diagram><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>
<mxCell id="2" parent="1" vertex="1"><mxGeometry width="80" height="40" as="geometry"/></mxCell>
<mxCell id="3" parent="1" vertex="1"><mxGeometry x="200" width="80" height="40" as="geometry"/></mxCell>
<mxCell id="4" parent="1" edge="1" source="2" target="3" style="startArrow=ERmandOne;endArrow=ERoneToMany;"><mxGeometry relative="1" as="geometry"/></mxCell>
</root></mxGraphModel></diagram></mxfile>"#;
        let got = decode(xml).unwrap();
        assert_eq!(got.pages[0].links[0].heads, [Head::One, Head::OneOrMany]);
    }

    #[test]
    fn cell_marked_vertex_and_edge_becomes_only_a_shape() {
        // Minimised from a fuzzer crash: re-encoding wrote two cells with ID 3.
        let xml = r#"<mxfile ><diagram><mxGraphModel ie="10"><root><mxCell id="2" vertex="1" ><mxGeometry /></mxCell>
<mxCell id="3" t="" vertex="1" edge="1" source="2" target="3"><mxGeometry t=""/></mxCell></root></mxGraphModel></diagram>
</mxfile>"#;
        let got = decode(xml).unwrap();
        assert_eq!(got.pages[0].nodes.len(), 2);
        assert!(got.pages[0].links.is_empty());
        assert!(got.imported);
        let again = decode(&encode(&got.pages)).unwrap();
        assert_eq!(again.pages, got.pages);
    }
}
