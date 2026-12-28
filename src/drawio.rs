mod html;
mod unread;

pub use unread::Unread;

use crate::{
    cloud,
    connector::{elbow_waypoints, fixed_point, orthogonal_waypoints, Joint},
    model::*,
    repo_marks::{self, Record},
    xml,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use flate2::read::DeflateDecoder;
use roxmltree::Node as Xml;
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
        Kind::Line => "line",
        Kind::Lifeline => "shape=umlLifeline;perimeter=lifelinePerimeter;container=1;collapsible=0;recursiveResize=0;outlineConnect=0;size=40",
        Kind::ActorLifeline => "shape=umlLifeline;participant=umlActor;perimeter=lifelinePerimeter;container=1;collapsible=0;recursiveResize=0;outlineConnect=0;size=64",
        Kind::Activation => "perimeter=orthogonalPerimeter;outlineConnect=0;targetShapes=umlLifeline",
        Kind::Frame => "shape=umlFrame;pointerEvents=0;height=26",
        Kind::Section => "lcKind=section;shape=partialRectangle;top=1;left=0;right=0;bottom=0;dashed=1",
    }
}
/// Shapes `direction` turns; a box looks the same any way round.
fn turns(k: Kind) -> bool {
    !(k.is_lifeline()
        || matches!(
            k,
            Kind::Process
                | Kind::Round
                | Kind::Terminal
                | Kind::Text
                | Kind::Container
                | Kind::Line
                | Kind::Activation
                | Kind::Frame
                | Kind::Section
        ))
}
/// The draw.io keys that show a node's look there, plus the exact value for us.
fn look_style(n: &Node) -> String {
    let look = &n.look;
    let mut s = String::new();
    if *look == Look::default() {
        return s;
    }
    if look.dashed {
        s.push_str("dashed=1;");
    }
    let name = |a: Place, start: &'static str, end: &'static str| match a {
        Place::Middle => None,
        Place::Start => Some(start),
        Place::End => Some(end),
    };
    if look.side == LabelSide::Inside && !n.label_below {
        if let Some(a) = name(look.align, "left", "right") {
            write!(s, "align={a};").unwrap();
        }
        if let Some(a) = name(look.valign, "top", "bottom") {
            write!(s, "verticalAlign={a};").unwrap();
        }
    }
    s.push_str(match look.side {
        LabelSide::Inside => "",
        LabelSide::Above => "verticalLabelPosition=top;verticalAlign=bottom;",
        LabelSide::Left => "labelPosition=left;align=right;",
        LabelSide::Right => "labelPosition=right;align=left;",
    });
    if look.inset != [0.; 4] {
        let [l, t, r, b] = look.inset;
        write!(
            s,
            "spacing=0;spacingLeft={l};spacingTop={t};spacingRight={r};spacingBottom={b};"
        )
        .unwrap();
    }
    if look.sideways && n.band().is_none() {
        s.push_str("horizontal=0;");
    }
    if look.open_sides & 15 != 0 && n.boxy() && n.kind != Kind::Round {
        s.push_str("shape=partialRectangle;");
        for (i, side) in ["top", "left", "bottom", "right"].iter().enumerate() {
            write!(s, "{side}={};", (look.open_sides >> i & 1) ^ 1).unwrap();
        }
    }
    if let Some(a) = look.radius.filter(|_| n.boxy() && n.kind != Kind::Process) {
        write!(s, "rounded=1;absoluteArcSize=1;arcSize={};", a * 2.).unwrap();
    }
    if turns(n.kind) {
        s.push_str(match look.turn % 4 {
            1 => "direction=south;",
            2 => "direction=west;",
            3 => "direction=north;",
            _ => "",
        });
    }
    let mut lane = "-".to_string();
    if let Some(l) = look.lane {
        let body = l.body.map_or("none".into(), |c| format!("#{c:06x}"));
        if l.size > 0. {
            write!(s, "swimlaneFillColor={body};").unwrap();
            if l.left {
                s.push_str("horizontal=0;");
            }
        }
        lane = format!("{}:{}:{body}", l.size, l.left as u8);
    }
    let flags = [
        look.no_fill,
        look.no_stroke,
        look.dashed,
        look.italic,
        look.nowrap,
        look.bare,
        look.sideways,
    ];
    let bits: u8 = flags.iter().enumerate().map(|(i, f)| (*f as u8) << i).sum();
    let place = |a: Place| match a {
        Place::Middle => 'm',
        Place::Start => 's',
        Place::End => 'e',
    };
    let side = match look.side {
        LabelSide::Inside => 'i',
        LabelSide::Above => 'a',
        LabelSide::Left => 'l',
        LabelSide::Right => 'r',
    };
    let [l, t, r, b] = look.inset;
    write!(
        s,
        "lcLook={bits},{}{}{side},{l},{t},{r},{b},{lane},{},{},{};",
        place(look.align),
        place(look.valign),
        look.open_sides,
        look.turn,
        look.radius.map_or("-".into(), |a| a.to_string())
    )
    .unwrap();
    s
}
/// Read back what [`look_style`] wrote.
fn look_from(v: &str) -> Option<Look> {
    let parts: Vec<&str> = v.split(',').collect();
    let [bits, places, l, t, r, b, lane, sides, turn, radius] = parts[..] else {
        return None;
    };
    let bits: u8 = bits.parse().ok()?;
    let mut places = places.chars();
    let mut place = || {
        Some(match places.next()? {
            's' => Place::Start,
            'e' => Place::End,
            _ => Place::Middle,
        })
    };
    let (align, valign) = (place()?, place()?);
    let side = match places.next()? {
        'a' => LabelSide::Above,
        'l' => LabelSide::Left,
        'r' => LabelSide::Right,
        _ => LabelSide::Inside,
    };
    let lane = match lane.split(':').collect::<Vec<_>>()[..] {
        [size, left, body] => Some(Lane {
            size: number(Some(size), 0.).max(0.),
            left: left == "1",
            body: html::color(body),
        }),
        _ => None,
    };
    let on = |i: u8| bits & (1 << i) != 0;
    Some(Look {
        no_fill: on(0),
        no_stroke: on(1),
        dashed: on(2),
        italic: on(3),
        nowrap: on(4),
        align,
        valign,
        side,
        inset: [l, t, r, b].map(|v| number(Some(v), 0.)),
        lane,
        bare: on(5),
        sideways: on(6),
        open_sides: sides.parse().ok()?,
        turn: turn.parse().ok()?,
        radius: radius.parse().ok().filter(|a: &f32| a.is_finite()),
    })
}
/// Shape keys of a node, whose container may have a title band of its own size.
fn shape_style(n: &Node) -> String {
    if let Some(s) = cloud::style(&n.icon) {
        return s;
    }
    match n.look.lane.filter(|_| n.kind == Kind::Container) {
        Some(l) if l.size > 0. => format!("swimlane;startSize={}", l.size),
        Some(_) => "rounded=0;container=1;collapsible=0".into(),
        None if n.kind == Kind::Line && n.rect.height() > n.rect.width() => {
            "line;direction=south".into()
        }
        None => style(n.kind).into(),
    }
}
/// Style keys for the pinned ends and the label font of a connector.
fn link_style(e: &Link) -> String {
    let mut s = String::new();
    if e.mark {
        s.push_str("lcRepo=1;");
    }
    for (end, name) in e.ends.iter().zip(["exit", "entry"]) {
        if let End::Port { at, offset, snap } = end {
            write!(
                s,
                "{name}X={};{name}Y={};{name}Dx={};{name}Dy={};{name}Perimeter={};",
                at.x, at.y, offset.x, offset.y, *snap as u8
            )
            .unwrap();
        }
    }
    write!(s, "fontSize={};", e.font.size).unwrap();
    if e.font != LinkFont::default() {
        write!(
            s,
            "fontStyle={};fontColor=#{:06x};",
            e.font.bold as u8, e.font.ink
        )
        .unwrap();
    }
    s
}
/// What a page remembers about its repository, as the style of its first layer.
/// draw.io keeps styles of layers and the names in them that it does not know.
fn repo_record(page: &Sheet) -> String {
    let record = page.repo.as_ref();
    record.map_or(String::new(), |r| {
        format!(r#" style="lcRepoSeen={};""#, escape(&r.to_line()))
    })
}
pub fn encode(pages: &[Sheet]) -> String {
    encode_with(pages, &[])
}
/// `pages`, plus what [`Loaded::unread`] kept of each page.
pub fn encode_with(pages: &[Sheet], unread: &[Vec<Unread>]) -> String {
    let mut s = String::from("<mxfile host=\"LinkCraft\" compressed=\"false\">\n");
    for (ix, page) in pages.iter().enumerate() {
        writeln!(s,r#"<diagram name="{}" id="page{}"><mxGraphModel grid="1" gridSize="10"><root><mxCell id="0"/><mxCell id="1" parent="0"{}/>"#,escape(&page.name),ix+1,repo_record(page)).unwrap();
        let rest = unread::still_attached(unread.get(ix).map_or(&[], Vec::as_slice), page);
        for u in rest.iter().filter(|u| u.layer) {
            writeln!(s, "{}", u.xml).unwrap();
        }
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
                // Hidden colours are kept so showing them again brings them back.
                let part = |hidden: bool, name: &str, lc: &str, c: u32| {
                    if hidden {
                        format!("{name}=none;{lc}={c:06x}")
                    } else {
                        format!("{name}=#{c:06x}")
                    }
                };
                format!(
                    "{};{}",
                    part(n.look.no_stroke, "strokeColor", "lcStroke", n.stroke),
                    part(n.look.no_fill, "fillColor", "lcFill", n.fill)
                )
            };
            let below = if n.label_below && (n.is_icon() || n.kind != Kind::Actor) {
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
            let key = if n.mark.is_empty() {
                key
            } else {
                format!("{key}lcRepo={};", repo_marks::escape(&n.mark))
            };
            writeln!(s,r##"<mxCell id="{}" parent="{}" vertex="1" value="{}" style="{};{}{}{tab}{}whiteSpace={};html=0;{};strokeWidth={};fontFamily=Segoe UI;fontColor=#{:06x};fontSize={};fontStyle={};"><mxGeometry x="{}" y="{}" width="{}" height="{}" as="geometry"/></mxCell>"##,n.id,parent_id,escape(&n.text),shape_style(n),key,below,look_style(n),if n.look.nowrap{"nowrap"}else{"wrap"},paint,n.width,n.ink,n.size,n.bold as u8+2*n.look.italic as u8,gx,gy,r.width(),r.height()).unwrap();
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
            let mut ends = String::new();
            let mut points = String::new();
            for ((end, id), (attr, name)) in e
                .ends
                .iter()
                .zip([e.from, e.to])
                .zip([("source", "sourcePoint"), ("target", "targetPoint")])
            {
                if let End::Free(p) = end {
                    write!(points, r#"<mxPoint x="{}" y="{}" as="{name}"/>"#, p.x, p.y).unwrap();
                } else {
                    write!(ends, r#" {attr}="{id}""#).unwrap();
                }
            }
            let mut place = String::new();
            let at = e.label_at;
            if at.along != 0. || at.across != 0. {
                write!(place, r#" x="{}" y="{}""#, at.along, at.across).unwrap();
            }
            if at.offset != Vec2::ZERO {
                write!(
                    points,
                    r#"<mxPoint x="{}" y="{}" as="offset"/>"#,
                    at.offset.x, at.offset.y
                )
                .unwrap();
            }
            if !e.waypoints.is_empty() {
                points.push_str(r#"<Array as="points">"#);
                for pt in &e.waypoints {
                    write!(points, r#"<mxPoint x="{}" y="{}"/>"#, pt.x, pt.y).unwrap();
                }
                points.push_str("</Array>");
            }
            writeln!(
                s,
                r##"<mxCell id="{}" parent="1" edge="1"{ends} value="{}" style="edgeStyle={};rounded=0;html=0;startArrow={start};endArrow={end};dashed={};strokeColor=#{:06x};strokeWidth={};{}labelBackgroundColor=#ffffff;"><mxGeometry{place} relative="1" as="geometry">{points}</mxGeometry></mxCell>"##,
                e.id,
                escape(&e.text),
                if e.elbow { "orthogonalEdgeStyle" } else { "none" },
                e.dashed as u8,
                e.color,
                e.width,
                link_style(e)
            )
            .unwrap();
        }
        for u in rest.iter().filter(|u| !u.layer) {
            writeln!(s, "{}", u.xml).unwrap();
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
        .rfind(|(k, _)| *k == key)
        .map(|(_, v)| v)
}
fn number(v: Option<&str>, def: f32) -> f32 {
    v.and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite() && v.abs() <= 1e6)
        .unwrap_or(def)
}
fn color(v: Option<&str>, def: u32) -> u32 {
    let v = v.map(str::trim);
    // Our own hidden colours are written without the leading `#`.
    let bare = |v: &str| {
        (v.len() == 6)
            .then(|| u32::from_str_radix(v, 16).ok())
            .flatten()
    };
    v.and_then(|v| bare(v).or_else(|| html::color(v)))
        .unwrap_or(def)
}
/// What draw.io's built-in named styles (`text;…`, `swimlane;…`) stand for.
fn named(token: &str, key: &str) -> Option<&'static str> {
    Some(match (token, key) {
        ("text" | "edgeLabel" | "group", "fillColor" | "strokeColor") => "none",
        ("text" | "edgeLabel", "align") => "left",
        ("text" | "edgeLabel" | "group" | "image" | "icon" | "line", "verticalAlign") => "top",
        ("edgeLabel", "fontSize") => "11",
        ("label", "fontStyle") => "1",
        ("label", "align") => "left",
        ("label", "spacingLeft") => "52",
        ("label" | "icon", "rounded") => "1",
        ("icon" | "image", "verticalLabelPosition") => "bottom",
        ("icon", "spacingTop") => "6",
        ("swimlane", "fontStyle") => "1",
        ("swimlane", "startSize") => "23",
        ("line", "strokeWidth") => "4",
        ("line", "spacingTop") => "8",
        _ => return None,
    })
}
/// A key of a draw.io style, falling back to its named styles.
fn styled<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    val(s, key).or_else(|| s.split(';').rev().find_map(|t| named(t.trim(), key)))
}
/// How opaque a part is: the shape's opacity and the part's own, from 0 to 1.
fn opacity(s: &str, part: &str) -> f32 {
    let one = |key: &str| (number(val(s, key), 100.) / 100.).clamp(0., 1.);
    one("opacity") * one(part)
}
/// A see-through colour as it looks on a white page.
fn faded(c: u32, opaque: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |out, shift| {
        let v = (c >> shift & 0xff) as f32;
        out << 8 | (255. + (v - 255.) * opaque).round() as u32
    })
}
/// Colours of a shape and whether each is painted, as draw.io resolves them.
struct Paint {
    fill: (u32, bool),
    stroke: (u32, bool),
}
fn foreign_paint(s: &str, parent: Option<&Paint>) -> Paint {
    let one = |key: &str, def: u32, up: Option<(u32, bool)>| match styled(s, key) {
        Some("none") => (def, false),
        Some("inherit") => up.unwrap_or((def, true)),
        v => {
            let own = if key == "fillColor" {
                "fillOpacity"
            } else {
                "strokeOpacity"
            };
            (faded(color(v, def), opacity(s, own)), true)
        }
    };
    Paint {
        fill: one("fillColor", 0xffffff, parent.map(|p| p.fill)),
        stroke: one("strokeColor", 0x000000, parent.map(|p| p.stroke)),
    }
}
/// The look draw.io gives a shape with this style.
fn foreign_look(s: &str, k: Kind, size: Vec2, paint: &Paint, rich: &html::HtmlLabel) -> Look {
    if k.is_lifeline() || matches!(k, Kind::Activation | Kind::Frame | Kind::Section) {
        // Sequence shapes place their own label.
        return Look {
            no_fill: !paint.fill.1,
            no_stroke: !paint.stroke.1,
            italic: rich.italic,
            ..Look::default()
        };
    }
    let pad = number(styled(s, "spacing"), 2.);
    let side_pad = |key: &str, base: f32| (number(styled(s, key), 0.) + base).clamp(-500., 500.);
    let place = |key: &str, start: &str, end: &str| match styled(s, key) {
        Some(v) if v == start => Place::Start,
        Some(v) if v == end => Place::End,
        _ => Place::Middle,
    };
    let shape = val(s, "shape").unwrap_or("");
    let is_lane = s.split(';').next() == Some("swimlane")
        || matches!(shape, "swimlane" | "table" | "umlClass");
    let lane = (k == Kind::Container).then(|| Lane {
        size: if is_lane {
            number(styled(s, "startSize"), 40.).clamp(0., 2000.)
        } else {
            0.
        },
        left: is_lane && val(s, "horizontal") == Some("0"),
        body: val(s, "swimlaneFillColor")
            .and_then(html::color)
            .map(|c| faded(c, opacity(s, "fillOpacity"))),
    });
    let mut open_sides = 0;
    if matches!(shape, "partialRectangle" | "tableRow") {
        for (i, side) in ["top", "left", "bottom", "right"].iter().enumerate() {
            open_sides |= ((val(s, side) == Some("0")) as u8) << i;
        }
    }
    let turn = match val(s, "direction") {
        Some("south") => 1,
        Some("west") => 2,
        Some("north") => 3,
        _ => 0,
    };
    let round = styled(s, "rounded") == Some("1");
    Look {
        no_fill: !paint.fill.1,
        no_stroke: !paint.stroke.1,
        dashed: val(s, "dashed") == Some("1"),
        italic: number(styled(s, "fontStyle"), 0.) as i32 & 2 != 0 || rich.italic,
        nowrap: val(s, "whiteSpace") != Some("wrap"),
        align: place("align", "left", "right"),
        valign: place("verticalAlign", "top", "bottom"),
        side: match (
            styled(s, "labelPosition"),
            styled(s, "verticalLabelPosition"),
        ) {
            (Some("left"), _) => LabelSide::Left,
            (Some("right"), _) => LabelSide::Right,
            (_, Some("top")) => LabelSide::Above,
            _ => LabelSide::Inside,
        },
        inset: [
            side_pad("spacingLeft", pad),
            side_pad("spacingTop", pad),
            side_pad("spacingRight", pad),
            side_pad("spacingBottom", pad),
        ],
        lane,
        bare: k == Kind::Actor && shape == "umlActor",
        sideways: val(s, "horizontal") == Some("0") && lane.is_none_or(|l| l.size == 0.),
        open_sides,
        turn: if turns(k) { turn } else { 0 },
        radius: (round && matches!(k, Kind::Round | Kind::Container)).then(|| {
            if val(s, "absoluteArcSize") == Some("1") {
                number(val(s, "arcSize"), 20.).max(0.) / 2.
            } else {
                size.x.min(size.y) * number(val(s, "arcSize"), 15.).max(0.) / 100.
            }
        }),
    }
}
/// Where draw.io fixes one end of a connector to its shape.
fn port(s: &str, name: &str) -> End {
    let get = |k: &str| val(s, &format!("{name}{k}"));
    let (Some(x), Some(y)) = (get("X"), get("Y")) else {
        return End::Auto;
    };
    let (x, y) = (number(Some(x), f32::NAN), number(Some(y), f32::NAN));
    if x.is_nan() || y.is_nan() {
        return End::Auto;
    }
    End::Port {
        at: vec2(x, y),
        offset: vec2(number(get("Dx"), 0.), number(get("Dy"), 0.)),
        snap: get("Perimeter") != Some("0"),
    }
}
/// Where the geometry of a connector, or of a label on it, puts the text.
fn label_place(g: Xml<'_, '_>) -> LabelAt {
    LabelAt {
        along: number(g.attribute("x"), 0.),
        across: number(g.attribute("y"), 0.),
        offset: geometry_point(g, "offset").map_or(Vec2::ZERO, |p| p.to_vec2()),
    }
}
/// The named point (`sourcePoint`, `targetPoint`, `offset`) of a geometry.
fn geometry_point(g: Xml<'_, '_>, name: &str) -> Option<Pos2> {
    g.children()
        .find(|v| v.has_tag_name("mxPoint") && v.attribute("as") == Some(name))
        .map(|p| pos2(number(p.attribute("x"), 0.), number(p.attribute("y"), 0.)))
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
        "text" => {
            // A filled or outlined text box is drawn as a plain rectangle.
            let shown = |k: &str| val(s, k).is_some_and(|v| v != "none");
            if val(s, "lcFill").is_none() && (shown("fillColor") || shown("strokeColor")) {
                Kind::Process
            } else {
                Kind::Text
            }
        }
        "line" => Kind::Line,
        "mxgraph.flowchart.decision" => Kind::Decision,
        "mxgraph.flowchart.data" => Kind::Data,
        "mxgraph.flowchart.database" | "mxgraph.flowchart.direct_data" => Kind::Store,
        "mxgraph.flowchart.predefined_process" => Kind::Step,
        "mxgraph.flowchart.preparation" => Kind::Hexagon,
        "mxgraph.flowchart.start_1"
        | "mxgraph.flowchart.start_2"
        | "mxgraph.flowchart.on-page_reference"
        | "doubleEllipse" => Kind::Ellipse,
        "tableRow" => Kind::Container,
        "mxgraph.c4.person2" => Kind::Round,
        "ellipse" | "mxgraph.bpmn.event" => Kind::Ellipse,
        "rhombus" | "mxgraph.bpmn.gateway2" => Kind::Decision,
        "triangle" => Kind::Triangle,
        "cylinder" | "cylinder3" | "database" => Kind::Store,
        "process" | "process2" => Kind::Step,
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
        "mxgraph.bpmn.task" | "mxgraph.bpmn.task2" => Kind::Round,
        _ if shape.starts_with("mxgraph.aws4.")
            || shape.starts_with("mxgraph.gcp2.")
            || shape.starts_with("mxgraph.azure.") =>
        {
            cloud::kind(val(s, "resIcon").unwrap_or(shape))
        }
        _ if val(s, "container") == Some("1") => Kind::Container,
        _ if val(s, "rounded") == Some("1") => {
            if val(s, "absoluteArcSize") != Some("1") && number(val(s, "arcSize"), 0.) >= 50. {
                Kind::Terminal
            } else {
                Kind::Round
            }
        }
        _ => Kind::Process,
    }
}
/// Fill in `%name%` from the shape's own data; unknown names stay as they are.
fn placeholders(text: &str, data: Xml<'_, '_>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let name = rest[1..].find('%').map(|n| &rest[1..=n]);
        match name.and_then(|n| Some((n, data.attribute(n).filter(|_| n != "label")?))) {
            Some((n, value)) => {
                out.push_str(value);
                rest = &rest[n.len() + 2..];
            }
            None => {
                out.push('%');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}
fn label(c: Xml<'_, '_>, style: &str) -> html::HtmlLabel {
    let v = c
        .attribute("value")
        .or_else(|| c.parent().and_then(|p| p.attribute("label")))
        .unwrap_or("");
    let filled = c
        .parent()
        .filter(|p| p.attribute("placeholders") == Some("1") && v.contains('%'))
        .map(|p| placeholders(v, p));
    let v = filled.as_deref().unwrap_or(v);
    if val(style, "html") != Some("1") {
        return html::HtmlLabel {
            text: v.into(),
            ..Default::default()
        };
    }
    html::parse(v)
}
pub struct Loaded {
    pub pages: Vec<Sheet>,
    pub imported: bool,
    pub skipped: usize,
    /// Per page, the cells that are hidden or cannot be shown, for
    /// [`encode_with`].
    pub unread: Vec<Vec<Unread>>,
    /// For a file in a language of [`crate::text_import`]: what is left out.
    pub notes: Option<Vec<String>>,
}
/// Placement of a cell inside its parent. A relative one is measured in
/// fractions of the parent's size, plus an offset.
struct Frame<'a> {
    parent: Option<&'a str>,
    at: Vec2,
    size: Vec2,
    offset: Option<Vec2>,
}
impl Frame<'_> {
    fn shift(&self, all: &HashMap<&str, Frame<'_>>) -> Vec2 {
        match self.offset {
            Some(offset) => {
                let size = self
                    .parent
                    .and_then(|p| all.get(p))
                    .map_or(Vec2::ZERO, |p| p.size);
                self.at * size + offset
            }
            None => self.at,
        }
    }
}
fn page<'a>(model: Xml<'a, 'a>, name: &str, doc: &mut Loaded) -> Result<(), String> {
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
    let own = !doc.imported;
    let key_of = |c: Xml<'a, 'a>| -> Option<&'a str> {
        c.attribute("id")
            .or_else(|| c.parent().and_then(|p| p.attribute("id")))
    };
    // Cells the author hid, themselves or through their layer or group.
    let mut above: HashMap<&str, (Option<&str>, bool)> = HashMap::new();
    for c in model.descendants().filter(|n| n.has_tag_name("mxCell")) {
        if let Some(key) = key_of(c) {
            above.insert(
                key,
                (c.attribute("parent"), c.attribute("visible") == Some("0")),
            );
        }
    }
    let invisible = |c: Xml<'_, '_>| {
        let mut hidden = c.attribute("visible") == Some("0");
        let mut cur = c.attribute("parent");
        for _ in 0..32 {
            let Some(&(next, off)) = cur.and_then(|k| above.get(k)) else {
                break;
            };
            hidden |= off;
            cur = next;
        }
        hidden
    };
    let mut parent_meta: HashMap<&str, Frame<'_>> = HashMap::new();
    let mut edges: HashMap<&str, Id> = HashMap::new();
    // Shapes a connector is attached to must exist even when they show nothing.
    let mut attached = std::collections::HashSet::new();
    for (c, id) in &cells {
        let Some(key) = key_of(*c) else { continue };
        if c.attribute("vertex") != Some("1") {
            edges.insert(key, *id);
            attached.extend(c.attribute("source"));
            attached.extend(c.attribute("target"));
            continue;
        }
        if let Some(g) = c.children().find(|v| v.has_tag_name("mxGeometry")) {
            parent_meta.insert(
                key,
                Frame {
                    parent: c.attribute("parent"),
                    at: vec2(number(g.attribute("x"), 0.), number(g.attribute("y"), 0.)),
                    size: vec2(
                        number(g.attribute("width"), 0.),
                        number(g.attribute("height"), 0.),
                    ),
                    offset: (g.attribute("relative") == Some("1"))
                        .then(|| geometry_point(g, "offset").map_or(Vec2::ZERO, |p| p.to_vec2())),
                },
            );
        }
    }
    let resolve_offset = |pid: Option<&str>| -> Vec2 {
        let mut sum = Vec2::ZERO;
        let mut cur = pid;
        for _ in 0..32 {
            let Some(f) = cur.and_then(|k| parent_meta.get(k)) else {
                break;
            };
            sum += f.shift(&parent_meta);
            cur = f.parent;
        }
        sum
    };
    let mut valid = std::collections::HashSet::new();
    let mut paints: HashMap<&str, Paint> = HashMap::new();
    // Labels draw.io keeps as children of a connector: (edge, position, text).
    let mut edge_labels: HashMap<Id, Vec<(LabelAt, String)>> = HashMap::new();
    let mut on_edge: HashMap<&str, Id> = HashMap::new();
    // Groups without a look of their own.
    let mut flat = std::collections::HashSet::new();
    for (c, id) in &cells {
        if c.attribute("vertex") != Some("1") {
            continue;
        }
        let Some(g) = c.children().find(|v| v.has_tag_name("mxGeometry")) else {
            doc.skipped += 1;
            continue;
        };
        if invisible(*c) {
            doc.skipped += 1;
            continue;
        }
        let s = c.attribute("style").unwrap_or("");
        let rich = label(*c, s);
        let key = key_of(*c).unwrap_or("");
        if let Some(edge) = c.attribute("parent").and_then(|p| edges.get(p)) {
            let blank = rich.text.trim().is_empty();
            if blank && !s.starts_with("edgeLabel") {
                doc.skipped += 1;
            } else {
                on_edge.insert(key, *edge);
                if !blank {
                    edge_labels
                        .entry(*edge)
                        .or_default()
                        .push((label_place(g), rich.text));
                }
            }
            continue;
        }
        let is_group = s.split(';').any(|t| t == "group") && rich.text.is_empty();
        let mut paint = foreign_paint(s, c.attribute("parent").and_then(|p| paints.get(p)));
        if is_group && !paint.fill.1 && !paint.stroke.1 && !attached.contains(key) {
            flat.insert(key);
            continue;
        }
        let icon = cloud::from_style(s).unwrap_or_default();
        let k = match &icon[..] {
            _ if is_group => Kind::Container,
            "" => kind(s),
            icon => cloud::kind(icon),
        };
        let origin = resolve_offset(Some(key)).to_pos2();
        let size = vec2(
            number(g.attribute("width"), if own { 140. } else { 5. }).clamp(5., MAX_EXTENT),
            number(g.attribute("height"), if own { 60. } else { 5. }).clamp(5., MAX_EXTENT),
        );
        let parent_id = c
            .attribute("parent")
            .and_then(|k| ids.get(k).copied())
            .filter(|pid| *pid != *id);
        let font_style = number(styled(s, "fontStyle"), 0.) as i32;
        let mut node = Node {
            id: *id,
            parent: parent_id,
            kind: k,
            rect: Rect::from_min_size(origin, size),
            fill: color(val(s, "lcFill").or(val(s, "fillColor")), 0xffffff),
            stroke: color(val(s, "lcStroke").or(val(s, "strokeColor")), 0x303946),
            ink: color(val(s, "fontColor"), INK),
            size: number(val(s, "fontSize"), 14.).clamp(6., 96.),
            bold: font_style & 1 != 0,
            width: number(val(s, "strokeWidth"), 1.5).clamp(0.25, 16.),
            label_below: styled(s, "verticalLabelPosition") == Some("bottom")
                && (k != Kind::Actor || !icon.is_empty()),
            look: val(s, "lcLook").and_then(look_from).unwrap_or_default(),
            icon,
            key: val(s, "lcKey").map(decode_key).unwrap_or_default(),
            mark: val(s, "lcRepo")
                .map(repo_marks::unescape)
                .unwrap_or_default(),
            text: String::new(),
        };
        if !own {
            if val(s, "shape").is_some_and(|v| v == "image") || s.starts_with("image;") {
                // The picture itself is not read; its place stays visible.
                (paint.fill, paint.stroke) = match cloud::find(&node.icon) {
                    Some(service) => ((service.fill, true), (0xffffff, false)),
                    None => ((0xf3f4f6, true), (0xc9ced6, true)),
                };
            }
            node.look = foreign_look(s, k, size, &paint, &rich);
            // A quarter turn swaps the sides of the box and turns shape and text.
            let quarter = (number(val(s, "rotation"), 0.) / 90.).round();
            if quarter != 0. && (number(val(s, "rotation"), 0.) - quarter * 90.).abs() < 1. {
                let quarter = quarter.rem_euclid(4.) as u8;
                if turns(k) {
                    node.look.turn = (node.look.turn + quarter) % 4;
                }
                if quarter % 2 == 1 {
                    node.rect = Rect::from_center_size(node.rect.center(), vec2(size.y, size.x));
                    node.look.sideways ^= true;
                }
            }
            node.fill = paint.fill.0;
            node.stroke = paint.stroke.0;
            node.ink = rich.color.unwrap_or(color(val(s, "fontColor"), 0));
            node.size = rich
                .size
                .unwrap_or(number(styled(s, "fontSize"), 12.))
                .clamp(6., 96.);
            node.bold |= rich.bold;
            node.width = number(styled(s, "strokeWidth"), 1.).clamp(0.25, 16.);
            node.label_below &= node.look.side == LabelSide::Inside;
        }
        node.text = rich.text;
        paints.insert(key, paint);
        sheet.nodes.push(node);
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
        if !parent_ids.contains(&n.id) {
            continue;
        }
        // Drawn as before, only with other shapes inside.
        let plain = matches!(n.kind, Kind::Process | Kind::Round) && !n.is_icon();
        let table = !own && n.kind == Kind::Class;
        if plain || table {
            n.kind = Kind::Container;
            if !own {
                let style = cells
                    .iter()
                    .find(|(_, id)| *id == n.id)
                    .and_then(|(c, _)| c.attribute("style"))
                    .unwrap_or("");
                n.look.lane = Some(Lane {
                    size: if table {
                        number(styled(style, "startSize"), 40.).clamp(0., 2000.)
                    } else {
                        0.
                    },
                    left: false,
                    body: None,
                });
            }
        }
    }
    if !own {
        // draw.io stacks shapes and connectors in one order. A box drawn under
        // other shapes becomes a container, so connectors on it stay visible.
        let rects: Vec<Rect> = sheet.nodes.iter().map(|n| n.rect).collect();
        for (i, n) in sheet.nodes.iter_mut().enumerate() {
            if matches!(n.kind, Kind::Process | Kind::Round)
                && !n.is_icon()
                && rects[i + 1..].iter().any(|r| n.rect.contains_rect(*r))
            {
                n.kind = Kind::Container;
                n.look.lane = Some(Lane {
                    size: 0.,
                    left: false,
                    body: None,
                });
            }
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
    let rects: HashMap<Id, usize> = sheet
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id, i))
        .collect();
    for (c, id) in &cells {
        let id = *id;
        if c.attribute("edge") != Some("1") {
            continue;
        }
        // A cell marked both vertex and edge already became a shape; reusing its
        // ID for a connector would write two cells with the same ID.
        if valid.contains(&id) || invisible(*c) {
            doc.skipped += 1;
            continue;
        }
        let s = c.attribute("style").unwrap_or("");
        let offset = resolve_offset(c.attribute("parent"));
        let geometry = c.children().find(|v| v.has_tag_name("mxGeometry"));
        let attach = |attr: &str, point: &str, name: &str| {
            let id = c
                .attribute(attr)
                .and_then(|k| ids.get(k))
                .copied()
                .filter(|i| valid.contains(i));
            match id {
                Some(id) => Some((id, port(s, name))),
                None => geometry
                    .and_then(|g| geometry_point(g, point))
                    .map(|p| (0, End::Free(p + offset))),
            }
        };
        let (Some((from, start)), Some((to, end))) = (
            attach("source", "sourcePoint", "exit"),
            attach("target", "targetPoint", "entry"),
        ) else {
            doc.skipped += 1;
            continue;
        };
        // Only a sequence participant can send a message to itself.
        let sequence = |id: Id| {
            rects.get(&id).is_some_and(|i| {
                let k = sheet.nodes[*i].kind;
                k.is_lifeline() || k == Kind::Activation
            })
        };
        if from == to && from != 0 && !sequence(from) {
            doc.skipped += 1;
            continue;
        }
        let mut waypoints = geometry
            .and_then(|g| {
                g.children()
                    .find(|v| v.has_tag_name("Array") && v.attribute("as") == Some("points"))
            })
            .map(|arr| {
                arr.children()
                    .filter(|v| v.has_tag_name("mxPoint"))
                    .filter_map(|pt| {
                        // draw.io leaves out a coordinate that is zero.
                        let get = |k: &str| pt.attribute(k).unwrap_or("0").parse::<f32>().ok();
                        let (x, y) = (get("x")?, get("y")?);
                        (x.is_finite() && y.is_finite()).then_some(pos2(x, y) + offset)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let elbow = val(s, "edgeStyle").is_some_and(|v| v != "none");
        let [mut start, mut end] = [start, end];
        if !own {
            let node = |id: Id| rects.get(&id).map(|i| &sheet.nodes[*i]);
            let joint = |id: Id, end: End| Joint {
                fixed: fixed_point(end, node(id)),
                rect: node(id).map(|n| n.rect),
            };
            let (a, b) = (joint(from, start), joint(to, end));
            if sequence(from) && sequence(to) {
                // A message only has a height; the life lines give the rest.
                if let Some(p) = a.fixed.or(b.fixed).filter(|_| waypoints.is_empty()) {
                    waypoints.push(p);
                }
                (start, end) = (End::Auto, End::Auto);
            } else {
                match val(s, "edgeStyle") {
                    Some("orthogonalEdgeStyle" | "segmentEdgeStyle") => {
                        waypoints = orthogonal_waypoints(a, &waypoints, b);
                    }
                    Some("elbowEdgeStyle") if !waypoints.is_empty() => {
                        let flat = val(s, "elbow") == Some("vertical");
                        waypoints = elbow_waypoints(a, waypoints[0], b, flat);
                    }
                    // This style ignores waypoints.
                    Some("entityRelationEdgeStyle") => waypoints.clear(),
                    _ => {}
                }
            }
        }
        let rich = label(*c, s);
        let mut text = rich.text;
        let mut end_labels = link_end_labels(s);
        let mut label_at = geometry.map(label_place).unwrap_or_default();
        for (at, part) in edge_labels.remove(&id).unwrap_or_default() {
            let slot = if at.along < -0.5 {
                &mut end_labels[0]
            } else if at.along > 0.5 {
                &mut end_labels[1]
            } else {
                if text.is_empty() {
                    label_at = at;
                }
                &mut text
            };
            if !slot.is_empty() {
                slot.push('\n');
            }
            slot.push_str(&part);
        }
        let style_bits = val(s, "fontStyle").map(|v| number(Some(v), 0.) as i32);
        let font = if own {
            LinkFont {
                size: number(val(s, "fontSize"), 14.).clamp(6., 96.),
                bold: style_bits.is_none_or(|b| b & 1 != 0),
                ink: color(val(s, "fontColor"), INK),
            }
        } else {
            LinkFont {
                size: rich
                    .size
                    .unwrap_or(number(val(s, "fontSize"), 11.))
                    .clamp(6., 96.),
                bold: rich.bold || style_bits.is_some_and(|b| b & 1 != 0),
                ink: rich.color.unwrap_or(color(val(s, "fontColor"), 0)),
            }
        };
        // A UML / ER marker replaces the plain arrow, so it never also sets the flag.
        let heads = link_heads(s);
        let mut link = Link {
            id,
            from,
            to,
            text,
            elbow,
            start_arrow: heads[0] == Head::Auto
                && val(s, "startArrow").is_some_and(|v| v != "none"),
            arrow: heads[1] == Head::Auto && val(s, "endArrow") != Some("none"),
            dashed: val(s, "dashed") == Some("1"),
            color: color(val(s, "strokeColor"), if own { LINE } else { 0 }),
            width: number(val(s, "strokeWidth"), if own { 1.5 } else { 1. }).clamp(0.25, 16.),
            waypoints,
            heads,
            end_labels,
            ends: [start, end],
            font,
            label_at,
            mark: val(s, "lcRepo") == Some("1"),
        };
        if !own && val(s, "strokeColor") == Some("none") {
            // An invisible connector still carries its label.
            link.color = 0xffffff;
            link.arrow = false;
            link.start_arrow = false;
        }
        sheet.links.push(link);
    }
    // A page of hidden shapes is an empty one; they stay in the file.
    let hidden: std::collections::HashSet<&str> = (cells.iter())
        .filter(|(c, _)| invisible(*c))
        .filter_map(|(c, _)| key_of(*c))
        .collect();
    let has_unsupported = cells.iter().any(|(c, _)| {
        let is_edge = c.attribute("vertex") != Some("1");
        // draw.io hides a connector with the shape it is attached to.
        let on_hidden = ["source", "target"]
            .iter()
            .any(|end| is_edge && c.attribute(*end).is_some_and(|k| hidden.contains(k)));
        let key = key_of(*c).unwrap_or("");
        !hidden.contains(key) && !on_hidden && !flat.contains(key)
    });
    if sheet.nodes.is_empty() && sheet.links.is_empty() && has_unsupported {
        return Err("No supported shapes on this page. The original file was left intact.".into());
    }
    sheet.repo = (model.descendants())
        .filter(|c| c.has_tag_name("mxCell"))
        .filter(|c| c.attribute("vertex") != Some("1") && c.attribute("edge") != Some("1"))
        .find_map(|c| val(c.attribute("style")?, "lcRepoSeen"))
        .map(|line| Box::new(Record::from_line(line)));
    let connected: std::collections::HashSet<Id> = sheet.links.iter().map(|l| l.id).collect();
    let drawn = |key: &str| -> Option<Id> {
        let id = *ids.get(key)?;
        (valid.contains(&id) || connected.contains(&id)).then_some(id)
    };
    let shown = |c: Xml<'a, 'a>| {
        let key = key_of(c).unwrap_or("");
        let is_cell = c.attribute("vertex") == Some("1") || c.attribute("edge") == Some("1");
        match on_edge.get(key) {
            _ if !is_cell => !invisible(c),
            // Part of its connector, if that is there.
            Some(edge) => connected.contains(edge),
            None => flat.contains(key) || drawn(key).is_some(),
        }
    };
    let unread = unread::collect(
        model,
        &key_of,
        &shown,
        &drawn,
        &invisible,
        &|parent, written| {
            let base = written.and_then(|id| sheet.node(id));
            resolve_offset(parent) - base.map_or(Vec2::ZERO, |n| n.rect.min.to_vec2())
        },
    );
    doc.unread.push(unread);
    doc.pages.push(sheet);
    Ok(())
}
/// Was this file last saved by draw.io or another program?
pub fn saved_elsewhere(xml: &str) -> bool {
    let doc = Document::parse(xml);
    doc.is_ok_and(|d| d.root_element().attribute("host") != Some("LinkCraft"))
}
pub fn decode(xml: &str) -> Result<Loaded, String> {
    if xml.len() > LIMIT {
        return Err("This file is larger than 16 MiB.".into());
    }
    let doc = xml::parse(xml)?;
    let root = doc.root_element();
    let mut out = Loaded {
        pages: vec![],
        imported: root.attribute("host") != Some("LinkCraft"),
        skipped: 0,
        unread: vec![],
        notes: None,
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
                let sub = xml::parse(&raw)?;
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
        // The turns draw.io makes on the way to the waypoint and on to the target.
        assert_eq!(
            page.links[0].waypoints,
            vec![pos2(280., 110.), pos2(410., 110.)]
        );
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
