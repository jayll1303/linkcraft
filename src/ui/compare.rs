//! What changed since another version of the diagram, drawn on the canvas.
//!
//! The comparison and its colours are those of `linkcraft diff`: this module only
//! picks the page to compare with and draws the marks. Nothing here is saved,
//! exported or undone.

use super::*;
use export::Decor;
use linkcraft::diff;
use widgets::*;

pub(super) struct Compare {
    /// File name of the other version.
    pub name: String,
    pages: Vec<Sheet>,
    /// The page last compared, as it was then, and the marks for it.
    seen: Option<(usize, Sheet, Decor)>,
}

impl Compare {
    pub fn new(name: String, pages: Vec<Sheet>) -> Self {
        Self {
            name,
            pages,
            seen: None,
        }
    }
    /// Compare again if the page or the diagram on it is not the one seen last.
    /// Page 2 is compared with page 2, as `linkcraft diff --page 1` does.
    pub fn sync(&mut self, page: usize, now: &Sheet) {
        if (self.seen.as_ref()).is_some_and(|(p, sheet, _)| *p == page && sheet == now) {
            return;
        }
        let blank = Sheet::blank("");
        let old = self.pages.get(page).unwrap_or(&blank);
        let marks = diff::decor(old, &diff::diff(old, now));
        self.seen = Some((page, now.clone(), marks));
    }
    pub fn marks(&self) -> Option<&Decor> {
        self.seen.as_ref().map(|(_, _, marks)| marks)
    }
    /// The space taken by what is no longer in the diagram.
    pub fn bounds(&self) -> Rect {
        let Some(marks) = self.marks() else {
            return Rect::NOTHING;
        };
        let nodes = (marks.ghost_nodes.iter()).fold(Rect::NOTHING, |b, n| b.union(n.rect));
        (marks.ghost_links.iter().flatten()).fold(nodes, |mut b, p| {
            b.extend_with(*p);
            b
        })
    }
}

/// Outline the shapes that are new or changed, and draw the removed ones where
/// they were.
pub(super) fn draw(p: &Painter, sheet: &Sheet, marks: &Decor, at: impl Fn(Pos2) -> Pos2, z: f32) {
    let place = |r: Rect| Rect::from_min_max(at(r.min), at(r.max));
    for n in &sheet.nodes {
        if let Some((_, color)) = marks.node_marks.get(&n.id) {
            p.rect_stroke(
                place(n.rect.expand(5.)),
                6. * z,
                Stroke::new((3. * z).max(2.), rgb(*color)),
                StrokeKind::Middle,
            );
        }
    }
    let red = rgb(marks.ghost_color).gamma_multiply(0.75);
    let line = |pts: Vec<Pos2>, width: f32| {
        let pts: Vec<Pos2> = pts.into_iter().map(&at).collect();
        let stroke = Stroke::new((width * z).max(1.5), red);
        p.extend(Shape::dashed_line(&pts, stroke, 7., 5.));
    };
    for n in &marks.ghost_nodes {
        let mut outline = n.outline();
        outline.extend(outline.first().copied());
        line(outline, n.width.max(2.));
        let mut label = n.clone();
        label.ink = marks.ghost_color;
        if let Some(class) = class_layout(n) {
            let (x0, x1) = (n.rect.left(), n.rect.right());
            for y in &class.dividers {
                line(vec![pos2(x0, *y), pos2(x1, *y)], n.width);
            }
            draw_class_text(p, &label, &class, place(n.rect), z);
            continue;
        }
        for pts in n.details() {
            line(pts, n.width);
        }
        let text = export::lines(n).join("\n");
        draw_label(p, &label, &text, at(n.label_spot().at), z);
    }
    for pts in &marks.ghost_links {
        line(pts.clone(), 2.5);
        let tip = head(pts).iter().map(|q| at(*q)).collect();
        p.add(Shape::convex_polygon(tip, red, Stroke::NONE));
    }
}

/// Height of the bar above the canvas while comparing.
pub(super) const BAR: f32 = 30.;

/// What is compared and what the colours mean, in `bar`.
pub(super) fn legend(p: &Painter, bar: Rect, name: &str, marks: &Decor) {
    p.rect_filled(bar, 0., Color32::WHITE);
    p.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1_f32, rgb(BORDER)),
    );
    let same = marks.node_marks.is_empty()
        && marks.link_marks.is_empty()
        && marks.ghost_nodes.is_empty()
        && marks.ghost_links.is_empty();
    let mut x = bar.right() - 12.;
    if same {
        let text = "No differences on this page";
        let at = pos2(x, bar.center().y);
        let drawn = p.text(at, Align2::RIGHT_CENTER, text, font(12., false), rgb(MUTED));
        x = drawn.left() - 16.;
    } else {
        for (color, caption) in marks.legend.iter().rev() {
            let at = pos2(x, bar.center().y);
            let drawn = p.text(
                at,
                Align2::RIGHT_CENTER,
                caption,
                font(12., false),
                rgb(INK),
            );
            p.rect_stroke(
                Rect::from_center_size(pos2(drawn.left() - 13., at.y), Vec2::splat(12.)),
                3.,
                Stroke::new(2.5_f32, rgb(*color)),
                StrokeKind::Middle,
            );
            x = drawn.left() - 34.;
        }
    }
    let left = bar.left() + 12.;
    let mut title = text::LayoutJob::simple_singleline(
        format!("Compared with {name}"),
        font(12.5, true),
        rgb(INK),
    );
    title.wrap = text::TextWrapping::truncate_at_width((x - left).max(0.));
    let title = p.layout_job(title);
    let top = bar.center().y - title.size().y * 0.5;
    p.galley(pos2(left, top), title, rgb(INK));
}

impl Editor {
    pub(super) fn sync_compare(&mut self) {
        if let Some(c) = &mut self.compare {
            let page = self.book.active;
            c.sync(page, &self.book.pages[page]);
        }
    }
    /// Mark what changed since `pages`, read from the file `name`.
    pub(super) fn compare_with(&mut self, ctx: &Context, name: String, pages: Vec<Sheet>) {
        self.compare = Some(Compare::new(name, pages));
        self.sync_compare();
        self.fit = true;
        self.hint(ctx, "Comparing. Use View > Compare again to stop");
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn compare_file(&mut self, ctx: &Context, path: &Path) {
        match Self::load_path(path, None) {
            Ok((doc, _)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.compare_with(ctx, name.into_owned(), doc.pages)
            }
            Err(e) => message("Couldn't compare", e),
        }
    }
    /// Ask for the version to compare with, or stop comparing.
    pub(super) fn toggle_compare(&mut self, ctx: &Context) {
        if self.compare.take().is_some() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = Self::pick_diagram() {
            self.compare_file(ctx, &path)
        }
        #[cfg(target_arch = "wasm32")]
        platform::trigger_web_file_open(self.compare_inbox.clone(), ctx.clone());
    }
}
