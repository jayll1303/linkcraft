use crate::{cloud, drawio::escape, model::*};
use eframe::egui::{pos2, Pos2, Rect};
use resvg::{tiny_skia, usvg};
use std::{collections::HashMap, fmt::Write, path::PathBuf};

pub fn font(bold: bool) -> Option<(String, Vec<u8>)> {
    let mut list = Vec::<(&str, PathBuf)>::new();
    if let Some(root) = std::env::var_os("WINDIR") {
        let f = PathBuf::from(root).join("Fonts");
        list.push((
            "Segoe UI",
            f.join(if bold { "segoeuib.ttf" } else { "segoeui.ttf" }),
        ));
        list.push((
            "Arial",
            f.join(if bold { "arialbd.ttf" } else { "arial.ttf" }),
        ));
    }
    list.push((
        "DejaVu Sans",
        PathBuf::from(if bold {
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
        } else {
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
        }),
    ));
    list.push((
        "Arial",
        PathBuf::from(if bold {
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf"
        } else {
            "/System/Library/Fonts/Supplemental/Arial.ttf"
        }),
    ));
    list.into_iter()
        .find_map(|(name, path)| std::fs::read(path).ok().map(|v| (name.into(), v)))
}

pub fn lines(n: &Node) -> Vec<String> {
    if n.label_hidden() {
        return vec![];
    }
    if n.look.nowrap {
        return n.text.split('\n').map(str::to_string).collect();
    }
    let ratio = match n.kind {
        Kind::Decision => 0.72,
        Kind::Triangle => 0.52,
        Kind::Data | Kind::Hexagon | Kind::Step => 0.78,
        _ => 0.92,
    };
    let ratio = if n.look.inset != [0.; 4] && ratio > 0.9 {
        // draw.io lets text use all the room its spacing leaves.
        1.
    } else {
        ratio
    };
    let eff_w = if n.below() || n.look.side != LabelSide::Inside {
        n.rect.width().max(115.)
    } else if n.label_spot().turned {
        n.rect.height() * ratio
    } else {
        (n.rect.width() - n.look.inset[0] - n.look.inset[2]) * ratio
    };
    let em = if n.look == Look::default() {
        0.51
    } else {
        0.47
    };
    let cap = ((eff_w / (n.size * em)) as usize).max(3);
    let mut result = Vec::new();
    for para in n.text.split('\n') {
        let mut current = String::new();
        for word in para.split(' ') {
            if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > cap {
                result.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ')
            }
            current.push_str(word);
        }
        result.push(current);
    }
    result
}
fn points(v: &[Pos2]) -> String {
    v.iter()
        .map(|p| format!("{:.2},{:.2}", p.x, p.y))
        .collect::<Vec<_>>()
        .join(" ")
}
fn text(s: &mut String, at: Pos2, lines: &[String], size: f32, bold: bool, color: u32) {
    for (i, line) in lines.iter().enumerate() {
        let y = at.y + (i as f32 - (lines.len() as f32 - 1.) * 0.5) * size * 1.22 + size * 0.34;
        writeln!(s,r##"<text x="{}" y="{}" font-size="{}" font-weight="{}" text-anchor="middle" fill="#{:06x}">{}</text>"##,at.x,y,size,if bold{700}else{400},color,escape(line)).unwrap();
    }
}
/// A shape's label where [`Node::label_spot`] puts it.
fn node_label(s: &mut String, n: &Node, color: u32) {
    let rows = lines(n);
    let spot = n.label_spot();
    let line_h = n.size * 1.22;
    let first = match spot.valign {
        Place::Middle => -(rows.len() as f32 - 1.) * 0.5 * line_h,
        Place::Start => line_h * 0.5,
        Place::End => -(rows.len() as f32 - 0.5) * line_h,
    } + n.size * 0.34;
    let anchor = match spot.align {
        Place::Middle => "middle",
        Place::Start => "start",
        Place::End => "end",
    };
    let mut extra = String::new();
    if n.look.italic {
        extra.push_str(r#" font-style="italic""#);
    }
    if spot.turned {
        write!(
            extra,
            r#" transform="rotate(-90 {} {})""#,
            spot.at.x, spot.at.y
        )
        .unwrap();
    }
    for (i, line) in rows.iter().enumerate() {
        writeln!(
            s,
            r##"<text x="{}" y="{}" font-size="{}" font-weight="{}" text-anchor="{anchor}" fill="#{color:06x}"{extra}>{}</text>"##,
            spot.at.x,
            spot.at.y + first + i as f32 * line_h,
            n.size,
            if n.bold { 700 } else { 400 },
            escape(line)
        )
        .unwrap();
    }
}
/// Rough area of a label outside its shape, or `None` when it is inside.
fn outside_label(n: &Node) -> Option<Rect> {
    let outside = n.below() || n.look.side != LabelSide::Inside || n.look.nowrap;
    if n.text.is_empty() || !outside {
        return None;
    }
    let rows = lines(n);
    let h = rows.len() as f32 * n.size * 1.22 + 4.;
    let longest = rows.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
    let mut w = longest * n.size * 0.6;
    if n.below() {
        w = w.max(n.rect.width().max(115.));
    }
    let spot = n.label_spot();
    let start = |at: f32, len: f32, a: Place| match a {
        Place::Middle => at - len / 2.,
        Place::Start => at,
        Place::End => at - len,
    };
    Some(Rect::from_min_size(
        pos2(
            start(spot.at.x, w, spot.align),
            start(spot.at.y, h, spot.valign),
        ),
        eframe::egui::vec2(w, h),
    ))
}
/// Extra marks drawn on top of a normal export, used by diagram diffs.
#[derive(Clone, Debug, Default)]
pub struct Decor {
    /// Outline drawn around a node: (`data-diff` tag, colour).
    pub node_marks: HashMap<Id, (&'static str, u32)>,
    /// Colour override for a link: (`data-diff` tag, colour).
    pub link_marks: HashMap<Id, (&'static str, u32)>,
    /// Shapes that no longer exist, drawn dashed in `ghost_color`.
    pub ghost_nodes: Vec<Node>,
    /// Connector paths that no longer exist, drawn dashed in `ghost_color`.
    pub ghost_links: Vec<Vec<Pos2>>,
    pub ghost_color: u32,
    /// Colour swatch and caption rows for a legend in the top-left corner.
    pub legend: Vec<(u32, String)>,
}

/// Class / entity with members: dividers, centred title, left-aligned members.
fn draw_class(s: &mut String, n: &Node, cl: &ClassLayout) {
    for y in &cl.dividers {
        writeln!(
            s,
            r##"<line x1="{}" y1="{y}" x2="{}" y2="{y}" stroke="#{:06x}" stroke-width="{}"/>"##,
            n.rect.min.x, n.rect.max.x, n.stroke, n.width
        )
        .unwrap();
    }
    let title_mid = pos2(n.rect.center().x, n.rect.min.y + cl.header_h * 0.5);
    text(s, title_mid, &cl.title, n.size, true, n.ink);
    let x = n.rect.min.x + 10.;
    let mut y = n.rect.min.y + cl.header_h + 4. + cl.line_h * 0.75;
    for (i, group) in [&cl.attrs, &cl.methods].iter().enumerate() {
        if i == 1 {
            y = cl.dividers.get(1).copied().unwrap_or(y) + 4. + cl.line_h * 0.75;
        }
        for line in group.iter() {
            writeln!(
                s,
                r##"<text x="{x}" y="{y}" font-size="{}" fill="#{:06x}">{}</text>"##,
                n.size * 0.9,
                n.ink,
                escape(line)
            )
            .unwrap();
            y += cl.line_h;
        }
    }
}
pub fn svg(page: &Sheet) -> Result<String, String> {
    svg_decorated(page, &Decor::default())
}

/// [`svg`] plus the highlights, ghosts and legend in `decor`.
pub fn svg_decorated(page: &Sheet, decor: &Decor) -> Result<String, String> {
    if page.nodes.is_empty() && page.links.is_empty() && decor.ghost_nodes.is_empty() {
        return Err("Add at least one shape before exporting.".into());
    }
    let mut bounds = page
        .nodes
        .iter()
        .chain(&decor.ghost_nodes)
        .fold(Rect::NOTHING, |b, n| b.union(n.rect.expand(6.)));
    for p in decor.ghost_links.iter().flatten() {
        bounds.extend_with(*p);
    }
    for n in &page.nodes {
        if let Some(r) = outside_label(n) {
            bounds = bounds.union(r);
        }
    }
    for l in page
        .links
        .iter()
        .filter(|l| l.ends != [End::Auto; 2] || !l.waypoints.is_empty())
    {
        for p in l.path(page) {
            bounds.extend_with(p);
        }
    }
    let mut labels = vec![];
    for e in &page.links {
        if e.text.is_empty() {
            continue;
        }
        let path = e.path(page);
        if path.len() < 2 {
            continue;
        }
        let middle = e.label_point(&path);
        let lines: Vec<_> = e.text.lines().map(|s| s.to_string()).collect();
        let width =
            lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * e.font.size * 0.572
                + 14.;
        let rect = Rect::from_center_size(
            middle,
            eframe::egui::vec2(width, lines.len() as f32 * e.font.size * 1.22 + 4.),
        );
        bounds = bounds.union(rect);
        labels.push((rect, lines, e.font));
    }
    let mut b = bounds.expand(34.);
    let legend_h = if decor.legend.is_empty() {
        0.
    } else {
        decor.legend.len() as f32 * 22. + 16.
    };
    if legend_h > 0. {
        b.min.y -= legend_h + 8.;
        b.max.x = b.max.x.max(b.min.x + 190.);
    }
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {} {}" font-family="Segoe UI, Arial, DejaVu Sans, sans-serif" stroke-linejoin="round" stroke-linecap="round">
<rect x="{}" y="{}" width="{}" height="{}" fill="#ffffff"/>
"##,
        b.width().ceil(),
        b.height().ceil(),
        b.min.x,
        b.min.y,
        b.width(),
        b.height(),
        b.min.x,
        b.min.y,
        b.width(),
        b.height()
    );
    // `ghost` draws a removed shape: no fill, dashed outline, faded text.
    let draw_node = |s: &mut String, n: &Node, ghost: Option<u32>| {
        let (fill, stroke, ink, extra) = match ghost {
            Some(c) => (
                "none".to_string(),
                c,
                c,
                r#" stroke-dasharray="7 5" opacity="0.75" data-diff="removed""#,
            ),
            None => (
                n.body_fill().map_or("none".into(), |c| format!("#{c:06x}")),
                n.stroke,
                n.ink,
                if n.look.dashed {
                    r#" stroke-dasharray="6 5""#
                } else {
                    ""
                },
            ),
        };
        let stroked = ghost.is_some() || !n.look.no_stroke;
        let paint = |c: u32| {
            if stroked {
                format!("#{c:06x}")
            } else {
                "none".into()
            }
        };
        if n.kind != Kind::Text || ghost.is_some() {
            if n.outlined() || ghost.is_some() {
                let sides = n.sides().filter(|_| ghost.is_none());
                writeln!(
                    s,
                    r##"<polygon points="{}" fill="{}" stroke="{}" stroke-width="{}"{}/>"##,
                    points(&n.outline()),
                    fill,
                    if sides.is_some() {
                        "none".into()
                    } else {
                        paint(stroke)
                    },
                    n.width.max(if ghost.is_some() { 2. } else { 0. }),
                    extra
                )
                .unwrap();
                for side in sides.into_iter().flatten() {
                    writeln!(
                        s,
                        r##"<polyline points="{}" fill="none" stroke="{}" stroke-width="{}"{}/>"##,
                        points(&side),
                        paint(stroke),
                        n.width,
                        extra
                    )
                    .unwrap();
                }
            }
            if let Some(b) = n.band().filter(|_| ghost.is_none() && !n.look.no_fill) {
                writeln!(
                    s,
                    r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#{:06x}" stroke="{}" stroke-width="{}"/>"##,
                    b.min.x,
                    b.min.y,
                    b.width(),
                    b.height(),
                    n.fill,
                    paint(stroke),
                    n.width
                )
                .unwrap();
            }
            for pts in n
                .details()
                .into_iter()
                .filter(|_| class_layout(n).is_none())
            {
                writeln!(
                    s,
                    r##"<polyline points="{}" fill="none" stroke="{}" stroke-width="{}"{}/>"##,
                    points(&pts),
                    paint(stroke),
                    n.width,
                    if ghost.is_some() {
                        r#" stroke-dasharray="7 5" opacity="0.75""#
                    } else if n.look.dashed && n.kind == Kind::Line {
                        r#" stroke-dasharray="6 5""#
                    } else {
                        ""
                    }
                )
                .unwrap();
            }
        }
        if let Some(cl) = class_layout(n) {
            let painted = Node {
                stroke,
                ink,
                ..n.clone()
            };
            draw_class(s, &painted, &cl);
        } else {
            if let Some((letters, c, size)) = cloud::badge(n).filter(|_| ghost.is_none()) {
                text(s, n.rect.center(), &[letters], size, true, c);
            }
            node_label(s, n, ink);
        }
        if let Some(&(tag, c)) = decor.node_marks.get(&n.id).filter(|_| ghost.is_none()) {
            let r = n.rect.expand(5.);
            writeln!(
                s,
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="6" fill="none" stroke="#{:06x}" stroke-width="3" data-diff="{}"/>"##,
                r.min.x, r.min.y, r.width(), r.height(), c, tag
            )
            .unwrap();
        }
    };
    for layer in [0, 1] {
        for n in page.nodes.iter().filter(|n| n.kind.layer() == layer) {
            draw_node(&mut s, n, None);
        }
    }
    for e in &page.links {
        let pts = e.path(page);
        if pts.len() < 2 {
            continue;
        }
        let mark = decor.link_marks.get(&e.id);
        let color = mark.map_or(e.color, |m| m.1);
        writeln!(
            s,
            r##"<polyline points="{}" fill="none" stroke="#{:06x}" stroke-width="{}" {}{}/>"##,
            points(&pts),
            color,
            if mark.is_some() {
                e.width + 1.2
            } else {
                e.width
            },
            if e.dashed {
                r#"stroke-dasharray="6 6""#
            } else {
                ""
            },
            mark.map(|m| format!(r#" data-diff="{}""#, m.0))
                .unwrap_or_default()
        )
        .unwrap();
        let e = &Link { color, ..e.clone() };
        let n = pts.len();
        let ends = [(pts[0], pts[1]), (pts[n - 1], pts[n - 2])];
        for (i, &(tip, from)) in ends.iter().enumerate() {
            let on = if i == 0 { e.start_arrow } else { e.arrow };
            if e.heads[i] == Head::Auto {
                if on {
                    let tri = if i == 0 { start_head(&pts) } else { head(&pts) };
                    writeln!(
                        s,
                        r##"<polygon fill="#{:06x}" points="{}"/>"##,
                        e.color,
                        points(&tri)
                    )
                    .unwrap();
                }
            } else {
                for part in head_marks(e.heads[i], tip, from) {
                    let fill = match part.fill {
                        Some(true) => format!("#{:06x}", e.color),
                        Some(false) => "#ffffff".into(),
                        None => "none".into(),
                    };
                    writeln!(
                        s,
                        r##"<{} points="{}" fill="{}" stroke="#{:06x}" stroke-width="{}"/>"##,
                        if part.closed { "polygon" } else { "polyline" },
                        points(&part.pts),
                        fill,
                        e.color,
                        e.width
                    )
                    .unwrap();
                }
            }
            let label = e.end_labels[i].trim();
            if !label.is_empty() {
                let at = end_label_at(tip, from);
                writeln!(
                    s,
                    r##"<text x="{}" y="{}" font-size="12" text-anchor="middle" fill="#{:06x}">{}</text>"##,
                    at.x,
                    at.y + 4.,
                    e.color,
                    escape(label)
                )
                .unwrap();
            }
        }
    }
    for (r, lines, font) in labels {
        writeln!(
            s,
            r##"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="#ffffff"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height()
        )
        .unwrap();
        text(&mut s, r.center(), &lines, font.size, font.bold, font.ink);
    }
    for n in page.nodes.iter().filter(|n| n.kind.layer() == 2) {
        draw_node(&mut s, n, None);
    }
    // Removed items go on top, unfilled, so they stay visible where something new now sits.
    for n in &decor.ghost_nodes {
        draw_node(&mut s, n, Some(decor.ghost_color));
    }
    for pts in &decor.ghost_links {
        writeln!(
            s,
            r##"<polyline points="{}" fill="none" stroke="#{:06x}" stroke-width="2.5" stroke-dasharray="7 5" opacity="0.75" data-diff="removed"/>"##,
            points(pts),
            decor.ghost_color
        )
        .unwrap();
        writeln!(
            s,
            r##"<polygon fill="#{:06x}" opacity="0.75" points="{}"/>"##,
            decor.ghost_color,
            points(&head(pts))
        )
        .unwrap();
    }
    if legend_h > 0. {
        let (x, y) = (b.min.x + 10., b.min.y + 10.);
        writeln!(
            s,
            r##"<rect x="{x}" y="{y}" width="170" height="{}" rx="6" fill="#ffffff" stroke="#d0d7de"/>"##,
            legend_h - 4.
        )
        .unwrap();
        for (i, (c, caption)) in decor.legend.iter().enumerate() {
            let ry = y + 10. + i as f32 * 22.;
            writeln!(
                s,
                r##"<rect x="{}" y="{ry}" width="14" height="14" rx="3" fill="none" stroke="#{c:06x}" stroke-width="3"/>"##,
                x + 10.
            )
            .unwrap();
            writeln!(
                s,
                r##"<text x="{}" y="{}" font-size="13" fill="#1f2328">{}</text>"##,
                x + 32.,
                ry + 12.,
                escape(caption)
            )
            .unwrap();
        }
    }
    s.push_str("</svg>");
    Ok(s)
}
fn load_embedded_fonts(options: &mut usvg::Options) -> bool {
    let defs = eframe::egui::FontDefinitions::default();
    let mut loaded_family = None;
    for (name, data) in defs.font_data {
        let bytes = data.font.to_vec();
        let before = options.fontdb.faces().count();
        options.fontdb_mut().load_font_data(bytes);
        if loaded_family.is_none() && options.fontdb.faces().count() > before {
            if let Some(face) = options.fontdb.faces().nth(before) {
                if let Some((fam, _)) = face.families.first() {
                    if name.contains("Ubuntu") || name.contains("Noto") {
                        loaded_family = Some(fam.clone());
                    }
                }
            }
        }
    }
    if let Some(fam) = loaded_family.or_else(|| {
        options
            .fontdb
            .faces()
            .next()
            .and_then(|f| f.families.first().map(|(s, _)| s.clone()))
    }) {
        options.font_family = fam.clone();
        options.fontdb_mut().set_sans_serif_family(fam);
        true
    } else {
        false
    }
}

fn render_pixmap(svg: &str) -> Result<(tiny_skia::Pixmap, u32, u32), String> {
    let mut options = usvg::Options::default();
    let mut has_font = false;
    for b in [false, true] {
        if let Some((name, data)) = font(b) {
            options.font_family = name.clone();
            options.fontdb_mut().load_font_data(data);
            options.fontdb_mut().set_sans_serif_family(name);
            has_font = true;
        }
    }
    if !has_font && !load_embedded_fonts(&mut options) {
        return Err("No fonts available for rendering.".into());
    }
    let tree = usvg::Tree::from_str(svg, &options).map_err(|e| e.to_string())?;
    let size = tree.size().to_int_size();
    let (w, h) = (size.width(), size.height());
    if w > 8192 || h > 8192 || w as u64 * h as u64 > 10_000_000 {
        return Err("This image is too large for a 2× raster export. Try SVG.".into());
    }
    let mut image =
        tiny_skia::Pixmap::new(2 * w, 2 * h).ok_or("Unable to allocate export bitmap.")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(2., 2.),
        &mut image.as_mut(),
    );
    Ok((image, w, h))
}

pub fn png(svg: &str) -> Result<Vec<u8>, String> {
    let (image, _, _) = render_pixmap(svg)?;
    image.encode_png().map_err(|e| e.to_string())
}

pub fn pdf(svg: &str) -> Result<Vec<u8>, String> {
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write as _;

    let (image, w_pt, h_pt) = render_pixmap(svg)?;
    let (pw, ph) = (image.width(), image.height());
    let mut rgb = Vec::with_capacity((pw * ph * 3) as usize);
    for px in image.pixels() {
        // Composite premultiplied RGBA over opaque white background.
        let a = px.alpha() as u16;
        let inv = 255 - a;
        rgb.push((px.red() as u16 + inv).min(255) as u8);
        rgb.push((px.green() as u16 + inv).min(255) as u8);
        rgb.push((px.blue() as u16 + inv).min(255) as u8);
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&rgb).map_err(|e| e.to_string())?;
    let compressed = enc.finish().map_err(|e| e.to_string())?;

    let content = format!("q\n{w_pt} 0 0 {h_pt} 0 0 cm\n/Im0 Do\nQ\n");
    let mut out = Vec::with_capacity(compressed.len() + 1024);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = vec![0usize; 6];
    let push_obj = |buf: &mut Vec<u8>, offsets: &mut [usize], id: usize, body: &[u8]| {
        offsets[id] = buf.len();
        buf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    };

    push_obj(
        &mut out,
        &mut offsets,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
    );
    push_obj(
        &mut out,
        &mut offsets,
        2,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    );
    push_obj(
        &mut out,
        &mut offsets,
        3,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt} {h_pt}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
        )
        .as_bytes(),
    );

    offsets[4] = out.len();
    out.extend_from_slice(
        format!(
            "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {pw} /Height {ph} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
            compressed.len()
        )
        .as_bytes(),
    );
    out.extend_from_slice(&compressed);
    out.extend_from_slice(b"\nendstream\nendobj\n");

    push_obj(
        &mut out,
        &mut offsets,
        5,
        format!(
            "<< /Length {} >>\nstream\n{content}endstream",
            content.len()
        )
        .as_bytes(),
    );

    let xref_pos = out.len();
    out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for off in &offsets[1..6] {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n").as_bytes(),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_has_text_and_graphics() {
        let mut doc = Sheet::demo();
        doc.nodes[0].text = "Soạn & gửi".into();
        let out = svg(&doc).unwrap();
        assert!(out.contains("Soạn &amp; gửi"));
        assert!(out.contains("polyline"));
        let bytes = png(&out).unwrap();
        let image = tiny_skia::Pixmap::decode_png(&bytes).unwrap();
        assert!(image.width() > 1200);
        assert!(image.pixels().iter().filter(|p| p.red() < 110).count() > 1000);
        let pdf_bytes = pdf(&out).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4\n"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        assert!(svg(&Sheet::blank("Blank")).is_err());
    }
    #[test]
    fn embedded_font_fallback_loads_without_os_fonts() {
        let mut options = usvg::Options::default();
        assert!(load_embedded_fonts(&mut options));
        assert!(options.fontdb.faces().count() > 0);
    }
}
