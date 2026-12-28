use crate::{drawio::Loaded, model::*, xml};
use eframe::egui::{pos2, vec2, Rect};
use flate2::read::DeflateDecoder;
use roxmltree::Node as Xml;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::Path,
};

const LIMIT: usize = 32 * 1024 * 1024;
const PT_PER_INCH: f32 = 72.0;

/// Minimal, safe ZIP reader supporting Stored (0) and Deflate (8) entries.
fn read_zip_entries(bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    if bytes.len() < 22 {
        return Err("Invalid .vsdx archive (file too small).".into());
    }
    let search_start = bytes.len().saturating_sub(65_557);
    let eocd = (search_start..=bytes.len() - 22)
        .rev()
        .find(|&i| &bytes[i..i + 4] == b"PK\x05\x06")
        .ok_or("Not a valid ZIP/.vsdx archive.")?;

    let entry_count = u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]) as usize;
    let cd_offset = u32::from_le_bytes([
        bytes[eocd + 16],
        bytes[eocd + 17],
        bytes[eocd + 18],
        bytes[eocd + 19],
    ]) as usize;

    let mut entries = HashMap::new();
    let mut pos = cd_offset;
    let mut remaining = LIMIT;

    for _ in 0..entry_count {
        if pos + 46 > bytes.len() || &bytes[pos..pos + 4] != b"PK\x01\x02" {
            return Err("Corrupt .vsdx central directory.".into());
        }
        let method = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
        let comp_size = u32::from_le_bytes([
            bytes[pos + 20],
            bytes[pos + 21],
            bytes[pos + 22],
            bytes[pos + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]) as usize;
        let local_off = u32::from_le_bytes([
            bytes[pos + 42],
            bytes[pos + 43],
            bytes[pos + 44],
            bytes[pos + 45],
        ]) as usize;

        if pos + 46 + name_len > bytes.len() {
            return Err("Truncated .vsdx entry name.".into());
        }
        let name =
            String::from_utf8_lossy(&bytes[pos + 46..pos + 46 + name_len]).replace('\\', "/");
        pos += 46 + name_len + extra_len + comment_len;

        if name.ends_with('/') {
            continue;
        }
        if local_off + 30 > bytes.len() || &bytes[local_off..local_off + 4] != b"PK\x03\x04" {
            return Err("Corrupt .vsdx local file header.".into());
        }
        let l_name = u16::from_le_bytes([bytes[local_off + 26], bytes[local_off + 27]]) as usize;
        let l_extra = u16::from_le_bytes([bytes[local_off + 28], bytes[local_off + 29]]) as usize;
        let data_start = local_off + 30 + l_name + l_extra;
        let data_end = data_start.saturating_add(comp_size);
        if data_end > bytes.len() {
            return Err("Truncated .vsdx entry payload.".into());
        }
        let raw = &bytes[data_start..data_end];
        let data = match method {
            0 => {
                remaining = remaining
                    .checked_sub(raw.len())
                    .ok_or("Expanded .vsdx exceeds 32 MiB limit.")?;
                raw.to_vec()
            }
            8 => {
                let mut out = Vec::new();
                DeflateDecoder::new(raw)
                    .take(remaining as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| format!("Failed to decompress {name}: {e}"))?;
                remaining = remaining
                    .checked_sub(out.len())
                    .ok_or("Expanded .vsdx exceeds 32 MiB limit.")?;
                out
            }
            _ => continue,
        };
        entries.insert(name, data);
    }
    Ok(entries)
}

fn cell_val<'a>(shape: Xml<'a, 'a>, name: &str) -> Option<&'a str> {
    // .vsdx format: <Cell N="PinX" V="2.5"/>
    if let Some(v) = shape
        .children()
        .find(|c| c.has_tag_name("Cell") && c.attribute("N") == Some(name))
        .and_then(|c| c.attribute("V"))
    {
        return Some(v);
    }
    // Legacy .vdx format: direct child or 1-level nested section child
    // (e.g. <XForm><PinX>2.5</PinX></XForm>, <Fill><FillForegnd>#E1EDFF</FillForegnd></Fill>,
    // <Line><LineColor>#487FDA</LineColor></Line>, <PageProps><PageHeight>11</PageHeight></PageProps>).
    for child in shape.children().filter(|c| c.is_element()) {
        if child.has_tag_name(name) {
            if let Some(txt) = child.text().map(str::trim).filter(|t| !t.is_empty()) {
                return Some(txt);
            }
        }
        if matches!(
            child.tag_name().name(),
            "XForm" | "XForm1D" | "Fill" | "Line" | "PageProps" | "Char" | "Misc"
        ) {
            if let Some(txt) = child
                .children()
                .find(|g| g.has_tag_name(name))
                .and_then(|g| g.text())
                .map(str::trim)
                .filter(|t| !t.is_empty())
            {
                return Some(txt);
            }
        }
    }
    None
}

fn cell_f32(shape: Xml<'_, '_>, name: &str) -> Option<f32> {
    cell_val(shape, name)
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite())
}

fn parse_hex_color(v: Option<&str>, def: u32) -> u32 {
    v.map(|s| s.trim().trim_start_matches('#'))
        .filter(|s| s.len() == 6)
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .unwrap_or(def)
}

fn shape_text(shape: Xml<'_, '_>) -> String {
    let Some(t) = shape.children().find(|c| c.has_tag_name("Text")) else {
        return String::new();
    };
    let mut out = String::new();
    for node in t.descendants().filter(|n| n.is_text()) {
        if let Some(txt) = node.text() {
            out.push_str(txt);
        }
    }
    out.trim().to_owned()
}

fn infer_kind(name: &str) -> Kind {
    let n = name.to_lowercase();
    if n.contains("decision") || n.contains("diamond") || n.contains("rhombus") {
        Kind::Decision
    } else if n.contains("start") || n.contains("end") || n.contains("terminator") {
        Kind::Terminal
    } else if n.contains("database") || n.contains("cylinder") || n.contains("store") {
        Kind::Store
    } else if n.contains("cloud") {
        Kind::Cloud
    } else if n.contains("document") {
        Kind::Document
    } else if n.contains("actor") || n.contains("user") {
        Kind::Actor
    } else if n.contains("swimlane") || n.contains("container") || n.contains("phase") {
        Kind::Container
    } else if n.contains("class") || n.contains("entity") || n.contains("table") {
        Kind::Class
    } else if n.contains("circle") || n.contains("ellipse") || n.contains("oval") {
        Kind::Ellipse
    } else if n.contains("triangle") {
        Kind::Triangle
    } else if n.contains("hexagon") || n.contains("prep") {
        Kind::Hexagon
    } else if n.contains("data") || n.contains("parallelogram") {
        Kind::Data
    } else if n.contains("subprocess") || n.contains("predefined") {
        Kind::Step
    } else if n.contains("note") || n.contains("callout") || n.contains("comment") {
        Kind::Note
    } else if n.contains("rounded") {
        Kind::Round
    } else {
        Kind::Process
    }
}

fn parse_page(xml: &str, name: &str, doc: &mut Loaded) -> Result<(), String> {
    let parsed = xml::parse(xml).map_err(|e| format!("Invalid Visio page XML: {e}"))?;
    parse_page_element(parsed.root_element(), name, doc)
}

fn parse_page_element(root: Xml<'_, '_>, name: &str, doc: &mut Loaded) -> Result<(), String> {
    let page_h_in = root
        .children()
        .find(|c| c.has_tag_name("PageSheet"))
        .and_then(|ps| cell_f32(ps, "PageHeight"))
        .unwrap_or(11.0);
    let page_h = page_h_in * PT_PER_INCH;

    let mut connect_from: HashMap<u64, u64> = HashMap::new();
    let mut connect_to: HashMap<u64, u64> = HashMap::new();
    let mut connector_ids: HashSet<u64> = HashSet::new();

    if let Some(connects) = root.children().find(|c| c.has_tag_name("Connects")) {
        for c in connects.children().filter(|c| c.has_tag_name("Connect")) {
            let Some(from_sheet) = c.attribute("FromSheet").and_then(|v| v.parse::<u64>().ok())
            else {
                continue;
            };
            let Some(to_sheet) = c.attribute("ToSheet").and_then(|v| v.parse::<u64>().ok()) else {
                continue;
            };
            connector_ids.insert(from_sheet);
            match c.attribute("FromCell") {
                Some("BeginX") => {
                    connect_from.insert(from_sheet, to_sheet);
                }
                Some("EndX") => {
                    connect_to.insert(from_sheet, to_sheet);
                }
                _ => {}
            }
        }
    }

    let mut sheet = Sheet::blank(name);
    let mut id_map: HashMap<u64, Id> = HashMap::new();
    let mut connector_shapes: HashMap<u64, Xml<'_, '_>> = HashMap::new();

    if let Some(shapes) = root.children().find(|c| c.has_tag_name("Shapes")) {
        for s in shapes.children().filter(|c| c.has_tag_name("Shape")) {
            let Some(raw_id) = s.attribute("ID").and_then(|v| v.parse::<u64>().ok()) else {
                continue;
            };
            let is_connector = connector_ids.contains(&raw_id)
                || (cell_f32(s, "BeginX").is_some() && cell_f32(s, "EndX").is_some());
            if is_connector {
                connector_shapes.insert(raw_id, s);
                continue;
            }
            if sheet.nodes.len() >= 3000 {
                return Err("This Visio page exceeds the 3,000 object limit.".into());
            }
            let (Some(px), Some(py)) = (cell_f32(s, "PinX"), cell_f32(s, "PinY")) else {
                doc.skipped += 1;
                continue;
            };
            let w = (cell_f32(s, "Width").unwrap_or(1.8) * PT_PER_INCH).clamp(24., 5000.);
            let h = (cell_f32(s, "Height").unwrap_or(0.85) * PT_PER_INCH).clamp(20., 5000.);
            let cx = px * PT_PER_INCH;
            let cy = page_h - py * PT_PER_INCH;

            let label = shape_text(s);
            let name_hint = s
                .attribute("NameU")
                .or_else(|| s.attribute("Name"))
                .unwrap_or("");
            let kind = infer_kind(name_hint);
            let id = sheet.next();
            id_map.insert(raw_id, id);

            sheet.nodes.push(Node {
                id,
                parent: None,
                kind,
                rect: Rect::from_center_size(pos2(cx, cy), vec2(w, h)),
                text: label,
                fill: parse_hex_color(cell_val(s, "FillForegnd"), COLORS[1].0),
                stroke: parse_hex_color(cell_val(s, "LineColor"), COLORS[1].1),
                ink: INK,
                size: 15.,
                bold: false,
                width: (cell_f32(s, "LineWeight").unwrap_or(0.02) * PT_PER_INCH).clamp(0.8, 8.),
                label_below: false,
                look: Look::default(),
                icon: String::new(),
                key: String::new(),
                mark: String::new(),
            });
        }
    }

    for &conn_raw in &connector_ids {
        let (Some(&src_raw), Some(&dst_raw)) =
            (connect_from.get(&conn_raw), connect_to.get(&conn_raw))
        else {
            doc.skipped += 1;
            continue;
        };
        let (Some(&from), Some(&to)) = (id_map.get(&src_raw), id_map.get(&dst_raw)) else {
            doc.skipped += 1;
            continue;
        };
        if from == to {
            continue;
        }
        let mut link = Link::new(sheet.next(), from, to);
        if let Some(&s) = connector_shapes.get(&conn_raw) {
            link.text = shape_text(s);
            link.color = parse_hex_color(cell_val(s, "LineColor"), LINE);
            link.start_arrow = cell_val(s, "BeginArrow").is_some_and(|v| v != "0");
            link.arrow = cell_val(s, "EndArrow").is_none_or(|v| v != "0");
            link.dashed = cell_val(s, "LinePattern").is_some_and(|v| v != "0" && v != "1");
        }
        sheet.links.push(link);
    }

    if !sheet.nodes.is_empty() {
        doc.pages.push(sheet);
    }
    Ok(())
}

pub fn decode(bytes: &[u8]) -> Result<Loaded, String> {
    let entries = read_zip_entries(bytes)?;
    let mut page_list: Vec<(String, String)> = Vec::new();

    if let Some(pages_xml) = entries.get("visio/pages/pages.xml") {
        let mut rels: HashMap<String, String> = HashMap::new();
        if let Some(rels_xml) = entries.get("visio/pages/_rels/pages.xml.rels") {
            if let Ok(text) = std::str::from_utf8(rels_xml) {
                if let Ok(doc) = xml::parse(text) {
                    for r in doc
                        .root_element()
                        .children()
                        .filter(|n| n.has_tag_name("Relationship"))
                    {
                        if let (Some(id), Some(target)) = (r.attribute("Id"), r.attribute("Target"))
                        {
                            let path = if target.starts_with("visio/") {
                                target.to_owned()
                            } else {
                                format!("visio/pages/{}", target.trim_start_matches('/'))
                            };
                            rels.insert(id.to_owned(), path);
                        }
                    }
                }
            }
        }
        if let Ok(text) = std::str::from_utf8(pages_xml) {
            if let Ok(doc) = xml::parse(text) {
                for (i, p) in doc
                    .root_element()
                    .children()
                    .filter(|n| n.has_tag_name("Page"))
                    .enumerate()
                {
                    let name = p
                        .attribute("Name")
                        .or_else(|| p.attribute("NameU"))
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("Page {}", i + 1));
                    let target = p
                        .children()
                        .find(|n| n.has_tag_name("Rel"))
                        .and_then(|r| {
                            r.attributes()
                                .find(|a| a.name() == "id")
                                .and_then(|a| rels.get(a.value()))
                                .cloned()
                        })
                        .unwrap_or_else(|| format!("visio/pages/page{}.xml", i + 1));
                    page_list.push((name, target));
                }
            }
        }
    }

    if page_list.is_empty() {
        let mut fallback: Vec<String> = entries
            .keys()
            .filter(|k| k.starts_with("visio/pages/page") && k.ends_with(".xml"))
            .cloned()
            .collect();
        fallback.sort();
        for (i, path) in fallback.into_iter().enumerate() {
            page_list.push((format!("Page {}", i + 1), path));
        }
    }

    if page_list.is_empty() {
        return Err("No Visio pages found inside this .vsdx file.".into());
    }

    let mut out = Loaded {
        pages: vec![],
        imported: true,
        skipped: 0,
        unread: vec![],
        notes: None,
    };
    for (name, path) in page_list.into_iter().take(64) {
        if let Some(raw) = entries.get(&path) {
            let xml =
                std::str::from_utf8(raw).map_err(|e| format!("Invalid UTF-8 in {path}: {e}"))?;
            parse_page(xml, &name, &mut out)?;
        }
    }
    if out.pages.is_empty() {
        return Err("No supported Visio shapes found in this .vsdx file.".into());
    }
    Ok(out)
}

pub fn load(path: &Path) -> Result<Loaded, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT {
        return Err("This Visio file exceeds the 32 MiB limit.".into());
    }
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("vdx"))
    {
        let xml = std::str::from_utf8(&bytes).map_err(|e| format!("Invalid UTF-8 in .vdx: {e}"))?;
        return decode_vdx(xml);
    }
    decode(&bytes)
}

/// Decode a legacy Visio 2003–2010 XML Drawing (`.vdx`).
pub fn decode_vdx(xml: &str) -> Result<Loaded, String> {
    if xml.len() > LIMIT {
        return Err("This .vdx file exceeds the 32 MiB limit.".into());
    }
    let clean = xml.trim_start_matches('\u{feff}').trim();
    let parsed = xml::parse(clean).map_err(|e| format!("Invalid Visio .vdx XML: {e}"))?;
    let root = parsed.root_element();
    if !root.has_tag_name("VisioDocument") {
        return Err("Expected <VisioDocument> root element in .vdx file.".into());
    }

    let mut out = Loaded {
        pages: Vec::new(),
        imported: true,
        skipped: 0,
        unread: vec![],
        notes: None,
    };

    if let Some(pages_el) = root.children().find(|c| c.has_tag_name("Pages")) {
        for (idx, page_el) in pages_el
            .children()
            .filter(|c| c.has_tag_name("Page"))
            .enumerate()
        {
            if out.pages.len() >= 64 {
                break;
            }
            // Skip background template pages when marked Background="1".
            if page_el.attribute("Background") == Some("1") {
                continue;
            }
            let name = page_el
                .attribute("Name")
                .or_else(|| page_el.attribute("NameU"))
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Page {}", idx + 1));
            parse_page_element(page_el, &name, &mut out)?;
        }
    }

    if out.pages.is_empty() {
        return Err("No supported Visio shapes found in this .vdx file.".into());
    }
    Ok(out)
}

pub fn load_vdx(path: &Path) -> Result<Loaded, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT {
        return Err("This .vdx file exceeds the 32 MiB limit.".into());
    }
    let xml = std::str::from_utf8(&bytes).map_err(|e| format!("Invalid UTF-8 in .vdx: {e}"))?;
    decode_vdx(xml)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for &(name, data) in files {
            let offset = out.len() as u32;
            let name_bytes = name.as_bytes();
            let size = data.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // stored
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&size.to_le_bytes());
            cd.extend_from_slice(&size.to_le_bytes());
            cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(name_bytes);
        }
        let cd_offset = out.len() as u32;
        let cd_size = cd.len() as u32;
        out.extend_from_slice(&cd);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn imports_visio_vsdx_shapes_and_connectors() {
        let pages_xml = br#"<?xml version="1.0" encoding="utf-8"?>
<Pages xmlns="http://schemas.microsoft.com/office/visio/2012/main"
       xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <Page ID="0" Name="System Flow"><Rel r:id="rId1"/></Page>
</Pages>"#;
        let rels_xml = br#"<?xml version="1.0" encoding="utf-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Target="page1.xml"/>
</Relationships>"#;
        let page1_xml = br##"<?xml version="1.0" encoding="utf-8"?>
<PageContents xmlns="http://schemas.microsoft.com/office/visio/2012/main">
  <PageSheet>
    <Cell N="PageWidth" V="11"/>
    <Cell N="PageHeight" V="8.5"/>
  </PageSheet>
  <Shapes>
    <Shape ID="1" NameU="Start/End" Type="Shape">
      <Cell N="PinX" V="2.0"/><Cell N="PinY" V="6.0"/>
      <Cell N="Width" V="2.0"/><Cell N="Height" V="0.8"/>
      <Cell N="FillForegnd" V="#e1edff"/>
      <Text>Start</Text>
    </Shape>
    <Shape ID="2" NameU="Decision" Type="Shape">
      <Cell N="PinX" V="5.5"/><Cell N="PinY" V="6.0"/>
      <Cell N="Width" V="2.0"/><Cell N="Height" V="1.2"/>
      <Text>Valid?</Text>
    </Shape>
    <Shape ID="3" NameU="Dynamic connector" Type="Shape">
      <Cell N="BeginX" V="3.0"/><Cell N="EndX" V="4.5"/>
      <Cell N="BeginArrow" V="4"/><Cell N="EndArrow" V="4"/>
      <Text>Check</Text>
    </Shape>
  </Shapes>
  <Connects>
    <Connect FromSheet="3" FromCell="BeginX" ToSheet="1"/>
    <Connect FromSheet="3" FromCell="EndX" ToSheet="2"/>
  </Connects>
</PageContents>"##;
        let zip = make_stored_zip(&[
            ("visio/pages/pages.xml", pages_xml),
            ("visio/pages/_rels/pages.xml.rels", rels_xml),
            ("visio/pages/page1.xml", page1_xml),
        ]);
        let loaded = decode(&zip).unwrap();
        assert!(loaded.imported);
        assert_eq!(loaded.pages.len(), 1);
        let p = &loaded.pages[0];
        assert_eq!(p.name, "System Flow");
        assert_eq!(p.nodes.len(), 2);
        assert_eq!(p.nodes[0].kind, Kind::Terminal);
        assert_eq!(p.nodes[0].text, "Start");
        assert_eq!(p.nodes[0].fill, 0xe1edff);
        assert_eq!(p.nodes[1].kind, Kind::Decision);
        assert_eq!(p.nodes[1].text, "Valid?");
        assert_eq!(p.links.len(), 1);
        assert_eq!(p.links[0].text, "Check");
        assert!(p.links[0].start_arrow);
        assert!(p.links[0].arrow);
    }

    #[test]
    fn imports_legacy_visio_vdx_multipage_shapes_and_connectors() {
        let vdx = r##"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Pages>
    <Page ID="0" Name="Legacy Process">
      <PageSheet>
        <PageProps><PageWidth>11</PageWidth><PageHeight>8.5</PageHeight></PageProps>
      </PageSheet>
      <Shapes>
        <Shape ID="1" NameU="Terminator" Type="Shape">
          <XForm><PinX>2.0</PinX><PinY>6.5</PinY><Width>2.0</Width><Height>0.75</Height></XForm>
          <Fill><FillForegnd>#d9f5ea</FillForegnd></Fill>
          <Line><LineColor>#2b9b78</LineColor><LineWeight>0.025</LineWeight></Line>
          <Text>Receive Order</Text>
        </Shape>
        <Shape ID="2" NameU="Database" Type="Shape">
          <XForm><PinX>6.0</PinX><PinY>6.5</PinY><Width>1.8</Width><Height>1.0</Height></XForm>
          <Fill><FillForegnd>#e1edff</FillForegnd></Fill>
          <Text>ERP Store</Text>
        </Shape>
        <Shape ID="3" NameU="Dynamic connector" Type="Shape">
          <XForm1D><BeginX>3.0</BeginX><EndX>5.1</EndX></XForm1D>
          <Line><LinePattern>2</LinePattern><BeginArrow>0</BeginArrow><EndArrow>4</EndArrow></Line>
          <Text>Sync</Text>
        </Shape>
      </Shapes>
      <Connects>
        <Connect FromSheet="3" FromCell="BeginX" ToSheet="1"/>
        <Connect FromSheet="3" FromCell="EndX" ToSheet="2"/>
      </Connects>
    </Page>
    <Page ID="1" Name="Background" Background="1">
      <Shapes>
        <Shape ID="9" NameU="Process"><XForm><PinX>1</PinX><PinY>1</PinY></XForm><Text>BG</Text></Shape>
      </Shapes>
    </Page>
    <Page ID="2" NameU="Overview">
      <Shapes>
        <Shape ID="10" NameU="Cloud"><XForm><PinX>4.0</PinX><PinY>4.0</PinY></XForm><Text>Edge</Text></Shape>
      </Shapes>
    </Page>
  </Pages>
</VisioDocument>"##;

        let loaded = decode_vdx(vdx).expect("decode legacy .vdx");
        assert!(loaded.imported);
        assert_eq!(loaded.pages.len(), 2);
        let p0 = &loaded.pages[0];
        assert_eq!(p0.name, "Legacy Process");
        assert_eq!(p0.nodes.len(), 2);
        assert_eq!(p0.nodes[0].kind, Kind::Terminal);
        assert_eq!(p0.nodes[0].text, "Receive Order");
        assert_eq!(p0.nodes[0].fill, 0xd9f5ea);
        assert_eq!(p0.nodes[1].kind, Kind::Store);
        assert_eq!(p0.links.len(), 1);
        assert_eq!(p0.links[0].text, "Sync");
        assert!(p0.links[0].dashed);
        assert!(p0.links[0].arrow);
        assert!(!p0.links[0].start_arrow);

        let p1 = &loaded.pages[1];
        assert_eq!(p1.name, "Overview");
        assert_eq!(p1.nodes[0].kind, Kind::Cloud);
    }
}
