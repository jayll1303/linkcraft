use eframe::egui::{self as eg, *};
use linkcraft::{
    cloud, drawio, export, layout, mermaid,
    model::{Id as Item, Link, *},
    sequence,
    templates::TemplateKind,
    text_import, vsdx,
};
use std::path::{Path, PathBuf};

mod cache;
mod canvas;
mod compare;
mod context_menu;
mod mermaid_select;
mod mermaid_sync;
mod panels;
mod paper;
mod platform;
mod ribbon;
mod widgets;
use context_menu::{ContextMenu, ContextTarget};
use ribbon::Tab;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Select,
    Connect,
    Pan,
    Text,
}
#[derive(Clone, Copy, PartialEq)]
enum ExportFormat {
    Svg,
    Png,
    Pdf,
    Mermaid,
}
/// Something the Shapes window can put on the page.
#[derive(Clone, Copy)]
enum Stencil {
    Shape(Kind),
    Service(&'static cloud::Service),
}
impl From<Kind> for Stencil {
    fn from(k: Kind) -> Self {
        Self::Shape(k)
    }
}
impl Stencil {
    fn name(self) -> &'static str {
        match self {
            Self::Shape(k) => k.name(),
            Self::Service(s) => s.name,
        }
    }
    fn size(self) -> Vec2 {
        match self {
            Self::Shape(k) => k.size(),
            Self::Service(_) => cloud::SIZE,
        }
    }
    fn node(self, id: Item, center: Pos2, color: usize) -> Node {
        match self {
            Self::Shape(k) => Node::new(id, k, center, color),
            Self::Service(s) => s.node(id, center),
        }
    }
}
#[derive(Clone)]
enum Gesture {
    Idle,
    Pan,
    Move(Pos2, Vec<(Item, Rect)>),
    Size(Item, Rect, usize),
    Wire(Item),
    Box(Pos2, Vec<Item>),
    Drop(Stencil),
    Waypoint(Item, usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Guide {
    Vertical { x: f32, y0: f32, y1: f32 },
    Horizontal { y: f32, x0: f32, x1: f32 },
    SpacingH { y: f32, x0: f32, x1: f32, gap: f32 },
    SpacingV { x: f32, y0: f32, y1: f32, gap: f32 },
}
struct Edit {
    id: Item,
    value: String,
    first: bool,
}
#[derive(Clone, PartialEq)]
struct Book {
    pages: Vec<Sheet>,
    active: usize,
    /// Mermaid text behind each page; may be shorter than `pages`.
    sources: Vec<Option<mermaid::Source>>,
}
#[derive(Clone, PartialEq)]
enum Snapshot {
    Sheet {
        page: usize,
        sheet: Sheet,
        source: Option<mermaid::Source>,
    },
    Book(Book),
}
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: Option<std::time::SystemTime>,
    len: u64,
}
#[cfg(not(target_arch = "wasm32"))]
fn file_stamp(path: &Path) -> Option<FileStamp> {
    std::fs::metadata(path).ok().map(|m| FileStamp {
        modified: m.modified().ok(),
        len: m.len(),
    })
}
struct Editor {
    book: Book,
    saved: Vec<Sheet>,
    file: Option<PathBuf>,
    name: String,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    before: Option<Snapshot>,
    route_cache: cache::RouteCache,
    text_cache: cache::TextCache,
    selected: Vec<Item>,
    clipboard: Sheet,
    clipboard_page: Option<usize>,
    paste_offset: f32,
    tool: Tool,
    gesture: Gesture,
    guides: Vec<Guide>,
    drop_container: Option<Item>,
    source: Option<Item>,
    edit: Option<Edit>,
    zoom: f32,
    pan: Vec2,
    fit: bool,
    grid: bool,
    snap: bool,
    minimap: bool,
    color: usize,
    help: bool,
    mermaid_open: bool,
    mermaid_text: String,
    mermaid_error: Option<String>,
    mermaid_live: bool,
    mermaid_dirty_at: Option<f64>,
    mermaid_synced: mermaid_sync::Synced,
    mermaid_follow: mermaid_select::Follow,
    notice: Option<(String, f64)>,
    last_view: Rect,
    tab: Tab,
    collapsed: bool,
    shapes_open: bool,
    format_open: bool,
    search: String,
    stencil: bool,
    rulers: bool,
    auto_connect: bool,
    follow_page: bool,
    elbow: bool,
    context_menu: Option<ContextMenu>,
    compare: Option<compare::Compare>,
    #[cfg(not(target_arch = "wasm32"))]
    live_reload: bool,
    #[cfg(not(target_arch = "wasm32"))]
    watch_file: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    watch_stamp: Option<FileStamp>,
    #[cfg(not(target_arch = "wasm32"))]
    watch_last_check: f64,
    #[cfg(not(target_arch = "wasm32"))]
    external_change: bool,
    #[cfg(target_arch = "wasm32")]
    web_inbox: platform::WebFileInbox,
    #[cfg(target_arch = "wasm32")]
    compare_inbox: platform::WebFileInbox,
}
fn message(title: &str, body: impl AsRef<str>) {
    platform::alert(title, body.as_ref());
}
/// What to tell about a file in a language LinkCraft only reads.
fn imported_text(notes: &[String]) -> String {
    let mut out = "The shapes are arranged automatically and are editable. Save your work under a new name; the original file is not changed.".to_string();
    if !notes.is_empty() {
        out.push_str("\n\nSome parts of the file are not shown:");
        for note in notes.iter().take(8) {
            out.push('\n');
            out.push_str(note);
        }
        if notes.len() > 8 {
            out.push_str(&format!("\nand {} more.", notes.len() - 8));
        }
    }
    out
}
fn mermaid_document(
    text: String,
    prior: Option<&Sheet>,
) -> Result<(drawio::Loaded, Option<String>), String> {
    let doc = drawio::Loaded {
        pages: vec![mermaid::decode_file(&text, prior)?],
        imported: true,
        skipped: 0,
        unread: vec![],
        notes: None,
    };
    Ok((doc, Some(text)))
}
impl Editor {
    fn new() -> Self {
        #[cfg(target_arch = "wasm32")]
        let (pages, name) = {
            let tpl = initial_web_template();
            (tpl.build(), tpl.name().to_string())
        };
        #[cfg(not(target_arch = "wasm32"))]
        let (pages, name) = (vec![Sheet::demo()], "Publishing workflow".to_string());
        Self {
            book: Book::new(pages.clone()),
            saved: pages,
            file: None,
            name,
            undo: vec![],
            redo: vec![],
            before: None,
            route_cache: cache::RouteCache::default(),
            text_cache: cache::TextCache::default(),
            selected: vec![],
            clipboard: Sheet::blank(""),
            clipboard_page: None,
            paste_offset: 0.,
            tool: Tool::Select,
            gesture: Gesture::Idle,
            guides: vec![],
            drop_container: None,
            source: None,
            edit: None,
            zoom: 1.,
            pan: Vec2::ZERO,
            fit: true,
            grid: true,
            snap: true,
            minimap: false,
            color: 1,
            help: false,
            mermaid_open: false,
            mermaid_text: String::new(),
            mermaid_error: None,
            mermaid_live: false,
            mermaid_dirty_at: None,
            mermaid_synced: Default::default(),
            mermaid_follow: Default::default(),
            notice: None,
            last_view: Rect::NOTHING,
            tab: Tab::Home,
            collapsed: false,
            shapes_open: true,
            format_open: false,
            search: String::new(),
            stencil: true,
            rulers: true,
            auto_connect: true,
            follow_page: true,
            elbow: true,
            context_menu: None,
            compare: None,
            #[cfg(not(target_arch = "wasm32"))]
            live_reload: true,
            #[cfg(not(target_arch = "wasm32"))]
            watch_file: None,
            #[cfg(not(target_arch = "wasm32"))]
            watch_stamp: None,
            #[cfg(not(target_arch = "wasm32"))]
            watch_last_check: 0.,
            #[cfg(not(target_arch = "wasm32"))]
            external_change: false,
            #[cfg(target_arch = "wasm32")]
            web_inbox: platform::WebFileInbox::default(),
            #[cfg(target_arch = "wasm32")]
            compare_inbox: platform::WebFileInbox::default(),
        }
    }
    fn sheet(&self) -> &Sheet {
        &self.book.pages[self.book.active]
    }
    fn sheet_mut(&mut self) -> &mut Sheet {
        &mut self.book.pages[self.book.active]
    }
    fn dirty(&self) -> bool {
        self.book.pages != self.saved
    }
    fn hint(&mut self, ctx: &Context, msg: &str) {
        self.notice = Some((msg.into(), ctx.input(|i| i.time) + 3.5));
        ctx.request_repaint_after(std::time::Duration::from_millis(3600))
    }
    fn begin(&mut self) {
        if self.before.is_none() {
            let page = self.book.active;
            self.before = Some(Snapshot::Sheet {
                page,
                sheet: self.book.pages[page].clone(),
                source: self.book.source(page).cloned(),
            });
        }
    }
    fn begin_book(&mut self) {
        if self.before.is_none() {
            self.before = Some(Snapshot::Book(self.book.clone()));
        }
    }
    fn commit(&mut self) {
        if let Some(snap) = self.before.take() {
            let changed = match &snap {
                Snapshot::Sheet {
                    page,
                    sheet,
                    source,
                } => {
                    self.book.pages.get(*page).is_none_or(|cur| cur != sheet)
                        || source.is_some() && self.book.source(*page) != source.as_ref()
                }
                Snapshot::Book(book) => book != &self.book,
            };
            if changed {
                if self.undo.len() >= 60 {
                    self.undo.remove(0);
                }
                self.undo.push(snap);
                self.redo.clear();
            }
        }
    }
    fn cancel(&mut self) {
        if let Some(snap) = self.before.take() {
            match snap {
                Snapshot::Sheet { page, sheet, .. } => {
                    if let Some(slot) = self.book.pages.get_mut(page) {
                        *slot = sheet;
                    }
                }
                Snapshot::Book(book) => self.book = book,
            }
        }
        self.gesture = Gesture::Idle;
        self.guides.clear();
        self.drop_container = None;
        self.source = None;
        self.edit = None;
        self.context_menu = None;
        self.tool = Tool::Select;
    }
    fn reset_view(&mut self) {
        self.cancel();
        self.selected.clear();
        self.fit = true;
    }
    fn history(&mut self, redo: bool) {
        self.finish_edit();
        self.commit();
        let from = if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        };
        if let Some(snap) = from {
            let (switched, inverse) = match snap {
                Snapshot::Sheet {
                    page,
                    sheet,
                    source,
                } if page < self.book.pages.len() => {
                    let switched = self.book.active != page;
                    self.book.active = page;
                    let old = std::mem::replace(&mut self.book.pages[page], sheet);
                    let old_source = self.book.source(page).cloned();
                    if let Some(source) = source {
                        self.book.set_source(page, source);
                    }
                    let inverse = Snapshot::Sheet {
                        page,
                        sheet: old,
                        source: old_source,
                    };
                    (switched, inverse)
                }
                Snapshot::Sheet { .. } => return,
                Snapshot::Book(book) => {
                    let switched = self.book.active != book.active;
                    let old = std::mem::replace(&mut self.book, book);
                    (switched, Snapshot::Book(old))
                }
            };
            if redo {
                self.undo.push(inverse)
            } else {
                self.redo.push(inverse)
            }
            self.cancel();
            self.selected.clear();
            self.fit |= switched;
        }
    }
    fn change_tool(&mut self, t: Tool) {
        self.finish_edit();
        self.commit();
        self.cancel();
        self.tool = t;
    }
    fn edit_label(&mut self, id: Item) {
        let val = self
            .sheet()
            .node(id)
            .map(|n| n.text.clone())
            .or_else(|| self.sheet().link(id).map(|e| e.text.clone()));
        if let Some(value) = val {
            self.selected = vec![id];
            self.edit = Some(Edit {
                id,
                value,
                first: true,
            });
        }
    }
    fn finish_edit(&mut self) {
        if let Some(e) = self.edit.take() {
            self.begin();
            let s = self.sheet_mut();
            if let Some(n) = s.nodes.iter_mut().find(|n| n.id == e.id) {
                n.text = e.value;
            } else if let Some(l) = s.links.iter_mut().find(|l| l.id == e.id) {
                l.text = e.value;
            }
            self.commit();
        }
    }
    fn insert_near_center(&mut self, item: impl Into<Stencil>) {
        let k = item.into();
        let center = if self.last_view.is_finite() {
            self.world(self.last_view.center())
        } else {
            Pos2::ZERO
        };
        let mut chosen = center;
        let mut min = f32::INFINITY;
        let d = k.size() + vec2(28., 28.);
        for y in -4i32..=4 {
            for x in -4i32..=4 {
                let pt = center + vec2(x as f32 * d.x, y as f32 * d.y);
                let rect = Rect::from_center_size(pt, k.size()).expand(8.);
                let inside = self.last_view.shrink(4.).contains_rect(Rect::from_min_max(
                    self.screen(rect.min),
                    self.screen(rect.max),
                ));
                let overlap = self
                    .sheet()
                    .nodes
                    .iter()
                    .map(|n| n.rect.intersect(rect))
                    .filter(|r| r.is_positive())
                    .map(|r| r.area())
                    .sum::<f32>();
                let score = pt.distance(center) + overlap + if inside { 0. } else { 1_000_000. };
                if score < min {
                    min = score;
                    chosen = pt;
                }
            }
        }
        self.insert(k, chosen);
    }
    fn insert(&mut self, item: impl Into<Stencil>, mut center: Pos2) {
        let item = item.into();
        if self.sheet().nodes.len() + self.sheet().links.len() >= 3000 {
            return;
        }
        self.finish_edit();
        self.begin();
        if self.snap {
            center = snap_pos(center)
        }
        let id = self.sheet().next();
        let n = item.node(id, center, self.color);
        self.sheet_mut().nodes.push(n);
        self.selected = vec![id];
        self.commit();
        self.change_tool(Tool::Select);
        if matches!(item, Stencil::Shape(Kind::Text)) {
            self.edit_label(id)
        }
    }
    /// `pointer_y` is where the line was dropped; it places a sequence message.
    fn connect(&mut self, from: Item, to: Item, pointer_y: Option<f32>) {
        if from == to
            || self.sheet().node(from).is_none()
            || self.sheet().node(to).is_none()
            || self.sheet().nodes.len() + self.sheet().links.len() >= 3000
        {
            return;
        }
        self.begin();
        let id = self.sheet().next();
        let mut line = Link::new(id, from, to);
        line.elbow = self.elbow;
        if let Some(route) = sequence::new_message_route(self.sheet(), from, to, pointer_y) {
            line.waypoints = route;
            line.elbow = false;
        }
        self.sheet_mut().links.push(line);
        self.selected = vec![id];
        self.source = None;
        self.commit();
    }
    fn delete(&mut self) {
        self.begin();
        let ids = std::mem::take(&mut self.selected);
        self.sheet_mut().remove(&ids);
        self.source = None;
        self.commit();
    }
    fn group(&mut self) {
        self.finish_edit();
        self.begin();
        let color = self.color;
        let ids = self.selected.clone();
        if let Some(gid) = self.sheet_mut().group_selection(&ids, color) {
            self.selected = vec![gid];
            self.commit();
        } else {
            self.before = None;
        }
    }
    fn ungroup(&mut self) {
        self.finish_edit();
        self.begin();
        let ids = self.selected.clone();
        let freed = self.sheet_mut().ungroup_selection(&ids);
        if !freed.is_empty() {
            self.selected = freed;
            self.commit();
        } else {
            self.before = None;
        }
    }
    fn copy(&mut self) {
        let ids = self.sheet().descendants(&self.selected);
        self.clipboard = Sheet {
            name: "".into(),
            nodes: self
                .sheet()
                .nodes
                .iter()
                .filter(|n| ids.contains(&n.id))
                .cloned()
                .collect(),
            links: self
                .sheet()
                .links
                .iter()
                .filter(|v| v.joins(&ids))
                .cloned()
                .collect(),
            repo: None,
        };
        self.clipboard_page = Some(self.book.active);
        self.paste_offset = 0.;
    }
    fn copy_with_ctx(&mut self, ctx: &Context) {
        self.copy();
        if !self.clipboard.nodes.is_empty() {
            ctx.copy_text(drawio::encode(std::slice::from_ref(&self.clipboard)));
        }
    }
    fn paste_sheet(&mut self, source: &Sheet, offset: f32) {
        if source.nodes.is_empty()
            || self.sheet().nodes.len()
                + self.sheet().links.len()
                + source.nodes.len()
                + source.links.len()
                > 3000
        {
            return;
        }
        self.begin();
        self.selected.clear();
        let mut new_ids = std::collections::HashMap::new();
        let mut next = self.sheet().next();
        let mut data = source.clone();
        for n in &mut data.nodes {
            new_ids.insert(n.id, next);
            n.id = next;
            self.selected.push(next);
            next += 1;
            n.rect = n.rect.translate(Vec2::splat(offset));
        }
        for n in &mut data.nodes {
            n.parent = n.parent.and_then(|p| new_ids.get(&p).copied());
        }
        for l in &mut data.links {
            l.id = next;
            next += 1;
            // A free end is attached to nothing and moves with the copy.
            l.from = new_ids.get(&l.from).copied().unwrap_or(0);
            l.to = new_ids.get(&l.to).copied().unwrap_or(0);
            for end in &mut l.ends {
                if let End::Free(p) = end {
                    *p += Vec2::splat(offset);
                }
            }
            for pt in &mut l.waypoints {
                *pt += Vec2::splat(offset);
            }
        }
        self.sheet_mut().nodes.extend(data.nodes);
        self.sheet_mut().links.extend(data.links);
        self.sheet_mut().ensure_parent_order();
        self.commit();
    }
    fn paste(&mut self) {
        let same_page = self.clipboard_page == Some(self.book.active);
        let offset = if same_page {
            self.paste_offset += 30.;
            self.paste_offset
        } else {
            self.clipboard_page = Some(self.book.active);
            self.paste_offset = 0.;
            0.
        };
        let clip = self.clipboard.clone();
        self.paste_sheet(&clip, offset);
    }
    fn paste_at(&mut self, world: Pos2) {
        let clip = self.clipboard.clone();
        if clip.nodes.is_empty() {
            return;
        }
        let bounds = clip.bounds();
        if !bounds.is_finite() {
            self.paste();
            return;
        }
        let target = if self.snap { snap_pos(world) } else { world };
        let delta = target - bounds.center();
        let mut shifted = clip;
        for n in &mut shifted.nodes {
            n.rect = n.rect.translate(delta);
        }
        for l in &mut shifted.links {
            for pt in &mut l.waypoints {
                *pt += delta;
            }
        }
        self.paste_sheet(&shifted, 0.);
    }
    fn reorder_selection(&mut self, front: bool) {
        if self.selected.is_empty() {
            return;
        }
        self.begin();
        let ids = self.sheet().descendants(&self.selected);
        self.sheet_mut()
            .nodes
            .sort_by_key(|n| ids.contains(&n.id) == front);
        self.sheet_mut().ensure_parent_order();
        self.commit();
    }
    fn duplicate_page(&mut self, idx: usize) {
        if self.book.pages.len() >= 64 || idx >= self.book.pages.len() {
            return;
        }
        self.finish_edit();
        self.commit();
        self.begin_book();
        let mut copy = self.book.pages[idx].clone();
        let base = if copy.name.is_empty() {
            format!("Page {}", idx + 1)
        } else {
            copy.name.clone()
        };
        let mut suffix = 2usize;
        let mut name = format!("{base} ({suffix})");
        while self.book.pages.iter().any(|p| p.name == name) {
            suffix += 1;
            name = format!("{base} ({suffix})");
        }
        copy.name = name;
        let insert_at = idx + 1;
        let source = self.book.source(idx).cloned();
        self.book.insert_page(insert_at, copy, source);
        self.book.active = insert_at;
        self.commit();
        self.reset_view();
    }
    fn delete_page(&mut self, idx: usize) {
        if self.book.pages.len() <= 1 || idx >= self.book.pages.len() {
            return;
        }
        self.finish_edit();
        self.commit();
        self.begin_book();
        self.book.remove_page(idx);
        if self.book.active >= self.book.pages.len() {
            self.book.active = self.book.pages.len() - 1;
        } else if idx < self.book.active {
            self.book.active -= 1;
        }
        self.commit();
        self.reset_view();
    }
    fn paste_text(&mut self, raw: &str) {
        let trimmed = raw.trim();
        if trimmed.contains("<mxfile") || trimmed.contains("<mxGraphModel") {
            if let Ok(loaded) = drawio::decode(trimmed) {
                if let Some(first) = loaded.pages.first().filter(|p| !p.nodes.is_empty()) {
                    self.clipboard = first.clone();
                    self.clipboard_page = None;
                    self.paste_offset = 0.;
                    self.paste_sheet(first, 0.);
                    return;
                }
            }
        }
        self.paste();
    }
    fn selection_or_page_sheet(&self) -> Sheet {
        let ids = self.sheet().descendants(&self.selected);
        let nodes: Vec<Node> = self
            .sheet()
            .nodes
            .iter()
            .filter(|n| ids.contains(&n.id))
            .cloned()
            .collect();
        if nodes.is_empty() {
            return self.sheet().clone();
        }
        let links = self
            .sheet()
            .links
            .iter()
            .filter(|l| l.joins(&ids))
            .cloned()
            .collect();
        Sheet {
            name: self.sheet().name.clone(),
            nodes,
            links,
            repo: None,
        }
    }
    fn copy_svg(&mut self, ctx: &Context) {
        self.finish_edit();
        let target = self.selection_or_page_sheet();
        match export::svg(&target) {
            Ok(svg) => {
                ctx.copy_text(svg);
                self.hint(ctx, "SVG copied to clipboard");
            }
            Err(e) => self.hint(ctx, &e),
        }
    }
    fn copy_png(&mut self, ctx: &Context) {
        self.finish_edit();
        let target = self.selection_or_page_sheet();
        let bytes = match export::svg(&target).and_then(|s| export::png(&s)) {
            Ok(b) => b,
            Err(e) => {
                self.hint(ctx, &e);
                return;
            }
        };
        if write_png_clipboard(&bytes) {
            self.hint(ctx, "PNG copied to clipboard");
        } else {
            use base64::{engine::general_purpose::STANDARD, Engine as _};
            ctx.copy_text(format!("data:image/png;base64,{}", STANDARD.encode(&bytes)));
            self.hint(ctx, "PNG data URI copied to clipboard");
        }
    }
    fn allow_discard(&mut self) -> bool {
        self.finish_edit();
        self.commit();
        if !self.dirty() {
            return true;
        }
        match platform::confirm_discard(&self.name) {
            platform::DiscardChoice::Save => self.save(false),
            platform::DiscardChoice::Discard => true,
            platform::DiscardChoice::Cancel => false,
        }
    }
    fn replace(&mut self, pages: Vec<Sheet>, name: &str, file: Option<PathBuf>) {
        self.reset_view();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.watch_stamp = file.as_deref().and_then(file_stamp);
            self.watch_file = file.clone();
            self.watch_last_check = 0.;
            self.external_change = false;
        }
        self.compare = None;
        self.file = file;
        self.name = name.into();
        self.book = Book::new(pages.clone());
        self.saved = pages;
        self.undo.clear();
        self.redo.clear();
        self.notice = None;
    }
    fn new_doc(&mut self, demo: bool) {
        if self.allow_discard() {
            if demo {
                self.replace(vec![Sheet::demo()], "Publishing workflow", None)
            } else {
                self.replace(vec![Sheet::blank("Page 1")], "Untitled diagram", None)
            }
        }
    }
    fn load_template(&mut self, kind: TemplateKind) {
        if self.allow_discard() {
            self.replace(kind.build(), kind.name(), None);
        }
    }
    fn auto_layout(&mut self, ctx: &Context, dir: layout::Direction) {
        self.finish_edit();
        if self.sheet().nodes.is_empty() {
            return;
        }
        self.begin();
        layout::apply(self.sheet_mut(), dir);
        self.commit();
        self.fit = true;
        self.hint(
            ctx,
            match dir {
                layout::Direction::TopDown => "Auto-layout applied (Top-Down)",
                layout::Direction::LeftRight => "Auto-layout applied (Left-Right)",
            },
        );
    }
    fn browse(&mut self, ctx: &Context) {
        self.pick_file(ctx, false)
    }
    /// Ask for a file, to open it or to compare the diagram with it.
    fn pick_file(&mut self, ctx: &Context, compare: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter(
                    "Diagrams (draw.io, Visio, Mermaid, D2, PlantUML)",
                    &[
                        "drawio", "xml", "vsdx", "vdx", "mmd", "mermaid", "d2", "puml", "plantuml",
                        "pu", "iuml", "wsd",
                    ],
                )
                .pick_file()
            {
                if compare {
                    self.compare_file(ctx, &p)
                } else {
                    self.open(p);
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let inbox = if compare {
                &self.compare_inbox
            } else {
                &self.web_inbox
            };
            platform::trigger_web_file_open(inbox.clone(), ctx.clone());
        }
    }
    /// `text` is the Mermaid text `doc` was read from, if it was.
    fn apply_loaded(
        &mut self,
        doc: drawio::Loaded,
        text: Option<String>,
        mut name: String,
        file: Option<PathBuf>,
    ) {
        if !self.allow_discard() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let watch = file.clone();
        if doc.imported {
            let extra = if doc.skipped == 0 {
                String::new()
            } else {
                format!("\n{} unsupported objects were skipped.", doc.skipped)
            };
            if let Some(notes) = &doc.notes {
                message("Import as a copy", imported_text(notes));
            } else {
                message("Import as a copy", format!("Basic shapes, labels and attached arrows are editable. Some shapes and styles may be simplified. Groups, images and manual routing are not preserved.{extra}\nSave your work under a new name to keep the original intact."));
            }
            name.push_str(" - copy");
        }
        self.replace(doc.pages, &name, (!doc.imported).then_some(file).flatten());
        if let Some(text) = text {
            let source = mermaid::Source::new(&text, self.sheet());
            self.book.set_source(0, source);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = watch {
            self.watch_stamp = file_stamp(&path);
            self.watch_file = Some(path);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    /// `prior` lets a Mermaid reload keep the positions of nodes already on screen.
    /// The second value is the text of a Mermaid file.
    fn load_path(
        p: &Path,
        prior: Option<&Sheet>,
    ) -> Result<(drawio::Loaded, Option<String>), String> {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let doc = match ext.as_str() {
            "vsdx" => vsdx::load(p)?,
            "vdx" => vsdx::load_vdx(p)?,
            "mmd" | "mermaid" => {
                let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
                return mermaid_document(text, prior);
            }
            ext if text_import::reads(ext) => {
                text_import::decode(ext, &std::fs::read(p).map_err(|e| e.to_string())?)?
            }
            _ => drawio::load(p)?,
        };
        Ok((doc, None))
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn open(&mut self, p: PathBuf) {
        let (doc, text) = match Self::load_path(&p, None) {
            Ok(v) => v,
            Err(e) => {
                message("Couldn't open diagram", e);
                return;
            }
        };
        let name = stem(&p);
        self.apply_loaded(doc, text, name, Some(p));
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn reload_from_disk(&mut self, ctx: &Context, silent_on_err: bool) -> bool {
        let Some(path) = self.watch_file.clone() else {
            return false;
        };
        let stamp = file_stamp(&path);
        match Self::load_path(&path, Some(self.sheet())) {
            Ok((doc, text)) => {
                let active = self.book.active.min(doc.pages.len().saturating_sub(1));
                let was_empty = self.sheet().nodes.is_empty();
                self.cancel();
                self.book = Book {
                    pages: doc.pages.clone(),
                    active,
                    sources: vec![text.map(|t| mermaid::Source::new(&t, &doc.pages[0]))],
                };
                self.saved = doc.pages;
                let sheet = &self.book.pages[self.book.active];
                self.selected
                    .retain(|id| sheet.node(*id).is_some() || sheet.link(*id).is_some());
                self.watch_stamp = stamp;
                self.external_change = false;
                if was_empty {
                    self.fit = true;
                }
                self.refresh_mermaid_panel();
                self.hint(ctx, "Live reloaded from disk");
                true
            }
            Err(e) => {
                if !silent_on_err {
                    message("Couldn't reload diagram", e);
                }
                false
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn poll_live_reload(&mut self, ctx: &Context) {
        if !self.live_reload {
            return;
        }
        let Some(path) = self.watch_file.as_ref() else {
            return;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let now = ctx.input(|i| i.time);
        if self.watch_last_check > 0.
            && now >= self.watch_last_check
            && now - self.watch_last_check < 0.45
        {
            return;
        }
        self.watch_last_check = now;
        let Some(stamp) = file_stamp(path) else {
            return;
        };
        if Some(stamp) == self.watch_stamp {
            return;
        }
        if !self.dirty() && self.edit.is_none() && matches!(self.gesture, Gesture::Idle) {
            let _ = self.reload_from_disk(ctx, true);
        } else {
            self.watch_stamp = Some(stamp);
            self.external_change = true;
        }
    }
    /// [`Self::load_path`] for a file that is already in memory.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn load_bytes(
        filename: &str,
        bytes: &[u8],
    ) -> Result<(drawio::Loaded, Option<String>), String> {
        let ext = Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "vsdx" => vsdx::decode(bytes).map(|d| (d, None)),
            "vdx" => std::str::from_utf8(bytes)
                .map_err(|e| format!("Invalid UTF-8 in .vdx: {e}"))
                .and_then(vsdx::decode_vdx)
                .map(|d| (d, None)),
            "mmd" | "mermaid" => std::str::from_utf8(bytes)
                .map_err(|e| format!("Invalid UTF-8 in Mermaid file: {e}"))
                .and_then(|s| mermaid_document(s.to_owned(), None)),
            ext if text_import::reads(ext) => text_import::decode(ext, bytes).map(|d| (d, None)),
            _ => std::str::from_utf8(bytes)
                .map_err(|e| format!("Invalid UTF-8 XML: {e}"))
                .and_then(drawio::decode)
                .map(|d| (d, None)),
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn open_bytes(&mut self, filename: &str, bytes: &[u8]) {
        let (doc, text) = match Self::load_bytes(filename, bytes) {
            Ok(v) => v,
            Err(e) => {
                message("Couldn't open diagram", e);
                return;
            }
        };
        let name = stem(Path::new(filename));
        let name = if name.is_empty() {
            "Imported diagram".to_string()
        } else {
            name
        };
        self.apply_loaded(doc, text, name, None);
    }
    fn save(&mut self, as_new: bool) -> bool {
        self.finish_edit();
        self.commit();
        let contents = drawio::encode(&self.book.pages);
        if let Err(e) = drawio::decode(&contents) {
            message("Unable to save", e);
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = if !as_new && self.file.is_some() {
                self.file.clone()
            } else {
                rfd::FileDialog::new()
                    .add_filter("Draw.io diagram", &["drawio"])
                    .set_file_name(format!("{}.drawio", self.name))
                    .save_file()
            };
            let Some(mut path) = path else { return false };
            if path.extension().is_none() {
                path.set_extension("drawio");
            }
            if let Err(e) = drawio::write(&path, contents.as_bytes()) {
                message("Unable to save", e);
                return false;
            }
            self.saved = self.book.pages.clone();
            self.name = stem(&path);
            self.watch_stamp = file_stamp(&path);
            self.watch_file = Some(path.clone());
            self.external_change = false;
            self.file = Some(path);
            true
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = as_new;
            let filename = format!("{}.drawio", self.name);
            if let Err(e) =
                platform::trigger_web_download(&filename, "application/xml", contents.as_bytes())
            {
                message("Unable to save", e);
                return false;
            }
            self.saved = self.book.pages.clone();
            true
        }
    }
    fn export(&mut self, ctx: &Context, fmt: ExportFormat) {
        self.finish_edit();
        let (ext, mime) = match fmt {
            ExportFormat::Svg => ("svg", "image/svg+xml"),
            ExportFormat::Png => ("png", "image/png"),
            ExportFormat::Pdf => ("pdf", "application/pdf"),
            ExportFormat::Mermaid => ("mmd", "text/plain"),
        };
        let mut done = String::from("Diagram exported");
        let payload: Result<Vec<u8>, String> = match fmt {
            ExportFormat::Mermaid => self.finished_mermaid().map(|new| {
                done = Self::mermaid_notice(&done, self.sheet(), &new);
                new.text.into_bytes()
            }),
            ExportFormat::Svg => export::svg(self.sheet()).map(String::into_bytes),
            ExportFormat::Png => export::svg(self.sheet()).and_then(|s| export::png(&s)),
            ExportFormat::Pdf => export::svg(self.sheet()).and_then(|s| export::pdf(&s)),
        };
        let bytes = match payload {
            Ok(b) => b,
            Err(e) => {
                message("Export", e);
                return;
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = mime;
            let mut dialog = rfd::FileDialog::new()
                .add_filter(ext.to_uppercase(), &[ext])
                .set_file_name(format!("{}.{}", self.name, ext));
            // Offer the Mermaid file the diagram came from.
            if let Some(p) = (self.opened_mermaid_file()).filter(|_| fmt == ExportFormat::Mermaid) {
                if let (Some(dir), Some(file)) = (p.parent(), p.file_name()) {
                    dialog = (dialog.set_directory(dir)).set_file_name(file.to_string_lossy());
                }
            }
            if let Some(mut p) = dialog.save_file() {
                if p.extension().is_none() {
                    p.set_extension(ext);
                }
                let fits = |v: &std::ffi::OsStr| {
                    v.eq_ignore_ascii_case(ext) || ext == "mmd" && v.eq_ignore_ascii_case("mermaid")
                };
                if !p.extension().is_some_and(fits) {
                    message("Export", format!("Choose a .{ext} file."));
                    return;
                }
                match drawio::write(&p, &bytes) {
                    Ok(_) => {
                        // Our own write is not an outside change.
                        if self.watch_file.as_deref() == Some(p.as_path()) {
                            self.watch_stamp = file_stamp(&p);
                        }
                        self.hint(ctx, &done)
                    }
                    Err(e) => message("Export failed", e),
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let filename = format!("{}.{}", self.name, ext);
            match platform::trigger_web_download(&filename, mime, &bytes) {
                Ok(_) => self.hint(ctx, &done),
                Err(e) => message("Export failed", e),
            }
        }
    }
    fn shortcuts(&mut self, ctx: &Context) {
        if self.help || self.mermaid_open || self.edit.is_some() || ctx.wants_keyboard_input() {
            return;
        }
        let modifiers = ctx.input(|i| {
            i.events
                .iter()
                .find_map(|ev| match ev {
                    Event::Key {
                        pressed: true,
                        modifiers,
                        ..
                    } => Some(*modifiers),
                    Event::Copy | Event::Cut | Event::Paste(_) => Some(Modifiers::COMMAND),
                    _ => None,
                })
                .unwrap_or(i.modifiers)
        });
        let (cmd, shift) = (modifiers.command || modifiers.ctrl, modifiers.shift);
        let key = |k| ctx.input(|i| i.key_pressed(k));
        if key(Key::Escape) {
            self.cancel();
            self.selected.clear();
            return;
        }
        if !matches!(self.gesture, Gesture::Idle) {
            return;
        }
        if cmd {
            if key(Key::S) {
                if self.save(shift) {
                    self.hint(ctx, "Diagram saved")
                }
            } else if key(Key::O) {
                self.browse(ctx)
            } else if key(Key::N) {
                self.new_doc(false)
            } else if key(Key::M) {
                self.open_mermaid_modal()
            } else if key(Key::Z) {
                self.history(shift)
            } else if key(Key::Y) {
                self.history(true)
            } else if key(Key::A) {
                self.selected = self.sheet().nodes.iter().map(|n| n.id).collect()
            } else if key(Key::D) {
                self.copy();
                self.paste()
            } else if key(Key::E) {
                self.export(
                    ctx,
                    if shift {
                        ExportFormat::Png
                    } else {
                        ExportFormat::Svg
                    },
                )
            } else if key(Key::Num0) {
                self.fit = true
            } else if key(Key::Num1) {
                self.change_tool(Tool::Select)
            } else if key(Key::Num2) {
                self.change_tool(Tool::Text)
            } else if key(Key::Num3) {
                self.change_tool(Tool::Connect)
            } else if key(Key::B) {
                self.toggle_bold()
            } else if key(Key::G) {
                if shift {
                    self.ungroup()
                } else {
                    self.group()
                }
            } else if key(Key::F1) {
                self.collapsed = !self.collapsed
            } else if key(Key::C)
                || ctx.input(|i| i.events.iter().any(|v| matches!(v, Event::Copy)))
            {
                self.copy_with_ctx(ctx)
            } else if key(Key::X) || ctx.input(|i| i.events.iter().any(|v| matches!(v, Event::Cut)))
            {
                self.copy_with_ctx(ctx);
                self.delete()
            } else if let Some(pasted) = ctx.input(|i| {
                i.events.iter().find_map(|v| match v {
                    Event::Paste(s) => Some(s.clone()),
                    _ => None,
                })
            }) {
                self.paste_text(&pasted)
            } else if key(Key::V) {
                self.paste()
            }
        } else {
            if key(Key::Delete) || key(Key::Backspace) {
                self.delete()
            }
            if key(Key::Enter) || key(Key::F2) {
                if let Some(&id) = self.selected.first() {
                    self.edit_label(id)
                }
            }
            for (k, t) in [
                (Key::V, Tool::Select),
                (Key::C, Tool::Connect),
                (Key::T, Tool::Text),
                (Key::H, Tool::Pan),
            ] {
                if key(k) {
                    self.change_tool(t)
                }
            }
            if key(Key::F) {
                self.fit = true
            }
            if key(Key::F3) {
                self.format_open = !self.format_open
            }
            if key(Key::F1) {
                self.help = true
            }
            for (k, x, y) in [
                (Key::ArrowUp, 0., -1.),
                (Key::ArrowDown, 0., 1.),
                (Key::ArrowLeft, -1., 0.),
                (Key::ArrowRight, 1., 0.),
            ] {
                if key(k) && !self.selected.is_empty() {
                    self.begin();
                    let ids = self.sheet().descendants(&self.selected);
                    for n in &mut self.sheet_mut().nodes {
                        if ids.contains(&n.id) {
                            n.rect = n.rect.translate(vec2(x, y) * if shift { 10. } else { 1. })
                        }
                    }
                    self.commit();
                }
            }
        }
    }
}
fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
fn snap_pos(p: Pos2) -> Pos2 {
    pos2((p.x / 10.).round() * 10., (p.y / 10.).round() * 10.)
}
fn write_png_clipboard(png_bytes: &[u8]) -> bool {
    platform::write_png_clipboard(png_bytes)
}

#[cfg(target_arch = "wasm32")]
fn initial_web_template() -> TemplateKind {
    let search = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if search.contains("template=flowchart") {
        TemplateKind::ApprovalFlowchart
    } else if search.contains("template=swimlane") {
        TemplateKind::SwimlaneProcess
    } else {
        TemplateKind::SystemArchitecture
    }
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        #[cfg(not(target_arch = "wasm32"))]
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_discard() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose)
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.open(path)
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_live_reload(ctx);
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(pending) = self.web_inbox.take_next() {
                self.open_bytes(&pending.name, &pending.bytes);
            }
            if let Some(file) = self.compare_inbox.take_next() {
                match Self::load_bytes(&file.name, &file.bytes) {
                    Ok((doc, _)) => self.compare_with(ctx, file.name, doc.pages),
                    Err(e) => message("Couldn't compare", e),
                }
            }
            if let Some((name, bytes)) = ctx.input(|i| {
                i.raw.dropped_files.first().and_then(|f| {
                    f.bytes
                        .as_ref()
                        .map(|b| (f.name.clone(), b.as_ref().to_vec()))
                })
            }) {
                self.open_bytes(&name, &bytes);
            }
        }
        self.shortcuts(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        ctx.send_viewport_cmd(ViewportCommand::Title(format!(
            "{}{}  —  LinkCraft",
            self.name,
            if self.dirty() { " *" } else { "" }
        )));
        self.panels(ctx);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> eframe::Result {
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1310., 752.])
            .with_min_inner_size([940., 620.])
            .with_icon(widgets::app_icon()),
        centered: true,
        ..Default::default()
    };
    #[cfg(all(feature = "wgpu", not(feature = "glow")))]
    {
        options.renderer = eframe::Renderer::Wgpu;
    }
    #[cfg(all(feature = "wgpu", feature = "glow"))]
    {
        if std::env::var("LINKCRAFT_RENDERER").is_ok_and(|v| v.eq_ignore_ascii_case("wgpu")) {
            options.renderer = eframe::Renderer::Wgpu;
        }
    }
    eframe::run_native(
        "LinkCraft",
        options,
        Box::new(|cc| {
            widgets::setup(&cc.egui_ctx);
            let mut editor = Editor::new();
            if let Some(p) = std::env::args_os().nth(1) {
                editor.open(PathBuf::from(p))
            }
            Ok(Box::new(editor))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
pub fn run_web() {
    use wasm_bindgen::JsCast;

    console_error_panic_hook::set_once();

    wasm_bindgen_futures::spawn_local(async {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(canvas) = document
            .get_element_by_id("linkcraft_canvas")
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            return;
        };

        let start_result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    widgets::setup(&cc.egui_ctx);
                    Ok(Box::new(Editor::new()))
                }),
            )
            .await;

        if let Some(loading) = document.get_element_by_id("loading") {
            match start_result {
                Ok(()) => loading.remove(),
                Err(e) => {
                    loading.set_text_content(Some(&format!("Failed to start LinkCraft: {e:?}")));
                }
            }
        }
    });
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod interactions;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_links_undo_redo_and_cancel() {
        let mut e = Editor::new();
        e.selected = vec![2, 3];
        e.copy();
        e.paste();
        assert_eq!(e.sheet().nodes.len(), 9);
        assert_eq!(e.sheet().links.len(), 8);
        let l = e.sheet().links.last().unwrap();
        assert!(e.selected.contains(&l.from) && e.selected.contains(&l.to));
        e.history(false);
        assert!(!e.dirty());
        e.history(true);
        assert!(e.dirty());
        e.begin();
        e.sheet_mut().nodes.clear();
        e.cancel();
        assert_eq!(e.sheet().nodes.len(), 9);
    }
}
