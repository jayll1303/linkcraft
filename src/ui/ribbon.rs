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
            3.,
            rgb(if hot { 0xd6e8fc } else { WASH }),
            Stroke::new(1_f32, rgb(if on { 0x94b9e8 } else { 0xb7cdea })),
            StrokeKind::Inside,
        );
    }
    let big = r.height() > 40.;
    let pos = if big {
        r.center_top() + vec2(0., 17.)
    } else if title.is_empty() {
        r.center()
    } else {
        r.left_center() + vec2(15., 0.)
    };
    let tint = match k {
        Icon::Cut | Icon::Trash => 0xb13c43,
        Icon::Paste => 0x996617,
        Icon::Pan | Icon::Text => INK,
        _ => ACC,
    };
    icon(painter, pos, k, rgb(if enabled { tint } else { 0xa7afba }));
    if !title.is_empty() {
        let at = if big {
            r.center_bottom() - vec2(0., 14.)
        } else {
            r.left_center() + vec2(30., 0.)
        };
        painter.text(
            at,
            if big {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            title,
            font(13., on),
            rgb(if !enabled {
                0x8792a2
            } else if on {
                ACC
            } else {
                INK
            }),
        );
    }
    res
}
fn header_button(
    ui: &Ui,
    r: Rect,
    k: Option<Icon>,
    label: &str,
    tip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let res = hit(ui, r, tip, enabled);
    let p = ui.painter();
    let c = rgb(if active {
        ACC
    } else if enabled {
        WHITE
    } else {
        0x9ab4d5
    });
    if active {
        p.rect_filled(
            r,
            CornerRadius {
                nw: 4,
                ne: 4,
                sw: 0,
                se: 0,
            },
            Color32::WHITE,
        );
    } else if enabled && (res.hovered() || res.has_focus()) {
        p.rect_filled(r, 3., rgb(0x3469ab));
    }
    if let Some(k) = k {
        icon(
            p,
            if label.is_empty() {
                r.center()
            } else {
                r.left_center() + vec2(16., 0.)
            },
            k,
            c,
        );
    }
    if !label.is_empty() {
        p.text(
            r.center()
                + if k.is_some() {
                    vec2(11., 0.)
                } else {
                    Vec2::ZERO
                },
            Align2::CENTER_CENTER,
            label,
            font(14., active),
            c,
        );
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
            ui.set_min_width(218.);
            ui.spacing_mut().item_spacing.y = 1.;
            for (i, (text, key)) in items.iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(vec2(218., 31.), Sense::click());
                if res.hovered() || res.has_focus() {
                    ui.painter().rect_filled(r, 2., rgb(WASH));
                }
                ui.painter().text(
                    r.left_center() + vec2(9., 0.),
                    Align2::LEFT_CENTER,
                    text,
                    font(14., false),
                    rgb(INK),
                );
                ui.painter().text(
                    r.right_center() - vec2(9., 0.),
                    Align2::RIGHT_CENTER,
                    key,
                    font(12., false),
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
        let r = area(self.r, self.x, 5., w, 56.);
        let p = ui.painter();
        if self.x > 10. {
            p.vline(
                r.left() - 9.,
                r.top() + 3. ..=r.bottom() + 17.,
                Stroke::new(1_f32, rgb(0xd4dbe4)),
            );
        }
        p.text(
            r.center_bottom() + vec2(0., 12.),
            Align2::CENTER_CENTER,
            title,
            font(12., false),
            rgb(MUTED),
        );
        self.x += w + 18.;
        r
    }
}

impl Editor {
    pub(super) fn ribbon(&mut self, ctx: &Context) {
        TopBottomPanel::top("tabs")
            .exact_height(41.)
            .frame(Frame::new().fill(rgb(0x1c4b89)))
            .show(ctx, |ui| {
                let b = ui.max_rect();
                let w = b.width();
                icon(
                    ui.painter(),
                    b.min + vec2(23., 20.),
                    Icon::Logo,
                    Color32::WHITE,
                );
                ui.painter().text(
                    b.min + vec2(44., 20.),
                    Align2::LEFT_CENTER,
                    "LinkCraft",
                    font(17., true),
                    Color32::WHITE,
                );
                let quick = |x, k, tip, enabled| {
                    header_button(
                        ui,
                        area(b, x, 4., 32., 33.),
                        Some(k),
                        "",
                        tip,
                        false,
                        enabled,
                    )
                    .clicked()
                };
                if quick(132., Icon::Save, "Save   Ctrl+S", true) && self.save(false) {
                    self.hint(ctx, "Diagram saved")
                }
                if quick(
                    166.,
                    Icon::Undo,
                    "Undo   Ctrl+Z",
                    !self.undo.is_empty() || self.edit.is_some(),
                ) {
                    self.history(false)
                }
                if quick(200., Icon::Redo, "Redo   Ctrl+Y", !self.redo.is_empty()) {
                    self.history(true)
                }
                ui.painter().vline(
                    b.left() + 242.,
                    b.top() + 10. ..=b.top() + 31.,
                    Stroke::new(1_f32, rgb(0x6185b1)),
                );
                let file = header_button(
                    ui,
                    area(b, 249., 4., 56., 37.),
                    None,
                    "File",
                    "File",
                    false,
                    true,
                );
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
                    let res = header_button(
                        ui,
                        area(b, 305. + i as f32 * 73., 5., 73., 36.),
                        None,
                        label,
                        label,
                        self.tab == *t && !self.collapsed,
                        true,
                    );
                    if res.clicked() {
                        self.tab = *t;
                        self.collapsed = repeated_click(&res, res.id);
                    }
                }
                let title = area(b, 611., 0., w - 611. - 180., 41.);
                let name = format!("{}{}", self.name, if self.dirty() { "  *" } else { "" });
                let galley =
                    ui.painter()
                        .layout(name, font(14., false), rgb(0xe7f0fd), f32::INFINITY);
                if galley.size().x < title.width() {
                    ui.painter().galley(
                        title.center() - galley.size() * 0.5,
                        galley,
                        Color32::WHITE,
                    );
                }
                let export = header_button(
                    ui,
                    area(b, w - 166., 4., 86., 33.),
                    Some(Icon::Export),
                    "Export",
                    "Export current page",
                    false,
                    !self.sheet().nodes.is_empty(),
                );
                if let Some(i) = menu(
                    ui,
                    &export,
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
                if header_button(
                    ui,
                    area(b, w - 76., 4., 34., 33.),
                    Some(Icon::Help),
                    "",
                    "Keyboard shortcuts   F1",
                    false,
                    true,
                )
                .clicked()
                {
                    self.help = true
                }
                if header_button(
                    ui,
                    area(b, w - 40., 4., 34., 33.),
                    Some(if self.collapsed { Icon::Down } else { Icon::Up }),
                    "",
                    "Toggle ribbon   Ctrl+F1",
                    false,
                    true,
                )
                .clicked()
                {
                    self.collapsed = !self.collapsed
                }
            });
        if self.collapsed {
            return;
        }
        TopBottomPanel::top("ribbon")
            .exact_height(86.)
            .frame(Frame::new().fill(Color32::WHITE))
            .show(ctx, |ui| {
                let mut bar = Strip {
                    r: ui.max_rect(),
                    x: 10.,
                };
                match self.tab {
                    Tab::Home => self.home(ui, &mut bar),
                    Tab::Insert => self.insert_tab(ui, &mut bar),
                    Tab::Design => self.design(ui, &mut bar),
                    Tab::View => self.view(ui, &mut bar),
                }
                ui.painter().hline(
                    bar.r.x_range(),
                    bar.r.bottom() - 0.5,
                    Stroke::new(1_f32, rgb(0xc3cbd7)),
                );
            });
    }
    fn format_nodes(&mut self, apply: impl Fn(&mut Node)) {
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
        let tw = if wide { 260. } else { 222. };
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
        let sw = if wide { 38. } else { 31. };
        let b = bar.group(ui, count as f32 * sw, "Shape Styles");
        for (i, &idx) in [0, 1, 2, 5, 6, 4, 7, 3].iter().take(count).enumerate() {
            let r = area(b, sw * i as f32, 4., sw, 48.);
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
                    rgb(WASH),
                    Stroke::new(1_f32, rgb(0x8db1dd)),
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
                font(13., true),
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
        let b = bar.group(ui, 138., "Arrange");
        let align = command(
            ui,
            area(b, 0., 0., 52., 56.),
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
                area(b, 53., if front { 0. } else { 29. }, 85., 27.),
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
        let b = bar.group(ui, if wide { 116. } else { 59. }, "Editing");
        if command(
            ui,
            area(b, 0., 0., 59., 56.),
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
        let b = bar.group(ui, 138., "Task Panes");
        if command(
            ui,
            area(b, 0., 0., 68., 56.),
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
            area(b, 70., 0., 68., 56.),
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
        let b = bar.group(ui, 296., "Zoom");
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
                area(b, i as f32 * 74., 0., 73., 56.),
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
    }
}
