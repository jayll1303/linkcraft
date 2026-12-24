use super::*;
use widgets::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum ContextTarget {
    Shape(Item),
    Link(Item),
    Canvas(Pos2),
    PageTab(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct ContextMenu {
    pub(super) pos: Pos2,
    pub(super) target: ContextTarget,
}

const MENU_W: f32 = 224.;
const ROW_H: f32 = 28.;

fn menu_frame() -> Frame {
    Frame::new()
        .fill(Color32::WHITE)
        .corner_radius(6)
        .stroke(Stroke::new(1_f32, rgb(BORDER_SUBTLE)))
        .inner_margin(Margin::symmetric(4, 4))
        .shadow(epaint::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(32),
        })
}

fn menu_sep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(MENU_W, 7.), Sense::hover());
    ui.painter().hline(
        (r.left() + 8.)..=(r.right() - 8.),
        r.center().y,
        Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
    );
}

fn menu_row(
    ui: &mut Ui,
    label: &str,
    shortcut: &str,
    ic: Option<Icon>,
    checked: Option<bool>,
    enabled: bool,
    danger: bool,
) -> bool {
    let (r, res) = ui.allocate_exact_size(
        vec2(MENU_W, ROW_H),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hot = enabled && (res.hovered() || res.has_focus());
    let p = ui.painter();
    if hot {
        p.rect_filled(r, 4., rgb(if danger { 0xfde7e9 } else { WASH }));
    }
    let fg = if !enabled {
        0xa19f9d
    } else if danger {
        0xc42b1c
    } else {
        INK
    };
    if let Some(is_on) = checked {
        if is_on {
            // Crisp Fluent checkmark
            let c = r.left_center() + vec2(14., 0.);
            let s = Stroke::new(1.7_f32, rgb(ACC));
            p.line_segment([c + vec2(-4.5, 0.5), c + vec2(-1.2, 3.8)], s);
            p.line_segment([c + vec2(-1.2, 3.8), c + vec2(4.8, -3.5)], s);
        }
    } else if let Some(k) = ic {
        let icon_color = if !enabled {
            0xa19f9d
        } else if danger {
            0xc42b1c
        } else {
            ACC
        };
        icon(p, r.left_center() + vec2(15., 0.), k, rgb(icon_color));
    }
    p.text(
        r.left_center() + vec2(30., 0.),
        Align2::LEFT_CENTER,
        label,
        font(13., false),
        rgb(fg),
    );
    if !shortcut.is_empty() {
        p.text(
            r.right_center() - vec2(10., 0.),
            Align2::RIGHT_CENTER,
            shortcut,
            font(11.5, false),
            rgb(if enabled { MUTED } else { 0xb3b0ad }),
        );
    }
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    enabled && res.clicked()
}

impl Editor {
    pub(super) fn open_context_menu(&mut self, pos: Pos2, target: ContextTarget) {
        self.finish_edit();
        self.commit();
        self.gesture = Gesture::Idle;
        self.context_menu = Some(ContextMenu { pos, target });
    }

    pub(super) fn show_context_menu(&mut self, ctx: &Context) {
        let Some(cm) = self.context_menu else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.context_menu = None;
            return;
        }
        let screen = ctx.screen_rect();
        // Estimate menu height so we flip upward cleanly near bottom edge (e.g. Page Tabs).
        let est_h = match cm.target {
            ContextTarget::Shape(_) => 330.,
            ContextTarget::Link(_) => 255.,
            ContextTarget::Canvas(_) => 320.,
            ContextTarget::PageTab(_) => 136.,
        };
        let mut x = cm.pos.x;
        let mut y = cm.pos.y;
        if x + MENU_W + 16. > screen.right() {
            x = (screen.right() - MENU_W - 16.).max(screen.left() + 6.);
        }
        if matches!(cm.target, ContextTarget::PageTab(_)) || y + est_h + 12. > screen.bottom() {
            y = (y - est_h).max(screen.top() + 8.);
        }
        let menu_pos = pos2(x, y);

        let mut close = false;
        let mut mini_rect: Option<Rect> = None;

        // Signature MS Visio Floating Mini Toolbar above Shape context menu
        if let ContextTarget::Shape(shape_id) = cm.target {
            if let Some(node) = self.sheet().node(shape_id).cloned() {
                let mini_h = 34.;
                let mini_y = if menu_pos.y - mini_h - 6. >= screen.top() + 6. {
                    menu_pos.y - mini_h - 6.
                } else {
                    menu_pos.y + est_h + 6.
                };
                let mini_w = 326.;
                let mini_x = menu_pos
                    .x
                    .min((screen.right() - mini_w - 10.).max(screen.left() + 6.));
                let mini_resp = Area::new(eg::Id::new("visio-mini-toolbar"))
                    .order(Order::Foreground)
                    .fixed_pos(pos2(mini_x, mini_y))
                    .show(ctx, |ui| {
                        menu_frame()
                            .inner_margin(Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 3.;
                                ui.horizontal_centered(|ui| {
                                    // Font size - / readout / + / Bold
                                    for (delta, lbl, tip) in [
                                        (-1.0_f32, "A−", "Decrease font size"),
                                        (1.0_f32, "A+", "Increase font size"),
                                    ] {
                                        let (r, res) =
                                            ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                                        if res.hovered() {
                                            ui.painter().rect_filled(r, 4., rgb(WASH));
                                        }
                                        ui.painter().text(
                                            r.center(),
                                            Align2::CENTER_CENTER,
                                            lbl,
                                            font(12., true),
                                            rgb(INK),
                                        );
                                        if res
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(tip)
                                            .clicked()
                                        {
                                            self.format_nodes(|n| {
                                                n.size = (n.size + delta).clamp(6., 96.);
                                            });
                                        }
                                    }
                                    let (br, bres) =
                                        ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                                    if node.bold || bres.hovered() {
                                        ui.painter().rect_filled(
                                            br,
                                            4.,
                                            rgb(if node.bold { WASH_ACTIVE } else { WASH }),
                                        );
                                    }
                                    ui.painter().text(
                                        br.center(),
                                        Align2::CENTER_CENTER,
                                        "B",
                                        font(13., true),
                                        rgb(if node.bold { ACC } else { INK }),
                                    );
                                    if bres
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text("Bold   Ctrl+B")
                                        .clicked()
                                    {
                                        self.toggle_bold();
                                    }
                                    // Subtle vertical divider
                                    let (dr, _) =
                                        ui.allocate_exact_size(vec2(5., 18.), Sense::hover());
                                    ui.painter().vline(
                                        dr.center().x,
                                        dr.y_range(),
                                        Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
                                    );
                                    // Quick Visio fill swatches
                                    for (idx, (fill, stroke)) in COLORS.iter().copied().enumerate()
                                    {
                                        let (sr, sres) =
                                            ui.allocate_exact_size(vec2(18., 22.), Sense::click());
                                        let active = node.fill == fill;
                                        ui.painter().circle(
                                            sr.center(),
                                            6.5,
                                            rgb(fill),
                                            Stroke::new(
                                                1.2_f32,
                                                rgb(if idx == 0 { 0x9aa3b2 } else { stroke }),
                                            ),
                                        );
                                        if active || sres.hovered() {
                                            ui.painter().circle_stroke(
                                                sr.center(),
                                                8.5,
                                                Stroke::new(
                                                    1.4_f32,
                                                    rgb(if active { ACC } else { MUTED }),
                                                ),
                                            );
                                        }
                                        if sres
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(
                                                [
                                                    "Neutral", "Blue", "Violet", "Pink", "Coral",
                                                    "Amber", "Green", "Cyan",
                                                ][idx],
                                            )
                                            .clicked()
                                        {
                                            self.color = idx;
                                            self.format_nodes(|n| {
                                                if n.kind != Kind::Text {
                                                    (n.fill, n.stroke) = COLORS[idx];
                                                }
                                            });
                                        }
                                    }
                                    let (dr2, _) =
                                        ui.allocate_exact_size(vec2(5., 18.), Sense::hover());
                                    ui.painter().vline(
                                        dr2.center().x,
                                        dr2.y_range(),
                                        Stroke::new(1_f32, rgb(BORDER_SUBTLE)),
                                    );
                                    for (front, ic, tip) in [
                                        (true, Icon::Front, "Bring to Front"),
                                        (false, Icon::Back, "Send to Back"),
                                    ] {
                                        let (rr, rres) =
                                            ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                                        if rres.hovered() {
                                            ui.painter().rect_filled(rr, 4., rgb(WASH));
                                        }
                                        icon(ui.painter(), rr.center(), ic, rgb(ACC));
                                        if rres
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(tip)
                                            .clicked()
                                        {
                                            self.reorder_selection(front);
                                        }
                                    }
                                });
                            });
                    });
                mini_rect = Some(mini_resp.response.rect);
            }
        }

        let menu_resp = Area::new(eg::Id::new("visio-context-menu"))
            .order(Order::Foreground)
            .fixed_pos(menu_pos)
            .show(ctx, |ui| {
                menu_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.;
                    match cm.target {
                        ContextTarget::Shape(shape_id) => {
                            let has_clip = !self.clipboard.nodes.is_empty();
                            let single = self.selected.len() == 1;
                            let can_group = self
                                .selected
                                .iter()
                                .filter(|id| self.sheet().node(**id).is_some())
                                .count()
                                >= 2;
                            let can_ungroup = self.selected.iter().any(|id| {
                                self.sheet()
                                    .node(*id)
                                    .is_some_and(|n| n.kind == Kind::Container)
                            });
                            if menu_row(ui, "Cut", "Ctrl+X", Some(Icon::Cut), None, true, false) {
                                self.copy_with_ctx(ctx);
                                self.delete();
                                close = true;
                            }
                            if menu_row(ui, "Copy", "Ctrl+C", Some(Icon::Copy), None, true, false) {
                                self.copy_with_ctx(ctx);
                                close = true;
                            }
                            if menu_row(
                                ui,
                                "Duplicate",
                                "Ctrl+D",
                                Some(Icon::Plus),
                                None,
                                true,
                                false,
                            ) {
                                self.copy();
                                self.paste();
                                close = true;
                            }
                            if menu_row(
                                ui,
                                "Paste",
                                "Ctrl+V",
                                Some(Icon::Paste),
                                None,
                                has_clip,
                                false,
                            ) {
                                self.paste();
                                close = true;
                            }
                            menu_sep(ui);
                            if menu_row(
                                ui,
                                "Edit Text",
                                "F2",
                                Some(Icon::Edit),
                                None,
                                single,
                                false,
                            ) {
                                self.edit_label(shape_id);
                                close = true;
                            }
                            if menu_row(
                                ui,
                                "Format Shape…",
                                "F3",
                                Some(Icon::Layers),
                                None,
                                true,
                                false,
                            ) {
                                self.format_open = true;
                                close = true;
                            }
                            menu_sep(ui);
                            if menu_row(
                                ui,
                                "Bring to Front",
                                "",
                                Some(Icon::Front),
                                None,
                                true,
                                false,
                            ) {
                                self.reorder_selection(true);
                                close = true;
                            }
                            if menu_row(ui, "Send to Back", "", Some(Icon::Back), None, true, false)
                            {
                                self.reorder_selection(false);
                                close = true;
                            }
                            if can_group
                                && menu_row(
                                    ui,
                                    "Group",
                                    "Ctrl+G",
                                    Some(Icon::Grid),
                                    None,
                                    true,
                                    false,
                                )
                            {
                                self.group();
                                close = true;
                            }
                            if can_ungroup
                                && menu_row(
                                    ui,
                                    "Ungroup",
                                    "Ctrl+Shift+G",
                                    Some(Icon::Grid),
                                    None,
                                    true,
                                    false,
                                )
                            {
                                self.ungroup();
                                close = true;
                            }
                            menu_sep(ui);
                            if menu_row(ui, "Delete", "Del", Some(Icon::Trash), None, true, true) {
                                self.delete();
                                close = true;
                            }
                        }
                        ContextTarget::Link(link_id) => {
                            let link = self.sheet().link(link_id).cloned();
                            if let Some(l) = link {
                                if menu_row(
                                    ui,
                                    "Right-Angle Connector",
                                    "",
                                    None,
                                    Some(l.elbow),
                                    true,
                                    false,
                                ) {
                                    self.begin();
                                    if let Some(e) =
                                        self.sheet_mut().links.iter_mut().find(|e| e.id == link_id)
                                    {
                                        e.elbow = true;
                                    }
                                    self.commit();
                                    close = true;
                                }
                                if menu_row(
                                    ui,
                                    "Straight Connector",
                                    "",
                                    None,
                                    Some(!l.elbow),
                                    true,
                                    false,
                                ) {
                                    self.begin();
                                    if let Some(e) =
                                        self.sheet_mut().links.iter_mut().find(|e| e.id == link_id)
                                    {
                                        e.elbow = false;
                                    }
                                    self.commit();
                                    close = true;
                                }
                                menu_sep(ui);
                                if menu_row(
                                    ui,
                                    "Edit Text",
                                    "F2",
                                    Some(Icon::Edit),
                                    None,
                                    true,
                                    false,
                                ) {
                                    self.edit_label(link_id);
                                    close = true;
                                }
                                if menu_row(
                                    ui,
                                    "Dashed Line",
                                    "",
                                    None,
                                    Some(l.dashed),
                                    true,
                                    false,
                                ) {
                                    self.begin();
                                    if let Some(e) =
                                        self.sheet_mut().links.iter_mut().find(|e| e.id == link_id)
                                    {
                                        e.dashed = !e.dashed;
                                    }
                                    self.commit();
                                    close = true;
                                }
                                if menu_row(
                                    ui,
                                    "Reverse Direction",
                                    "",
                                    Some(Icon::Wire),
                                    None,
                                    true,
                                    false,
                                ) {
                                    self.begin();
                                    if let Some(e) =
                                        self.sheet_mut().links.iter_mut().find(|e| e.id == link_id)
                                    {
                                        std::mem::swap(&mut e.from, &mut e.to);
                                        e.ends.reverse();
                                        e.waypoints.reverse();
                                    }
                                    self.commit();
                                    close = true;
                                }
                                if menu_row(
                                    ui,
                                    "Reset Waypoints",
                                    "",
                                    None,
                                    None,
                                    !l.waypoints.is_empty(),
                                    false,
                                ) {
                                    self.begin();
                                    if let Some(e) =
                                        self.sheet_mut().links.iter_mut().find(|e| e.id == link_id)
                                    {
                                        e.waypoints.clear();
                                    }
                                    self.commit();
                                    close = true;
                                }
                                menu_sep(ui);
                                if menu_row(
                                    ui,
                                    "Format Line…",
                                    "F3",
                                    Some(Icon::Layers),
                                    None,
                                    true,
                                    false,
                                ) {
                                    self.format_open = true;
                                    close = true;
                                }
                                if menu_row(
                                    ui,
                                    "Delete",
                                    "Del",
                                    Some(Icon::Trash),
                                    None,
                                    true,
                                    true,
                                ) {
                                    self.delete();
                                    close = true;
                                }
                            } else {
                                close = true;
                            }
                        }
                        ContextTarget::Canvas(world) => {
                            let has_clip = !self.clipboard.nodes.is_empty();
                            let has_nodes = !self.sheet().nodes.is_empty();
                            if menu_row(
                                ui,
                                "Paste Here",
                                "Ctrl+V",
                                Some(Icon::Paste),
                                None,
                                has_clip,
                                false,
                            ) {
                                self.paste_at(world);
                                close = true;
                            }
                            if menu_row(
                                ui,
                                "Select All",
                                "Ctrl+A",
                                Some(Icon::Select),
                                None,
                                has_nodes,
                                false,
                            ) {
                                self.selected = self.sheet().nodes.iter().map(|n| n.id).collect();
                                close = true;
                            }
                            menu_sep(ui);
                            if menu_row(
                                ui,
                                "Fit to Window",
                                "F",
                                Some(Icon::Fit),
                                None,
                                true,
                                false,
                            ) {
                                self.fit = true;
                                close = true;
                            }
                            if menu_row(ui, "Zoom to 100%", "", Some(Icon::Page), None, true, false)
                            {
                                self.zoom_at(1. / self.zoom, self.last_view.center());
                                close = true;
                            }
                            menu_sep(ui);
                            if menu_row(ui, "Show Grid", "", None, Some(self.grid), true, false) {
                                self.grid = !self.grid;
                                close = true;
                            }
                            if menu_row(ui, "Show Rulers", "", None, Some(self.rulers), true, false)
                            {
                                self.rulers = !self.rulers;
                                close = true;
                            }
                            if menu_row(ui, "Snap to Grid", "", None, Some(self.snap), true, false)
                            {
                                self.snap = !self.snap;
                                close = true;
                            }
                            if menu_row(
                                ui,
                                "AutoConnect",
                                "",
                                None,
                                Some(self.auto_connect),
                                true,
                                false,
                            ) {
                                self.auto_connect = !self.auto_connect;
                                close = true;
                            }
                            menu_sep(ui);
                            if menu_row(
                                ui,
                                "Auto Layout (Top-Down)",
                                "",
                                Some(Icon::Align),
                                None,
                                has_nodes,
                                false,
                            ) {
                                self.auto_layout(ctx, layout::Direction::TopDown);
                                close = true;
                            }
                            if menu_row(
                                ui,
                                "Page Setup…",
                                "F3",
                                Some(Icon::Layers),
                                None,
                                true,
                                false,
                            ) {
                                self.selected.clear();
                                self.format_open = true;
                                close = true;
                            }
                        }
                        ContextTarget::PageTab(idx) => {
                            if menu_row(
                                ui,
                                "Insert Page",
                                "",
                                Some(Icon::Plus),
                                None,
                                self.book.pages.len() < 64,
                                false,
                            ) {
                                self.add_page();
                                close = true;
                            }
                            if menu_row(
                                ui,
                                "Duplicate Page",
                                "",
                                Some(Icon::Copy),
                                None,
                                self.book.pages.len() < 64,
                                false,
                            ) {
                                self.duplicate_page(idx);
                                close = true;
                            }
                            if menu_row(ui, "Rename Page…", "", Some(Icon::Edit), None, true, false)
                            {
                                self.finish_edit();
                                self.commit();
                                if idx < self.book.pages.len() {
                                    self.book.active = idx;
                                }
                                self.selected.clear();
                                self.format_open = true;
                                close = true;
                            }
                            menu_sep(ui);
                            if menu_row(
                                ui,
                                "Delete Page",
                                "",
                                Some(Icon::Trash),
                                None,
                                self.book.pages.len() > 1,
                                true,
                            ) {
                                self.delete_page(idx);
                                close = true;
                            }
                        }
                    }
                });
            });

        // Close on left-click outside both the context menu and mini toolbar
        let outside_click = ctx.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer.interact_pos().is_some_and(|p| {
                    !menu_resp.response.rect.contains(p)
                        && !mini_rect.is_some_and(|r| r.contains(p))
                })
        });
        if close || outside_click {
            self.context_menu = None;
        }
    }
}
