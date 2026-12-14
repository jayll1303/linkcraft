use super::*;
use widgets::*;

const RULER: f32 = 22.;

impl Editor {
    fn page_rect(&self) -> Rect {
        let base = Rect::from_min_size(pos2(-100., -20.), vec2(900., 530.));
        let bounds = self.sheet().bounds();
        if !bounds.is_finite() {
            return base;
        }
        let padded = bounds.expand(36.);
        if !padded.intersects(base) {
            Rect::from_center_size(padded.center(), base.size().max(padded.size()))
        } else {
            base.union(padded)
        }
    }
    pub(super) fn viewport(&mut self, outer: Rect) -> Rect {
        let offset = if self.rulers {
            Vec2::splat(RULER)
        } else {
            Vec2::ZERO
        };
        let r = Rect::from_min_max(outer.min + offset, outer.max);
        if self.fit || (self.follow_page && self.last_view.size() != r.size()) {
            let page = self.page_rect();
            self.zoom = ((r.width() - 36.) / page.width())
                .min((r.height() - 32.) / page.height())
                .clamp(0.1, 4.);
            self.pan = -page.center().to_vec2() * self.zoom;
            self.fit = false;
            self.follow_page = true;
        }
        self.last_view = r;
        r
    }
    pub(super) fn paper(&self, ui: &Ui, outer: Rect) {
        let r = self.last_view;
        let p = ui.painter_at(r);
        p.rect_filled(r, 0., rgb(0xe8ebef));
        let page = self.page_rect();
        let paper = Rect::from_min_max(self.screen(page.min), self.screen(page.max));
        for d in [4., 2., 1.] {
            p.rect_filled(
                paper.expand(d).translate(vec2(0., 1.5)),
                1.,
                Color32::from_black_alpha(11),
            );
        }
        p.rect(
            paper,
            0.,
            Color32::WHITE,
            Stroke::new(1_f32, rgb(0xbfc7d2)),
            StrokeKind::Outside,
        );
        let mut step = 10.;
        while step * self.zoom < 8.5 {
            step *= 2.;
        }
        let gap = step * self.zoom;
        let rule = ui.painter_at(outer);
        if self.rulers {
            rule.rect_filled(
                Rect::from_min_max(outer.min, pos2(outer.right(), r.top())),
                0.,
                rgb(0xfafbfd),
            );
            rule.rect_filled(
                Rect::from_min_max(outer.min, pos2(r.left(), outer.bottom())),
                0.,
                rgb(0xfafbfd),
            );
            rule.hline(
                outer.x_range(),
                r.top() - 0.5,
                Stroke::new(1_f32, rgb(0xc5cdd7)),
            );
            rule.vline(
                r.left() - 0.5,
                outer.y_range(),
                Stroke::new(1_f32, rgb(0xc5cdd7)),
            );
        }
        let clip = paper.intersect(r);
        let origin = self.screen(pos2(-100., -20.));
        for vertical in [true, false] {
            let (start, end, zero) = if vertical {
                (r.left(), r.right(), origin.x)
            } else {
                (r.top(), r.bottom(), origin.y)
            };
            let first = ((start - zero) / gap).ceil() as i32;
            for i in 0..=((end - start) / gap).ceil() as i32 {
                let idx = first + i;
                let v = zero + (idx as f32) * gap;
                let major = idx % 5 == 0;
                if self.grid && clip.is_positive() {
                    let stroke = Stroke::new(1_f32, rgb(if major { 0xe8edf3 } else { 0xf5f7fa }));
                    if vertical && clip.x_range().contains(v) {
                        p.vline(v, clip.y_range(), stroke);
                    }
                    if !vertical && clip.y_range().contains(v) {
                        p.hline(clip.x_range(), v, stroke);
                    }
                }
                if self.rulers && v > start + 4. && v < end {
                    let tick = if major { 7. } else { 3.5 };
                    let stroke = Stroke::new(1_f32, rgb(0x93a1b2));
                    let point = if vertical {
                        rule.vline(v, r.top() - tick..=r.top(), stroke);
                        pos2(v, r.top() - 14.)
                    } else {
                        rule.hline(r.left() - tick..=r.left(), v, stroke);
                        pos2(r.left() - 13., v)
                    };
                    if major {
                        rule.text(
                            point,
                            Align2::CENTER_CENTER,
                            format!("{:.0}", idx as f32 * step / 50.),
                            font(10., false),
                            rgb(MUTED),
                        );
                    }
                }
            }
        }
    }
}
