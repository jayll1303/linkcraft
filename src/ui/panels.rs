use super::*;
use widgets::*;

fn card() -> Frame {
    Frame::new()
        .fill(rgb(WHITE))
        .inner_margin(Margin::symmetric(16, 14))
}
fn dialog() -> Frame {
    Frame::new()
        .fill(rgb(WHITE))
        .inner_margin(22)
        .corner_radius(14)
        .stroke(Stroke::new(1_f32, rgb(BORDER)))
}
fn heading(ui: &mut Ui, icon: Icon, label: &str) {
    ui.horizontal(|ui| {
        glyph(ui, icon, ACC);
        ui.label(rich(label, 16., true, INK));
    });
    ui.add_space(8.);
}
fn pair(ui: &mut Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(rich(key, 14., false, MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(rich(value, 14., true, INK));
        });
    });
}
fn wide(ui: &mut Ui, s: &str) -> bool {
    let w = ui.available_width();
    ui.add_sized(
        [w, 33.],
        Button::new(rich(s, 14., true, ACC))
            .fill(rgb(WASH))
            .corner_radius(6.),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}
pub(super) fn matching_shapes(filter: &str) -> Vec<Kind> {
    KINDS
        .into_iter()
        .filter(|k| {
            let alias = match k {
                Kind::Process => "rectangle task box",
                Kind::Round => "rounded rectangle",
                Kind::Decision => "diamond condition",
                Kind::Terminal => "terminator start end",
                Kind::Data => "data parallelogram",
                Kind::Store => "storage cylinder",
                Kind::Ellipse => "circle oval",
                Kind::Note => "sticky comment memo",
                Kind::Step => "predefined process",
                Kind::Container => "swimlane group frame boundary",
                Kind::Class => "uml entity table erd struct",
                Kind::Cloud => "aws azure gcp network internet",
                Kind::Document => "doc file report page",
                Kind::Actor => "uml user person stick",
                Kind::Line => "divider separator rule",
                Kind::Lifeline => "sequence participant uml",
                Kind::ActorLifeline => "sequence participant uml person",
                Kind::Activation => "sequence bar uml",
                Kind::Frame => "sequence frame loop alt opt par uml",
                Kind::Section => "sequence else and option divider uml",
                _ => "",
            };
            k.name().to_lowercase().contains(filter) || alias.contains(filter)
        })
        .collect()
}
/// Services shown for one search; more letters narrow the list down.
const MOST_SERVICES: usize = 60;
impl Editor {
    pub(super) fn panels(&mut self, ctx: &Context) {
        // Finish inline editing on pointer-down so the same click can select a different shape.
        if let Some(e) = self.edit.as_ref() {
            let rect = ctx.memory(|m| m.area_rect(eg::Id::new("inline-text").with(e.id)));
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| rect.is_some_and(|r| !r.contains(p)))
            });
            if outside {
                self.finish_edit()
            }
        }
        self.ribbon(ctx);
        // Bottom Row 2 (very bottom): Visio 365 Status Bar (Page X of Y, Width/Height, Hint, Zoom)
        TopBottomPanel::bottom("statusbar")
            .exact_height(26.)
            .frame(Frame::new().fill(rgb(CHROME)).inner_margin(Margin::symmetric(10, 0)))
            .show(ctx, |ui| {
                ui.painter().hline(
                    ui.max_rect().expand(12.).x_range(),
                    ui.max_rect().top(),
                    Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
                );
                ui.spacing_mut().item_spacing.x = 4.;
                ui.horizontal_centered(|ui| {
                    ui.label(rich(
                        format!("Page {} of {}", self.book.active + 1, self.book.pages.len()),
                        11.5,
                        false,
                        MUTED,
                    ));
                    ui.painter().vline(
                        ui.cursor().left() + 3.,
                        ui.max_rect().top() + 5. ..=ui.max_rect().bottom() - 5.,
                        Stroke::new(1_f32, rgb(BORDER)),
                    );
                    ui.add_space(7.);
                    // Live Visio-style shape dimension readout (Width / Height) when selected
                    let dims = if self.selected.len() == 1 {
                        self.sheet().node(self.selected[0]).map(|n| {
                            format!(
                                "Width: {:.0} pt   Height: {:.0} pt",
                                n.rect.width(),
                                n.rect.height()
                            )
                        })
                    } else if self.selected.len() > 1 {
                        Some(format!("{} items selected", self.selected.len()))
                    } else {
                        None
                    };
                    if let Some(dim_text) = dims {
                        ui.label(rich(dim_text, 11.5, false, INK));
                        ui.painter().vline(
                            ui.cursor().left() + 3.,
                            ui.max_rect().top() + 5. ..=ui.max_rect().bottom() - 5.,
                            Stroke::new(1_f32, rgb(BORDER)),
                        );
                        ui.add_space(7.);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(watched) = self.watch_file.clone() {
                        let fname = watched
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        if self.external_change {
                            if ui
                                .add(
                                    Button::new(rich(
                                        "Disk changed · Reload",
                                        11.5,
                                        true,
                                        WHITE,
                                    ))
                                    .fill(rgb(ACC))
                                    .corner_radius(3.),
                                )
                                .on_hover_text(format!(
                                    "{fname} changed on disk while you have unsaved edits. Click to reload."
                                ))
                                .clicked()
                            {
                                let _ = self.reload_from_disk(ctx, false);
                            }
                        } else {
                            let (color, label) = if self.live_reload {
                                (0x168648, "● Live")
                            } else {
                                (MUTED, "○ Live off")
                            };
                            let resp = ui
                                .add(
                                    Button::new(
                                        RichText::new(label)
                                            .font(font(11.5, self.live_reload))
                                            .color(rgb(color)),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text(format!(
                                    "Watching {fname} for external AI/MCP edits. Click to toggle."
                                ));
                            if resp.clicked() {
                                self.live_reload = !self.live_reload;
                                self.watch_last_check = 0.;
                            }
                        }
                        ui.painter().vline(
                            ui.cursor().left() + 3.,
                            ui.max_rect().top() + 5. ..=ui.max_rect().bottom() - 5.,
                            Stroke::new(1_f32, rgb(BORDER)),
                        );
                        ui.add_space(7.);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action(ui, Icon::Fit, "", "Fit page to current window   F", false, true)
                        {
                            self.fit = true
                        }
                        if ui
                            .add_sized(
                                [44., 22.],
                                Button::new(rich(
                                    format!("{:.0}%", 100. * self.zoom),
                                    11.5,
                                    false,
                                    INK,
                                ))
                                .frame(false),
                            )
                            .on_hover_text("Reset zoom to 100%")
                            .clicked()
                        {
                            self.zoom_at(1. / self.zoom, self.last_view.center());
                        }
                        if action(ui, Icon::ZoomIn, "", "Zoom in", false, self.zoom < 4.) {
                            self.zoom_at(1.2, self.last_view.center());
                        }
                        let mut z = self.zoom;
                        ui.spacing_mut().slider_width = 104.;
                        if ui
                            .add(Slider::new(&mut z, 0.1..=4.).logarithmic(true).show_value(false))
                            .on_hover_text("Zoom")
                            .changed()
                        {
                            self.zoom_at(z / self.zoom, self.last_view.center());
                        }
                        if action(ui, Icon::ZoomOut, "", "Zoom out", false, self.zoom > 0.1) {
                            self.zoom_at(1. / 1.2, self.last_view.center());
                        }
                        ui.add_space(4.);
                        let hint = match self.tool {
                            Tool::Connect => {
                                if self.source.is_some() {
                                    "Choose the destination shape"
                                } else {
                                    "Click the first shape, then the second"
                                }
                            }
                            Tool::Text => "Click the page to place text",
                            Tool::Pan => "Drag the canvas to pan",
                            _ if self.edit.is_some() => {
                                "Enter to finish   ·   Shift + Enter for new line   ·   Esc to cancel"
                            }
                            _ if self.selected.len() == 1
                                && self.sheet().node(self.selected[0]).is_some()
                                && self.auto_connect =>
                            {
                                "Click arrow to AutoConnect   ·   Drag port to wire"
                            }
                            _ if !self.selected.is_empty() => {
                                "F2 to edit   ·   F3 to format   ·   Del to remove"
                            }
                            _ => "Drag a shape onto the page   ·   Double-click to edit text",
                        };
                        let status = self
                            .notice
                            .as_ref()
                            .filter(|(_, t)| *t > ctx.input(|i| i.time))
                            .map(|v| v.0.as_str());
                        let hint = if ui.available_width() < 280. && self.edit.is_some() {
                            "Enter to finish   ·   Esc to cancel"
                        } else {
                            hint
                        };
                        ui.add(
                            Label::new(rich(
                                status.unwrap_or(hint),
                                11.5,
                                status.is_some(),
                                if status.is_some() { ACC } else { MUTED },
                            ))
                            .truncate(),
                        );
                    });
                });
            });

        // Bottom Row 1 (directly under canvas): Visio / Excel-style Page Tabs bar
        TopBottomPanel::bottom("pagetabs")
            .exact_height(28.)
            .frame(
                Frame::new()
                    .fill(rgb(CHROME))
                    .inner_margin(Margin::symmetric(8, 0)),
            )
            .show(ctx, |ui| {
                ui.painter().hline(
                    ui.max_rect().expand(10.).x_range(),
                    ui.max_rect().top(),
                    Stroke::new(1_f32, rgb(BORDER)),
                );
                ui.spacing_mut().item_spacing.x = 2.;
                ui.horizontal_centered(|ui| {
                    let tabs_w = (ui.available_width() - 48.).clamp(160., 760.);
                    ui.allocate_ui_with_layout(
                        vec2(tabs_w, 27.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ScrollArea::horizontal()
                                .id_salt("tabs")
                                .auto_shrink([true, false])
                                .scroll_bar_visibility(
                                    eg::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.horizontal_centered(|ui| {
                                        for idx in 0..self.book.pages.len() {
                                            let on = idx == self.book.active;
                                            let n = &self.book.pages[idx].name;
                                            let label = if n.is_empty() {
                                                format!("Page-{}", idx + 1)
                                            } else {
                                                n.chars().take(24).collect()
                                            };
                                            let tab = ui
                                                .add(
                                                    Button::new(rich(
                                                        label,
                                                        12.5,
                                                        on,
                                                        if on { ACC } else { MUTED },
                                                    ))
                                                    .fill(rgb(if on { WHITE } else { CHROME }))
                                                    .corner_radius(CornerRadius {
                                                        nw: 0,
                                                        ne: 0,
                                                        sw: 3,
                                                        se: 3,
                                                    }),
                                                )
                                                .on_hover_text("Double-click for page properties");
                                            if on {
                                                ui.painter().hline(
                                                    tab.rect.x_range(),
                                                    tab.rect.bottom() - 1.,
                                                    Stroke::new(2.5_f32, rgb(ACC)),
                                                );
                                            }
                                            if tab.clicked() {
                                                self.finish_edit();
                                                self.commit();
                                                self.book.active = idx;
                                                self.reset_view();
                                            }
                                            if tab.secondary_clicked() {
                                                let pos = tab
                                                    .interact_pointer_pos()
                                                    .unwrap_or(tab.rect.center());
                                                self.open_context_menu(
                                                    pos,
                                                    ContextTarget::PageTab(idx),
                                                );
                                            }
                                            if repeated_click(&tab, tab.id) {
                                                self.format_open = true
                                            }
                                            if on && self.fit {
                                                tab.scroll_to_me(None);
                                            }
                                        }
                                        // Insert Page (+) button right after page tabs (Visio style)
                                        if action(
                                            ui,
                                            Icon::Plus,
                                            "",
                                            "Insert Page",
                                            false,
                                            self.book.pages.len() < 64,
                                        ) {
                                            self.add_page();
                                        }
                                    });
                                });
                        },
                    );
                });
            });

        if self.shapes_open {
            SidePanel::left("shapes")
                .resizable(false)
                .exact_width(236.)
                .frame(
                    Frame::new()
                        .fill(rgb(CHROME))
                        .inner_margin(Margin::symmetric(10, 8)),
                )
                .show(ctx, |ui| {
                    // Right border separating Shapes pane from canvas
                    ui.painter().vline(
                        ui.max_rect().right() + 9.5,
                        ui.max_rect().expand(12.).y_range(),
                        Stroke::new(1_f32, rgb(BORDER)),
                    );
                    ui.horizontal(|ui| {
                        ui.label(rich("Shapes", 15., true, INK));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if action(
                                ui,
                                Icon::CollapseLeft,
                                "",
                                "Collapse Shapes window   ·   Reopen from View",
                                false,
                                true,
                            ) {
                                self.shapes_open = false
                            }
                        });
                    });
                    ui.add_space(4.);
                    // Visio Fluent Search input (white box + bottom focus accent bar)
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
                    let p = ui.painter().clone();
                    p.rect_filled(rect, 4., Color32::WHITE);
                    icon(
                        &p,
                        rect.left_center() + vec2(14., 0.),
                        Icon::Search,
                        rgb(MUTED),
                    );
                    let input = ui.put(
                        rect.shrink2(vec2(28., 3.)),
                        TextEdit::singleline(&mut self.search)
                            .frame(false)
                            .hint_text("Search shapes")
                            .char_limit(40)
                            .margin(Margin::symmetric(0, 3)),
                    );
                    p.rect_stroke(
                        rect,
                        4.,
                        Stroke::new(1_f32, rgb(BORDER)),
                        StrokeKind::Inside,
                    );
                    // Windows 11 Fluent bottom accent line on TextBox
                    p.hline(
                        (rect.left() + 3.)..=(rect.right() - 3.),
                        rect.bottom() - 1.,
                        Stroke::new(
                            if input.has_focus() { 2_f32 } else { 1_f32 },
                            rgb(if input.has_focus() { ACC } else { 0x8a8886 }),
                        ),
                    );
                    if !self.search.is_empty() {
                        let clear = ui.interact(
                            Rect::from_center_size(
                                rect.right_center() - vec2(14., 0.),
                                Vec2::splat(22.),
                            ),
                            ui.id().with("clear"),
                            Sense::click(),
                        );
                        icon(&p, clear.rect.center(), Icon::Close, rgb(MUTED));
                        if clear.on_hover_text("Clear search").clicked() {
                            self.search.clear()
                        }
                    }
                    ui.add_space(4.);
                    let filter = self.search.trim().to_lowercase();
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .id_salt("library")
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(3., 3.);
                            if filter.is_empty() {
                                ui.add_space(2.);
                                ui.label(rich("Quick Shapes", 12., true, MUTED));
                                ui.horizontal(|ui| {
                                    let w = (ui.available_width() - 9.) / 4.;
                                    for k in
                                        [Kind::Process, Kind::Decision, Kind::Terminal, Kind::Store]
                                    {
                                        self.stencil_item(ui, k, vec2(w, 34.), true)
                                    }
                                });
                                ui.add_space(4.);
                            }
                            // Visio Stencil Accordion Header
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 28.),
                                Sense::click(),
                            );
                            let label = if filter.is_empty() {
                                "Basic Flowchart Shapes"
                            } else {
                                "Search results"
                            };
                            ui.painter().rect(
                                r,
                                4.,
                                rgb(if resp.hovered() {
                                    CHROME_HOVER
                                } else {
                                    0xe9e7e5
                                }),
                                Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
                                StrokeKind::Inside,
                            );
                            if filter.is_empty() {
                                icon(
                                    ui.painter(),
                                    r.left_center() + vec2(13., 0.),
                                    if self.stencil { Icon::Down } else { Icon::Up },
                                    rgb(ACC),
                                );
                                if resp.clicked() {
                                    self.stencil = !self.stencil
                                }
                            }
                            ui.painter().text(
                                r.left_center()
                                    + vec2(if filter.is_empty() { 27. } else { 10. }, 0.),
                                Align2::LEFT_CENTER,
                                label,
                                font(12.5, true),
                                rgb(0x323130),
                            );
                            if self.stencil || !filter.is_empty() {
                                ui.add_space(3.);
                                let kinds = matching_shapes(&filter);
                                let services = cloud::search(&filter);
                                if kinds.is_empty() && services.is_empty() {
                                    ui.add_space(12.);
                                    ui.label(rich("No matching shapes", 13., false, MUTED));
                                }
                                let w = (ui.available_width() - 3.) / 2.;
                                let h = ((ui.available_height() - 12.) / 6.).clamp(58., 78.);
                                for row in kinds.chunks(2) {
                                    ui.horizontal(|ui| {
                                        for &k in row {
                                            self.stencil_item(ui, k, vec2(w, h), false)
                                        }
                                    });
                                }
                                if !services.is_empty() {
                                    ui.add_space(4.);
                                    ui.label(rich(
                                        format!("Cloud services ({})", services.len()),
                                        12.,
                                        true,
                                        MUTED,
                                    ));
                                }
                                for s in services.iter().take(MOST_SERVICES) {
                                    self.service_item(ui, s);
                                }
                                if services.len() > MOST_SERVICES {
                                    let more = services.len() - MOST_SERVICES;
                                    ui.label(rich(
                                        format!("{more} more. Type more letters."),
                                        12.,
                                        false,
                                        MUTED,
                                    ));
                                }
                            }
                        });
                });
        }
        if self.format_open {
            SidePanel::right("inspector")
                .resizable(false)
                .exact_width(256.)
                .frame(card())
                .show(ctx, |ui| {
                    ui.painter().vline(
                        ui.max_rect().left() - 15.5,
                        ui.max_rect().expand(16.).y_range(),
                        Stroke::new(1_f32, rgb(BORDER)),
                    );
                    ui.horizontal(|ui| {
                        ui.label(rich(
                            if self.selected.is_empty() {
                                "Page Setup"
                            } else if self.selected.len() == 1
                                && self.sheet().link(self.selected[0]).is_some()
                            {
                                "Format Line"
                            } else {
                                "Format Shape"
                            },
                            15.5,
                            true,
                            INK,
                        ));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if action(ui, Icon::Close, "", "Close pane   F3", false, true) {
                                self.format_open = false
                            }
                        });
                    });
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt("properties")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.inspector(ui));
                });
        }
        if self.mermaid_open {
            self.mermaid_dialog(ctx)
        }
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| self.canvas(ui));
        if self.edit.is_some() {
            self.edit_inline(ctx)
        }
        self.show_context_menu(ctx);
        if self.help {
            self.help_dialog(ctx)
        }
    }
    pub(super) fn add_page(&mut self) {
        if self.book.pages.len() >= 64 {
            return;
        }
        self.finish_edit();
        self.commit();
        self.begin_book();
        let i = self.book.pages.len();
        let index = (1..)
            .find(|j| {
                !self
                    .book
                    .pages
                    .iter()
                    .any(|p| p.name == format!("Page {j}"))
            })
            .unwrap();
        self.book.pages.push(Sheet::blank(&format!("Page {index}")));
        self.book.active = i;
        self.commit();
        self.reset_view();
    }
    fn stencil_item(&mut self, ui: &mut Ui, k: Kind, dims: Vec2, quick: bool) {
        let (r, resp) = ui.allocate_exact_size(dims, Sense::click_and_drag());
        let hot = resp.hovered() || resp.dragged() || resp.has_focus();
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, k.name()));
        let p = ui.painter();
        p.rect(
            r,
            4.,
            rgb(if hot { WASH } else { WHITE }),
            Stroke::new(1_f32, rgb(if hot { ACC } else { BORDER_SUBTLE })),
            StrokeKind::Inside,
        );
        let center = r.center() - vec2(0., if quick { 0. } else { 9. });
        let size = match k {
            Kind::Terminal => vec2(42., 19.),
            Kind::Decision => vec2(36., 26.),
            Kind::Store => vec2(28., 28.),
            Kind::Triangle => vec2(32., 25.),
            Kind::Actor => vec2(24., 30.),
            Kind::Cloud => vec2(38., 24.),
            Kind::Lifeline => vec2(34., 30.),
            Kind::ActorLifeline => vec2(26., 34.),
            Kind::Activation => vec2(7., 28.),
            _ => vec2(38., 22.),
        } * if quick { 0.72 } else { 1. };
        if k == Kind::Text {
            icon(p, center, Icon::Text, rgb(VISIO_BLUE));
        } else {
            draw_shape(
                p,
                k,
                Rect::from_center_size(center, size),
                rgb(if quick || hot { 0xdceafb } else { 0xeff5fc }),
                Stroke::new(1.35_f32, rgb(if quick || hot { ACC } else { VISIO_BLUE })),
            );
        }
        if !quick {
            p.text(
                r.center_bottom() - vec2(0., 11.),
                Align2::CENTER_CENTER,
                k.name(),
                font(11.5, false),
                rgb(INK),
            );
        }
        self.pick_up(ui, &resp, k.into());
        resp.on_hover_cursor(CursorIcon::Grab)
            .on_hover_text(format!(
                "{}   ·   Drag onto the page or click to add",
                k.name()
            ));
    }
    /// A row for a cloud service: its tile, name and vendor.
    fn service_item(&mut self, ui: &mut Ui, s: &'static cloud::Service) {
        let (r, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click_and_drag());
        let hot = resp.hovered() || resp.dragged() || resp.has_focus();
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, s.name));
        if ui.is_rect_visible(r) {
            let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
            p.rect(
                r,
                4.,
                rgb(if hot { WASH } else { WHITE }),
                Stroke::new(1_f32, rgb(if hot { ACC } else { BORDER_SUBTLE })),
                StrokeKind::Inside,
            );
            let tile = Rect::from_center_size(r.left_center() + vec2(18., 0.), Vec2::splat(24.));
            draw_service(&p, s, tile);
            for (dy, text, size, ink) in [(-7., s.name, 12., INK), (8., s.vendor(), 10.5, MUTED)] {
                let at = r.left_center() + vec2(37., dy);
                p.text(at, Align2::LEFT_CENTER, text, font(size, false), rgb(ink));
            }
        }
        self.pick_up(ui, &resp, Stencil::Service(s));
        resp.on_hover_cursor(CursorIcon::Grab)
            .on_hover_text(format!(
                "{} {}   ·   Drag onto the page or click to add\ndraw.io shows the official icon",
                s.vendor(),
                s.name
            ));
    }
    /// Add an item of the Shapes window by click, or start dragging it.
    fn pick_up(&mut self, ui: &Ui, resp: &Response, item: Stencil) {
        let r = resp.rect;
        let pressed=ui.input(|i|i.events.iter().any(|ev|matches!(ev,Event::PointerButton{pos,button:PointerButton::Primary,pressed:true,..} if r.contains(*pos)&&ui.clip_rect().contains(*pos))));
        if resp.clicked() {
            self.insert_near_center(item)
        } else if resp.drag_started()
            || (pressed
                && !self.help
                && self.edit.is_none()
                && ui.ctx().layer_id_at(r.center()) == Some(ui.layer_id()))
        {
            self.change_tool(Tool::Select);
            self.gesture = Gesture::Drop(item)
        }
    }
    fn inspector(&mut self, ui: &mut Ui) {
        let id = self.selected.first().copied().unwrap_or(0);
        if self.selected.is_empty() {
            caption(ui, "Page name");
            let mut name = self.sheet().name.clone();
            let response = ui.add_sized(
                [ui.available_width(), 32.],
                TextEdit::singleline(&mut name)
                    .margin(Margin::symmetric(8, 6))
                    .char_limit(60),
            );
            if response.changed() {
                self.begin();
                self.sheet_mut().name = name;
                self.commit()
            }
            if response.lost_focus() {
                self.commit()
            }
            ui.add_space(10.);
            pair(ui, "Shapes", &self.sheet().nodes.len().to_string());
            pair(ui, "Connectors", &self.sheet().links.len().to_string());
            if self.book.pages.len() > 1
                && ui
                    .button(rich("Remove this page", 13., false, 0xbc3c50))
                    .clicked()
                && super::platform::confirm_yes_no("Remove this page and all its contents?")
            {
                self.finish_edit();
                self.commit();
                self.begin_book();
                self.book.pages.remove(self.book.active);
                self.book.active = self.book.active.saturating_sub(1);
                self.commit();
                self.reset_view();
            }
            divider(ui);
            caption(ui, "Canvas");
            ui.checkbox(&mut self.grid, "Show grid");
            ui.checkbox(&mut self.rulers, "Show rulers");
            ui.checkbox(&mut self.snap, "Snap to grid");
            ui.checkbox(&mut self.minimap, "Show minimap");
            divider(ui);
            caption(ui, "Quick actions");
            if wide(ui, "Fit page to view") {
                self.fit = true
            }
            if wide(ui, "Keyboard shortcuts") {
                self.help = true
            }
            divider(ui);
            caption(ui, "Editing tips");
            ui.label(rich(
                "Drag from a shape’s blue dot to attach an arrow.",
                14.,
                false,
                MUTED,
            ));
            ui.add_space(4.);
            ui.label(rich(
                "Double-click any shape or connector to edit its label.",
                14.,
                false,
                MUTED,
            ));
            return;
        }
        if self.selected.len() == 1 {
            if let Some(node) = self.sheet().node(id).cloned() {
                let mut n = node.clone();
                if n.is_icon() {
                    pair(ui, "Service", &cloud::name(&n.icon));
                } else {
                    pair(ui, "Shape", n.kind.name());
                }
                if action(ui, Icon::Edit, "Edit label", "Edit label   F2", false, true) {
                    self.edit_label(id)
                }
                divider(ui);
                if n.kind != Kind::Text {
                    caption(ui, "Fill");
                    if let Some(i) = palette(ui, n.fill, false) {
                        n.fill = COLORS[i].0;
                        n.stroke = COLORS[i].1;
                    }
                    ui.add_space(4.);
                    caption(ui, "Outline");
                    if let Some(i) = palette(ui, n.stroke, true) {
                        n.stroke = COLORS[i].1;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Width");
                        ui.add(
                            DragValue::new(&mut n.width)
                                .speed(0.1)
                                .range(0.25..=16.)
                                .suffix(" px"),
                        );
                    });
                    divider(ui);
                }
                caption(ui, "Typography");
                ui.horizontal(|ui| {
                    ui.add(
                        DragValue::new(&mut n.size)
                            .range(6.0..=96.)
                            .speed(0.25)
                            .suffix(" px"),
                    );
                    ui.toggle_value(&mut n.bold, rich("Bold", 14., true, INK));
                    let mut c = rgb(n.ink).to_array();
                    let mut data = [c[0], c[1], c[2]];
                    if ui
                        .color_edit_button_srgb(&mut data)
                        .on_hover_text("Text color")
                        .changed()
                    {
                        c[..3].copy_from_slice(&data);
                        n.ink = u32::from_be_bytes([0, c[0], c[1], c[2]]);
                    }
                });
                divider(ui);
                caption(ui, "Dimensions");
                let mut size = n.rect.size();
                ui.horizontal(|ui| {
                    ui.add(
                        DragValue::new(&mut size.x)
                            .range(n.kind.min_size().x..=MAX_EXTENT)
                            .prefix("W  ")
                            .speed(1.),
                    );
                    ui.add(
                        DragValue::new(&mut size.y)
                            .range(n.kind.min_size().y..=MAX_EXTENT)
                            .prefix("H  ")
                            .speed(1.),
                    );
                });
                if size != n.rect.size() {
                    n.rect = Rect::from_center_size(n.rect.center(), size)
                }
                if node != n {
                    self.begin();
                    if let Some(old) = self.sheet_mut().nodes.iter_mut().find(|v| v.id == id) {
                        *old = n
                    }
                }
                let kids = self.sheet().children(id);
                if node.parent.is_some() || !kids.is_empty() {
                    divider(ui);
                    caption(ui, "Group / Container");
                    if let Some(pid) = node.parent {
                        let pname = self
                            .sheet()
                            .node(pid)
                            .map(|p| p.text.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Container");
                        pair(ui, "Inside", pname);
                        if wide(ui, "Detach from container") {
                            self.ungroup();
                        }
                    }
                    if !kids.is_empty() {
                        pair(ui, "Children", &kids.len().to_string());
                        if wide(ui, "Ungroup   Ctrl+Shift+G") {
                            self.ungroup();
                        }
                    }
                }
            } else if let Some(link) = self.sheet().link(id).cloned() {
                let mut e = link.clone();
                if action(
                    ui,
                    Icon::Edit,
                    "Edit label",
                    "Edit connector label",
                    false,
                    true,
                ) {
                    self.edit_label(id)
                }
                divider(ui);
                caption(ui, "Connector");
                ui.checkbox(&mut e.elbow, "Right-angle bends");
                ui.checkbox(&mut e.dashed, "Dashed line");
                ui.checkbox(&mut e.start_arrow, "Start arrow");
                ui.checkbox(&mut e.arrow, "End arrow");
                if wide(ui, "Reverse direction") {
                    std::mem::swap(&mut e.from, &mut e.to);
                    e.ends.reverse();
                    std::mem::swap(&mut e.start_arrow, &mut e.arrow);
                    e.waypoints.reverse();
                }
                if !e.waypoints.is_empty() && wide(ui, "Reset route") {
                    e.waypoints.clear();
                }
                divider(ui);
                caption(ui, "Line color");
                if let Some(i) = palette(ui, e.color, true) {
                    e.color = COLORS[i].1;
                }
                ui.add(
                    DragValue::new(&mut e.width)
                        .range(0.25..=16.)
                        .speed(0.1)
                        .suffix(" px"),
                );
                if link != e {
                    self.begin();
                    if let Some(old) = self.sheet_mut().links.iter_mut().find(|v| v.id == id) {
                        *old = e
                    }
                }
            }
        } else {
            pair(ui, "Selected", &self.selected.len().to_string());
            divider(ui);
            caption(ui, "Group / Container");
            if self
                .selected
                .iter()
                .filter(|id| self.sheet().node(**id).is_some())
                .count()
                >= 2
                && wide(ui, "Group into container   Ctrl+G")
            {
                self.group();
            }
            if self.selected.iter().any(|id| {
                self.sheet().node(*id).is_some_and(|n| n.parent.is_some())
                    || !self.sheet().children(*id).is_empty()
            }) && wide(ui, "Ungroup / Detach   Ctrl+Shift+G")
            {
                self.ungroup();
            }
            divider(ui);
            caption(ui, "Align shapes");
            for (axis, name) in [
                "Align left",
                "Align horizontal centers",
                "Align top",
                "Align vertical centers",
            ]
            .iter()
            .enumerate()
            {
                if wide(ui, name) {
                    self.align(axis)
                }
            }
            divider(ui);
            caption(ui, "Fill");
            if let Some(i) = palette(ui, 0, false) {
                self.begin();
                let selected = self.selected.clone();
                for n in &mut self.sheet_mut().nodes {
                    if selected.contains(&n.id) {
                        (n.fill, n.stroke) = COLORS[i];
                    }
                }
            }
        }
        if matches!(self.gesture, Gesture::Idle) && !ui.input(|i| i.pointer.primary_down()) {
            self.commit();
        }
        divider(ui);
        if self
            .selected
            .iter()
            .any(|id| self.sheet().node(*id).is_some())
            && action(
                ui,
                Icon::Copy,
                "Duplicate",
                "Duplicate   Ctrl+D",
                false,
                true,
            )
        {
            self.copy();
            self.paste()
        }
        if action(ui, Icon::Trash, "Delete", "Delete selection", false, true) {
            self.delete()
        }
    }
    pub(super) fn align(&mut self, axis: usize) {
        self.begin();
        let ids = self.selected.clone();
        let bounds = self
            .sheet()
            .nodes
            .iter()
            .filter(|n| ids.contains(&n.id))
            .fold(Rect::NOTHING, |b, n| b.union(n.rect));
        for n in &mut self.sheet_mut().nodes {
            if ids.contains(&n.id) {
                let r = n.rect;
                let d = match axis {
                    0 => vec2(bounds.left() - r.left(), 0.),
                    1 => vec2(bounds.center().x - r.center().x, 0.),
                    2 => vec2(0., bounds.top() - r.top()),
                    _ => vec2(0., bounds.center().y - r.center().y),
                };
                n.rect = r.translate(d);
            }
        }
        self.commit();
    }
    fn edit_inline(&mut self, ctx: &Context) {
        let id = self.edit.as_ref().unwrap().id;
        let (pos, width, size, bold) = if let Some(n) = self.sheet().node(id) {
            (
                self.screen(n.text_anchor()),
                n.rect.width() * self.zoom,
                n.size * self.zoom,
                n.bold,
            )
        } else if let Some(l) = self.sheet().link(id) {
            (
                self.screen(l.label_point(&l.path(self.sheet()))),
                155.,
                14. * self.zoom,
                true,
            )
        } else {
            self.edit = None;
            return;
        };
        let e = self.edit.as_mut().unwrap();
        let w = width.clamp(138., 360.);
        let size = size.clamp(14., 28.);
        let area = Rect::from_center_size(pos, vec2(w, size * 1.5 + 12.));
        let first = e.first;
        let response = Area::new(eg::Id::new("inline-text").with(id))
            .order(Order::Foreground)
            .movable(false)
            .fixed_pos(area.min)
            .constrain_to(self.last_view)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.6_f32, rgb(ACC)))
                    .corner_radius(2.)
                    .inner_margin(4)
                    .show(ui, |ui| {
                        let mut out = TextEdit::multiline(&mut e.value)
                            .id_salt(id)
                            .desired_rows(1)
                            .desired_width(w - 12.)
                            .font(font(size, bold))
                            .char_limit(4096)
                            .horizontal_align(Align::Center)
                            .frame(false)
                            .margin(2.)
                            .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                            .show(ui);
                        if first {
                            out.response.request_focus();
                            e.first = false;
                            out.state
                                .cursor
                                .set_char_range(Some(eg::text::CCursorRange::two(
                                    eg::text::CCursor::new(0),
                                    eg::text::CCursor::new(e.value.chars().count()),
                                )));
                            out.state.store(ctx, out.response.id);
                        }
                    });
            })
            .response;
        let key = |key| ctx.input(|i| i.key_pressed(key));
        if key(Key::Escape) {
            self.edit = None;
        } else if !first {
            let save = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    Event::Key {
                        key: Key::S,
                        pressed: true,
                        modifiers: m,
                        ..
                    } if m.ctrl || m.command => Some(m.shift),
                    _ => None,
                })
            });
            if let Some(as_new)=save{if self.save(as_new){self.hint(ctx,"Diagram saved")}}
   else if response.clicked_elsewhere()||ctx.input(|i|i.events.iter().any(|e|matches!(e,Event::Key{key:Key::Enter,pressed:true,modifiers,..} if !modifiers.shift))){self.finish_edit()}
        }
    }
    fn help_dialog(&mut self, ctx: &Context) {
        let result = Modal::new(eg::Id::new("help"))
            .frame(dialog())
            .show(ctx, |ui| {
                ui.set_width(360.);
                heading(ui, Icon::Help, "Keyboard shortcuts");
                for (name, key) in [
                    ("Pointer / text / connector", "Ctrl + 1 / 2 / 3"),
                    ("Bold / format pane", "Ctrl + B / F3"),
                    ("Collapse ribbon", "Ctrl + F1"),
                    ("Select / connect / text / pan", "V   C   T   H"),
                    ("Pan canvas", "Space + drag"),
                    ("Zoom / fit", "Wheel / F"),
                    ("Multi-select", "Shift + click"),
                    ("Move selection", "Arrow keys"),
                    ("Bypass snapping", "Alt + drag"),
                    ("Rename selection", "F2 / double-click"),
                    ("Group / ungroup", "Ctrl + G / Ctrl + Shift + G"),
                    ("Duplicate", "Ctrl + D"),
                    ("Undo / redo", "Ctrl + Z / Y"),
                    ("Save / save as", "Ctrl + S / Ctrl + Shift + S"),
                    ("Export SVG / PNG", "Ctrl + E / Ctrl + Shift + E"),
                    ("Mermaid code", "Ctrl + M"),
                    ("Cancel", "Esc"),
                ] {
                    pair(ui, name, key)
                }
                divider(ui);
                if wide(ui, "Done") {
                    self.help = false;
                }
            });
        if result.should_close() {
            self.help = false
        }
    }
    fn mermaid_dialog(&mut self, ctx: &Context) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.mermaid_open = false;
            return;
        }
        let ctrl_enter =
            ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(Key::Enter));
        if ctrl_enter {
            self.import_mermaid(ctx);
            return;
        }

        let mut do_import = false;
        let mut do_load = false;
        let mut do_copy = false;
        let mut do_close = false;

        SidePanel::right("mermaid_panel")
            .exact_width(360.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(rgb(WHITE))
                    .inner_margin(Margin::symmetric(14, 12))
                    .stroke(Stroke::new(1_f32, rgb(BORDER))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    glyph(ui, Icon::Layers, ACC);
                    ui.label(rich("Mermaid Code ↔ Diagram", 15., true, INK));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, res) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                        if res.hovered() {
                            ui.painter().rect_filled(r, 4., rgb(WASH));
                        }
                        icon(ui.painter(), r.center(), Icon::Close, rgb(MUTED));
                        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            do_close = true;
                        }
                    });
                });
                ui.add_space(4.);
                ui.label(rich(
                    "Paste Mermaid flowchart, ER, class or sequence diagram code, or load from canvas. Press Ctrl+Enter to import.",
                    12.,
                    false,
                    MUTED,
                ));
                ui.add_space(8.);

                // Primary action bar above editor so buttons are always visible and clickable.
                ui.horizontal(|ui| {
                    let (r, res) = ui.allocate_exact_size(vec2(130., 32.), Sense::click());
                    let bg = if res.hovered() { 0x184480 } else { ACC };
                    ui.painter().rect_filled(r, 5., rgb(bg));
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "Import to Canvas",
                        font(12.5, true),
                        Color32::WHITE,
                    );
                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        do_import = true;
                    }

                    let (r, res) = ui.allocate_exact_size(vec2(96., 32.), Sense::click());
                    ui.painter().rect(
                        r,
                        5.,
                        rgb(if res.hovered() { WASH } else { SOFT }),
                        Stroke::new(1_f32, rgb(BORDER)),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "From Canvas",
                        font(12., false),
                        rgb(INK),
                    );
                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        do_load = true;
                    }

                    let (r, res) = ui.allocate_exact_size(vec2(48., 32.), Sense::click());
                    ui.painter().rect(
                        r,
                        5.,
                        rgb(if res.hovered() { WASH } else { SOFT }),
                        Stroke::new(1_f32, rgb(BORDER)),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "Copy",
                        font(12., false),
                        rgb(INK),
                    );
                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        do_copy = true;
                    }

                    let prev_live = self.mermaid_live;
                    ui.checkbox(&mut self.mermaid_live, "Live")
                        .on_hover_text("Auto-sync Mermaid code to canvas after 250 ms pause");
                    if self.mermaid_live && !prev_live {
                        self.mermaid_dirty_at = Some(ctx.input(|i| i.time));
                        ctx.request_repaint_after(std::time::Duration::from_millis(260));
                    }
                });

                if let Some(err) = &self.mermaid_error {
                    ui.add_space(6.);
                    ui.label(rich(err, 12., false, 0xbc3c50));
                }
                ui.add_space(8.);
                let mut edited = false;
                ScrollArea::vertical().show(ui, |ui| {
                    let resp = ui.add(
                        TextEdit::multiline(&mut self.mermaid_text)
                            .code_editor()
                            .desired_rows(22)
                            .desired_width(f32::INFINITY),
                    );
                    edited = resp.changed();
                });
                if edited && self.mermaid_live {
                    self.mermaid_dirty_at = Some(ctx.input(|i| i.time));
                    ctx.request_repaint_after(std::time::Duration::from_millis(260));
                }
            });

        if do_import {
            self.import_mermaid(ctx);
        } else if do_load {
            self.mermaid_text = mermaid::encode(self.sheet());
            self.mermaid_error = None;
            self.mermaid_dirty_at = None;
        } else if do_copy {
            ctx.copy_text(self.mermaid_text.clone());
            self.hint(ctx, "Mermaid copied");
        } else if do_close {
            self.mermaid_open = false;
            self.mermaid_dirty_at = None;
        } else if self.mermaid_live {
            if let Some(dirty_at) = self.mermaid_dirty_at {
                let now = ctx.input(|i| i.time);
                if now - dirty_at >= 0.25 {
                    self.import_mermaid_live();
                } else {
                    let rem = ((0.26 - (now - dirty_at)).max(0.01) * 1000.) as u64;
                    ctx.request_repaint_after(std::time::Duration::from_millis(rem));
                }
            }
        }
    }
}
