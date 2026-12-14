use crate::{drawio::escape, model::*};
use eframe::egui::{Pos2, Rect};
use resvg::{tiny_skia, usvg};
use std::{fmt::Write, path::PathBuf};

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
    let ratio = match n.kind {
        Kind::Decision => 0.72,
        Kind::Triangle => 0.52,
        Kind::Data | Kind::Hexagon | Kind::Step => 0.78,
        _ => 0.92,
    };
    let cap = ((n.rect.width() * ratio / (n.size * 0.51)) as usize).max(3);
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
pub fn svg(page: &Sheet) -> Result<String, String> {
    if page.nodes.is_empty() {
        return Err("Add at least one shape before exporting.".into());
    }
    let mut bounds = page.bounds();
    let mut labels = vec![];
    for e in &page.links {
        if e.text.is_empty() {
            continue;
        }
        let path = e.path(page);
        if path.len() < 2 {
            continue;
        }
        let middle = midpoint(&path);
        let lines: Vec<_> = e.text.lines().map(|s| s.to_string()).collect();
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * 8. + 14.;
        let rect = Rect::from_center_size(
            middle,
            eframe::egui::vec2(width, lines.len() as f32 * 17. + 4.),
        );
        bounds = bounds.union(rect);
        labels.push((rect, lines));
    }
    let b = bounds.expand(34.);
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
    for e in &page.links {
        let pts = e.path(page);
        if pts.len() < 2 {
            continue;
        }
        writeln!(
            s,
            r##"<polyline points="{}" fill="none" stroke="#{:06x}" stroke-width="{}" {}/>"##,
            points(&pts),
            e.color,
            e.width,
            if e.dashed {
                r#"stroke-dasharray="6 6""#
            } else {
                ""
            }
        )
        .unwrap();
        if e.start_arrow {
            writeln!(
                s,
                r##"<polygon fill="#{:06x}" points="{}"/>"##,
                e.color,
                points(&start_head(&pts))
            )
            .unwrap();
        }
        if e.arrow {
            writeln!(
                s,
                r##"<polygon fill="#{:06x}" points="{}"/>"##,
                e.color,
                points(&head(&pts))
            )
            .unwrap();
        }
    }
    for (r, lines) in labels {
        writeln!(
            s,
            r##"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="#ffffff"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height()
        )
        .unwrap();
        text(&mut s, r.center(), &lines, 14., true, INK);
    }
    for n in &page.nodes {
        if n.kind != Kind::Text {
            writeln!(
                s,
                r##"<polygon points="{}" fill="#{:06x}" stroke="#{:06x}" stroke-width="{}"/>"##,
                points(&n.kind.outline(n.rect)),
                n.fill,
                n.stroke,
                n.width
            )
            .unwrap();
            for pts in n.kind.details(n.rect) {
                writeln!(
                    s,
                    r##"<polyline points="{}" fill="none" stroke="#{:06x}" stroke-width="{}"/>"##,
                    points(&pts),
                    n.stroke,
                    n.width
                )
                .unwrap();
            }
        }
        text(
            &mut s,
            n.kind.text_center(n.rect),
            &lines(n),
            n.size,
            n.bold,
            n.ink,
        );
    }
    s.push_str("</svg>");
    Ok(s)
}
pub fn png(svg: &str) -> Result<Vec<u8>, String> {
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
    if !has_font {
        return Err("Install Segoe UI, Arial or DejaVu Sans to export PNG.".into());
    }
    let tree = usvg::Tree::from_str(svg, &options).map_err(|e| e.to_string())?;
    let size = tree.size().to_int_size();
    let (w, h) = (size.width(), size.height());
    if w > 8192 || h > 8192 || w as u64 * h as u64 > 10_000_000 {
        return Err("This image is too large for a 2× PNG. Try SVG.".into());
    }
    let mut image =
        tiny_skia::Pixmap::new(2 * w, 2 * h).ok_or("Unable to allocate export bitmap.")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(2., 2.),
        &mut image.as_mut(),
    );
    image.encode_png().map_err(|e| e.to_string())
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
        assert!(svg(&Sheet::blank("Blank")).is_err());
    }
}
