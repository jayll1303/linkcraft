mod document;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod repository;

use crate::{cloud, diff, drawio, export, layout, mermaid, model::*, sandbox::Sandbox, sequence};
use document::{is_mermaid, Document, Saved};
use eframe::egui::{pos2, vec2, Pos2, Rect};
use std::{
    collections::BTreeMap,
    io::{BufRead, Write},
    path::Path,
};

// ---------------------------------------------------------------------------
// Minimal zero-dependency RFC 8259 JSON parser & encoder
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(key),
            _ => None,
        }
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
    fn as_u64(&self) -> Option<u64> {
        self.as_f64()
            .filter(|n| *n >= 0.0 && n.fract() == 0.0)
            .map(|n| n as u64)
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub(crate) fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
    pub fn stringify(&self) -> String {
        let mut out = String::new();
        self.write_to(&mut out);
        out
    }
    fn write_to(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => {
                if n.is_finite() {
                    if n.fract() == 0.0 && n.abs() < 1e15 {
                        out.push_str(&format!("{}", *n as i64));
                    } else {
                        out.push_str(&format!("{n}"));
                    }
                } else {
                    out.push_str("null");
                }
            }
            Json::Str(s) => {
                out.push('"');
                for ch in s.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c if (c as u32) < 0x20 => {
                            out.push_str(&format!("\\u{:04x}", c as u32));
                        }
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Json::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write_to(out);
                }
                out.push(']');
            }
            Json::Obj(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    Json::Str(k.clone()).write_to(out);
                    out.push(':');
                    v.write_to(out);
                }
                out.push('}');
            }
        }
    }
}

fn obj(pairs: impl IntoIterator<Item = (&'static str, Json)>) -> Json {
    let mut m = BTreeMap::new();
    for (k, v) in pairs {
        m.insert(k.to_owned(), v);
    }
    Json::Obj(m)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }
    fn parse_val(&mut self, depth: usize) -> Result<Json, String> {
        if depth > 64 {
            return Err("JSON nesting too deep".into());
        }
        match self.peek() {
            Some(b'n') => self.expect_lit(b"null", Json::Null),
            Some(b't') => self.expect_lit(b"true", Json::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", Json::Bool(false)),
            Some(b'"') => self.parse_str().map(Json::Str),
            Some(b'[') => self.parse_arr(depth + 1),
            Some(b'{') => self.parse_obj(depth + 1),
            Some(b'-' | b'0'..=b'9') => self.parse_num(),
            Some(c) => Err(format!(
                "Unexpected character '{}' at {}",
                c as char, self.pos
            )),
            None => Err("Unexpected end of JSON".into()),
        }
    }
    fn expect_lit(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("Invalid literal at {}", self.pos))
        }
    }
    fn parse_str(&mut self) -> Result<String, String> {
        self.pos += 1; // skip '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or("Unterminated escape sequence")?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err("Invalid \\u escape".into());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|_| "Invalid UTF-8 in \\u escape")?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| "Invalid hex in \\u escape")?;
                        self.pos += 4;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.bytes[self.pos..].starts_with(b"\\u")
                            && self.pos + 6 <= self.bytes.len()
                        {
                            let lo_hex =
                                std::str::from_utf8(&self.bytes[self.pos + 2..self.pos + 6])
                                    .map_err(|_| "Invalid UTF-8 in surrogate")?;
                            if let Ok(lo) = u32::from_str_radix(lo_hex, 16) {
                                if (0xDC00..=0xDFFF).contains(&lo) {
                                    self.pos += 6;
                                    let combined =
                                        0x10000 + (((code - 0xD800) << 10) | (lo - 0xDC00));
                                    if let Some(c) = char::from_u32(combined) {
                                        out.push(c);
                                        continue;
                                    }
                                }
                            }
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    }
                    _ => return Err(format!("Unknown escape \\{}", esc as char)),
                }
            } else {
                let s = std::str::from_utf8(&self.bytes[self.pos..])
                    .map_err(|_| "Invalid UTF-8 in string")?;
                let ch = s.chars().next().ok_or("Unterminated string")?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("Unterminated string".into())
    }
    fn parse_num(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.bytes.get(self.pos).is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            while self.bytes.get(self.pos).is_some_and(|b| b.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        if self
            .bytes
            .get(self.pos)
            .is_some_and(|b| matches!(b, b'e' | b'E'))
        {
            self.pos += 1;
            if self
                .bytes
                .get(self.pos)
                .is_some_and(|b| matches!(b, b'+' | b'-'))
            {
                self.pos += 1;
            }
            while self.bytes.get(self.pos).is_some_and(|b| b.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "Invalid number")?;
        s.parse::<f64>()
            .map(Json::Num)
            .map_err(|_| format!("Invalid number '{s}'"))
    }
    fn parse_arr(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1; // skip '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_val(depth)?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err(format!("Expected ',' or ']' at {}", self.pos)),
            }
        }
    }
    fn parse_obj(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1; // skip '{'
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(map));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err(format!("Expected string key at {}", self.pos));
            }
            let key = self.parse_str()?;
            if self.peek() != Some(b':') {
                return Err(format!("Expected ':' at {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_val(depth)?;
            map.insert(key, val);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(map));
                }
                _ => return Err(format!("Expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

pub fn parse_json(s: &str) -> Result<Json, String> {
    let mut p = Parser::new(s);
    let v = p.parse_val(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!("Trailing characters at {}", p.pos));
    }
    Ok(v)
}

// ---------------------------------------------------------------------------
// Diagram helpers for CLI & MCP tools
// ---------------------------------------------------------------------------

fn kind_from_str(s: &str) -> Kind {
    match s.trim().to_lowercase().as_str() {
        "process" | "rect" | "rectangle" | "box" => Kind::Process,
        "round" | "rounded" => Kind::Round,
        "decision" | "diamond" | "rhombus" => Kind::Decision,
        "terminal" | "terminator" | "start" | "end" => Kind::Terminal,
        "data" | "io" | "parallelogram" => Kind::Data,
        "store" | "database" | "db" | "cylinder" => Kind::Store,
        "ellipse" | "circle" | "oval" => Kind::Ellipse,
        "triangle" => Kind::Triangle,
        "hexagon" => Kind::Hexagon,
        "note" | "comment" | "sticky" => Kind::Note,
        "step" | "subprocess" => Kind::Step,
        "text" | "label" => Kind::Text,
        "container" | "swimlane" | "group" => Kind::Container,
        "class" | "entity" | "table" | "uml" => Kind::Class,
        "cloud" => Kind::Cloud,
        "document" | "doc" => Kind::Document,
        "actor" | "user" | "person" => Kind::Actor,
        "line" => Kind::Line,
        "lifeline" | "participant" => Kind::Lifeline,
        "actor_lifeline" => Kind::ActorLifeline,
        "activation" => Kind::Activation,
        "frame" | "block" => Kind::Frame,
        "section" => Kind::Section,
        _ => Kind::Process,
    }
}

fn kind_to_key(k: Kind) -> &'static str {
    match k {
        Kind::Process => "process",
        Kind::Round => "round",
        Kind::Decision => "decision",
        Kind::Terminal => "terminal",
        Kind::Data => "data",
        Kind::Store => "store",
        Kind::Ellipse => "ellipse",
        Kind::Triangle => "triangle",
        Kind::Hexagon => "hexagon",
        Kind::Note => "note",
        Kind::Step => "step",
        Kind::Text => "text",
        Kind::Container => "container",
        Kind::Class => "class",
        Kind::Cloud => "cloud",
        Kind::Document => "document",
        Kind::Actor => "actor",
        Kind::Line => "line",
        Kind::Lifeline => "lifeline",
        Kind::ActorLifeline => "actor_lifeline",
        Kind::Activation => "activation",
        Kind::Frame => "frame",
        Kind::Section => "section",
    }
}

fn load_any(path: &Path) -> Result<Vec<Sheet>, String> {
    Ok(Document::open(path)?.pages)
}

fn resolve_page_index(pages: &[Sheet], page_arg: Option<&Json>) -> Result<usize, String> {
    let Some(arg) = page_arg else {
        return Ok(0);
    };
    if let Some(idx) = arg.as_u64() {
        let i = idx as usize;
        if i < pages.len() {
            return Ok(i);
        }
        return Err(format!("Page index {i} out of range (0..{})", pages.len()));
    }
    if let Some(name) = arg.as_str() {
        if let Some(i) = pages.iter().position(|p| p.name.eq_ignore_ascii_case(name)) {
            return Ok(i);
        }
        return Err(format!("Page '{name}' not found"));
    }
    Ok(0)
}

/// One page of a diagram for `diff`. `/dev/null` (git's name for a missing side)
/// and a page the file does not have both give an empty sheet.
fn load_diff_page(path: &Path, page: Option<&str>) -> Result<(Sheet, Vec<String>), String> {
    if path == Path::new("/dev/null") {
        return Ok((Sheet::blank("Page 1"), vec![]));
    }
    let Document { pages, notes, .. } = Document::open(path)?;
    let idx = match page {
        None => Some(0),
        Some(p) => match p.parse::<usize>() {
            Ok(i) => Some(i),
            Err(_) => pages.iter().position(|s| s.name.eq_ignore_ascii_case(p)),
        },
    };
    let sheet = idx.and_then(|i| pages.get(i).cloned());
    Ok((sheet.unwrap_or_else(|| Sheet::blank("Page 1")), notes))
}

/// Load both sides of a diff and compare them.
pub fn diff_files(old: &Path, new: &Path, page: Option<&str>) -> Result<Compared, String> {
    compare_files(old, new, page).map(|c| c.0)
}

type Compared = (Sheet, Sheet, diff::SheetDiff);

/// The same, with what the pages do not show of the files.
fn compare_files(
    old: &Path,
    new: &Path,
    page: Option<&str>,
) -> Result<(Compared, Vec<String>), String> {
    let (a, old_notes) = load_diff_page(old, page)?;
    let (b, new_notes) = load_diff_page(new, page)?;
    let d = diff::diff(&a, &b);
    let named = |side: &'static str, notes: Vec<String>| {
        notes.into_iter().map(move |n| format!("{side} file: {n}"))
    };
    let notes = named("Old", old_notes).chain(named("New", new_notes));
    Ok(((a, b, d), notes.collect()))
}

fn sheet_to_json(sheet: &Sheet, index: usize) -> Json {
    let nodes = sheet
        .nodes
        .iter()
        .map(|n| {
            obj([
                ("id", Json::Num(n.id as f64)),
                (
                    "parent",
                    n.parent.map_or(Json::Null, |p| Json::Num(p as f64)),
                ),
                ("kind", Json::Str(kind_to_key(n.kind).into())),
                ("text", Json::Str(n.text.clone())),
                ("x", Json::Num(n.rect.min.x as f64)),
                ("y", Json::Num(n.rect.min.y as f64)),
                ("width", Json::Num(n.rect.width() as f64)),
                ("height", Json::Num(n.rect.height() as f64)),
                ("fill", Json::Str(format!("#{:06x}", n.fill))),
                ("stroke", Json::Str(format!("#{:06x}", n.stroke))),
                (
                    "icon",
                    if n.is_icon() {
                        Json::Str(n.icon.clone())
                    } else {
                        Json::Null
                    },
                ),
            ])
        })
        .collect();
    let links = sheet
        .links
        .iter()
        .map(|l| {
            let wps = l
                .waypoints
                .iter()
                .map(|pt| obj([("x", Json::Num(pt.x as f64)), ("y", Json::Num(pt.y as f64))]))
                .collect();
            obj([
                ("id", Json::Num(l.id as f64)),
                ("from", Json::Num(l.from as f64)),
                ("to", Json::Num(l.to as f64)),
                ("text", Json::Str(l.text.clone())),
                ("elbow", Json::Bool(l.elbow)),
                ("start_arrow", Json::Bool(l.start_arrow)),
                ("arrow", Json::Bool(l.arrow)),
                ("dashed", Json::Bool(l.dashed)),
                ("waypoints", Json::Arr(wps)),
            ])
        })
        .collect();
    obj([
        ("index", Json::Num(index as f64)),
        ("name", Json::Str(sheet.name.clone())),
        ("nodes", Json::Arr(nodes)),
        ("links", Json::Arr(links)),
    ])
}

/// `text`, followed by what the pages do not show of the file they came from.
fn with_notes(mut text: String, notes: &[String]) -> String {
    if !notes.is_empty() {
        text.push_str("\nNot shown:");
        for note in notes {
            text.push_str("\n  ");
            text.push_str(note);
        }
    }
    text
}

fn notes_markdown(notes: &[String]) -> String {
    let items = notes.iter().map(|n| format!("- {}\n", diff::md_escape(n)));
    match notes.is_empty() {
        true => String::new(),
        false => format!("\n**Not shown:**\n\n{}", items.collect::<String>()),
    }
}

fn add_notes(out: &mut Json, notes: &[String]) {
    if let (Json::Obj(map), false) = (out, notes.is_empty()) {
        let list = notes.iter().cloned().map(Json::Str).collect();
        map.insert("not_shown".into(), Json::Arr(list));
    }
}

pub fn inspect_file(path: &Path) -> Result<Json, String> {
    let doc = Document::open(path)?;
    let pages = &doc.pages;
    let arr = pages
        .iter()
        .enumerate()
        .map(|(i, s)| sheet_to_json(s, i))
        .collect();
    let mut out = obj([
        ("file", Json::Str(path.display().to_string())),
        ("page_count", Json::Num(pages.len() as f64)),
        ("pages", Json::Arr(arr)),
    ]);
    add_notes(&mut out, &doc.notes);
    Ok(out)
}

pub fn export_file(input: &Path, output: &Path, page: Option<&str>) -> Result<String, String> {
    let doc = Document::open(input)?;
    let done = export_document(&doc, output, page)?;
    Ok(with_notes(done, &doc.notes))
}

fn export_document(doc: &Document, output: &Path, page: Option<&str>) -> Result<String, String> {
    let pages = &doc.pages;
    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .ok_or("Output file must have an extension (.svg, .png, or .drawio)")?;
    if ext == "drawio" || ext == "xml" {
        doc.write_drawio(output)?;
        return Ok(format!(
            "Saved {} page(s) to {}",
            pages.len(),
            output.display()
        ));
    }
    let page_idx = match page {
        None => 0,
        Some(p) => {
            if let Ok(i) = p.parse::<usize>() {
                if i < pages.len() {
                    i
                } else {
                    return Err(format!("Page index {i} out of range"));
                }
            } else {
                pages
                    .iter()
                    .position(|s| s.name.eq_ignore_ascii_case(p))
                    .ok_or_else(|| format!("Page '{p}' not found"))?
            }
        }
    };
    let sheet = &pages[page_idx];
    if ext == "mmd" || ext == "mermaid" {
        // A connector or group Mermaid has no form for is left out, as always.
        let text = doc.mermaid_text(page_idx);
        drawio::write(output, text.as_bytes())?;
        return Ok(format!("Exported Mermaid to {}", output.display()));
    }
    let svg = export::svg(sheet)?;
    match ext.as_str() {
        "svg" => {
            drawio::write(output, svg.as_bytes())?;
            Ok(format!("Exported SVG to {}", output.display()))
        }
        "png" => {
            let bytes = export::png(&svg)?;
            drawio::write(output, &bytes)?;
            Ok(format!("Exported PNG to {}", output.display()))
        }
        "pdf" => {
            let bytes = export::pdf(&svg)?;
            drawio::write(output, &bytes)?;
            Ok(format!("Exported PDF to {}", output.display()))
        }
        other => Err(format!(
            "Unsupported export format '.{other}'. Use .svg, .png, .pdf, .mmd, or .drawio."
        )),
    }
}

pub fn layout_file(
    input: &Path,
    output: &Path,
    direction: layout::Direction,
    page: Option<&str>,
) -> Result<String, String> {
    let doc = Document::open(input)?;
    let notes = doc.notes.clone();
    let done = layout_document(doc, output, direction, page)?;
    Ok(with_notes(done, &notes))
}

fn layout_document(
    mut doc: Document,
    output: &Path,
    direction: layout::Direction,
    page: Option<&str>,
) -> Result<String, String> {
    let pages = &mut doc.pages;
    let count = pages.len();
    let page_idx = match page {
        None => 0,
        Some(p) => {
            if let Ok(i) = p.parse::<usize>() {
                if i < pages.len() {
                    i
                } else {
                    return Err(format!("Page index {i} out of range"));
                }
            } else {
                pages
                    .iter()
                    .position(|s| s.name.eq_ignore_ascii_case(p))
                    .ok_or_else(|| format!("Page '{p}' not found"))?
            }
        }
    };
    layout::apply(&mut pages[page_idx], direction);
    doc.save(output, page_idx)?;
    let name = &doc.pages[page_idx].name;
    let mut done = format!(
        "Applied {} auto-layout to '{name}' and saved to {}",
        direction.as_str(),
        output.display()
    );
    if is_mermaid(output) && count > 1 {
        done += &format!(
            "\nWarning: a Mermaid file holds one page. Only '{name}' of {count} pages was written; \
             use --page to choose another, or a .drawio file for all of them."
        );
    }
    Ok(done)
}

fn validation_to_json(report: &layout::ValidationReport) -> Json {
    obj([
        ("clean", Json::Bool(report.is_clean())),
        (
            "overlapping_pairs",
            Json::Arr(
                report
                    .overlapping_pairs
                    .iter()
                    .map(|&(a, b)| Json::Arr(vec![Json::Num(a as f64), Json::Num(b as f64)]))
                    .collect(),
            ),
        ),
        (
            "isolated_nodes",
            Json::Arr(
                report
                    .isolated_nodes
                    .iter()
                    .map(|&id| Json::Num(id as f64))
                    .collect(),
            ),
        ),
        (
            "empty_labels",
            Json::Arr(
                report
                    .empty_labels
                    .iter()
                    .map(|&id| Json::Num(id as f64))
                    .collect(),
            ),
        ),
        (
            "out_of_bounds",
            Json::Arr(
                report
                    .out_of_bounds
                    .iter()
                    .map(|&id| Json::Num(id as f64))
                    .collect(),
            ),
        ),
    ])
}

fn append_nodes_from_json(sheet: &mut Sheet, items: &[Json]) -> Result<Vec<Id>, String> {
    let mut created = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let kind = item
            .get("kind")
            .and_then(Json::as_str)
            .map(kind_from_str)
            .unwrap_or(Kind::Process);
        let color = item
            .get("color")
            .and_then(Json::as_u64)
            .map(|c| (c as usize) % COLORS.len())
            .unwrap_or(1);
        let id = item
            .get("id")
            .and_then(Json::as_u64)
            .filter(|id| *id >= 2 && sheet.node(*id).is_none() && sheet.link(*id).is_none())
            .unwrap_or_else(|| sheet.next());
        let def_pos = pos2(
            120.0 + (idx % 4) as f32 * 220.0,
            100.0 + (idx / 4) as f32 * 140.0,
        );
        let cx = item
            .get("x")
            .and_then(Json::as_f64)
            .map(|v| v as f32)
            .unwrap_or(def_pos.x);
        let cy = item
            .get("y")
            .and_then(Json::as_f64)
            .map(|v| v as f32)
            .unwrap_or(def_pos.y);
        let mut node = match item.get("icon").and_then(Json::as_str) {
            Some(icon) => cloud::resolve(icon)?.node(id, pos2(cx, cy)),
            None => Node::new(id, kind, pos2(cx, cy), color),
        };
        let min = kind.min_size();
        if let Some(w) = item.get("width").and_then(Json::as_f64) {
            let h = item
                .get("height")
                .and_then(Json::as_f64)
                .map(|v| v as f32)
                .unwrap_or(node.rect.height());
            node.rect = Rect::from_center_size(
                pos2(cx, cy),
                vec2(
                    (w as f32).clamp(min.x, MAX_EXTENT),
                    h.clamp(min.y, MAX_EXTENT),
                ),
            );
        } else if let Some(h) = item.get("height").and_then(Json::as_f64) {
            node.rect = Rect::from_center_size(
                pos2(cx, cy),
                vec2(node.rect.width(), (h as f32).clamp(min.y, MAX_EXTENT)),
            );
        }
        if let Some(t) = item.get("text").and_then(Json::as_str) {
            node.text = t.to_owned();
        }
        if let Some(b) = item.get("bold").and_then(Json::as_bool) {
            node.bold = b;
        }
        if let Some(pid) = item.get("parent").and_then(Json::as_u64) {
            node.parent = Some(pid);
        }
        sheet.nodes.push(node);
        created.push(id);
    }
    sheet.ensure_parent_order();
    Ok(created)
}

fn append_links_from_json(sheet: &mut Sheet, items: &[Json]) -> Result<Vec<Id>, String> {
    let mut created = Vec::with_capacity(items.len());
    for item in items {
        let from = item
            .get("from")
            .and_then(Json::as_u64)
            .ok_or("Link missing numeric 'from' node ID")?;
        let to = item
            .get("to")
            .and_then(Json::as_u64)
            .ok_or("Link missing numeric 'to' node ID")?;
        if from == to || sheet.node(from).is_none() || sheet.node(to).is_none() {
            return Err(format!("Invalid link endpoints {from} -> {to}"));
        }
        let id = sheet.next();
        let mut link = Link::new(id, from, to);
        if let Some(t) = item.get("text").and_then(Json::as_str) {
            link.text = t.to_owned();
        }
        if let Some(v) = item.get("elbow").and_then(Json::as_bool) {
            link.elbow = v;
        }
        if let Some(v) = item.get("start_arrow").and_then(Json::as_bool) {
            link.start_arrow = v;
        }
        if let Some(v) = item.get("arrow").and_then(Json::as_bool) {
            link.arrow = v;
        }
        if let Some(v) = item.get("dashed").and_then(Json::as_bool) {
            link.dashed = v;
        }
        if let Some(wps) = item.get("waypoints").and_then(Json::as_arr) {
            link.waypoints = wps
                .iter()
                .filter_map(|pt| {
                    let x = pt.get("x").and_then(Json::as_f64)? as f32;
                    let y = pt.get("y").and_then(Json::as_f64)? as f32;
                    Some(Pos2::new(x, y))
                })
                .collect();
        }
        if link.waypoints.is_empty() {
            // Messages without a height go below the previous one.
            if let Some(route) = sequence::new_message_route(sheet, from, to, None) {
                link.waypoints = route;
            }
        }
        sheet.links.push(link);
        created.push(id);
    }
    Ok(created)
}

// ---------------------------------------------------------------------------
// MCP JSON-RPC 2.0 protocol handler
// ---------------------------------------------------------------------------

fn tools_schema() -> Json {
    let tool = |name: &'static str, desc: &'static str, props: Json, req: &[&'static str]| {
        obj([
            ("name", Json::Str(name.into())),
            ("description", Json::Str(desc.into())),
            (
                "inputSchema",
                obj([
                    ("type", Json::Str("object".into())),
                    ("properties", props),
                    (
                        "required",
                        Json::Arr(req.iter().map(|s| Json::Str((*s).into())).collect()),
                    ),
                ]),
            ),
        ])
    };
    let str_prop = |desc: &'static str| {
        obj([
            ("type", Json::Str("string".into())),
            ("description", Json::Str(desc.into())),
        ])
    };
    let bool_prop = |desc: &'static str| {
        obj([
            ("type", Json::Str("boolean".into())),
            ("description", Json::Str(desc.into())),
        ])
    };
    let arr_prop = |desc: &'static str| {
        obj([
            ("type", Json::Str("array".into())),
            ("description", Json::Str(desc.into())),
        ])
    };

    Json::Arr(vec![
        tool(
            "inspect_diagram",
            "Read a .drawio, .vsdx, .vdx or Mermaid (.mmd) diagram file and return its pages, shapes, containers, and connectors as JSON.",
            obj([("path", str_prop("Path to .drawio, .xml, .vsdx, .vdx or .mmd file"))]),
            &["path"],
        ),
        tool(
            "create_diagram",
            "Create a .drawio file from explicit nodes and links with manual coordinates. To draw a new diagram, prefer from_mermaid, which lays shapes out for you; use this only when exact positions matter.",
            obj([
                ("path", str_prop("Output .drawio or .mmd file path")),
                ("page_name", str_prop("Optional page name (default: Page 1)")),
                ("nodes", arr_prop("Array of node objects: {id?, kind, text, x?, y?, width?, height?, color?, parent?, icon?}. icon is an AWS, Azure or Google Cloud service such as 'AWS Lambda' and replaces kind and color; an unknown one is answered with the closest names.")),
                ("links", arr_prop("Array of link objects: {from, to, text?, elbow?, start_arrow?, arrow?, dashed?, waypoints?}")),
            ]),
            &["path"],
        ),
        tool(
            "add_nodes",
            "Add one or more shapes to a page of an existing .drawio diagram. Positions are optional; run auto_layout afterwards instead of guessing coordinates.",
            obj([
                ("path", str_prop("Path to .drawio or .mmd file. A .mmd file keeps its text; only the lines the edit needs change, and ids can shift, so use the returned ones")),
                ("page", str_prop("Optional page name or 0-based index")),
                ("nodes", arr_prop("Array of node objects to add, with the same fields as in create_diagram")),
            ]),
            &["path", "nodes"],
        ),
        tool(
            "add_links",
            "Add one or more connectors between existing nodes in a .drawio diagram.",
            obj([
                ("path", str_prop("Path to .drawio or .mmd file. A .mmd file keeps its text; only the lines the edit needs change, and ids can shift, so use the returned ones")),
                ("page", str_prop("Optional page name or 0-based index")),
                ("links", arr_prop("Array of link objects: {from, to, text?, elbow?, start_arrow?, arrow?, dashed?, waypoints?}")),
            ]),
            &["path", "links"],
        ),
        tool(
            "update_node",
            "Update an existing node's text, position, size, kind, color, or parent container.",
            obj([
                ("path", str_prop("Path to .drawio or .mmd file. A .mmd file keeps its text; only the lines the edit needs change, and ids can shift, so use the returned ones")),
                ("page", str_prop("Optional page name or 0-based index")),
                ("id", obj([("type", Json::Str("integer".into())), ("description", Json::Str("Node ID to update".into()))])),
                ("text", str_prop("Optional new label")),
                ("kind", str_prop("Optional new shape kind")),
                ("icon", str_prop("Optional AWS, Azure or Google Cloud service to turn the node into, such as 'AWS Lambda'")),
                ("x", obj([("type", Json::Str("number".into()))])),
                ("y", obj([("type", Json::Str("number".into()))])),
                ("width", obj([("type", Json::Str("number".into()))])),
                ("height", obj([("type", Json::Str("number".into()))])),
                ("color", obj([("type", Json::Str("integer".into()))])),
                ("parent", obj([("type", Json::Str("integer".into()))])),
            ]),
            &["path", "id"],
        ),
        tool(
            "group_nodes",
            "Group 2 or more nodes into a Container shape.",
            obj([
                ("path", str_prop("Path to .drawio or .mmd file. A .mmd file keeps its text; only the lines the edit needs change, and ids can shift, so use the returned ones")),
                ("page", str_prop("Optional page name or 0-based index")),
                ("ids", arr_prop("Array of numeric node IDs to group")),
                ("label", str_prop("Optional container label (default: Group)")),
                ("color", obj([("type", Json::Str("integer".into()))])),
            ]),
            &["path", "ids"],
        ),
        tool(
            "delete_items",
            "Delete nodes (including descendants and attached links) or links by ID.",
            obj([
                ("path", str_prop("Path to .drawio or .mmd file. A .mmd file keeps its text; only the lines the edit needs change, and ids can shift, so use the returned ones")),
                ("page", str_prop("Optional page name or 0-based index")),
                ("ids", arr_prop("Array of numeric node/link IDs to remove")),
            ]),
            &["path", "ids"],
        ),
        tool(
            "export_diagram",
            "Export a .drawio, .vsdx, .vdx, .mmd, .d2, or .puml diagram page to .svg, .png, .pdf, .mmd, or .drawio.",
            obj([
                ("input", str_prop("Input .drawio, .vsdx, .vdx, .mmd, .d2, or .puml file path")),
                ("output", str_prop("Output .svg, .png, .pdf, .mmd, or .drawio file path")),
                ("page", str_prop("Optional page name or 0-based index")),
            ]),
            &["input", "output"],
        ),
        tool(
            "from_mermaid",
            "Best way to draw a new diagram: write Mermaid text and get a laid-out, non-overlapping .drawio file. No coordinates needed. Accepts flowchart/graph (subgraphs become containers), erDiagram (entities with attributes, crow's-foot cardinalities), classDiagram (members, <<annotations>>, inheritance/composition/aggregation, multiplicities, namespaces) and sequenceDiagram (participants, actors, messages, activations, notes, loop/alt/opt/par/critical/break/rect blocks). When the file already exists, nodes keep their current positions (matched by Mermaid key) and only new nodes are placed; `%% @pos` lines from to_mermaid are honoured too. Pass `direction` to force a fresh auto-layout. Follow with validate_diagram.",
            obj([
                ("path", str_prop("Output .drawio or .mmd file path")),
                ("mermaid", str_prop("Mermaid flowchart, graph, erDiagram, classDiagram or sequenceDiagram source text")),
                ("page_name", str_prop("Optional page title")),
                ("direction", str_prop("Optional layout direction override: top_down or left_right")),
            ]),
            &["path", "mermaid"],
        ),
        tool(
            "to_mermaid",
            "Serialize a .drawio, .vsdx, .vdx, .d2, or .puml diagram page into Mermaid. Pages with crow's-foot ends or entity attributes become erDiagram, pages of class boxes become classDiagram, pages of life lines become sequenceDiagram, everything else a flowchart; pass `flavor` to choose. Trailing `%% @pos`/`%% @route` comment lines record the manual layout and `%% @icon` lines the cloud services; keep them when editing so from_mermaid can restore them.",
            obj([
                ("path", str_prop("Input diagram file path")),
                ("page", str_prop("Optional page name or 0-based index")),
                ("flavor", str_prop("Optional diagram type: auto (default), flowchart, er, class or sequence")),
            ]),
            &["path"],
        ),
        tool(
            "auto_layout",
            "Apply deterministic hierarchical auto-layout (top_down or left_right) to a diagram page, resizing containers around their children.",
            obj([
                ("path", str_prop("Path to .drawio file (updated in place)")),
                ("direction", str_prop("Layout direction: top_down (default) or left_right")),
                ("page", str_prop("Optional page name or 0-based index")),
            ]),
            &["path"],
        ),
        tool(
            "diff_diagrams",
            "Compare two versions of a diagram (e.g. before and after your edit) and return which nodes and links were added, removed or changed (moved, resized, relabelled, restyled, reparented). Use it to check that an edit changed only what you intended.",
            obj([
                ("old_path", str_prop("Path to the earlier .drawio, .vsdx, .vdx, .mmd, .d2, or .puml file")),
                ("new_path", str_prop("Path to the later file")),
                ("page", str_prop("Optional page name or 0-based index (default 0)")),
            ]),
            &["old_path", "new_path"],
        ),
        tool(
            "diagram_repository",
            "Draw the architecture of a code repository into a .drawio or .mmd file, or bring that file up to date after the code changed. Boxes and arrows come from the package manifests, not from guessing. Without `write` nothing is saved: the answer lists by name what would be added, removed and changed, with a preview_id. Show this to the user, above all `removed`, then call again with the same arguments plus write: true and that preview_id. Only generated boxes and arrows are ever removed; hand-made ones, positions, texts and colours stay.",
            obj([
                ("repo", str_prop("Folder of the repository")),
                ("path", str_prop("The .drawio or .mmd file to create or update, such as docs/architecture.drawio")),
                ("detail", str_prop("What a new diagram has a box for: packages, folders, or modules (those of one Rust package). Default: packages, or folders when there are more than 40. An existing diagram keeps its own")),
                ("only", arr_prop("Folders to draw, from the root of the repository; the rest is left alone. [\".\"] is everything. Default: what the diagram remembers")),
                ("exclude", arr_prop("Folders to leave out")),
                ("rename", arr_prop("\"old=new\" texts, each a folder or name of a package that was moved and renamed at once, to keep its box. `hints` in the answer suggests them")),
                ("adopt", bool_prop("Take up a diagram that lost its marks, by the names of its boxes")),
                ("allow_loss", bool_prop("Write a file last saved by draw.io although its rich text, pictures and custom shape data get lost. Ask the user first")),
                ("write", bool_prop("Save the change. Needs preview_id")),
                ("preview_id", str_prop("From the preview of exactly this change. When the code or the file changed since, nothing is saved and a new preview is returned")),
            ]),
            &["repo", "path"],
        ),
        tool(
            "validate_diagram",
            "Check a diagram page for visual/structural issues (overlapping shapes, isolated nodes, empty labels, negative coordinates) so AI agents can self-correct.",
            obj([
                ("path", str_prop("Path to .drawio, .vsdx, .vdx, or .mmd file")),
                ("page", str_prop("Optional page name or 0-based index")),
            ]),
            &["path"],
        ),
    ])
}

/// Why a node in a Mermaid file does not have the shape or service it was given.
fn not_kept(node: &Node, saved: &Saved, kind: bool, icon: bool) -> Option<String> {
    let now = saved.written(node)?;
    let is = kind_to_key(now.kind);
    if icon && now.icon != node.icon {
        return Some(format!(
            "This Mermaid diagram cannot keep the icon; the node is saved as '{is}'. \
             Use a .drawio file to keep it"
        ));
    }
    (kind && !icon && now.kind != node.kind).then(|| {
        format!(
            "This Mermaid diagram has no shape '{}'; the node is saved as '{is}'. \
             Use a .drawio file to keep it",
            kind_to_key(node.kind)
        )
    })
}

fn ids_to_json(ids: &[Id], saved: &Saved) -> Json {
    let new = ids.iter().map(|&i| Json::Num(saved.id(i) as f64));
    Json::Arr(new.collect())
}

fn call_tool(name: &str, args: &Json, sb: &Sandbox) -> Result<Json, String> {
    match name {
        "inspect_diagram" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            inspect_file(Path::new(path))
        }
        "create_diagram" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let page_name = args
                .get("page_name")
                .and_then(Json::as_str)
                .unwrap_or("Page 1");
            let mut sheet = Sheet::blank(page_name);
            let node_ids = match args.get("nodes").and_then(Json::as_arr) {
                Some(arr) => append_nodes_from_json(&mut sheet, arr)?,
                None => vec![],
            };
            let link_ids = match args.get("links").and_then(Json::as_arr) {
                Some(arr) => append_links_from_json(&mut sheet, arr)?,
                None => vec![],
            };
            let saved = Document::new(sheet).save(Path::new(path), 0)?;
            Ok(obj([
                ("path", Json::Str(path.display().to_string())),
                ("node_ids", ids_to_json(&node_ids, &saved)),
                ("link_ids", ids_to_json(&link_ids, &saved)),
            ]))
        }
        "add_nodes" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let items = args
                .get("nodes")
                .and_then(Json::as_arr)
                .ok_or("Missing 'nodes' array")?;
            let mut doc = Document::open(Path::new(path))?;
            let pi = resolve_page_index(&doc.pages, args.get("page"))?;
            let ids = append_nodes_from_json(&mut doc.pages[pi], items)?;
            let placed = |i: &Json| i.get("x").is_some() || i.get("y").is_some();
            doc.unplaced = (ids.iter().zip(items))
                .filter(|(_, item)| !placed(item))
                .map(|(id, _)| *id)
                .collect();
            let saved = doc.save(Path::new(path), pi)?;
            Ok(obj([("node_ids", ids_to_json(&ids, &saved))]))
        }
        "add_links" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let items = args
                .get("links")
                .and_then(Json::as_arr)
                .ok_or("Missing 'links' array")?;
            let mut doc = Document::open(Path::new(path))?;
            let pi = resolve_page_index(&doc.pages, args.get("page"))?;
            let ids = append_links_from_json(&mut doc.pages[pi], items)?;
            let saved = doc.save(Path::new(path), pi)?;
            Ok(obj([("link_ids", ids_to_json(&ids, &saved))]))
        }
        "update_node" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let id = args
                .get("id")
                .and_then(Json::as_u64)
                .ok_or("Missing numeric 'id'")?;
            let mut doc = Document::open(Path::new(path))?;
            let pi = resolve_page_index(&doc.pages, args.get("page"))?;
            let sheet = &mut doc.pages[pi];
            let node = sheet
                .nodes
                .iter_mut()
                .find(|n| n.id == id)
                .ok_or_else(|| format!("Node {id} not found"))?;
            if let Some(t) = args.get("text").and_then(Json::as_str) {
                node.text = t.to_owned();
            }
            if let Some(k) = args.get("kind").and_then(Json::as_str) {
                node.kind = kind_from_str(k);
                node.icon.clear();
            }
            if let Some(icon) = args.get("icon").and_then(Json::as_str) {
                cloud::resolve(icon)?.apply(node);
            }
            if let Some(c) = args.get("color").and_then(Json::as_u64) {
                let (fill, stroke) = COLORS[(c as usize) % COLORS.len()];
                node.fill = fill;
                node.stroke = stroke;
            }
            let cx = args
                .get("x")
                .and_then(Json::as_f64)
                .map(|v| v as f32)
                .unwrap_or(node.rect.center().x);
            let cy = args
                .get("y")
                .and_then(Json::as_f64)
                .map(|v| v as f32)
                .unwrap_or(node.rect.center().y);
            let min = node.kind.min_size();
            let w = args
                .get("width")
                .and_then(Json::as_f64)
                .map(|v| (v as f32).clamp(min.x, MAX_EXTENT))
                .unwrap_or(node.rect.width());
            let h = args
                .get("height")
                .and_then(Json::as_f64)
                .map(|v| (v as f32).clamp(min.y, MAX_EXTENT))
                .unwrap_or(node.rect.height());
            node.rect = Rect::from_center_size(pos2(cx, cy), vec2(w, h));
            if let Some(p) = args.get("parent") {
                let pid = p.as_u64();
                sheet.set_parent(id, pid);
            }
            let saved = doc.save(Path::new(path), pi)?;
            let mut out = vec![("updated", Json::Num(saved.id(id) as f64))];
            if let Some(node) = doc.pages[pi].node(id) {
                let asked = |name: &str| args.get(name).and_then(Json::as_str).is_some();
                let lost = not_kept(node, &saved, asked("kind"), asked("icon"));
                out.extend(lost.map(|w| ("warning", Json::Str(w))));
            }
            Ok(obj(out))
        }
        "group_nodes" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let ids: Vec<Id> = args
                .get("ids")
                .and_then(Json::as_arr)
                .ok_or("Missing 'ids' array")?
                .iter()
                .filter_map(Json::as_u64)
                .collect();
            let color = args
                .get("color")
                .and_then(Json::as_u64)
                .map(|c| (c as usize) % COLORS.len())
                .unwrap_or(0);
            let mut doc = Document::open(Path::new(path))?;
            let pi = resolve_page_index(&doc.pages, args.get("page"))?;
            let gid = doc.pages[pi]
                .group_selection(&ids, color)
                .ok_or("Need at least 2 valid nodes to group")?;
            if let Some(label) = args.get("label").and_then(Json::as_str) {
                if let Some(g) = doc.pages[pi].nodes.iter_mut().find(|n| n.id == gid) {
                    g.text = label.to_owned();
                }
            }
            let saved = doc.save(Path::new(path), pi)?;
            Ok(obj([("group_id", Json::Num(saved.id(gid) as f64))]))
        }
        "delete_items" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let ids: Vec<Id> = args
                .get("ids")
                .and_then(Json::as_arr)
                .ok_or("Missing 'ids' array")?
                .iter()
                .filter_map(Json::as_u64)
                .collect();
            let mut doc = Document::open(Path::new(path))?;
            let pi = resolve_page_index(&doc.pages, args.get("page"))?;
            doc.pages[pi].remove(&ids);
            doc.save(Path::new(path), pi)?;
            Ok(obj([("deleted", Json::Num(ids.len() as f64))]))
        }
        "export_diagram" => {
            let input = args
                .get("input")
                .and_then(Json::as_str)
                .ok_or("Missing 'input'")?;
            let input = &sb.resolve(input)?;
            let output = args
                .get("output")
                .and_then(Json::as_str)
                .ok_or("Missing 'output'")?;
            let output = &sb.resolve(output)?;
            let page = args.get("page").and_then(|v| {
                v.as_str()
                    .map(|s| s.to_owned())
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            });
            let msg = export_file(Path::new(input), Path::new(output), page.as_deref())?;
            Ok(obj([("message", Json::Str(msg))]))
        }
        "from_mermaid" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let src = args
                .get("mermaid")
                .and_then(Json::as_str)
                .ok_or("Missing 'mermaid'")?;
            // Re-importing onto an existing diagram keeps nodes the user already arranged,
            // unless the caller explicitly asks for a fresh layout via `direction`.
            let prior = if args.get("direction").is_none() {
                Document::open(Path::new(path))
                    .ok()
                    .filter(Document::has_positions)
                    .and_then(|doc| doc.pages.into_iter().next())
            } else {
                None
            };
            let mut sheet = mermaid::decode_with_prior(src, prior.as_ref())?;
            if let Some(name) = args.get("page_name").and_then(Json::as_str) {
                if !name.trim().is_empty() {
                    sheet.name = name.trim().to_owned();
                }
            }
            if let Some(dir_str) = args.get("direction").and_then(Json::as_str) {
                layout::apply(&mut sheet, layout::Direction::parse(dir_str));
            }
            let report = layout::validate_sheet(&sheet);
            let node_count = sheet.nodes.len();
            let link_count = sheet.links.len();
            let doc = if is_mermaid(path) {
                Document::from_mermaid(src, sheet)?
            } else {
                Document::new(sheet)
            };
            doc.save(Path::new(path), 0)?;
            Ok(obj([
                ("path", Json::Str(path.display().to_string())),
                ("nodes", Json::Num(node_count as f64)),
                ("links", Json::Num(link_count as f64)),
                ("validation", validation_to_json(&report)),
            ]))
        }
        "to_mermaid" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let doc = Document::open(Path::new(path))?;
            let pi = resolve_page_index(&doc.pages, args.get("page"))?;
            let sheet = &doc.pages[pi];
            let auto = doc.flavor().unwrap_or_else(|| mermaid::flavor_of(sheet));
            let flavor = match args.get("flavor").and_then(Json::as_str).map(str::trim) {
                None | Some("") | Some("auto") => auto,
                Some(f) => mermaid::Flavor::parse(f).ok_or_else(|| {
                    format!("Unknown flavor '{f}': use auto, flowchart, er, class or sequence")
                })?,
            };
            if flavor == mermaid::Flavor::Sequence
                && !sheet.nodes.iter().any(|n| n.kind.is_lifeline())
            {
                return Err(
                    "This page has no life lines, so it cannot be a sequenceDiagram".into(),
                );
            }
            // A Mermaid file already has a text; hand it back as it is.
            let text = if flavor == auto {
                doc.mermaid_text(pi)
            } else {
                mermaid::encode_as(sheet, flavor)
            };
            let mut out = obj([
                ("mermaid", Json::Str(text)),
                ("flavor", Json::Str(flavor.as_str().into())),
            ]);
            add_notes(&mut out, &doc.notes);
            Ok(out)
        }
        "auto_layout" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let dir = args
                .get("direction")
                .and_then(Json::as_str)
                .map(layout::Direction::parse)
                .unwrap_or(layout::Direction::TopDown);
            let mut doc = Document::open(Path::new(path))?;
            let pi = resolve_page_index(&doc.pages, args.get("page"))?;
            layout::apply(&mut doc.pages[pi], dir);
            let report = layout::validate_sheet(&doc.pages[pi]);
            let node_count = doc.pages[pi].nodes.len();
            doc.save(Path::new(path), pi)?;
            Ok(obj([
                ("direction", Json::Str(dir.as_str().into())),
                ("nodes", Json::Num(node_count as f64)),
                ("validation", validation_to_json(&report)),
            ]))
        }
        "validate_diagram" => {
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .ok_or("Missing 'path'")?;
            let path = &sb.resolve(path)?;
            let pages = load_any(Path::new(path))?;
            let pi = resolve_page_index(&pages, args.get("page"))?;
            let report = layout::validate_sheet(&pages[pi]);
            Ok(validation_to_json(&report))
        }
        "diff_diagrams" => {
            let old = args
                .get("old_path")
                .and_then(Json::as_str)
                .ok_or("Missing 'old_path'")?;
            let new = args
                .get("new_path")
                .and_then(Json::as_str)
                .ok_or("Missing 'new_path'")?;
            let page = args.get("page").and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            });
            // `/dev/null` stands for an empty diagram and is never opened.
            let confine = |p: &str| -> Result<std::path::PathBuf, String> {
                if p == "/dev/null" {
                    Ok(std::path::PathBuf::from(p))
                } else {
                    sb.resolve(p)
                }
            };
            let (old, new) = (confine(old)?, confine(new)?);
            let ((a, b, d), notes) = compare_files(&old, &new, page.as_deref())?;
            let mut out = diff::to_json(&a, &b, &d);
            add_notes(&mut out, &notes);
            Ok(out)
        }
        #[cfg(not(target_arch = "wasm32"))]
        "diagram_repository" => repository::call(args, sb),
        _ => Err(format!("Unknown tool '{name}'")),
    }
}

/// Handle one JSON-RPC request line, running tool calls against the file system.
pub fn handle_rpc(line: &str) -> Option<String> {
    handle_rpc_in(line, &Sandbox::open())
}

/// Handle one JSON-RPC request line, confining every tool path to `sb`.
pub fn handle_rpc_in(line: &str, sb: &Sandbox) -> Option<String> {
    respond(line, &|name, args| call_tool(name, args, sb))
}

/// Handle one JSON-RPC request line without touching the file system: protocol
/// methods answer as usual and every `tools/call` reports that tools are disabled.
/// Lets fuzzers and tests exercise request parsing and dispatch in isolation.
pub fn handle_line(line: &str) -> Option<String> {
    respond(line, &|name, _| {
        Err(format!(
            "Tool '{name}' is not available without a file system"
        ))
    })
}

type ToolRunner<'a> = &'a dyn Fn(&str, &Json) -> Result<Json, String>;

fn respond(line: &str, run_tool: ToolRunner) -> Option<String> {
    let req = match parse_json(line) {
        Ok(v) => v,
        Err(e) => {
            return Some(
                obj([
                    ("jsonrpc", Json::Str("2.0".into())),
                    ("id", Json::Null),
                    (
                        "error",
                        obj([
                            ("code", Json::Num(-32700.0)),
                            ("message", Json::Str(format!("Parse error: {e}"))),
                        ]),
                    ),
                ])
                .stringify(),
            );
        }
    };
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Json::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(obj([]));

    // Notifications (no id) do not receive a response.
    let id = id?;

    let result = match method {
        "initialize" => Ok(obj([
            ("protocolVersion", Json::Str("2024-11-05".into())),
            ("capabilities", obj([("tools", obj([]))])),
            (
                "serverInfo",
                obj([
                    ("name", Json::Str("linkcraft".into())),
                    ("version", Json::Str(env!("CARGO_PKG_VERSION").into())),
                ]),
            ),
        ])),
        "ping" => Ok(obj([])),
        "tools/list" => Ok(obj([("tools", tools_schema())])),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Json::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(obj([]));
            match run_tool(tool_name, &args) {
                Ok(data) => Ok(obj([
                    (
                        "content",
                        Json::Arr(vec![obj([
                            ("type", Json::Str("text".into())),
                            ("text", Json::Str(data.stringify())),
                        ])]),
                    ),
                    ("isError", Json::Bool(false)),
                ])),
                Err(msg) => Ok(obj([
                    (
                        "content",
                        Json::Arr(vec![obj([
                            ("type", Json::Str("text".into())),
                            ("text", Json::Str(msg)),
                        ])]),
                    ),
                    ("isError", Json::Bool(true)),
                ])),
            }
        }
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    let resp = match result {
        Ok(res) => obj([
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", id),
            ("result", res),
        ]),
        Err((code, msg)) => obj([
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", id),
            (
                "error",
                obj([
                    ("code", Json::Num(code as f64)),
                    ("message", Json::Str(msg)),
                ]),
            ),
        ]),
    };
    Some(resp.stringify())
}

pub fn serve_stdio(sb: &Sandbox) -> Result<(), String> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_rpc_in(trimmed, sb) {
            writeln!(out, "{resp}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Parse `linkcraft mcp` options: `--root <dir>` / `--root=<dir>`, repeatable.
pub fn parse_mcp_args(args: &[String]) -> Result<Sandbox, String> {
    let mut roots = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--root" {
            let dir = it.next().ok_or("--root needs a directory")?;
            roots.push(dir.clone());
        } else if let Some(dir) = a.strip_prefix("--root=") {
            roots.push(dir.to_owned());
        } else {
            return Err(format!("unknown option '{a}'"));
        }
    }
    if roots.iter().any(|r| r.trim().is_empty()) {
        return Err("--root needs a directory".into());
    }
    Sandbox::with_roots(&roots)
}

/// Dispatch CLI subcommands. Returns `Some(exit_code)` if handled, or `None` to launch the GUI.
pub fn run_cli(args: &[String]) -> Option<i32> {
    let cmd = args.first().map(String::as_str)?;
    match cmd {
        "-h" | "--help" | "help" => {
            println!(
                "LinkCraft {} — Native diagram & flowchart editor\n\n\
                 USAGE:\n  \
                   linkcraft [file.drawio|vsdx|vdx|mmd|d2|puml]      Open desktop editor\n  \
                   linkcraft mcp [--root <dir>]...                   Start MCP JSON-RPC server on stdio\n  \
                                                                     (--root confines tool file access)\n  \
                   linkcraft inspect <file>                          Print diagram structure as JSON\n  \
                   linkcraft export <in> <out> [--page <p>]          Export to .svg, .png, .pdf, .mmd, or .drawio\n  \
                   linkcraft layout <in> <out> [--direction td|lr]   Apply hierarchical auto-layout\n  \
                   linkcraft diff <old> <new> [--page <p>] [--svg <out.svg>] [--png <out.png>] [--json] [--markdown]\n  \
                                                                     Report added/removed/changed nodes and links\n  \
                   linkcraft repo <folder> [--output <file.drawio|mmd>] [--write]\n  \
                                                                     Draw the architecture of a repository, or update its\n  \
                                                                     diagram; shows what would change without --write\n",
                env!("CARGO_PKG_VERSION")
            );
            Some(0)
        }
        "-V" | "--version" => {
            println!("linkcraft {}", env!("CARGO_PKG_VERSION"));
            Some(0)
        }
        "mcp" => {
            let sb = match parse_mcp_args(&args[1..]) {
                Ok(sb) => sb,
                Err(e) => {
                    eprintln!("linkcraft mcp: {e}\nUsage: linkcraft mcp [--root <dir>]...");
                    return Some(2);
                }
            };
            match serve_stdio(&sb) {
                Ok(()) => Some(0),
                Err(e) => {
                    eprintln!("linkcraft mcp error: {e}");
                    Some(1)
                }
            }
        }
        "inspect" => {
            let Some(path) = args.get(1) else {
                eprintln!("Usage: linkcraft inspect <file.drawio|vsdx|vdx|mmd>");
                return Some(2);
            };
            match inspect_file(Path::new(path)) {
                Ok(v) => {
                    println!("{}", v.stringify());
                    Some(0)
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    Some(1)
                }
            }
        }
        "export" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                eprintln!(
                    "Usage: linkcraft export <input> <output.svg|png|pdf|mmd|drawio> [--page <index|name>]"
                );
                return Some(2);
            };
            let page = args
                .windows(2)
                .find(|w| w[0] == "--page")
                .map(|w| w[1].as_str());
            match export_file(Path::new(input), Path::new(output), page) {
                Ok(msg) => {
                    println!("{msg}");
                    Some(0)
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    Some(1)
                }
            }
        }
        "layout" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                eprintln!(
                    "Usage: linkcraft layout <input> <output.drawio> [--direction td|lr] [--page <index|name>]"
                );
                return Some(2);
            };
            let dir = args
                .windows(2)
                .find(|w| w[0] == "--direction" || w[0] == "-d")
                .map(|w| layout::Direction::parse(&w[1]))
                .unwrap_or(layout::Direction::TopDown);
            let page = args
                .windows(2)
                .find(|w| w[0] == "--page")
                .map(|w| w[1].as_str());
            match layout_file(Path::new(input), Path::new(output), dir, page) {
                Ok(msg) => {
                    println!("{msg}");
                    Some(0)
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    Some(1)
                }
            }
        }
        "diff" => Some(run_diff(&args[1..])),
        #[cfg(not(target_arch = "wasm32"))]
        "repo" => Some(crate::repo::run(&args[1..])),
        _ => None,
    }
}

/// `linkcraft diff`: always exits 0 once both files load; it reports, it does not gate.
fn run_diff(args: &[String]) -> i32 {
    let usage = "Usage: linkcraft diff <old> <new> [--page <index|name>] [--svg <out.svg>] [--png <out.png>] [--json] [--markdown]";
    let mut files = Vec::new();
    let (mut page, mut svg_out, mut png_out) = (None, None, None);
    let (mut json, mut markdown) = (false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--page" | "--svg" | "--png" => {
                let Some(v) = it.next() else {
                    eprintln!("{a} needs a value\n{usage}");
                    return 2;
                };
                match a.as_str() {
                    "--page" => page = Some(v.clone()),
                    "--svg" => svg_out = Some(v.clone()),
                    _ => png_out = Some(v.clone()),
                }
            }
            "--json" => json = true,
            "--markdown" | "--md" => markdown = true,
            f if !f.starts_with("--") => files.push(f.to_owned()),
            other => {
                eprintln!("Unknown option '{other}'\n{usage}");
                return 2;
            }
        }
    }
    let [old, new] = files.as_slice() else {
        eprintln!("{usage}");
        return 2;
    };
    let compared = compare_files(Path::new(old), Path::new(new), page.as_deref());
    let ((a, b, d), notes) = match compared {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Error: {e}");
            return 1;
        }
    };
    if svg_out.is_some() || png_out.is_some() {
        let svg = match diff::render_svg(&a, &b, &d) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Error: {e}");
                return 1;
            }
        };
        let written = svg_out
            .map(|p| drawio::write(Path::new(&p), svg.as_bytes()))
            .unwrap_or(Ok(()))
            .and_then(|_| match png_out {
                Some(p) => export::png(&svg).and_then(|b| drawio::write(Path::new(&p), &b)),
                None => Ok(()),
            });
        if let Err(e) = written {
            eprintln!("Error: {e}");
            return 1;
        }
    }
    if json {
        let mut out = diff::to_json(&a, &b, &d);
        add_notes(&mut out, &notes);
        println!("{}", out.stringify());
    }
    if markdown || !json {
        print!(
            "{}{}",
            diff::to_markdown(&a, &b, &d),
            notes_markdown(&notes)
        );
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_lifecycle_create_inspect_group_and_export() {
        // Initialize
        let init_resp =
            handle_rpc(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#).unwrap();
        let init = parse_json(&init_resp).unwrap();
        assert_eq!(
            init.get("result")
                .and_then(|r| r.get("serverInfo"))
                .and_then(|s| s.get("name"))
                .and_then(Json::as_str),
            Some("linkcraft")
        );

        // Notification returns None
        assert!(handle_rpc(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());

        // List tools
        let list_resp = handle_rpc(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let list = parse_json(&list_resp).unwrap();
        assert!(
            list.get("result")
                .and_then(|r| r.get("tools"))
                .and_then(Json::as_arr)
                .unwrap()
                .len()
                >= 8
        );

        // Create diagram, group nodes, inspect, and export SVG
        let dir = tempfile::tempdir().unwrap();
        let drawio_path = dir.path().join("flow.drawio");
        let svg_path = dir.path().join("flow.svg");
        let create_req = obj([
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", Json::Num(3.0)),
            ("method", Json::Str("tools/call".into())),
            (
                "params",
                obj([
                    ("name", Json::Str("create_diagram".into())),
                    (
                        "arguments",
                        obj([
                            ("path", Json::Str(drawio_path.display().to_string())),
                            ("page_name", Json::Str("API Flow".into())),
                            (
                                "nodes",
                                Json::Arr(vec![
                                    obj([
                                        ("id", Json::Num(2.0)),
                                        ("kind", Json::Str("terminal".into())),
                                        ("text", Json::Str("Request".into())),
                                        ("x", Json::Num(120.0)),
                                        ("y", Json::Num(120.0)),
                                    ]),
                                    obj([
                                        ("id", Json::Num(3.0)),
                                        ("kind", Json::Str("database".into())),
                                        ("text", Json::Str("Postgres".into())),
                                        ("x", Json::Num(360.0)),
                                        ("y", Json::Num(120.0)),
                                    ]),
                                ]),
                            ),
                            (
                                "links",
                                Json::Arr(vec![obj([
                                    ("from", Json::Num(2.0)),
                                    ("to", Json::Num(3.0)),
                                    ("text", Json::Str("SQL".into())),
                                ])]),
                            ),
                        ]),
                    ),
                ]),
            ),
        ]);
        let create_resp = parse_json(&handle_rpc(&create_req.stringify()).unwrap()).unwrap();
        assert_eq!(
            create_resp
                .get("result")
                .and_then(|r| r.get("isError"))
                .and_then(Json::as_bool),
            Some(false)
        );
        assert!(drawio_path.exists());

        // Group nodes via MCP
        let group_req = obj([
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", Json::Num(4.0)),
            ("method", Json::Str("tools/call".into())),
            (
                "params",
                obj([
                    ("name", Json::Str("group_nodes".into())),
                    (
                        "arguments",
                        obj([
                            ("path", Json::Str(drawio_path.display().to_string())),
                            ("ids", Json::Arr(vec![Json::Num(2.0), Json::Num(3.0)])),
                            ("label", Json::Str("Backend".into())),
                        ]),
                    ),
                ]),
            ),
        ]);
        let group_resp = parse_json(&handle_rpc(&group_req.stringify()).unwrap()).unwrap();
        assert_eq!(
            group_resp
                .get("result")
                .and_then(|r| r.get("isError"))
                .and_then(Json::as_bool),
            Some(false)
        );

        // Inspect via helper
        let inspected = inspect_file(&drawio_path).unwrap();
        let nodes = inspected.get("pages").and_then(Json::as_arr).unwrap()[0]
            .get("nodes")
            .and_then(Json::as_arr)
            .unwrap();
        assert_eq!(nodes.len(), 3);
        assert_eq!(
            nodes[0].get("kind").and_then(Json::as_str),
            Some("container")
        );
        assert_eq!(nodes[0].get("text").and_then(Json::as_str), Some("Backend"));

        // Export SVG via CLI
        let code = run_cli(&[
            "export".into(),
            drawio_path.display().to_string(),
            svg_path.display().to_string(),
        ]);
        assert_eq!(code, Some(0));
        let svg = std::fs::read_to_string(&svg_path).unwrap();
        assert!(svg.contains("Postgres") && svg.contains("Backend"));
    }

    #[test]
    fn mcp_mermaid_er_and_class_round_trip_with_flavor() {
        let dir = tempfile::tempdir().unwrap();
        let sb = Sandbox::open();
        let path = dir.path().join("schema.drawio").display().to_string();
        let er =
            "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  CUSTOMER {\n    string name PK\n  }\n";
        call_tool(
            "from_mermaid",
            &obj([
                ("path", Json::Str(path.clone())),
                ("mermaid", Json::Str(er.into())),
            ]),
            &sb,
        )
        .unwrap();
        let auto = call_tool("to_mermaid", &obj([("path", Json::Str(path.clone()))]), &sb).unwrap();
        assert_eq!(auto.get("flavor").and_then(Json::as_str), Some("er"));
        let text = auto.get("mermaid").and_then(Json::as_str).unwrap();
        assert!(text.contains("CUSTOMER ||--o{ ORDER : \"places\""));
        assert!(text.contains("string name PK"));

        let flow = call_tool(
            "to_mermaid",
            &obj([
                ("path", Json::Str(path.clone())),
                ("flavor", Json::Str("flowchart".into())),
            ]),
            &sb,
        )
        .unwrap();
        assert!(flow
            .get("mermaid")
            .and_then(Json::as_str)
            .unwrap()
            .starts_with("flowchart"));
        let bad = call_tool(
            "to_mermaid",
            &obj([
                ("path", Json::Str(path)),
                ("flavor", Json::Str("gantt".into())),
            ]),
            &sb,
        );
        assert!(bad.unwrap_err().contains("Unknown flavor"));
    }

    #[test]
    fn mcp_ai_native_mermaid_layout_and_validate() {
        let dir = tempfile::tempdir().unwrap();
        let drawio_path = dir.path().join("ai_flow.drawio");
        let mmd_out = dir.path().join("ai_flow.mmd");

        // 1. Create diagram via from_mermaid
        let mmd = "flowchart LR\n  A([Start]) --> B[API]\n  subgraph Data[\"Data Tier\"]\n    C[(Postgres)]\n  end\n  B --> C\n";
        let from_res = call_tool(
            "from_mermaid",
            &obj([
                ("path", Json::Str(drawio_path.display().to_string())),
                ("mermaid", Json::Str(mmd.into())),
                ("page_name", Json::Str("AI Flow".into())),
            ]),
            &Sandbox::open(),
        )
        .unwrap();
        assert_eq!(
            from_res
                .get("validation")
                .and_then(|v| v.get("clean"))
                .and_then(Json::as_bool),
            Some(true)
        );

        // 2. Validate via validate_diagram
        let val = call_tool(
            "validate_diagram",
            &obj([("path", Json::Str(drawio_path.display().to_string()))]),
            &Sandbox::open(),
        )
        .unwrap();
        assert_eq!(val.get("clean").and_then(Json::as_bool), Some(true));

        // 3. Re-layout TopDown via auto_layout
        let laid = call_tool(
            "auto_layout",
            &obj([
                ("path", Json::Str(drawio_path.display().to_string())),
                ("direction", Json::Str("top_down".into())),
            ]),
            &Sandbox::open(),
        )
        .unwrap();
        assert_eq!(
            laid.get("direction").and_then(Json::as_str),
            Some("top_down")
        );
        assert_eq!(
            laid.get("validation")
                .and_then(|v| v.get("clean"))
                .and_then(Json::as_bool),
            Some(true)
        );

        // 4. Export back to Mermaid via to_mermaid & CLI
        let to_res = call_tool(
            "to_mermaid",
            &obj([("path", Json::Str(drawio_path.display().to_string()))]),
            &Sandbox::open(),
        )
        .unwrap();
        let out_mmd = to_res.get("mermaid").and_then(Json::as_str).unwrap();
        assert!(out_mmd.contains("Postgres") && out_mmd.contains("Data Tier"));

        assert_eq!(
            run_cli(&[
                "export".into(),
                drawio_path.display().to_string(),
                mmd_out.display().to_string(),
            ]),
            Some(0)
        );
        assert!(std::fs::read_to_string(&mmd_out)
            .unwrap()
            .contains("Postgres"));

        assert_eq!(
            run_cli(&[
                "layout".into(),
                drawio_path.display().to_string(),
                drawio_path.display().to_string(),
                "--direction".into(),
                "lr".into(),
            ]),
            Some(0)
        );
    }

    #[test]
    fn mcp_root_confines_tool_paths() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let sb = parse_mcp_args(&["--root".into(), root.display().to_string()]).unwrap();
        assert!(sb.is_restricted());
        let call = |args: Json| {
            let req = obj([
                ("jsonrpc", Json::Str("2.0".into())),
                ("id", Json::Num(1.0)),
                ("method", Json::Str("tools/call".into())),
                (
                    "params",
                    obj([
                        ("name", Json::Str("from_mermaid".into())),
                        ("arguments", args),
                    ]),
                ),
            ]);
            parse_json(&handle_rpc_in(&req.stringify(), &sb).unwrap()).unwrap()
        };
        let mmd = Json::Str("flowchart LR\n  A --> B\n".into());

        // Relative path inside the root is written under the root.
        let ok = call(obj([
            ("path", Json::Str("flow.drawio".into())),
            ("mermaid", mmd.clone()),
        ]));
        assert_eq!(
            ok.get("result").unwrap().get("isError"),
            Some(&Json::Bool(false))
        );
        assert!(root.join("flow.drawio").exists());

        // `..` and absolute paths outside the root are refused and nothing is written.
        let outside = base.path().join("escape.drawio");
        for p in [
            "../escape.drawio".to_string(),
            outside.display().to_string(),
        ] {
            let res = call(obj([
                ("path", Json::Str(p.clone())),
                ("mermaid", mmd.clone()),
            ]));
            let res = res.get("result").unwrap();
            assert_eq!(res.get("isError"), Some(&Json::Bool(true)), "{p}");
            let msg = res.get("content").unwrap().as_arr().unwrap()[0]
                .get("text")
                .and_then(Json::as_str)
                .unwrap()
                .to_owned();
            assert!(msg.contains("outside the allowed root"), "{msg}");
        }
        assert!(!outside.exists());

        // Export cannot read inside and write outside either.
        let err = call_tool(
            "export_diagram",
            &obj([
                ("input", Json::Str("flow.drawio".into())),
                (
                    "output",
                    Json::Str(outside.with_extension("svg").display().to_string()),
                ),
            ]),
            &sb,
        )
        .unwrap_err();
        assert!(err.contains("outside the allowed root"), "{err}");
    }

    #[test]
    fn mcp_cli_root_flag_parsing() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().display().to_string();
        assert!(!parse_mcp_args(&[]).unwrap().is_restricted());
        assert_eq!(
            parse_mcp_args(&[format!("--root={d}")])
                .unwrap()
                .roots()
                .len(),
            1
        );
        assert!(parse_mcp_args(&["--root".into()]).is_err());
        assert!(parse_mcp_args(&["--root=".into()]).is_err());
        assert!(parse_mcp_args(&["--bogus".into()]).is_err());
        assert!(parse_mcp_args(&["--root".into(), format!("{d}/missing")]).is_err());
        assert_eq!(run_cli(&["mcp".into(), "--root".into()]), Some(2));
    }

    #[test]
    fn tool_descriptions_steer_agents_to_mermaid() {
        let tools = tools_schema();
        let desc = |name: &str| {
            tools
                .as_arr()
                .unwrap()
                .iter()
                .find(|t| t.get("name").and_then(Json::as_str) == Some(name))
                .and_then(|t| t.get("description"))
                .and_then(Json::as_str)
                .unwrap()
                .to_owned()
        };
        assert!(desc("from_mermaid").contains("No coordinates needed"));
        assert!(desc("create_diagram").contains("prefer from_mermaid"));
    }

    #[test]
    fn cli_diff_writes_marked_svg_and_always_exits_zero() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.mmd");
        let new = dir.path().join("new.mmd");
        std::fs::write(&old, "flowchart LR\n  A[Start] --> B[Build] --> C[Ship]\n").unwrap();
        // Build is renamed, Ship removed, Test and Deploy added.
        std::fs::write(
            &new,
            "flowchart LR\n  A[Start] --> B[Compile] --> T[Test] --> D[Deploy]\n",
        )
        .unwrap();
        let svg = dir.path().join("diff.svg");
        let png = dir.path().join("diff.png");
        let arg = |p: &std::path::Path| p.display().to_string();
        let code = run_cli(&[
            "diff".into(),
            arg(&old),
            arg(&new),
            "--svg".into(),
            arg(&svg),
            "--png".into(),
            arg(&png),
            "--json".into(),
        ]);
        assert_eq!(code, Some(0));
        let text = std::fs::read_to_string(&svg).unwrap();
        // Added: Test, Deploy, B→T, T→D. Removed: Ship, B→C. Changed: Build.
        assert_eq!(text.matches("data-diff=\"added\"").count(), 4);
        assert_eq!(text.matches("data-diff=\"removed\"").count(), 2);
        assert_eq!(text.matches("data-diff=\"changed\"").count(), 1);
        assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));

        // Identical files and a missing old side (a newly added file).
        assert_eq!(run_cli(&["diff".into(), arg(&new), arg(&new)]), Some(0));
        assert_eq!(
            run_cli(&["diff".into(), "/dev/null".into(), arg(&new)]),
            Some(0)
        );
        assert_eq!(run_cli(&["diff".into(), arg(&old)]), Some(2));
        assert_eq!(
            run_cli(&[
                "diff".into(),
                arg(&old),
                dir.path().join("nope.drawio").display().to_string()
            ]),
            Some(1)
        );
    }

    #[test]
    fn a_diff_tells_what_the_files_do_not_show() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).display().to_string();
        std::fs::write(path("a.d2"), "a -> b").unwrap();
        std::fs::write(path("b.d2"), "a -> b\na.icon: x").unwrap();
        let args = [
            ("old_path", Json::Str(path("a.d2"))),
            ("new_path", Json::Str(path("b.d2"))),
        ];
        let res = call_tool("diff_diagrams", &obj(args), &Sandbox::open()).unwrap();
        let text = res.stringify();
        assert!(
            text.contains("New file: Line 2: `icon` is left out."),
            "{text}"
        );
        let notes = ["New file: Line 2: `icon` is left out.".to_string()];
        assert_eq!(
            notes_markdown(&notes),
            "\n**Not shown:**\n\n- New file: Line 2: \\`icon\\` is left out.\n"
        );
        assert_eq!(notes_markdown(&[]), "");
    }

    #[test]
    fn mcp_diff_diagrams_reports_changes() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("a.drawio");
        let new = dir.path().join("b.drawio");
        let mut s = Sheet::demo();
        drawio::write(&old, drawio::encode(std::slice::from_ref(&s)).as_bytes()).unwrap();
        s.nodes[0].text = "Renamed".into();
        let gone = s.nodes.last().unwrap().id;
        s.remove(&[gone]);
        drawio::write(&new, drawio::encode(&[s]).as_bytes()).unwrap();
        let res = call_tool(
            "diff_diagrams",
            &obj([
                ("old_path", Json::Str(old.display().to_string())),
                ("new_path", Json::Str(new.display().to_string())),
            ]),
            &Sandbox::open(),
        )
        .unwrap();
        // Under --root both paths are confined like every other tool path.
        let elsewhere = tempfile::tempdir().unwrap();
        let sb = Sandbox::with_roots(&[elsewhere.path().to_path_buf()]).unwrap();
        let args = |a: &Path| {
            obj([
                ("old_path", Json::Str(a.display().to_string())),
                ("new_path", Json::Str("/dev/null".into())),
            ])
        };
        assert!(call_tool("diff_diagrams", &args(&old), &sb).is_err());
        let inside = elsewhere.path().join("a.drawio");
        std::fs::copy(&old, &inside).unwrap();
        assert!(call_tool("diff_diagrams", &args(&inside), &sb).is_ok());
        let counts = res.get("counts").unwrap();
        assert_eq!(counts.get("nodes_removed").and_then(Json::as_u64), Some(1));
        assert_eq!(counts.get("nodes_changed").and_then(Json::as_u64), Some(1));
        assert_eq!(res.get("identical"), Some(&Json::Bool(false)));
        let names: Vec<_> = tools_schema()
            .as_arr()
            .unwrap()
            .iter()
            .filter_map(|t| t.get("name").and_then(Json::as_str).map(str::to_owned))
            .collect();
        assert!(names.contains(&"diff_diagrams".to_string()));
    }
}
