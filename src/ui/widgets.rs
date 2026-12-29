use super::*;
pub const ACC: u32 = 0x185abd;
pub const VISIO_BLUE: u32 = 0x3955a3;
pub const VISIO_GREEN: u32 = 0x107c10;
pub const WASH: u32 = 0xe8f1fb;
pub const WASH_ACTIVE: u32 = 0xcfe4fa;
pub const CHROME: u32 = 0xf3f2f1;
pub const CHROME_HOVER: u32 = 0xe1dfdd;
pub const CANVAS_BG: u32 = 0xe6e6e6;
pub const BORDER: u32 = 0xd2d0ce;
pub const BORDER_SUBTLE: u32 = 0xe1dfdd;
pub const MUTED: u32 = 0x605e5c;
pub const SOFT: u32 = 0xfaf9f8;
pub const WHITE: u32 = 0xffffff;
pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(
        size,
        if bold {
            FontFamily::Name("semibold".into())
        } else {
            FontFamily::Proportional
        },
    )
}
pub fn rich(v: impl Into<String>, size: f32, bold: bool, color: u32) -> RichText {
    RichText::new(v).font(font(size, bold)).color(rgb(color))
}
pub fn setup(ctx: &Context) {
    ctx.set_visuals(Visuals::light());
    let mut defs = FontDefinitions::default();
    let mut fallback = defs.families[&FontFamily::Proportional].clone();
    let mut heavy = fallback.clone();
    for (b, fonts) in [(true, &mut heavy), (false, &mut fallback)] {
        if let Some((_, data)) = export::font(b) {
            let name = format!("interface-{b}");
            defs.font_data
                .insert(name.clone(), FontData::from_owned(data).into());
            fonts.insert(0, name);
        }
    }
    defs.families
        .insert(FontFamily::Name("semibold".into()), heavy);
    defs.families.insert(FontFamily::Proportional, fallback);
    ctx.set_fonts(defs);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(6., 6.);
        s.spacing.button_padding = vec2(9., 5.);
        s.spacing.interact_size.y = 26.;
        s.visuals.override_text_color = Some(rgb(INK));
        s.visuals.panel_fill = rgb(CHROME);
        s.visuals.window_fill = Color32::WHITE;
        s.visuals.extreme_bg_color = Color32::WHITE;
        s.visuals.selection.bg_fill = rgb(WASH_ACTIVE);
        s.visuals.selection.stroke.color = rgb(ACC);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, rgb(BORDER_SUBTLE));
        s.visuals.widgets.inactive.bg_fill = rgb(SOFT);
        s.visuals.widgets.inactive.weak_bg_fill = rgb(SOFT);
        s.visuals.widgets.hovered.weak_bg_fill = rgb(WASH);
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, rgb(ACC));
        s.visuals.widgets.active.bg_stroke = Stroke::new(1_f32, rgb(ACC));
        for (key, size) in [
            (TextStyle::Body, 13.5),
            (TextStyle::Button, 13.5),
            (TextStyle::Small, 11.5),
            (TextStyle::Heading, 17.),
        ] {
            s.text_styles.insert(key, font(size, false));
        }
    });
}
#[cfg(not(target_arch = "wasm32"))]
const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icons/linkcraft-512.png");

#[cfg(not(target_arch = "wasm32"))]
pub fn app_icon() -> IconData {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(APP_ICON_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    if let Ok(mut reader) = decoder.read_info() {
        let mut buf = vec![0; reader.output_buffer_size()];
        if let Ok(info) = reader.next_frame(&mut buf) {
            let bytes = &buf[..info.buffer_size()];
            let rgba = match info.color_type {
                png::ColorType::Rgba => bytes.to_vec(),
                png::ColorType::Rgb => bytes
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|c| [c[0], c[1], c[2], 255])
                    .collect(),
                _ => Vec::new(),
            };
            if rgba.len() == (info.width * info.height * 4) as usize {
                return IconData {
                    rgba,
                    width: info.width,
                    height: info.height,
                };
            }
        }
    }
    IconData {
        rgba: vec![0, 0, 0, 0],
        width: 1,
        height: 1,
    }
}

pub fn draw_shape(p: &Painter, k: Kind, r: Rect, fill: Color32, stroke: Stroke) {
    draw_shape_in(p, k, r, |at| at, fill, stroke);
}
/// Draw a shape from its size on the page, so parts with a fixed height (such as
/// a life line's head) scale with the zoom like everything else.
pub fn draw_shape_in(
    p: &Painter,
    k: Kind,
    r: Rect,
    to_screen: impl Fn(Pos2) -> Pos2,
    fill: Color32,
    stroke: Stroke,
) {
    let map = |pts: Vec<Pos2>| pts.into_iter().map(&to_screen).collect::<Vec<_>>();
    // A block section is only a divider line.
    if !matches!(k, Kind::Section | Kind::Line) {
        p.add(Shape::convex_polygon(map(k.outline(r)), fill, stroke));
    }
    for row in k.details(r) {
        p.add(Shape::line(map(row), stroke));
    }
}
/// Draw a shape on the page with its own styling. Parts are measured on the page
/// and then mapped, so a fixed-size title band scales with the zoom.
pub fn draw_node_shape(p: &Painter, n: &Node, to_screen: impl Fn(Pos2) -> Pos2, stroke: Stroke) {
    let map = |pts: Vec<Pos2>| pts.into_iter().map(&to_screen).collect::<Vec<_>>();
    let line = |mut pts: Vec<Pos2>, closed: bool| {
        if n.look.no_stroke {
            return;
        }
        if closed {
            pts.extend(pts.first().copied());
        }
        if n.look.dashed {
            p.extend(Shape::dashed_line(&pts, stroke, 6., 5.));
        } else {
            p.add(Shape::line(pts, stroke));
        }
    };
    let outline = map(n.outline());
    if n.outlined() {
        if let Some(fill) = n.body_fill() {
            p.add(Shape::convex_polygon(
                outline.clone(),
                rgb(fill),
                Stroke::NONE,
            ));
        }
        if let Some(b) = n.band().filter(|_| !n.look.no_fill) {
            let band = Rect::from_min_max(to_screen(b.min), to_screen(b.max));
            p.rect_filled(band, 0., rgb(n.fill));
        }
        match n.sides() {
            Some(sides) => sides.into_iter().for_each(|side| line(map(side), false)),
            None => line(outline, true),
        }
    }
    for row in n.details() {
        line(map(row), false);
    }
}
/// The letters on the tile of a cloud service.
pub fn draw_badge(p: &Painter, n: &Node, center: Pos2, zoom: f32) {
    if let Some((letters, color, size)) = cloud::badge(n) {
        let size = font(size * zoom, true);
        p.text(center, Align2::CENTER_CENTER, letters, size, rgb(color));
    }
}
/// The tile of a cloud service filling `r`.
pub fn draw_service(p: &Painter, s: &cloud::Service, r: Rect) {
    let mut n = s.node(1, r.center());
    n.rect = r;
    draw_node_shape(p, &n, |at| at, Stroke::NONE);
    draw_badge(p, &n, r.center(), 1.);
}
/// The name and members of a class box filling `rect` on screen.
pub fn draw_class_text(p: &Painter, n: &Node, cl: &ClassLayout, rect: Rect, z: f32) {
    p.text(
        pos2(rect.center().x, rect.min.y + cl.header_h * 0.5 * z),
        Align2::CENTER_CENTER,
        cl.title.join("\n"),
        font(n.size * z, true),
        rgb(n.ink),
    );
    let member = font(n.size * 0.9 * z, false);
    let column = |lines: &[String], mut y: f32| {
        for line in lines {
            let at = pos2(rect.min.x + 10. * z, y);
            p.text(at, Align2::LEFT_TOP, line, member.clone(), rgb(n.ink));
            y += cl.line_h * z;
        }
        y
    };
    let below = column(&cl.attrs, rect.min.y + (cl.header_h + 4.) * z);
    let methods = (cl.dividers.get(1)).map_or(below, |d| rect.min.y + (d - n.rect.min.y + 4.) * z);
    column(&cl.methods, methods);
}
/// Draw a label at `at`, the screen position of its anchor.
pub fn draw_label(p: &Painter, n: &Node, text: &str, at: Pos2, zoom: f32) {
    let spot = n.label_spot();
    let along = |a: Place| match a {
        Place::Middle => 0.5,
        Place::Start => 0.,
        Place::End => 1.,
    };
    let mut job = text::LayoutJob::simple(
        text.to_owned(),
        font(n.size * zoom, n.bold),
        rgb(n.ink),
        f32::INFINITY,
    );
    job.halign = match spot.align {
        Place::Middle => eframe::egui::Align::Center,
        Place::Start => eframe::egui::Align::Min,
        Place::End => eframe::egui::Align::Max,
    };
    for s in &mut job.sections {
        s.format.italics = n.look.italic;
    }
    let galley = p.layout_job(job);
    let h = galley.size().y;
    if spot.turned {
        // Turned a quarter left: the text's own "down" points right on screen.
        let shape = epaint::TextShape::new(at - vec2(h / 2., 0.), galley, rgb(n.ink))
            .with_angle(-std::f32::consts::FRAC_PI_2);
        p.add(shape);
        return;
    }
    // `halign` already places the lines around x; only the height is left.
    p.galley(at - vec2(0., h * along(spot.valign)), galley, rgb(n.ink));
}
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    New,
    Save,
    Export,
    Undo,
    Redo,
    Select,
    Wire,
    Text,
    Pan,
    ZoomIn,
    ZoomOut,
    Fit,
    Copy,
    Trash,
    Help,
    Grid,
    Layers,
    Plus,
    Edit,
    Page,
    Logo,
    Cut,
    Paste,
    Align,
    Front,
    Back,
    Close,
    Search,
    Up,
    Down,
    CollapseLeft,
}
pub fn icon(p: &Painter, at: Pos2, k: Icon, c: Color32) {
    let pt = |x: f32, y: f32| at + vec2(x, y);
    let s = Stroke::new(1.65_f32, c);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|(x, y)| pt(*x, *y)).collect(),
            s,
        ));
    };
    let rect = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        p.rect_stroke(
            Rect::from_min_size(pt(x, y), vec2(w, h)),
            r,
            s,
            StrokeKind::Middle,
        );
    };
    match k {
        Icon::Search => {
            p.circle_stroke(pt(-2., -2.), 5.4, s);
            line(&[(2., 2.), (7., 7.)]);
        }
        Icon::Close => {
            line(&[(-5., -5.), (5., 5.)]);
            line(&[(5., -5.), (-5., 5.)]);
        }
        Icon::Up | Icon::Down => {
            let d = if k == Icon::Up { 1. } else { -1. };
            line(&[(-5., 2. * d), (0., -3. * d), (5., 2. * d)]);
        }
        Icon::CollapseLeft => {
            line(&[(1., -4.5), (-3.5, 0.), (1., 4.5)]);
            line(&[(5.5, -4.5), (1., 0.), (5.5, 4.5)]);
        }
        Icon::Paste => {
            rect(-7., -7., 12., 14., 1.5);
            p.rect(
                Rect::from_min_size(pt(-4., -9.), vec2(6., 4.)),
                1.,
                rgb(WHITE),
                s,
                StrokeKind::Middle,
            );
            p.rect(
                Rect::from_min_size(pt(-1., -1.), vec2(9., 10.)),
                1.,
                rgb(0xffefc2),
                s,
                StrokeKind::Middle,
            );
        }
        Icon::Cut => {
            for d in [-1., 1.] {
                p.circle_stroke(pt(4. * d, 5.), 2.6, s);
                line(&[(d * 3., 3.), (-d * 6., -8.)]);
            }
        }
        Icon::Align => {
            line(&[(-8., -9.), (-8., 9.)]);
            rect(-4., -6., 12., 4., 0.);
            rect(-4., 2., 8., 4., 0.);
        }
        Icon::Front | Icon::Back => {
            for (a, front) in [(-8., false), (-2., true)] {
                p.rect(
                    Rect::from_min_size(pt(a, a), Vec2::splat(10.)),
                    1.,
                    if (k == Icon::Front) == front {
                        c
                    } else {
                        Color32::WHITE
                    },
                    s,
                    StrokeKind::Middle,
                );
            }
        }
        Icon::Logo => {
            p.rect_filled(Rect::from_center_size(at, Vec2::splat(34.)), 9., rgb(ACC));
            for (x, y) in [(-6., -7.), (6., 7.)] {
                p.rect_filled(
                    Rect::from_center_size(pt(x, y), vec2(9., 7.)),
                    2.,
                    Color32::WHITE,
                );
            }
            p.add(Shape::line(
                vec![pt(-6., -7.), pt(-6., 0.), pt(6., 0.), pt(6., 6.)],
                Stroke::new(2_f32, Color32::WHITE),
            ));
        }
        Icon::New | Icon::Page => {
            line(&[
                (-6., 8.),
                (-6., -8.),
                (2., -8.),
                (6., -4.),
                (6., 8.),
                (-6., 8.),
            ]);
            line(&[(2., -8.), (2., -4.), (6., -4.)]);
            if k == Icon::New {
                line(&[(-3., 2.), (3., 2.)]);
                line(&[(0., -1.), (0., 5.)])
            }
        }

        Icon::Save => {
            line(&[
                (-7., 7.),
                (-7., -7.),
                (3., -7.),
                (7., -3.),
                (7., 7.),
                (-7., 7.),
            ]);
            rect(-4., 1., 8., 6., 0.5);
            line(&[(-3., -7.), (-3., -3.), (2., -3.), (2., -7.)]);
        }
        Icon::Undo | Icon::Redo => {
            let h = if k == Icon::Undo { 1. } else { -1. };
            line(&[(-2. * h, -7.), (-7. * h, -2.), (-2. * h, 3.)]);
            line(&[
                (-7. * h, -2.),
                (3. * h, -2.),
                (6. * h, 0.),
                (7. * h, 3.),
                (6. * h, 6.),
                (3. * h, 7.),
                (0., 7.),
            ]);
        }
        Icon::Export => {
            line(&[(0., -8.), (0., 3.)]);
            line(&[(-4., -4.), (0., -8.), (4., -4.)]);
            line(&[(-7., 1.), (-7., 7.), (7., 7.), (7., 1.)]);
        }
        Icon::Select => {
            line(&[
                (-6., -8.),
                (7., 0.),
                (1., 1.),
                (5., 7.),
                (1., 9.),
                (-2., 3.),
                (-6., 7.),
                (-6., -8.),
            ]);
        }
        Icon::Wire => {
            p.circle_stroke(pt(-7., 6.), 2.2, s);
            line(&[(-5., 6.), (0., 6.), (0., -5.), (8., -5.)]);
            line(&[(4., -9.), (8., -5.), (4., -1.)]);
        }
        Icon::Text => {
            line(&[(-7., -3.), (-7., -7.), (7., -7.), (7., -3.)]);
            line(&[(0., -7.), (0., 7.)]);
            line(&[(-4., 7.), (4., 7.)]);
        }
        Icon::Pan => line(&[
            (-3., 8.),
            (-9., 0.),
            (-7., -2.),
            (-4., 1.),
            (-4., -6.),
            (-1., -6.),
            (-1., -1.),
            (-1., -8.),
            (2., -8.),
            (2., -1.),
            (2., -6.),
            (5., -6.),
            (5., -1.),
            (5., -4.),
            (8., -4.),
            (8., 3.),
            (5., 8.),
            (-3., 8.),
        ]),
        Icon::ZoomIn | Icon::ZoomOut | Icon::Plus => {
            line(&[(-6., 0.), (6., 0.)]);
            if k != Icon::ZoomOut {
                line(&[(0., -6.), (0., 6.)]);
            }
        }
        Icon::Fit => {
            for (x, y) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
                line(&[(3. * x, 7. * y), (7. * x, 7. * y), (7. * x, 3. * y)]);
            }
        }
        Icon::Copy => {
            rect(-3., -3., 10., 11., 2.);
            line(&[(-6., 4.), (-8., 4.), (-8., -8.), (3., -8.), (3., -6.)]);
        }
        Icon::Trash => {
            line(&[(-8., -5.), (8., -5.)]);
            line(&[(-3., -5.), (-3., -8.), (3., -8.), (3., -5.)]);
            line(&[(-6., -5.), (-5., 8.), (5., 8.), (6., -5.)]);
            for x in [-2., 2.] {
                line(&[(x, -2.), (x, 5.)]);
            }
        }
        Icon::Help => {
            p.circle_stroke(at, 8., s);
            p.text(
                at - vec2(0., 0.6),
                Align2::CENTER_CENTER,
                "?",
                font(13., true),
                c,
            );
        }
        Icon::Grid => {
            for x in [-7., 2.] {
                for y in [-7., 2.] {
                    rect(x, y, 5., 5., 1.)
                }
            }
        }
        Icon::Layers => {
            line(&[(-9., -3.), (0., -8.), (9., -3.), (0., 2.), (-9., -3.)]);
            line(&[(-9., 2.), (0., 7.), (9., 2.)]);
        }
        Icon::Edit => {
            line(&[
                (-7., 7.),
                (-6., 2.),
                (4., -8.),
                (8., -4.),
                (-2., 6.),
                (-7., 7.),
            ]);
            line(&[(1., -5.), (5., -1.)]);
        }
    }
}
pub fn glyph(ui: &mut Ui, k: Icon, c: u32) {
    let (r, _) = ui.allocate_exact_size(
        Vec2::splat(if k == Icon::Logo { 36. } else { 20. }),
        Sense::hover(),
    );
    icon(ui.painter(), r.center(), k, rgb(c));
}
pub fn action(ui: &mut Ui, k: Icon, label: &str, tip: &str, active: bool, enabled: bool) -> bool {
    let primary = k == Icon::Export;
    let font = font(14., true);
    let w = if label.is_empty() {
        34.
    } else {
        ui.painter()
            .layout_no_wrap(label.into(), font.clone(), rgb(INK))
            .size()
            .x
            + 47.
    };
    let (rect, res) = ui.allocate_exact_size(
        vec2(w, 34.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, tip));
    let hover = res.hovered() && enabled;
    let bg = if primary {
        Some(rgb(if hover { 0x104599 } else { ACC }))
    } else if active {
        Some(rgb(WASH_ACTIVE))
    } else if hover {
        Some(rgb(CHROME_HOVER))
    } else {
        None
    };
    let ink = if !enabled {
        0xa19f9d
    } else if primary {
        WHITE
    } else if k == Icon::Trash {
        0xc42b1c
    } else if active {
        ACC
    } else {
        0x323130
    };
    let p = ui.painter();
    if let Some(fill) = bg {
        p.rect_filled(rect, 4., fill);
    }
    if res.has_focus() {
        p.rect_stroke(rect, 4., Stroke::new(1_f32, rgb(ACC)), StrokeKind::Outside);
    }
    icon(
        p,
        if label.is_empty() {
            rect.center()
        } else {
            rect.left_center() + vec2(19., 0.)
        },
        k,
        rgb(ink),
    );
    if !label.is_empty() {
        p.text(
            rect.left_center() + vec2(35., 0.),
            Align2::LEFT_CENTER,
            label,
            font,
            rgb(ink),
        );
    }
    if hover {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand)
    }
    res.on_hover_text(tip).clicked() && enabled
}
// egui counts nearby clicks in time across widgets, even across distant shapes.
pub fn repeated_click(response: &Response, target: eg::Id) -> bool {
    if !response.clicked() {
        return false;
    }
    let Some(at) = response.interact_pointer_pos() else {
        return false;
    };
    let now = response.ctx.input(|i| i.time);
    let id = eg::Id::new("last-diagram-click");
    response.ctx.data_mut(|data| {
        let prev = data.get_temp::<(eg::Id, Pos2, f64)>(id);
        let repeated = prev.is_some_and(|(item, point, time)| {
            item == target && point.distance(at) < 6. && now - time < 0.4
        });
        if repeated {
            data.remove::<(eg::Id, Pos2, f64)>(id);
        } else {
            data.insert_temp(id, (target, at, now));
        }
        repeated
    })
}
pub fn caption(ui: &mut Ui, s: &str) {
    ui.label(rich(s, 13., true, MUTED));
}
pub fn divider(ui: &mut Ui) {
    ui.add_space(8.);
    ui.separator();
    ui.add_space(8.);
}
pub fn palette(ui: &mut Ui, current: u32, outline: bool) -> Option<usize> {
    let mut answer = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ((ui.available_width() - 176.) / 7.).clamp(1., 4.);
        for (i, (fill, stroke)) in COLORS.iter().copied().enumerate() {
            let value = if outline { stroke } else { fill };
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.), Sense::click());
            ui.painter().circle(
                rect.center(),
                8.,
                rgb(value),
                Stroke::new(1_f32, rgb(if i == 0 { 0xb3bacb } else { stroke })),
            );
            if current == value || resp.hovered() {
                ui.painter().circle_stroke(
                    rect.center(),
                    10.6,
                    Stroke::new(1.5_f32, rgb(if current == value { ACC } else { MUTED })),
                );
            }
            if resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(
                    [
                        "Neutral", "Blue", "Violet", "Pink", "Coral", "Amber", "Green", "Cyan",
                    ][i],
                )
                .clicked()
            {
                answer = Some(i)
            }
        }
    });
    answer
}

#[cfg(test)]
mod icon_tests {
    use super::app_icon;

    #[test]
    fn embedded_app_icon_decodes_512x512_rgba() {
        let icon = app_icon();
        assert_eq!(icon.width, 512);
        assert_eq!(icon.height, 512);
        assert_eq!(icon.rgba.len(), 512 * 512 * 4);
        // Rounded-square corners are transparent, center pixel is opaque.
        assert_eq!(icon.rgba[3], 0);
        let center = (256 * 512 + 256) * 4;
        assert!(icon.rgba[center + 3] >= 250);
    }
}
