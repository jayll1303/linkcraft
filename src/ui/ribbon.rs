use super::*;
use widgets::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tab {
    Home,
    Insert,
    Design,
    View,
}

fn area(base: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(base.min + vec2(x, y), vec2(w, h))
}
fn hit(ui: &Ui, r: Rect, tip: &str, enabled: bool) -> Response {
    let id = ui.id().with(tip);
    let res = ui.interact(
        r,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, tip));
    if enabled {
        res.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip)
    } else {
        res
    }
}
fn command(ui: &Ui, r: Rect, k: Icon, title: &str, tip: &str, on: bool, enabled: bool) -> Response {
    let res = hit(ui, r, tip, enabled);
    let painter = ui.painter();
    let hot = enabled && (res.hovered() || res.has_focus());
    if hot || on {
        painter.rect(
            r,
            4.,
            rgb(if on && hot {
                0xc2dcf8
            } else if on {
                WASH_ACTIVE
            } else {
                0xedece9
            }),
            Stroke::new(1_f32, rgb(if on { 0x9ac1ec } else { 0xdad8d5 })),
            StrokeKind::Inside,
        );
    }
    let big = r.height() > 40.;
    let pos = if big {
        r.center_top() + vec2(0., 17.)
    } else if title.is_empty() {
        r.center()
    } else {
        r.left_center() + vec2(14., 0.)
    };
    let tint = match k {
        Icon::Cut | Icon::Trash => 0xc42b1c,
        Icon::Paste => 0x996617,
        Icon::Pan | Icon::Text => INK,
        _ => ACC,
    };
    icon(painter, pos, k, rgb(if enabled { tint } else { 0xa19f9d }));
    if !title.is_empty() {
        let at = if big {
            r.center_bottom() - vec2(0., 12.)
        } else {
            r.left_center() + vec2(28., 0.)
        };
        painter.text(
            at,
            if big {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            title,
            font(12., on),
            rgb(if !enabled {
                0xa19f9d
            } else if on {
                ACC
            } else {
                INK
            }),
        );
    }
    res
}
fn qat_button(ui: &Ui, r: Rect, k: Icon, tip: &str, enabled: bool) -> Response {
    let res = hit(ui, r, tip, enabled);
    let p = ui.painter();
    if enabled && (res.hovered() || res.has_focus()) {
        p.rect_filled(r, 4., rgb(CHROME_HOVER));
    }
    icon(
        p,
        r.center(),
        k,
        rgb(if enabled { 0x323130 } else { 0xb3b0ad }),
    );
    res
}
fn tab_button(ui: &Ui, r: Rect, label: &str, tip: &str, active: bool) -> Response {
    let res = hit(ui, r, tip, true);
    let p = ui.painter();
    if res.hovered() || res.has_focus() {
        p.rect_filled(r.shrink2(vec2(2., 2.)), 4., rgb(CHROME_HOVER));
    }
    p.text(
        r.center() - vec2(0., 1.),
        Align2::CENTER_CENTER,
        label,
        font(13., active),
        rgb(if active { ACC } else { 0x323130 }),
    );
    if active {
        // Signature Office 365 / Windows 11 Fluent active tab underline indicator
        let bar = Rect::from_min_max(
            pos2(r.left() + 10., r.bottom() - 3.5),
            pos2(r.right() - 10., r.bottom() - 1.),
        );
        p.rect_filled(bar, 1.5, rgb(ACC));
    }
    res
}
fn menu(ui: &mut Ui, response: &Response, items: &[(&str, &str)]) -> Option<usize> {
    let id = response.id.with("menu");
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let mut choice = None;
    eg::popup_below_widget(
        ui,
        id,
        response,
        PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(222.);
            ui.spacing_mut().item_spacing.y = 1.;
            for (i, (text, key)) in items.iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(vec2(222., 30.), Sense::click());
                if res.hovered() || res.has_focus() {
                    ui.painter().rect_filled(r, 4., rgb(WASH));
                }
                ui.painter().text(
                    r.left_center() + vec2(10., 0.),
                    Align2::LEFT_CENTER,
                    text,
                    font(13.5, false),
                    rgb(INK),
                );
                ui.painter().text(
                    r.right_center() - vec2(10., 0.),
                    Align2::RIGHT_CENTER,
                    key,
                    font(11.5, false),
                    rgb(MUTED),
                );
                if res.clicked() {
                    choice = Some(i);
                    ui.memory_mut(|m| m.close_popup());
                }
            }
        },
    );
    choice
}
struct Strip {
    r: Rect,
    x: f32,
}
impl Strip {
    fn group(&mut self, ui: &Ui, w: f32, title: &str) -> Rect {
        let r = area(self.r, self.x, 4., w, 56.);
        let p = ui.painter();
        if self.x > 12. {
            p.vline(
                r.left() - 9.,
                r.top() + 3. ..=r.bottom() + 15.,
                Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
            );
        }
        p.text(
            r.center_bottom() + vec2(0., 11.),
            Align2::CENTER_CENTER,
            title,
            font(11., false),
            rgb(MUTED),
        );
        self.x += w + 18.;
        r
    }
    fn launcher(&self, ui: &Ui, group_rect: Rect, tip: &str) -> bool {
        let r = Rect::from_min_size(
            pos2(group_rect.right() - 11., group_rect.bottom() + 4.),
            vec2(14., 14.),
        );
        let res = hit(ui, r, tip, true);
        let p = ui.painter();
        if res.hovered() {
            p.rect_filled(r, 2., rgb(CHROME_HOVER));
        }
        let c = rgb(if res.hovered() { ACC } else { MUTED });
        let s = Stroke::new(1.1_f32, c);
        let o = r.center();
        // Tiny Office Dialog Box Launcher glyph (corner bracket + diagonal arrow)
        p.line_segment([o + vec2(-3.5, -3.5), o + vec2(1.5, -3.5)], s);
        p.line_segment([o + vec2(-3.5, -3.5), o + vec2(-3.5, 1.5)], s);
        p.line_segment([o + vec2(-1.5, -1.5), o + vec2(3.5, 3.5)], s);
        p.line_segment([o + vec2(3.5, 3.5), o + vec2(0.5, 3.5)], s);
        p.line_segment([o + vec2(3.5, 3.5), o + vec2(3.5, 0.5)], s);
        res.clicked()
    }
}

impl Editor {
    pub(super) fn ribbon(&mut self, ctx: &Context) {
        // Row 1: Visio 365 Fluent Title Bar (Quick Access Toolbar + Doc Title + Search Pill + Actions)
        TopBottomPanel::top("titlebar")
            .exact_height(36.)
            .frame(Frame::new().fill(rgb(CHROME)))
            .show(ctx, |ui| {
                let b = ui.max_rect();
                let w = b.width();
                // Visio-style blue app badge on far left
                let badge = Rect::from_center_size(b.min + vec2(22., 18.), Vec2::splat(22.));
                ui.painter().rect_filled(badge, 5., rgb(VISIO_BLUE));
                ui.painter().text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    "V",
                    font(13., true),
                    Color32::WHITE,
                );
                // Quick Access Toolbar (Save, Undo, Redo)
                if qat_button(
                    ui,
                    area(b, 40., 4., 28., 28.),
                    Icon::Save,
                    "Save   Ctrl+S",
                    true,
                )
                .clicked()
                    && self.save(false)
                {
                    self.hint(ctx, "Diagram saved")
                }
                if qat_button(
                    ui,
                    area(b, 70., 4., 28., 28.),
                    Icon::Undo,
                    "Undo   Ctrl+Z",
                    !self.undo.is_empty() || self.edit.is_some(),
                )
                .clicked()
                {
                    self.history(false)
                }
                if qat_button(
                    ui,
                    area(b, 100., 4., 28., 28.),
                    Icon::Redo,
                    "Redo   Ctrl+Y",
                    !self.redo.is_empty(),
                )
                .clicked()
                {
                    self.history(true)
                }
                ui.painter().vline(
                    b.left() + 134.,
                    b.top() + 9. ..=b.top() + 27.,
                    Stroke::new(1_f32, rgb(BORDER)),
                );
                // Document filename
                let doc_name = format!("{}{}", self.name, if self.dirty() { " •" } else { "" });
                let title_max_w = ((w - 480.) * 0.5).clamp(90., 240.);
                let title_rect = area(b, 144., 0., title_max_w, 36.);
                let galley =
                    ui.painter()
                        .layout(doc_name, font(12.5, true), rgb(0x323130), f32::INFINITY);
                if galley.size().x <= title_rect.width() {
                    ui.painter().galley(
                        pos2(
                            title_rect.left(),
                            title_rect.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        rgb(0x323130),
                    );
                }
                // Centered Office 365 Search / Tell Me pill
                let search_w = (w - 580.).clamp(190., 340.);
                if w >= 820. {
                    let sr = Rect::from_center_size(b.center(), vec2(search_w, 26.));
                    let p = ui.painter().clone();
                    p.rect(
                        sr,
                        4.,
                        Color32::WHITE,
                        Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
                        StrokeKind::Inside,
                    );
                    icon(&p, sr.left_center() + vec2(15., 0.), Icon::Search, rgb(ACC));
                    let search_input = ui.put(
                        sr.shrink2(vec2(28., 2.)),
                        TextEdit::singleline(&mut self.search)
                            .frame(false)
                            .hint_text("Search shapes (Alt+Q)")
                            .char_limit(40)
                            .margin(Margin::symmetric(0, 3)),
                    );
                    if search_input.has_focus() {
                        p.rect_stroke(sr, 4., Stroke::new(1.5_f32, rgb(ACC)), StrokeKind::Inside);
                    }
                    if search_input.changed() && !self.search.is_empty() {
                        self.shapes_open = true;
                    }
                }
                // Right-side Export pill & Help
                let exp_r = area(b, w - 126., 5., 82., 26.);
                let exp_res = hit(
                    ui,
                    exp_r,
                    "Export current page",
                    !self.sheet().nodes.is_empty(),
                );
                {
                    let p = ui.painter();
                    let enabled = !self.sheet().nodes.is_empty();
                    let hot = enabled && (exp_res.hovered() || exp_res.has_focus());
                    p.rect(
                        exp_r,
                        4.,
                        rgb(if !enabled {
                            CHROME_HOVER
                        } else if hot {
                            0x104599
                        } else {
                            ACC
                        }),
                        Stroke::NONE,
                        StrokeKind::Inside,
                    );
                    let fg = rgb(if enabled { WHITE } else { MUTED });
                    icon(p, exp_r.left_center() + vec2(15., 0.), Icon::Export, fg);
                    p.text(
                        exp_r.left_center() + vec2(29., 0.),
                        Align2::LEFT_CENTER,
                        "Export",
                        font(12.5, true),
                        fg,
                    );
                }
                if let Some(i) = menu(
                    ui,
                    &exp_res,
                    &[
                        ("SVG vector", "Ctrl+E"),
                        ("PNG image  2×", "Ctrl+Shift+E"),
                        ("PDF document", ""),
                        ("Mermaid (.mmd)", ""),
                        ("Copy SVG", ""),
                        ("Copy PNG", ""),
                        ("Copy Mermaid", ""),
                    ],
                ) {
                    match i {
                        0 => self.export(ctx, ExportFormat::Svg),
                        1 => self.export(ctx, ExportFormat::Png),
                        2 => self.export(ctx, ExportFormat::Pdf),
                        3 => self.export(ctx, ExportFormat::Mermaid),
                        4 => self.copy_svg(ctx),
                        5 => self.copy_png(ctx),
                        _ => self.copy_mermaid(ctx),
                    }
                }
                if qat_button(
                    ui,
                    area(b, w - 38., 4., 28., 28.),
                    Icon::Help,
                    "Keyboard shortcuts   F1",
                    true,
                )
                .clicked()
                {
                    self.help = true
                }
            });

        // Row 2: Visio 365 Fluent Ribbon Tab Bar (File | Home | Insert | Design | View)
        TopBottomPanel::top("tabs")
            .exact_height(30.)
            .frame(Frame::new().fill(rgb(CHROME)))
            .show(ctx, |ui| {
                let b = ui.max_rect();
                let w = b.width();
                let file = tab_button(ui, area(b, 10., 1., 52., 28.), "File", "File", false);
                if let Some(i) = menu(
                    ui,
                    &file,
                    &[
                        ("New diagram", "Ctrl+N"),
                        ("Open…", "Ctrl+O"),
                        ("Save", "Ctrl+S"),
                        ("Save as…", "Ctrl+Shift+S"),
                        ("Export SVG…", "Ctrl+E"),
                        ("Export PNG…", "Ctrl+Shift+E"),
                        ("Export PDF…", ""),
                        (TemplateKind::SystemArchitecture.menu_label(), ""),
                        (TemplateKind::ApprovalFlowchart.menu_label(), ""),
                        (TemplateKind::SwimlaneProcess.menu_label(), ""),
                        ("Open example", ""),
                    ],
                ) {
                    match i {
                        0 => self.new_doc(false),
                        1 => self.browse(ctx),
                        2 | 3 => {
                            if self.save(i == 3) {
                                self.hint(ctx, "Diagram saved")
                            }
                        }
                        4 => self.export(ctx, ExportFormat::Svg),
                        5 => self.export(ctx, ExportFormat::Png),
                        6 => self.export(ctx, ExportFormat::Pdf),
                        7 => self.load_template(TemplateKind::SystemArchitecture),
                        8 => self.load_template(TemplateKind::ApprovalFlowchart),
                        9 => self.load_template(TemplateKind::SwimlaneProcess),
                        _ => self.new_doc(true),
                    }
                }
                for (i, (t, label)) in [
                    (Tab::Home, "Home"),
                    (Tab::Insert, "Insert"),
                    (Tab::Design, "Design"),
                    (Tab::View, "View"),
                ]
                .iter()
                .enumerate()
                {
                    let res = tab_button(
                        ui,
                        area(b, 66. + i as f32 * 64., 1., 62., 28.),
                        label,
                        label,
                        self.tab == *t && !self.collapsed,
                    );
                    if res.clicked() {
                        self.tab = *t;
                        self.collapsed = repeated_click(&res, res.id);
                    }
                }
                if qat_button(
                    ui,
                    area(b, w - 38., 1., 28., 28.),
                    if self.collapsed { Icon::Down } else { Icon::Up },
                    "Collapse the Ribbon   Ctrl+F1",
                    true,
                )
                .clicked()
                {
                    self.collapsed = !self.collapsed
                }
                if self.collapsed {
                    ui.painter().hline(
                        b.x_range(),
                        b.bottom() - 0.5,
                        Stroke::new(1_f32, rgb(BORDER)),
                    );
                }
            });
        if self.collapsed {
            return;
        }
        // Row 3: Floating White Rounded Fluent Ribbon Card over #F3F2F1 chrome
        TopBottomPanel::top("ribbon")
            .exact_height(92.)
            .frame(Frame::new().fill(rgb(CHROME)))
            .show(ctx, |ui| {
                let outer = ui.max_rect();
                let card = Rect::from_min_max(outer.min + vec2(8., 2.), outer.max - vec2(8., 6.));
                // Subtle Fluent card elevation shadow + white rounded card
                ui.painter().rect_filled(
                    card.translate(vec2(0., 1.5)),
                    6.,
                    Color32::from_black_alpha(12),
                );
                ui.painter().rect(
                    card,
                    6.,
                    Color32::WHITE,
                    Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
                    StrokeKind::Inside,
                );
                let mut bar = Strip { r: card, x: 10. };
                match self.tab {
                    Tab::Home => self.home(ui, &mut bar),
                    Tab::Insert => self.insert_tab(ui, &mut bar),
                    Tab::Design => self.design(ui, &mut bar),
                    Tab::View => self.view(ui, &mut bar),
                }
                ui.painter().hline(
                    outer.x_range(),
                    outer.bottom() - 0.5,
                    Stroke::new(1_f32, rgb(BORDER)),
                );
            });
    }
    pub(super) fn format_nodes(&mut self, apply: impl Fn(&mut Node)) {
        self.finish_edit();
        self.begin();
        let ids = self.selected.clone();
        for n in &mut self.sheet_mut().nodes {
            if ids.contains(&n.id) {
                apply(n);
            }
        }
        self.commit();
    }
    pub(super) fn toggle_bold(&mut self) {
        if let Some(n) = self.selected.iter().find_map(|id| self.sheet().node(*id)) {
            let state = !n.bold;
            self.format_nodes(|n| n.bold = state)
        }
    }
    fn home(&mut self, ui: &mut Ui, bar: &mut Strip) {
        let wide = bar.r.width() >= 1160.;
        let node = self
            .selected
            .iter()
            .find_map(|id| self.sheet().node(*id))
            .cloned();
        let has = node.is_some();
        let b = bar.group(ui, 124., "Clipboard");
        if command(
            ui,
            area(b, 0., 0., 52., 56.),
            Icon::Paste,
            "Paste",
            "Paste   Ctrl+V",
            false,
            !self.clipboard.nodes.is_empty(),
        )
        .clicked()
        {
            self.paste()
        }
        if command(
            ui,
            area(b, 54., 0., 70., 27.),
            Icon::Cut,
            "Cut",
            "Cut   Ctrl+X",
            false,
            has,
        )
        .clicked()
        {
            self.copy();
            self.delete()
        }
        if command(
            ui,
            area(b, 54., 29., 70., 27.),
            Icon::Copy,
            "Copy",
            "Copy   Ctrl+C",
            false,
            has,
        )
        .clicked()
        {
            self.copy()
        }
        let b = bar.group(ui, 108., "Font");
        let size = node.as_ref().map_or(16., |n| n.size);
        let bold = node.as_ref().is_some_and(|n| n.bold);
        let field = area(b, 0., 2., 48., 25.);
        if has {
            let mut value = size;
            let response = ui
                .put(
                    field,
                    DragValue::new(&mut value)
                        .range(6.0..=96.)
                        .speed(0.25)
                        .max_decimals(1),
                )
                .on_hover_text("Font size   ·   Click to enter a size or drag to adjust");
            if response.changed() {
                self.begin();
                let ids = self.selected.clone();
                for n in &mut self.sheet_mut().nodes {
                    if ids.contains(&n.id) {
                        n.size = value;
                    }
                }
                if !response.dragged() {
                    self.commit()
                }
            }
            if response.drag_stopped() {
                self.commit()
            }
        } else {
            ui.painter().rect_stroke(
                field,
                2.,
                Stroke::new(1_f32, rgb(0xc8d0dc)),
                StrokeKind::Inside,
            );
            ui.painter().text(
                field.center(),
                Align2::CENTER_CENTER,
                format!("{size:.0}"),
                font(13., false),
                rgb(MUTED),
            );
        }
        for (i, label, tip) in [
            (0, "A−", "Decrease font size"),
            (1, "A+", "Increase font size"),
            (2, "B", "Bold   Ctrl+B"),
        ] {
            let r = if i == 2 {
                area(b, 0., 29., 48., 26.)
            } else {
                area(b, 50. + i as f32 * 29., 1., 29., 26.)
            };
            let resp = hit(ui, r, tip, has);
            if (has && (resp.hovered() || resp.has_focus())) || (i == 2 && bold) {
                ui.painter().rect_filled(r, 3., rgb(WASH));
            }
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                font(if i == 2 { 16. } else { 14. }, true),
                rgb(if has { INK } else { MUTED }),
            );
            if resp.clicked() {
                if i == 2 {
                    self.toggle_bold()
                } else {
                    self.format_nodes(|n| {
                        n.size = (n.size + if i == 1 { 1. } else { -1. }).clamp(6., 96.)
                    })
                }
            }
        }
        if command(
            ui,
            area(b, 51., 29., 57., 26.),
            Icon::Edit,
            "Edit",
            "Edit label   F2",
            false,
            self.selected.len() == 1,
        )
        .clicked()
        {
            self.edit_label(self.selected[0])
        }
        if bar.launcher(ui, b, "Format Text   F3") {
            self.format_open = true;
        }
        let tw = if wide { 260. } else { 200. };
        let b = bar.group(ui, tw, "Tools");
        let mut x = 0.;
        for (k, t, label, tip, frac) in [
            (
                Icon::Select,
                Tool::Select,
                "Pointer",
                "Pointer tool   Ctrl+1",
                0.27,
            ),
            (
                Icon::Wire,
                Tool::Connect,
                "Connector",
                "Connect two shapes   Ctrl+3",
                0.34,
            ),
            (Icon::Text, Tool::Text, "Text", "Text tool   Ctrl+2", 0.19),
            (Icon::Pan, Tool::Pan, "Pan", "Pan   H", 0.20),
        ] {
            let w = tw * frac;
            if command(
                ui,
                area(b, x, 0., w, 56.),
                k,
                label,
                tip,
                self.tool == t,
                true,
            )
            .clicked()
            {
                self.change_tool(t)
            }
            x += w;
        }
        let count = if wide { 8 } else { 6 };
        let sw = if wide { 38. } else { 30. };
        let b = bar.group(ui, count as f32 * sw + 8., "Shape Styles");
        // Subtle recessed Visio Quick Styles gallery well
        ui.painter().rect(
            area(b, 0., 2., count as f32 * sw + 8., 52.),
            4.,
            rgb(SOFT),
            Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
            StrokeKind::Inside,
        );
        for (i, &idx) in [0, 1, 2, 5, 6, 4, 7, 3].iter().take(count).enumerate() {
            let r = area(b, 4. + sw * i as f32, 4., sw, 48.);
            let (fill, stroke) = COLORS[idx];
            let selected = node.as_ref().map_or(idx == self.color, |n| n.fill == fill);
            let res = hit(
                ui,
                r,
                [
                    "Neutral", "Blue", "Violet", "Pink", "Coral", "Amber", "Green", "Cyan",
                ][idx],
                true,
            );
            let p = ui.painter();
            if res.hovered() || res.has_focus() || selected {
                p.rect(
                    r,
                    3.,
                    rgb(if selected { WASH_ACTIVE } else { WASH }),
                    Stroke::new(1_f32, rgb(ACC)),
                    StrokeKind::Inside,
                );
            }
            let tile = r.shrink2(vec2(4., 9.));
            p.rect(
                tile,
                2.,
                rgb(fill),
                Stroke::new(1.3_f32, rgb(stroke)),
                StrokeKind::Inside,
            );
            p.text(
                tile.center(),
                Align2::CENTER_CENTER,
                "Aa",
                font(12.5, true),
                rgb(INK),
            );
            if res.clicked() {
                self.color = idx;
                self.format_nodes(|n| {
                    if n.kind != Kind::Text {
                        (n.fill, n.stroke) = COLORS[idx];
                    }
                })
            }
        }
        if bar.launcher(ui, b, "Format Shape   F3") {
            self.format_open = true;
        }
        let aw = if wide { 138. } else { 128. };
        let b = bar.group(ui, aw, "Arrange");
        let align = command(
            ui,
            area(b, 0., 0., 50., 56.),
            Icon::Align,
            "Align",
            "Align selected shapes",
            false,
            self.selected
                .iter()
                .filter(|i| self.sheet().node(**i).is_some())
                .count()
                >= 2,
        );
        if let Some(i) = menu(
            ui,
            &align,
            &[
                ("Align left", ""),
                ("Align horizontal centers", ""),
                ("Align top", ""),
                ("Align vertical centers", ""),
            ],
        ) {
            self.align(i)
        }
        for (front, label, k) in [
            (true, "To front", Icon::Front),
            (false, "To back", Icon::Back),
        ] {
            if command(
                ui,
                area(b, 51., if front { 0. } else { 29. }, aw - 51., 27.),
                k,
                label,
                label,
                false,
                has,
            )
            .clicked()
            {
                self.begin();
                let ids = self.sheet().descendants(&self.selected);
                self.sheet_mut()
                    .nodes
                    .sort_by_key(|n| ids.contains(&n.id) == front);
                self.sheet_mut().ensure_parent_order();
                self.commit()
            }
        }
        if bar.launcher(ui, b, "Size & Position   F3") {
            self.format_open = true;
        }
        let b = bar.group(ui, if wide { 116. } else { 56. }, "Editing");
        if command(
            ui,
            area(b, 0., 0., if wide { 59. } else { 56. }, 56.),
            Icon::Layers,
            "Format",
            "Format pane   F3",
            self.format_open,
            true,
        )
        .clicked()
        {
            self.format_open = !self.format_open
        }
        if wide
            && command(
                ui,
                area(b, 60., 0., 56., 56.),
                Icon::Trash,
                "Delete",
                "Delete selection   Del",
                false,
                !self.selected.is_empty(),
            )
            .clicked()
        {
            self.delete()
        }
    }
    fn insert_tab(&mut self, ui: &Ui, bar: &mut Strip) {
        let b = bar.group(ui, 141., "Pages");
        if command(
            ui,
            area(b, 0., 0., 69., 56.),
            Icon::New,
            "New page",
            "Add a page",
            false,
            self.book.pages.len() < 64,
        )
        .clicked()
        {
            self.add_page()
        }
        if command(
            ui,
            area(b, 70., 0., 71., 56.),
            Icon::Page,
            "Page info",
            "Page name and properties",
            false,
            true,
        )
        .clicked()
        {
            self.selected.clear();
            self.format_open = true
        }
        let b = bar.group(ui, 147., "Tools");
        if command(
            ui,
            area(b, 0., 0., 60., 56.),
            Icon::Text,
            "Text",
            "Add text   Ctrl+2",
            self.tool == Tool::Text,
            true,
        )
        .clicked()
        {
            self.change_tool(Tool::Text)
        }
        if command(
            ui,
            area(b, 62., 0., 85., 56.),
            Icon::Wire,
            "Connector",
            "Add connector   Ctrl+3",
            self.tool == Tool::Connect,
            true,
        )
        .clicked()
        {
            self.change_tool(Tool::Connect)
        }
        let b = bar.group(ui, 554., "Insert Shape");
        for (i, k) in [
            Kind::Process,
            Kind::Decision,
            Kind::Terminal,
            Kind::Data,
            Kind::Store,
            Kind::Note,
            Kind::Step,
        ]
        .iter()
        .copied()
        .enumerate()
        {
            let r = area(b, i as f32 * 79., 0., 79., 56.);
            let res = hit(ui, r, k.name(), true);
            if res.hovered() || res.has_focus() {
                ui.painter().rect_filled(r, 3., rgb(WASH));
            }
            draw_shape(
                ui.painter(),
                k,
                Rect::from_center_size(r.center_top() + vec2(0., 17.), vec2(30., 19.)),
                rgb(COLORS[self.color].0),
                Stroke::new(1.4_f32, rgb(COLORS[self.color].1)),
            );
            ui.painter().text(
                r.center_bottom() - vec2(0., 13.),
                Align2::CENTER_CENTER,
                k.name(),
                font(12., false),
                rgb(INK),
            );
            if res.clicked() {
                self.insert_near_center(k);
            }
        }
        let b = bar.group(ui, 82., "Code");
        if command(
            ui,
            area(b, 0., 0., 80., 56.),
            Icon::Layers,
            "Mermaid",
            "Import / edit Mermaid code   Ctrl+M",
            self.mermaid_open,
            true,
        )
        .clicked()
        {
            self.open_mermaid_modal()
        }
    }
    fn design(&mut self, ui: &Ui, bar: &mut Strip) {
        let b = bar.group(ui, 376., "Page Colors");
        for (i, (name, colors)) in [
            ("Office", [1, 7, 6, 5]),
            ("Ocean", [7, 1, 7, 1]),
            ("Orchid", [2, 3, 4, 2]),
            ("Citrus", [5, 4, 5, 6]),
            ("Mono", [0; 4]),
        ]
        .iter()
        .enumerate()
        {
            let r = area(b, i as f32 * 75., 0., 74., 56.);
            let res=hit(ui,r,&format!("Apply {name} colors to all shapes on this page and set the color for new shapes"),true);
            if res.hovered() || res.has_focus() {
                ui.painter().rect_filled(r, 3., rgb(WASH));
            }
            for (j, &color) in colors.iter().enumerate() {
                ui.painter().rect_filled(
                    area(r, 10. + j as f32 * 14., 6., 13., 21.),
                    1.,
                    rgb(COLORS[color].1),
                );
            }
            ui.painter().text(
                r.center_bottom() - vec2(0., 14.),
                Align2::CENTER_CENTER,
                name,
                font(13., false),
                rgb(INK),
            );
            if res.clicked() {
                self.begin();
                self.color = colors[0];
                for (idx, n) in self.sheet_mut().nodes.iter_mut().enumerate() {
                    if n.kind != Kind::Text {
                        (n.fill, n.stroke) = COLORS[colors[idx % 4]];
                    }
                }
                self.commit();
            }
        }
        let b = bar.group(ui, 166., "Page Connectors");
        for (i, (elbow, label)) in [(true, "Right angle"), (false, "Straight")]
            .iter()
            .enumerate()
        {
            let r = area(b, i as f32 * 83., 0., 82., 56.);
            let res = hit(
                ui,
                r,
                &format!("{label} connectors on this page and for new lines"),
                true,
            );
            if res.hovered()
                || res.has_focus()
                || (self.elbow == *elbow && self.sheet().links.iter().all(|e| e.elbow == *elbow))
            {
                ui.painter().rect_filled(r, 3., rgb(WASH));
            }
            let p = r.center_top() + vec2(0., 17.);
            if *elbow {
                icon(ui.painter(), p, Icon::Wire, rgb(ACC))
            } else {
                ui.painter().arrow(
                    p + vec2(-9., 7.),
                    vec2(18., -14.),
                    Stroke::new(1.7_f32, rgb(ACC)),
                );
            }
            ui.painter().text(
                r.center_bottom() - vec2(0., 14.),
                Align2::CENTER_CENTER,
                *label,
                font(13., false),
                rgb(INK),
            );
            if res.clicked() {
                self.begin();
                self.elbow = *elbow;
                for l in &mut self.sheet_mut().links {
                    l.elbow = *elbow;
                }
                self.commit()
            }
        }
        let b = bar.group(ui, 168., "Auto Layout");
        if command(
            ui,
            area(b, 0., 0., 82., 56.),
            Icon::Down,
            "Top-Down",
            "Arrange shapes hierarchically top to bottom",
            false,
            !self.sheet().nodes.is_empty(),
        )
        .clicked()
        {
            self.auto_layout(ui.ctx(), layout::Direction::TopDown);
        }
        if command(
            ui,
            area(b, 84., 0., 82., 56.),
            Icon::Align,
            "Left-Right",
            "Arrange shapes hierarchically left to right",
            false,
            !self.sheet().nodes.is_empty(),
        )
        .clicked()
        {
            self.auto_layout(ui.ctx(), layout::Direction::LeftRight);
        }
    }
    fn view(&mut self, ui: &mut Ui, bar: &mut Strip) {
        let b = bar.group(ui, 235., "Show");
        for (idx, (label, v)) in [
            ("Grid", &mut self.grid),
            ("Rulers", &mut self.rulers),
            ("Snap to grid", &mut self.snap),
            ("AutoConnect", &mut self.auto_connect),
        ]
        .into_iter()
        .enumerate()
        {
            ui.put(
                area(
                    b,
                    (idx / 2) as f32 * 109.,
                    (idx % 2) as f32 * 28.,
                    if idx < 2 { 105. } else { 122. },
                    26.,
                ),
                Checkbox::new(v, label),
            );
        }
        let b = bar.group(ui, 186., "Task Panes");
        if command(
            ui,
            area(b, 0., 0., 61., 56.),
            Icon::Grid,
            "Shapes",
            "Shapes pane",
            self.shapes_open,
            true,
        )
        .clicked()
        {
            self.shapes_open = !self.shapes_open
        }
        if command(
            ui,
            area(b, 62., 0., 61., 56.),
            Icon::Layers,
            "Format",
            "Format pane   F3",
            self.format_open,
            true,
        )
        .clicked()
        {
            self.format_open = !self.format_open
        }
        if command(
            ui,
            area(b, 124., 0., 61., 56.),
            Icon::Fit,
            "Minimap",
            "Toggle canvas overview minimap",
            self.minimap,
            true,
        )
        .clicked()
        {
            self.minimap = !self.minimap
        }
        let b = bar.group(ui, 248., "Zoom");
        for (i, (k, name, amount)) in [
            (Icon::ZoomOut, "Zoom out", 1. / 1.2),
            (Icon::ZoomIn, "Zoom in", 1.2),
            (Icon::Page, "100%", 1. / self.zoom),
            (Icon::Fit, "Fit page", 0.),
        ]
        .iter()
        .enumerate()
        {
            if command(
                ui,
                area(b, i as f32 * 62., 0., 61., 56.),
                *k,
                name,
                name,
                false,
                true,
            )
            .clicked()
            {
                if *amount == 0. {
                    self.fit = true
                } else {
                    self.zoom_at(*amount, self.last_view.center())
                }
            }
        }
        let b = bar.group(ui, 68., "Changes");
        if command(
            ui,
            area(b, 0., 0., 68., 56.),
            Icon::Layers,
            "Compare",
            "Colour what changed since another version of this diagram",
            self.compare.is_some(),
            true,
        )
        .clicked()
        {
            self.toggle_compare(ui.ctx())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let b = bar.group(ui, 74., "Live Sync");
            if command(
                ui,
                area(b, 0., 0., 74., 56.),
                Icon::Redo,
                "Live Reload",
                "Auto-reload open file when modified externally (AI / MCP)",
                self.live_reload,
                true,
            )
            .clicked()
            {
                self.live_reload = !self.live_reload;
                if self.live_reload {
                    self.watch_last_check = 0.;
                    self.hint(ui.ctx(), "Live Reload enabled");
                } else {
                    self.hint(ui.ctx(), "Live Reload paused");
                }
            }
        }
    }
}
