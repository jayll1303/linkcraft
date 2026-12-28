use super::*;

mod agent_demo;
mod compare_versions;
mod mermaid_selection;
mod mermaid_text;
mod repository;

mod import_text;

#[test]
fn search_includes_flowchart_aliases() {
    assert_eq!(panels::matching_shapes("diamond"), [Kind::Decision]);
    assert_eq!(panels::matching_shapes("cyl"), [Kind::Store]);
    assert_eq!(panels::matching_shapes(""), KINDS);
}

// Feed the real editor without OS dialogs or taking over the desktop.
struct Window {
    ctx: Context,
    e: Editor,
    size: Vec2,
    time: f64,
}
impl Window {
    fn new(w: f32, h: f32) -> Self {
        let ctx = Context::default();
        widgets::setup(&ctx);
        let mut win = Self {
            ctx,
            e: Editor::new(),
            size: vec2(w, h),
            time: 0.,
        };
        for _ in 0..4 {
            win.frame(vec![])
        }
        win
    }
    fn frame(&mut self, events: Vec<Event>) {
        assert!(!self.run(events).shapes.is_empty());
    }
    fn run(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 0.05;
        let raw = RawInput {
            time: Some(self.time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        self.ctx.run(raw, |ctx| {
            self.e.shortcuts(ctx);
            self.e.panels(ctx);
        })
    }
    fn click(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p), button(p, true)]);
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }
    fn key(&mut self, key: Key, ctrl: bool) {
        let key_event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers {
                ctrl,
                command: ctrl,
                ..Default::default()
            },
        };
        self.frame(vec![key_event(true), key_event(false)]);
        self.frame(vec![]);
    }
}
fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn ribbon_commands_work_at_minimum_size() {
    let mut w = Window::new(940., 620.);
    // Insert tab (Row 2: y=36..66, Insert x=130..192)
    w.click(pos2(161., 51.));
    assert_eq!(w.e.tab, Tab::Insert);
    // New page button inside floating ribbon card (y=72..128)
    w.click(pos2(52., 100.));
    assert_eq!(w.e.book.pages.len(), 2);
    assert!(w.e.sheet().nodes.is_empty());
    // Decision shape in Insert Shape group
    w.click(pos2(460., 100.));
    assert_eq!(w.e.sheet().nodes[0].kind, Kind::Decision);
    // Design tab (x=194..256)
    w.click(pos2(225., 51.));
    assert_eq!(w.e.tab, Tab::Design);
    // Orchid palette (i=2)
    w.click(pos2(205., 100.));
    assert_eq!(w.e.sheet().nodes[0].fill, COLORS[2].0);
    // View tab (x=258..320)
    w.click(pos2(289., 51.));
    assert_eq!(w.e.tab, Tab::View);
    // Grid checkbox in Show group
    w.click(pos2(30., 85.));
    assert!(!w.e.grid);
    // Home tab (x=66..128)
    w.click(pos2(97., 51.));
    assert_eq!(w.e.tab, Tab::Home);
    // Format button in Editing group (x=858..914 at 940px)
    w.click(pos2(886., 100.));
    assert!(w.e.format_open);
    w.key(Key::F3, false);
    assert!(!w.e.format_open);
    w.key(Key::F1, true);
    assert!(w.e.collapsed);
    w.click(pos2(97., 51.));
    assert!(!w.e.collapsed);
}
#[test]
fn fast_stencil_drag_autoconnect_and_undo() {
    let mut w = Window::new(1310., 752.);
    let start = pos2(61., 360.);
    let end = w.e.screen(pos2(95., 230.));
    w.frame(vec![
        Event::PointerMoved(start),
        button(start, true),
        Event::PointerMoved(end),
        button(end, false),
    ]);
    assert_eq!(w.e.sheet().nodes.len(), 8);
    let n = w.e.sheet().nodes.last().unwrap().clone();
    assert_eq!(n.kind, Kind::Process);
    assert!(n.rect.center().distance(pos2(95., 230.)) <= 6.);
    let arrow = w.e.screen(n.rect.left_center()) - vec2(20., 0.);
    w.click(arrow);
    assert_eq!(w.e.sheet().nodes.len(), 9);
    assert_eq!(w.e.sheet().links.len(), 8);
    let added = w.e.sheet().nodes.last().unwrap();
    assert!(added.rect.right() < n.rect.left());
    let edge = w.e.sheet().links.last().unwrap();
    assert_eq!((edge.from, edge.to), (n.id, added.id));
    w.key(Key::Z, true);
    assert_eq!(w.e.sheet().nodes.len(), 8);
    assert_eq!(w.e.sheet().links.len(), 7);
    w.key(Key::Y, true);
    assert_eq!(w.e.sheet().nodes.len(), 9);
}
#[test]
fn edit_vietnamese_on_canvas_save_and_reopen() {
    let mut w = Window::new(1310., 752.);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("quy-trinh.drawio");
    w.e.file = Some(path.clone());
    let p = w.e.screen(w.e.sheet().nodes[1].rect.center());
    w.click(p);
    w.click(p);
    assert!(w.e.edit.is_some());
    w.frame(vec![Event::Text("Duyệt bài".into())]);
    w.key(Key::Enter, false);
    assert_eq!(w.e.sheet().nodes[1].text, "Duyệt bài");
    w.key(Key::B, true);
    assert!(!w.e.sheet().nodes[1].bold);
    w.key(Key::S, true);
    assert!(path.exists());
    assert!(!w.e.dirty());
    w.key(Key::F2, false);
    w.frame(vec![Event::Text("Thay đổi".into())]);
    w.key(Key::Escape, false);
    assert_eq!(w.e.sheet().nodes[1].text, "Duyệt bài");
    w.key(Key::F2, false);
    w.frame(vec![Event::Text("Biên tập".into())]);
    w.key(Key::S, true);
    assert!(w.e.edit.is_none());
    let mut e = Editor::new();
    e.open(path);
    assert_eq!(e.sheet().nodes[1].text, "Biên tập");
    assert_eq!(e.sheet().links.len(), 7);
    assert!(export::svg(e.sheet()).unwrap().contains("Biên tập"));
}
#[test]
fn connect_move_and_switch_tools_with_keyboard() {
    let mut w = Window::new(1310., 752.);
    w.key(Key::Num2, true);
    assert!(w.e.tool == Tool::Text);
    w.key(Key::Num1, true);
    assert!(w.e.tool == Tool::Select);
    w.key(Key::Num3, true);
    assert!(w.e.tool == Tool::Connect);
    let p = w.e.screen(w.e.sheet().nodes[0].rect.center());
    let q = w.e.screen(w.e.sheet().nodes[4].rect.center());
    w.click(p);
    w.click(q);
    assert_eq!(w.e.sheet().links.len(), 8);
    let path = w.e.sheet().links.last().unwrap().path(w.e.sheet());
    assert!(w.e.edit.is_none());
    let end = p + vec2(0., 42.);
    w.frame(vec![
        Event::PointerMoved(p),
        button(p, true),
        Event::PointerMoved(end),
        button(end, false),
    ]);
    let moved = w.e.sheet().links.last().unwrap().path(w.e.sheet());

    assert!(moved[0].y > path[0].y + 35.);
    assert_eq!(moved[1], path[1]);
}
#[test]
fn new_document_drag_and_edit_next_shape_with_one_click() {
    let mut w = Window::new(1310., 752.);
    // File tab (x=10..62, y=36..66)
    w.click(pos2(36., 51.));
    assert!(w.ctx.memory(|m| m.any_popup_open()));
    // "New diagram" first menu item below File tab
    w.click(pos2(60., 84.));
    assert!(w.e.sheet().nodes.is_empty());
    // Quick Shapes Process tile
    let shape = pos2(36., 270.);
    let target = w.e.screen(pos2(180., 230.));
    w.frame(vec![Event::PointerMoved(shape), button(shape, true)]);
    w.frame(vec![Event::PointerMoved(target)]);
    w.frame(vec![button(target, false)]);
    assert_eq!(w.e.sheet().nodes.len(), 1);
    assert_eq!(w.e.sheet().nodes[0].kind, Kind::Process);
    let other = w.e.sheet().nodes[0].id;
    w.click(w.e.screen(w.e.sheet().nodes[0].rect.right_center()) + vec2(20., 0.));
    assert_eq!(w.e.sheet().nodes.len(), 2);
    w.key(Key::F2, false);
    w.frame(vec![Event::Text("Đã xong".into())]);
    w.click(target);
    assert_eq!(w.e.sheet().nodes[1].text, "Đã xong");
    assert_eq!(w.e.selected, [other]);
}
#[test]
fn change_color_and_font_then_fit_page() {
    let mut w = Window::new(1310., 752.);
    let at = w.e.screen(w.e.sheet().nodes[0].rect.center());
    w.click(at);
    // Font A+ button (x=239..268, y=73..99)
    w.click(pos2(253., 86.));
    assert_eq!(w.e.sheet().nodes[0].size, 17.);
    // Green shape style swatch (i=4 -> x=720..758, y=76..124)
    w.click(pos2(739., 100.));
    assert_eq!(w.e.sheet().nodes[0].fill, COLORS[6].0);
    let initial = w.e.zoom;
    // Zoom in button in bottom Status Bar (y=726..752)
    w.click(pos2(1197., 739.));
    assert!(w.e.zoom > initial);
    // Fit page button in bottom Status Bar (y=726..752)
    w.click(pos2(1283., 739.));
    assert_eq!(w.e.zoom, initial);
}

#[test]
fn search_and_switch_pages_without_losing_edits() {
    let mut w = Window::new(1310., 752.);
    // Shapes pane search input (x=10..226, y=200..230)
    w.click(pos2(100., 215.));
    w.frame(vec![Event::Text("diamond".into())]);
    assert_eq!(w.e.search, "diamond");
    w.frame(vec![]);
    // First search result (Decision)
    w.click(pos2(60., 305.));
    assert_eq!(w.e.sheet().nodes.len(), 8);
    assert_eq!(w.e.sheet().nodes.last().unwrap().kind, Kind::Decision);
    // Insert Page (+) button in Page Tabs bar (y=698..726) right after "Page 1" tab
    w.click(pos2(84., 712.));
    assert_eq!(w.e.book.pages.len(), 2);
    assert!(w.e.sheet().nodes.is_empty());
    // Switch back to Page 1 tab
    w.click(pos2(36., 712.));
    assert_eq!(w.e.book.active, 0);
    assert_eq!(w.e.sheet().nodes.len(), 8);
}

#[test]
fn drag_connector_waypoint_and_undo() {
    let mut w = Window::new(1310., 752.);
    let link_id = w.e.sheet().links[0].id;
    let pts = w.e.sheet().links[0].path(w.e.sheet());
    let mid = w.e.screen(pts[0].lerp(pts[1], 0.5));
    w.click(mid);
    assert_eq!(w.e.selected, [link_id]);
    let target = mid + vec2(0., 60.);
    w.frame(vec![
        Event::PointerMoved(mid),
        button(mid, true),
        Event::PointerMoved(target),
        button(target, false),
    ]);
    assert_eq!(w.e.sheet().link(link_id).unwrap().waypoints.len(), 1);
    w.key(Key::Z, true);
    assert!(w.e.sheet().link(link_id).unwrap().waypoints.is_empty());
}

#[test]
fn group_drag_moves_children_and_ungroup_restores() {
    let mut w = Window::new(1310., 752.);
    w.e.selected = vec![2, 3];
    w.key(Key::G, true);
    assert_eq!(w.e.selected.len(), 1);
    let gid = w.e.selected[0];
    assert_eq!(w.e.sheet().node(gid).unwrap().kind, Kind::Container);
    assert_eq!(w.e.sheet().node(2).unwrap().parent, Some(gid));
    assert_eq!(w.e.sheet().node(3).unwrap().parent, Some(gid));

    let before_2 = w.e.sheet().node(2).unwrap().rect.min;
    let before_3 = w.e.sheet().node(3).unwrap().rect.min;
    // Drag from the container's header area.
    let container_rect = w.e.sheet().node(gid).unwrap().rect;
    let start =
        w.e.screen(pos2(container_rect.center().x, container_rect.top() + 12.));
    let end = start + vec2(0., 60.);
    w.frame(vec![
        Event::PointerMoved(start),
        button(start, true),
        Event::PointerMoved(end),
        button(end, false),
    ]);
    let after_2 = w.e.sheet().node(2).unwrap().rect.min;
    let after_3 = w.e.sheet().node(3).unwrap().rect.min;
    let dy2 = after_2.y - before_2.y;
    let dy3 = after_3.y - before_3.y;
    assert!(dy2 > 40., "child 2 should move with container: dy={dy2}");
    assert!((dy2 - dy3).abs() < 0.01, "children should move together");

    // Ungroup via Ctrl+Shift+G
    let key_ev = |pressed| Event::Key {
        key: Key::G,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers {
            ctrl: true,
            command: true,
            shift: true,
            ..Default::default()
        },
    };
    w.frame(vec![key_ev(true), key_ev(false)]);
    w.frame(vec![]);
    assert!(w.e.sheet().node(gid).is_none());
    assert_eq!(w.e.sheet().node(2).unwrap().parent, None);
    assert_eq!(w.e.sheet().node(3).unwrap().parent, None);
}

#[test]
fn smart_guides_snap_alignment_and_equal_spacing() {
    let mut w = Window::new(1310., 752.);
    // Build a clean 3-node scene to test center alignment & horizontal equal spacing.
    let mut s = Sheet::blank("Guides");
    s.nodes
        .push(Node::new(2, Kind::Process, pos2(100., 200.), 1));
    s.nodes
        .push(Node::new(3, Kind::Process, pos2(500., 200.), 1));
    s.nodes
        .push(Node::new(4, Kind::Process, pos2(296., 203.), 2));
    w.e.replace(vec![s], "Guides", None);
    for _ in 0..3 {
        w.frame(vec![]);
    }

    // Drag node 4 slightly so it sits within snap tolerance of exact horizontal midpoint (300, 200).
    let start = w.e.screen(w.e.sheet().node(4).unwrap().rect.center());
    let mid_drag = w.e.screen(pos2(298., 201.));
    w.frame(vec![Event::PointerMoved(start), button(start, true)]);
    w.frame(vec![Event::PointerMoved(mid_drag)]);
    // Active drag should snap node 4 to (300, 200) and emit horizontal alignment + equal spacing guides.
    let c = w.e.sheet().node(4).unwrap().rect.center();
    assert!(
        (c.x - 300.).abs() < 0.5,
        "expected equal-spacing x=300, got {}",
        c.x
    );
    assert!(
        (c.y - 200.).abs() < 0.5,
        "expected center-aligned y=200, got {}",
        c.y
    );
    assert!(
        w.e.guides
            .iter()
            .any(|g| matches!(g, Guide::Horizontal { .. })),
        "expected Horizontal guide, got {:?}",
        w.e.guides
    );
    assert!(
        w.e.guides
            .iter()
            .any(|g| matches!(g, Guide::SpacingH { .. })),
        "expected SpacingH guide, got {:?}",
        w.e.guides
    );
    // Releasing clears guides.
    w.frame(vec![button(mid_drag, false)]);
    assert!(w.e.guides.is_empty());
}

#[test]
fn cross_page_clipboard_external_xml_paste_and_svg_copy() {
    let mut w = Window::new(1310., 752.);
    // Group nodes 2 & 3 on Page 1, then copy and paste onto a new Page 2.
    w.e.selected = vec![2, 3];
    w.key(Key::G, true);
    let gid = w.e.selected[0];
    let orig_pos = w.e.sheet().node(gid).unwrap().rect.min;
    w.key(Key::C, true);

    // Add Page 2 and paste there — should paste at exact original coordinates (offset = 0).
    w.e.add_page();
    assert_eq!(w.e.book.active, 1);
    assert!(w.e.sheet().nodes.is_empty());
    w.key(Key::V, true);
    assert_eq!(w.e.sheet().nodes.len(), 3);
    assert_eq!(w.e.sheet().links.len(), 1);
    let pasted_container =
        w.e.sheet()
            .nodes
            .iter()
            .find(|n| n.kind == Kind::Container)
            .unwrap();
    assert_eq!(pasted_container.rect.min, orig_pos);
    assert_eq!(w.e.sheet().children(pasted_container.id).len(), 2);

    // Pasting external draw.io XML via Event::Paste imports its shapes.
    let xml = r#"<mxfile><diagram name="Clip"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="9" parent="1" vertex="1" value="From External" style="ellipse;"><mxGeometry x="40" y="40" width="120" height="60" as="geometry"/></mxCell></root></mxGraphModel></diagram></mxfile>"#;
    w.frame(vec![Event::Paste(xml.into())]);
    assert_eq!(w.e.sheet().nodes.len(), 4);
    assert_eq!(w.e.sheet().nodes.last().unwrap().text, "From External");

    // Selection-scoped SVG export only includes selected node.
    let target = w.e.selection_or_page_sheet();
    let svg = export::svg(&target).unwrap();
    assert!(svg.contains("From External"));
    assert!(!svg.contains("Editorial review"));
}

#[test]
fn mermaid_modal_click_import_and_auto_layout() {
    let mut w = Window::new(1200., 750.);
    // Open Mermaid modal with Ctrl+M
    w.key(Key::M, true);
    assert!(w.e.mermaid_open);
    w.e.mermaid_text =
        "flowchart LR\n  A([Start]) --> B[Service]\n  subgraph Core[\"Backend\"]\n    C[(DB)]\n  end\n  B --> C\n"
            .into();
    w.frame(vec![]);
    // Click "Import to Canvas" button in the docked right Mermaid panel (x ~= 920, y ~= 170..260)
    let mut clicked = false;
    for y in (160..280).step_by(10) {
        w.click(pos2(920., y as f32));
        if !w.e.mermaid_open {
            clicked = true;
            break;
        }
    }
    assert!(
        clicked,
        "Import to Canvas button should close modal on click"
    );
    assert!(w.e.sheet().nodes.iter().any(|n| n.text == "Backend"));
    assert!(w.e.sheet().nodes.iter().any(|n| n.text == "DB"));
}

#[test]
fn route_cache_reuses_paths_and_only_reroutes_affected_edges() {
    let mut w = Window::new(1200., 750.);
    // Create two far-apart pairs of connected nodes on a clean sheet.
    w.e.replace(vec![Sheet::blank("Cache test")], "Cache test", None);
    w.e.insert(Kind::Process, pos2(100., 100.));
    let a = w.e.sheet().nodes.last().unwrap().id;
    w.e.insert(Kind::Process, pos2(320., 100.));
    let b = w.e.sheet().nodes.last().unwrap().id;
    w.e.insert(Kind::Process, pos2(1200., 900.));
    let c = w.e.sheet().nodes.last().unwrap().id;
    w.e.insert(Kind::Process, pos2(1420., 900.));
    let d = w.e.sheet().nodes.last().unwrap().id;
    w.e.connect(a, b, None);
    w.e.connect(c, d, None);

    // The first frame looks for a path for both new edges.
    let base = w.e.route_cache.searched();
    w.frame(vec![]);
    let first = w.e.route_cache.searched();
    assert_eq!(first - base, 2);

    w.frame(vec![]);
    let idle = w.e.route_cache.searched();
    assert_eq!(idle, first, "idle frame must not re-route edges");

    // Moving node A far from C-D should only re-route edge A->B.
    w.e.sheet_mut().nodes[0].rect = w.e.sheet().nodes[0].rect.translate(vec2(10., 20.));
    w.frame(vec![]);
    assert_eq!(
        w.e.route_cache.searched(),
        idle + 1,
        "moving A should only invalidate edge A->B, not distant edge C->D"
    );
}

#[test]
fn page_level_undo_and_book_level_page_add_undo() {
    let mut w = Window::new(1200., 750.);
    w.e.add_page();
    assert_eq!(w.e.book.pages.len(), 2);
    assert!(matches!(w.e.undo.last(), Some(Snapshot::Book(_))));

    // In-page edit should record a lightweight Snapshot::Sheet rather than cloning the whole Book.
    w.e.insert(Kind::Process, pos2(300., 260.));
    assert!(matches!(
        w.e.undo.last(),
        Some(Snapshot::Sheet { page: 1, .. })
    ));
    assert_eq!(w.e.sheet().nodes.len(), 1);

    // Undo in-page edit, then undo add_page.
    w.e.history(false);
    assert_eq!(w.e.sheet().nodes.len(), 0);
    w.e.history(false);
    assert_eq!(w.e.book.pages.len(), 1);

    // Redo both restores Page 2 and its inserted shape.
    w.e.history(true);
    assert_eq!(w.e.book.pages.len(), 2);
    w.e.history(true);
    assert_eq!(w.e.sheet().nodes.len(), 1);
}

#[test]
fn mermaid_live_sync_and_minimap_pan() {
    let mut w = Window::new(1200., 750.);
    w.e.open_mermaid_modal();
    w.e.mermaid_live = true;
    w.e.mermaid_text = "flowchart TD\n  X[Alpha] --> Y[Beta]\n".into();
    w.e.mermaid_dirty_at = Some(0.0);
    // Advance frames so ctx time passes the 250ms debounce threshold.
    for _ in 0..20 {
        w.frame(vec![]);
        if w.e.sheet().nodes.iter().any(|n| n.text == "Alpha") {
            break;
        }
    }
    assert!(
        w.e.mermaid_open,
        "Live Mermaid sync should keep the side panel open"
    );
    assert!(w.e.sheet().nodes.iter().any(|n| n.text == "Alpha"));
    assert!(w.e.sheet().nodes.iter().any(|n| n.text == "Beta"));

    // Close Mermaid panel, enable minimap, and verify clicking inside it pans the canvas.
    w.e.mermaid_open = false;
    w.e.minimap = true;
    w.frame(vec![]);
    let mm =
        w.e.minimap_rect(w.e.last_view)
            .expect("minimap should be visible on 1200x750 viewport");
    let pan_before = w.e.pan;
    w.click(mm.center());
    let view_center_world = w.e.world(w.e.last_view.center());
    let diagram_bounds =
        w.e.sheet()
            .nodes
            .iter()
            .fold(Rect::NOTHING, |b, n| b.union(n.rect));
    assert!(
        diagram_bounds.expand(400.).contains(view_center_world),
        "minimap click should center near diagram, got {view_center_world:?} vs {diagram_bounds:?}"
    );
    w.click(mm.left_top() + vec2(18., 18.));
    assert_ne!(w.e.pan, pan_before, "clicking minimap should pan canvas");
}

#[test]
fn visio_right_click_context_menus_work_for_shape_link_canvas_and_page_tab() {
    let mut w = Window::new(1310., 752.);
    let right_click = |w: &mut Window, p: Pos2| {
        let ev = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        w.frame(vec![Event::PointerMoved(p), ev(true)]);
        w.frame(vec![ev(false)]);
        w.frame(vec![]);
    };

    // 1. Right-click on a Shape opens Shape context menu + selects it
    let node_id = w.e.sheet().nodes[0].id;
    let shape_pos = w.e.screen(w.e.sheet().nodes[0].rect.center());
    right_click(&mut w, shape_pos);
    assert_eq!(w.e.selected, [node_id]);
    assert!(matches!(
        w.e.context_menu.map(|m| m.target),
        Some(ContextTarget::Shape(id)) if id == node_id
    ));
    // Click "Duplicate" (3rd row: 0=Cut, 1=Copy, 2=Duplicate)
    let before_nodes = w.e.sheet().nodes.len();
    w.click(shape_pos + vec2(40., 4. + 2. * 29. + 14.));
    assert_eq!(w.e.sheet().nodes.len(), before_nodes + 1);
    assert!(w.e.context_menu.is_none());

    // 2. Right-click on a Connector opens Link context menu
    let link_id = w.e.sheet().links[0].id;
    let pts = w.e.sheet().links[0].path(w.e.sheet());
    let link_pos = w.e.screen(pts[0].lerp(pts[1], 0.5));
    right_click(&mut w, link_pos);
    assert_eq!(w.e.selected, [link_id]);
    assert!(matches!(
        w.e.context_menu.map(|m| m.target),
        Some(ContextTarget::Link(id)) if id == link_id
    ));
    // Click "Straight Connector" (2nd row)
    w.click(link_pos + vec2(40., 4. + 29. + 14.));
    assert!(!w.e.sheet().link(link_id).unwrap().elbow);
    assert!(w.e.context_menu.is_none());

    // 3. Right-click on Empty Canvas opens Canvas context menu and Esc closes it
    let empty_pos = pos2(300., 220.);
    right_click(&mut w, empty_pos);
    assert!(matches!(
        w.e.context_menu.map(|m| m.target),
        Some(ContextTarget::Canvas(_))
    ));
    w.key(Key::Escape, false);
    assert!(w.e.context_menu.is_none());

    // 4. Right-click on Page Tab opens PageTab context menu & duplicates page
    let tab_pos = pos2(36., 712.);
    right_click(&mut w, tab_pos);
    assert!(matches!(
        w.e.context_menu.map(|m| m.target),
        Some(ContextTarget::PageTab(0))
    ));
    // PageTab menu flips upward (y = 712 - 136 = 576); 2nd row is "Duplicate Page"
    w.click(pos2(36. + 40., 576. + 4. + 29. + 14.));
    assert_eq!(w.e.book.pages.len(), 2);
    assert_eq!(w.e.book.active, 1);
    assert!(w.e.context_menu.is_none());
}

#[test]
fn live_reload_tracks_external_edits_and_protects_dirty_work() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ai_flow.drawio");
    let mut s1 = Sheet::blank("Page 1");
    s1.nodes
        .push(Node::new(2, Kind::Process, pos2(120., 120.), 1));
    s1.nodes[0].text = "Initial Node".into();
    drawio::write(&path, drawio::encode(&[s1]).as_bytes()).unwrap();

    let mut w = Window::new(1200., 750.);
    w.e.open(path.clone());
    assert_eq!(w.e.watch_file.as_deref(), Some(path.as_path()));
    assert_eq!(w.e.sheet().nodes.len(), 1);
    assert_eq!(w.e.sheet().nodes[0].text, "Initial Node");
    assert!(!w.e.dirty());

    // Simulate an AI agent updating the file on disk while the editor is clean.
    let mut s2 = Sheet::blank("Page 1");
    s2.nodes
        .push(Node::new(2, Kind::Process, pos2(120., 120.), 1));
    s2.nodes[0].text = "AI Updated Node".into();
    s2.nodes
        .push(Node::new(3, Kind::Store, pos2(340., 120.), 2));
    s2.nodes[1].text = "Vector DB".into();
    drawio::write(&path, drawio::encode(&[s2]).as_bytes()).unwrap();

    // Advance virtual clock beyond the 0.45s poll interval and poll.
    w.time += 1.0;
    w.frame(vec![]);
    w.e.poll_live_reload(&w.ctx);
    assert_eq!(w.e.sheet().nodes.len(), 2);
    assert_eq!(w.e.sheet().nodes[0].text, "AI Updated Node");
    assert_eq!(w.e.sheet().nodes[1].text, "Vector DB");
    assert!(!w.e.external_change);

    // Make a local unsaved edit, then have the AI update disk again: must NOT clobber user work.
    w.e.insert(Kind::Decision, pos2(520., 120.));
    assert!(w.e.dirty());
    assert_eq!(w.e.sheet().nodes.len(), 3);

    let mut s3 = Sheet::blank("Page 1");
    s3.nodes
        .push(Node::new(2, Kind::Cloud, pos2(180., 180.), 3));
    s3.nodes[0].text = "External Third Version".into();
    drawio::write(&path, drawio::encode(&[s3]).as_bytes()).unwrap();

    w.time += 1.0;
    w.frame(vec![]);
    w.e.poll_live_reload(&w.ctx);
    assert!(w.e.external_change);
    assert_eq!(w.e.sheet().nodes.len(), 3);

    // Explicit reload applies the external version and clears external_change.
    assert!(w.e.reload_from_disk(&w.ctx, false));
    assert!(!w.e.external_change);
    assert!(!w.e.dirty());
    assert_eq!(w.e.sheet().nodes.len(), 1);
    assert_eq!(w.e.sheet().nodes[0].text, "External Third Version");
}

#[test]
fn mermaid_reload_from_disk_keeps_arranged_nodes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flow.mmd");
    std::fs::write(&path, "flowchart LR\n  A[Start] --> B[Build]\n").unwrap();

    let mut w = Window::new(1200., 750.);
    w.e.open(path.clone());
    assert_eq!(w.e.watch_file.as_deref(), Some(path.as_path()));

    // The user drags `Build` somewhere else on the canvas.
    let page = w.e.book.active;
    let b = w.e.book.pages[page]
        .nodes
        .iter_mut()
        .find(|n| n.key == "B")
        .unwrap();
    b.rect = b.rect.translate(vec2(40., 360.));
    let arranged = b.rect;

    // An AI agent rewrites the file with a new step and no layout comments.
    std::fs::write(
        &path,
        "flowchart LR\n  A[Start] --> B[Build]\n  B --> C[Deploy]\n",
    )
    .unwrap();
    assert!(w.e.reload_from_disk(&w.ctx, false));

    let sheet = w.e.sheet();
    assert_eq!(sheet.nodes.len(), 3);
    let b = sheet.nodes.iter().find(|n| n.key == "B").unwrap();
    assert_eq!(
        b.rect, arranged,
        "reload must not undo the user's arrangement"
    );
    assert!(linkcraft::layout::validate_sheet(sheet)
        .overlapping_pairs
        .is_empty());
}

#[test]
fn sequence_diagram_is_edited_on_the_canvas_and_exported_again() {
    let mut w = Window::new(1600., 1000.);
    w.e.open_mermaid_modal();
    w.e.mermaid_text =
        "sequenceDiagram\n  Ann->>Bob: first\n  Bob-->>Ann: second\n  Note over Bob: done\n".into();
    let ctx = w.ctx.clone();
    w.e.import_mermaid(&ctx);
    assert!(w.e.mermaid_error.is_none());
    w.e.mermaid_open = false;
    for _ in 0..4 {
        w.frame(vec![]);
    }

    // Draw a message from Ann's life line to Bob's, between the two others.
    let sheet = w.e.sheet();
    let y = (sheet.links[0].waypoints[0].y + sheet.links[1].waypoints[0].y) / 2.;
    let x = |key: &str| {
        let n = sheet.nodes.iter().find(|n| n.key == key).unwrap();
        n.rect.center().x
    };
    let (from, to) = (w.e.screen(pos2(x("Ann"), y)), w.e.screen(pos2(x("Bob"), y)));
    w.key(Key::Num3, true);
    w.frame(vec![Event::PointerMoved(from), button(from, true)]);
    w.frame(vec![Event::PointerMoved(to), button(to, false)]);
    assert_eq!(w.e.sheet().links.len(), 3);
    let id = w.e.sheet().links[2].id;
    w.e.sheet_mut().links[2].text = "drawn".into();
    let body = |w: &Window| -> Vec<String> {
        mermaid::encode(w.e.sheet())
            .lines()
            .take_while(|l| !l.is_empty())
            .skip(3)
            .map(|l| l.trim().to_string())
            .collect()
    };
    let (first, second, note) = (
        "Ann->>Bob: first",
        "Bob-->>Ann: second",
        "Note over Bob: done",
    );
    assert_eq!(body(&w), [first, "Ann->>Bob: drawn", second, note]);

    // Drag its handle below the second message: the text order follows.
    w.key(Key::Num1, true);
    w.e.selected = vec![id];
    w.frame(vec![]);
    let handle = w.e.sheet().link(id).unwrap().waypoints[0];
    let below = w.e.sheet().links[1].waypoints[0].y + 14.;
    let (p, q) = (w.e.screen(handle), w.e.screen(pos2(handle.x, below)));
    w.frame(vec![Event::PointerMoved(p), button(p, true)]);
    w.frame(vec![Event::PointerMoved(q), button(q, false)]);
    assert_eq!(body(&w), [first, second, "Ann->>Bob: drawn", note]);
}

#[test]
fn real_drawio_files_can_be_edited_on_the_canvas() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drawio-files");
    for name in ["fishbone", "bpmn", "cloud-azure", "uml-use-case"] {
        let loaded = drawio::load(&dir.join(format!("{name}.drawio"))).unwrap();
        let mut w = Window::new(1310., 752.);
        w.e.book.pages = loaded.pages;
        w.e.book.active = 0;
        w.e.selected.clear();
        w.frame(vec![]);
        let (nodes, links) = (w.e.sheet().nodes.len(), w.e.sheet().links.len());
        // Connectors with a loose end can be selected, copied and deleted too.
        w.e.selected = w.e.sheet().nodes.iter().map(|n| n.id).collect();
        let ids: Vec<Item> = w.e.sheet().links.iter().map(|l| l.id).collect();
        w.e.selected.extend(ids);
        w.frame(vec![]);
        w.e.copy();
        w.e.paste();
        w.frame(vec![]);
        assert_eq!(w.e.sheet().nodes.len(), nodes * 2, "{name}");
        assert_eq!(w.e.sheet().links.len(), links * 2, "{name}");
        let id = w.e.sheet().links[0].id;
        w.e.selected = vec![id];
        w.frame(vec![]);
        w.key(Key::Delete, false);
        assert!(w.e.sheet().link(id).is_none(), "{name}");
    }
}

#[test]
fn a_cloud_service_is_found_placed_and_survives_saving() {
    let mut w = Window::new(1310., 752.);
    w.click(pos2(100., 215.));
    w.frame(vec![Event::Text("aws lambda".into())]);
    w.frame(vec![]);
    // Only services match, so the first row sits under the "Cloud services" line.
    let row = pos2(60., 320.);
    w.click(row);
    let placed = w.e.sheet().nodes.last().unwrap().clone();
    assert_eq!(
        (&placed.icon[..], &placed.text[..]),
        ("aws/lambda", "Lambda")
    );
    assert_eq!(w.e.selected, [placed.id]);

    // The same row can be dragged to a place of its own.
    let target = w.e.last_view.center() + vec2(90., 120.);
    w.frame(vec![Event::PointerMoved(row), button(row, true)]);
    w.frame(vec![Event::PointerMoved(target)]);
    w.frame(vec![button(target, false)]);
    let dragged = w.e.sheet().nodes.last().unwrap().clone();
    assert_ne!(dragged.id, placed.id);
    assert_eq!(dragged.icon, "aws/lambda");
    assert!(w.e.screen(dragged.rect.center()).distance(target) < 20.);

    let back = drawio::decode(&drawio::encode(&w.e.book.pages)).unwrap();
    assert_eq!(back.pages, w.e.book.pages);
    w.key(Key::Z, true);
    assert!(w.e.sheet().node(dragged.id).is_none(), "undo removes it");
}

#[test]
fn a_broad_service_search_stays_drawable() {
    let mut w = Window::new(1310., 752.);
    w.click(pos2(100., 215.));
    w.frame(vec![Event::Text("azure".into())]);
    w.frame(vec![]);
    assert!(cloud::search("azure").len() > 600);
    w.frame(vec![]);
}

/// 500 boxes in groups of 20 and 800 arrows, most of them to a box close by.
fn large_sheet() -> Sheet {
    let mut s = Sheet::blank("Large");
    let mut seed = 7_u32;
    let mut random = move |below: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % below
    };
    let mut boxes = vec![];
    for group in 0..25 {
        let at = pos2(
            100. + (group % 5) as f32 * 1200.,
            100. + (group / 5) as f32 * 700.,
        );
        let id = s.next();
        let mut n = Node::new(id, Kind::Container, at, 1);
        n.rect = Rect::from_min_size(at, vec2(1100., 600.));
        n.text = format!("group {group}");
        s.nodes.push(n);
        for i in 0..19 {
            let mut n = Node::new(s.next(), Kind::Process, at, 1);
            let corner = at + vec2(40. + (i % 5) as f32 * 210., 70. + (i / 5) as f32 * 130.);
            n.rect = Rect::from_min_size(corner, vec2(150., 60.));
            n.parent = Some(id);
            boxes.push(n.id);
            s.nodes.push(n);
        }
    }
    while s.links.len() < 800 {
        let from = random(boxes.len());
        let to = match random(10) {
            0 => random(boxes.len()),
            _ => (from / 19) * 19 + random(19),
        };
        if from != to {
            s.links.push(Link::new(s.next(), boxes[from], boxes[to]));
        }
    }
    s
}

#[test]
#[ignore = "measures time"]
fn time_to_drag_a_box_in_a_large_diagram() {
    let mut w = Window::new(1200., 750.);
    w.e.replace(vec![large_sheet()], "Large", None);
    let start = std::time::Instant::now();
    w.frame(vec![]);
    println!("first frame {:?}", start.elapsed());
    w.e.fit = false;
    let id = w.e.sheet().nodes[30].id;
    let mut times = vec![];
    for i in 0..60 {
        let by = vec2(if i % 20 < 10 { 6. } else { -6. }, 3.);
        w.e.sheet_mut()
            .nodes
            .iter_mut()
            .find(|n| n.id == id)
            .unwrap()
            .rect = {
            let r = w.e.sheet().node(id).unwrap().rect;
            r.translate(by)
        };
        let start = std::time::Instant::now();
        w.frame(vec![]);
        times.push(start.elapsed());
    }
    times.sort();
    println!("dragging: middle {:?}, slowest {:?}", times[30], times[59]);
}
