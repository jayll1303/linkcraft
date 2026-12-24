//! Selection shared by the Mermaid code panel and the canvas.
//!
//! Selecting shapes marks their lines and scrolls to the first one. In the other
//! direction the text cursor selects what it is on or nearest to in its line:
//!
//! - a node name or label: that node, also in `style`, `class` and `click` lines
//! - an arrow or its text: that connector; `A & B --> C` selects both
//! - `subgraph` / `namespace` and their `end`: the group
//! - an attribute or method: its entity or class
//! - `activate`, `Note`, `loop`, `else` and so on: that bar, note, block or section
//! - `+` or `-` after a message arrow: the bar it starts or ends
//! - a comment, an empty line, a header or unknown syntax: nothing changes
//!
//! Only moving the cursor selects; typing and text written by the app do not. The
//! canvas moves only for a mouse click on code whose shape is out of view.

use super::{
    widgets::{ACC, WASH},
    *,
};
use linkcraft::mermaid::Mark;
use std::collections::{HashMap, HashSet, VecDeque};

/// Something in a text, recognised when the text is read again. Several can share
/// a `group`, such as the messages between two participants; `label` and order
/// tell those apart.
struct Named {
    group: String,
    label: String,
    id: Item,
}

/// The parts of a text, with the canvas id each had when text and canvas last
/// agreed.
#[derive(Default)]
pub(super) struct Names(Vec<Named>);

impl Names {
    fn read(sheet: &Sheet) -> Self {
        let nodes: HashMap<Item, &Node> = sheet.nodes.iter().map(|n| (n.id, n)).collect();
        let key = |id: Item| nodes.get(&id).map_or("", |n| n.key.as_str());
        let shapes = sheet.nodes.iter().map(|n| match &n.key[..] {
            // Notes, blocks and bars of a sequence diagram have no name.
            "" => Named {
                group: format!("{:?} {}", n.kind, n.parent.map_or("", key)),
                label: n.text.clone(),
                id: n.id,
            },
            key => Named {
                group: format!("{key}\0"),
                label: String::new(),
                id: n.id,
            },
        });
        let links = sheet.links.iter().map(|l| {
            let message = nodes.get(&l.from).is_some_and(|n| n.kind.is_lifeline());
            Named {
                group: format!("{}\0{}", key(l.from), key(l.to)),
                label: if message {
                    l.text.clone()
                } else {
                    String::new()
                },
                id: l.id,
            }
        });
        Self(shapes.chain(links).collect())
    }

    /// `ids` gives the id in `text` of each canvas id.
    pub(super) fn of(text: &str, ids: &HashMap<Item, Item>) -> Self {
        let Ok((sheet, _)) = mermaid::locate(text) else {
            return Self::default();
        };
        let canvas: HashMap<Item, Item> = ids.iter().map(|(c, t)| (*t, *c)).collect();
        let mut out = Self::read(&sheet);
        out.0.retain_mut(|n| match canvas.get(&n.id) {
            Some(id) => {
                n.id = *id;
                true
            }
            None => false,
        });
        out
    }

    /// For each part of `new` that was already here: its id there and here.
    fn pairs(&self, new: &Names) -> Vec<(Item, Item)> {
        let mut groups: HashMap<&str, [Vec<&Named>; 2]> = HashMap::new();
        for (side, names) in [self, new].into_iter().enumerate() {
            for n in &names.0 {
                groups.entry(&n.group).or_default()[side].push(n);
            }
        }
        let mut out = vec![];
        for [old, new] in groups.into_values() {
            let mut by_label: HashMap<&str, VecDeque<Item>> = HashMap::new();
            for n in &old {
                by_label.entry(&n.label).or_default().push_back(n.id);
            }
            let mut found = HashSet::new();
            let mut open = vec![];
            for n in new {
                match by_label.get_mut(&n.label[..]).and_then(VecDeque::pop_front) {
                    Some(id) => {
                        found.insert(id);
                        out.push((n.id, id));
                    }
                    None => open.push(n.id),
                }
            }
            // Only the label was edited.
            let rest: Vec<Item> = (old.iter().map(|n| n.id))
                .filter(|id| !found.contains(id))
                .collect();
            if rest.len() == open.len() {
                out.extend(open.into_iter().zip(rest));
            }
        }
        out
    }

    /// The ids in `new` of the shapes that `ids` are here.
    pub(super) fn follow(&self, ids: &[Item], new: &Names) -> Vec<Item> {
        let moved: HashMap<Item, Item> =
            (self.pairs(new).into_iter()).map(|(n, o)| (o, n)).collect();
        ids.iter().filter_map(|id| moved.get(id).copied()).collect()
    }
}

/// The panel text as last read, with canvas ids.
#[derive(Default)]
pub(super) struct Reading {
    text: String,
    marks: Vec<Mark>,
    /// Byte offset of every line start.
    lines: Vec<usize>,
}

impl Reading {
    fn new(text: &str, names: &Names) -> Self {
        let mut marks = vec![];
        if let Ok((sheet, map)) = mermaid::locate(text) {
            let canvas: HashMap<Item, Item> =
                names.pairs(&Names::read(&sheet)).into_iter().collect();
            marks = map.marks(text, &sheet);
            marks.retain_mut(|m| match canvas.get(&m.id) {
                Some(id) => {
                    m.id = *id;
                    true
                }
                None => false,
            });
        }
        let starts = text.match_indices('\n').map(|(i, _)| i + 1);
        Self {
            marks,
            lines: std::iter::once(0).chain(starts).collect(),
            text: text.into(),
        }
    }

    fn line(&self, offset: usize) -> usize {
        self.lines.partition_point(|start| *start <= offset) - 1
    }

    /// Lines about any of `ids`, sorted.
    fn lines_of(&self, ids: &[Item]) -> Vec<usize> {
        let ids: HashSet<&Item> = ids.iter().collect();
        let mut out: Vec<usize> = (self.marks.iter())
            .filter(|m| ids.contains(&m.id))
            .flat_map(|m| self.line(m.stmt.start)..=self.line(m.stmt.end))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// What the cursor before character `index` is on or nearest to in its line.
    fn at(&self, index: usize) -> Vec<Item> {
        let offset = (self.text.char_indices().nth(index)).map_or(self.text.len(), |(i, _)| i);
        let line = self.line(offset);
        let gap = |m: &Mark| {
            let r = &m.token;
            r.start
                .saturating_sub(offset)
                .max(offset.saturating_sub(r.end))
        };
        let on_line = || {
            self.marks
                .iter()
                .filter(|m| self.line(m.token.start) == line)
        };
        // The first of two equally near marks wins; nodes come before arrows.
        let Some(best) = on_line().min_by_key(|m| gap(m)) else {
            return vec![];
        };
        let mut out: Vec<Item> = on_line()
            .filter(|m| m.token == best.token)
            .map(|m| m.id)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// What the panel and the canvas have already told each other.
#[derive(Default)]
pub(super) struct Follow {
    reading: Reading,
    /// Cursor position that has been acted on; `None` accepts the next one as is.
    cursor: Option<usize>,
    /// Selection the panel has scrolled to, or made itself.
    shown: Vec<Item>,
}

impl Follow {
    /// The app wrote the text or changed ids; nobody moved the cursor.
    pub(super) fn text_replaced(&mut self) {
        self.reading = Reading::default();
        self.cursor = None;
    }
    pub(super) fn selection_kept(&mut self, selected: &[Item]) {
        self.shown = selected.to_vec();
    }
}

/// Fill and edge of a marked line. Selected text stays visible on the fill, and
/// the edge marks the line without relying on a faint tint.
pub(super) fn marker_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (rgb(0x1f3f63), rgb(0x6cb0f5))
    } else {
        (rgb(WASH), rgb(ACC))
    }
}

impl Editor {
    /// Selected shapes that are still the ones the panel text describes.
    fn selection_in_text(&self) -> Vec<Item> {
        let Some(then) = self.mermaid_synced.sheet_of(self.book.active) else {
            return vec![];
        };
        let now = self.sheet();
        let same = |id: &Item| match (then.node(*id), now.node(*id)) {
            (Some(a), Some(b)) => a.key == b.key && (!a.key.is_empty() || a.text == b.text),
            _ => (then.link(*id).zip(now.link(*id)))
                .is_some_and(|(a, b)| (a.from, a.to) == (b.from, b.to)),
        };
        self.selected.iter().copied().filter(same).collect()
    }

    /// The code field. Returns whether the text was edited.
    pub(super) fn mermaid_editor(&mut self, ui: &mut Ui) -> bool {
        let behind = ui.painter().add(Shape::Noop);
        let fill = ui.visuals().extreme_bg_color;
        let out = TextEdit::multiline(&mut self.mermaid_text)
            .id_salt("mermaid_code")
            .code_editor()
            .desired_rows(22)
            .desired_width(f32::INFINITY)
            .background_color(Color32::TRANSPARENT)
            .show(ui);
        let edited = out.response.changed();
        if self.mermaid_follow.reading.text != self.mermaid_text {
            let names = &self.mermaid_synced.names;
            self.mermaid_follow.reading = Reading::new(&self.mermaid_text, names);
        }

        if out.response.has_focus() {
            let pressed = out.response.contains_pointer() && ui.input(|i| i.pointer.any_pressed());
            let cursor = (out.cursor_range)
                .filter(|c| c.is_empty())
                .map(|c| c.primary.ccursor.index);
            let known = self.mermaid_follow.cursor;
            if let Some(at) = cursor {
                if !edited && (pressed || known.is_some_and(|k| k != at)) {
                    self.select_from_code(at, pressed);
                }
            }
            self.mermaid_follow.cursor = cursor.or(known);
        } else {
            self.mermaid_follow.cursor = None;
        }

        let lines = self
            .mermaid_follow
            .reading
            .lines_of(&self.selection_in_text());
        let (marked, edge) = marker_colors(ui.visuals().dark_mode);
        let area = out.response.rect.expand2(vec2(4., 0.));
        let mut shapes = vec![Shape::rect_filled(area.expand2(vec2(0., 2.)), 2., fill)];
        let mut first = None;
        let (mut line, mut next) = (0, lines.iter().peekable());
        for row in &out.galley.rows {
            let Some(&&wanted) = next.peek() else { break };
            if line == wanted {
                let y = row.rect.y_range();
                let rect =
                    Rect::from_x_y_ranges(area.x_range(), y).translate(vec2(0., out.galley_pos.y));
                first = first.or(Some(rect));
                if ui.is_rect_visible(rect) {
                    let bar = Rect::from_min_size(rect.min, vec2(3., rect.height()));
                    shapes.push(Shape::rect_filled(rect, 0., marked));
                    shapes.push(Shape::rect_filled(bar, 0., edge));
                }
            }
            if row.ends_with_newline {
                if line == wanted {
                    next.next();
                }
                line += 1;
            }
        }
        ui.painter().set(behind, Shape::Vec(shapes));

        if edited || self.selected.is_empty() {
            self.mermaid_follow.shown = self.selected.clone();
        } else if let Some(rect) = first.filter(|_| self.mermaid_follow.shown != self.selected) {
            self.mermaid_follow.shown = self.selected.clone();
            if !ui.clip_rect().y_range().contains(rect.top())
                || !ui.clip_rect().y_range().contains(rect.bottom())
            {
                ui.scroll_to_rect(rect, Some(Align::Center));
            }
        }
        edited
    }

    fn select_from_code(&mut self, cursor: usize, clicked: bool) {
        let busy =
            self.before.is_some() || self.edit.is_some() || !matches!(self.gesture, Gesture::Idle);
        let ids = self.mermaid_follow.reading.at(cursor);
        if busy || ids.is_empty() {
            return;
        }
        let before = std::mem::replace(&mut self.selected, ids);
        // The canvas may have changed since the text was in step with it.
        self.selected = self.selection_in_text();
        if self.selected.is_empty() {
            self.selected = before;
            return;
        }
        self.mermaid_follow.selection_kept(&self.selected);
        if clicked {
            self.reveal_selection();
        }
    }

    /// Pan, without zooming, until the selection can be seen.
    fn reveal_selection(&mut self) {
        let sheet = self.sheet();
        let mut bounds = Rect::NOTHING;
        for id in &self.selected {
            let ends = sheet.link(*id).map(|l| [l.from, l.to]);
            for n in ends.iter().flatten().chain([id]) {
                if let Some(n) = sheet.node(*n) {
                    bounds = bounds.union(n.rect);
                }
            }
        }
        if !bounds.is_positive() || !self.last_view.is_finite() {
            return;
        }
        let shown = Rect::from_min_max(self.screen(bounds.min), self.screen(bounds.max));
        if !self
            .last_view
            .intersects(shown.shrink(shown.size().min_elem() * 0.25))
        {
            self.pan = -bounds.center().to_vec2() * self.zoom;
            self.follow_page = false;
        }
    }
}
