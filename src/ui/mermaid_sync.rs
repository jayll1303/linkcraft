//! Keeps the Mermaid text of a page next to its shapes.
//!
//! A page that came from Mermaid, or was shown in the code panel, remembers its
//! text as a [`Source`]. Every place that writes Mermaid patches that text, so
//! comments, order and formatting survive canvas edits. Sources are part of undo
//! snapshots: undoing an import brings the old text back with the old shapes.

use super::{mermaid_select::Names, *};
use linkcraft::mermaid::Source;
use std::collections::HashMap;

/// What the code panel showed when it last agreed with the canvas.
#[derive(Default)]
pub(super) struct Synced {
    text: String,
    page: usize,
    sheet: Option<Sheet>,
    /// Which canvas shape each name in `text` stands for.
    pub(super) names: Names,
}

impl Synced {
    /// The canvas as it was then, if it was `page`.
    pub(super) fn sheet_of(&self, page: usize) -> Option<&Sheet> {
        self.sheet.as_ref().filter(|_| self.page == page)
    }
}

impl Book {
    pub(super) fn new(pages: Vec<Sheet>) -> Self {
        Self {
            pages,
            active: 0,
            sources: vec![],
        }
    }
    pub(super) fn source(&self, page: usize) -> Option<&Source> {
        self.sources.get(page)?.as_ref()
    }
    pub(super) fn set_source(&mut self, page: usize, source: Source) {
        if self.sources.len() <= page {
            self.sources.resize(page + 1, None);
        }
        self.sources[page] = Some(source);
    }
    pub(super) fn insert_page(&mut self, at: usize, sheet: Sheet, source: Option<Source>) {
        self.pages.insert(at, sheet);
        if self.sources.len() < at {
            self.sources.resize(at, None);
        }
        self.sources.insert(at, source);
    }
    pub(super) fn remove_page(&mut self, at: usize) {
        self.pages.remove(at);
        if at < self.sources.len() {
            self.sources.remove(at);
        }
    }
}

impl Editor {
    /// Put `sheet`, read from the Mermaid `text`, on the current page.
    fn set_page_from_mermaid(&mut self, text: &str, mut sheet: Sheet) {
        let active = self.book.active;
        sequence::keep_others(self.sheet(), &mut sheet);
        // Give undo a text to return to.
        if self.book.source(active).is_none() && !self.sheet().nodes.is_empty() {
            let old = Source::encode(self.sheet());
            self.book.set_source(active, old);
        }
        self.begin();
        self.book.set_source(active, Source::new(text, &sheet));
        self.book.pages[active] = sheet;
        self.selected.clear();
        self.commit();
        // Ids in a sheet just read are those of its text.
        let nodes = self.sheet().nodes.iter().map(|n| n.id);
        let links = self.sheet().links.iter().map(|l| l.id);
        let ids = nodes.chain(links).map(|id| (id, id)).collect();
        self.mark_synced(&ids);
    }

    /// The current page as Mermaid: its own text with the canvas edits patched in.
    pub(super) fn page_mermaid(&self) -> mermaid::Patched {
        match self.book.source(self.book.active) {
            Some(s) => s.patch(self.sheet()),
            None => mermaid::write_new(self.sheet()),
        }
    }

    /// [`Editor::page_mermaid`] to hand out: an error when the text cannot take
    /// what the canvas shows.
    pub(super) fn finished_mermaid(&self) -> Result<mermaid::Patched, String> {
        let new = self.page_mermaid();
        match new.problem().filter(|_| new.scope == mermaid::Scope::Kept) {
            Some(problem) => Err(format!(
                "{problem}. Undo the change, edit the Mermaid text instead, or save as .drawio"
            )),
            None => Ok(new),
        }
    }

    /// What to tell when `sheet` was written as `text`: `done`, and what is
    /// missing there.
    pub(super) fn mermaid_notice(done: &str, sheet: &Sheet, text: &mermaid::Patched) -> String {
        let ids = sheet.nodes.iter().map(|n| n.id);
        let ids = ids.chain(sheet.links.iter().map(|l| l.id));
        let mut out = match ids.filter(|id| !text.ids.contains_key(id)).count() {
            0 => done.into(),
            1 => format!("{done}. 1 item has no Mermaid form and was left out"),
            n => format!("{done}. {n} items have no Mermaid form and were left out"),
        };
        if let Some(problem) = text.problem() {
            out += &format!(". {problem}");
        }
        out
    }

    /// `ids` gives the id in the panel text of each canvas id.
    fn mark_synced(&mut self, ids: &HashMap<Item, Item>) {
        self.mermaid_synced = Synced {
            text: self.mermaid_text.clone(),
            page: self.book.active,
            sheet: Some(self.sheet().clone()),
            names: Names::of(&self.mermaid_text, ids),
        };
        self.mermaid_follow.text_replaced();
    }

    /// Text typed into the panel that is not on the canvas yet.
    fn has_mermaid_draft(&self) -> bool {
        !self.mermaid_text.trim().is_empty() && self.mermaid_text != self.mermaid_synced.text
    }

    /// Show the current page in the code panel.
    pub(super) fn mermaid_from_canvas(&mut self) {
        let active = self.book.active;
        if self.book.source(active).is_none() {
            let new = Source::encode(self.sheet());
            self.book.set_source(active, new);
        }
        let Some(source) = self.book.source(active) else {
            return;
        };
        let new = source.patch(self.sheet());
        // The canvas keeps the edit; only the text could not follow.
        self.mermaid_error = new.problem();
        self.mermaid_text = new.text;
        self.mermaid_dirty_at = None;
        self.mark_synced(&new.ids);
    }

    /// In Live mode, bring finished canvas edits into the panel. Text that is
    /// being typed or does not parse is never overwritten.
    pub(super) fn sync_mermaid_panel(&mut self) {
        let busy = self.before.is_some()
            || self.edit.is_some()
            || self.mermaid_dirty_at.is_some()
            || !matches!(self.gesture, Gesture::Idle);
        if !self.mermaid_open || !self.mermaid_live || busy || self.has_mermaid_draft() {
            return;
        }
        let seen = &self.mermaid_synced;
        if seen.page != self.book.active || seen.sheet.as_ref() != Some(self.sheet()) {
            self.mermaid_from_canvas();
        }
    }

    pub(super) fn refresh_mermaid_panel(&mut self) {
        if self.mermaid_open && !self.has_mermaid_draft() {
            self.mermaid_from_canvas();
        }
    }

    pub(super) fn copy_mermaid(&mut self, ctx: &Context) {
        self.finish_edit();
        let target = self.selection_or_page_sheet();
        let new = if target == *self.sheet() {
            match self.finished_mermaid() {
                Ok(new) => new,
                Err(problem) => {
                    // The status bar has no room for the reason.
                    self.open_mermaid_modal();
                    self.mermaid_error = Some(problem);
                    return self.hint(ctx, "Mermaid not copied: the code panel says why");
                }
            }
        } else {
            mermaid::write_new(&target)
        };
        let done = Self::mermaid_notice("Mermaid copied", &target, &new);
        ctx.copy_text(new.text);
        self.hint(ctx, &done);
    }

    pub(super) fn open_mermaid_modal(&mut self) {
        self.finish_edit();
        self.mermaid_error = None;
        if !self.has_mermaid_draft() {
            self.mermaid_from_canvas();
        }
        self.mermaid_dirty_at = None;
        self.mermaid_open = true;
    }

    pub(super) fn import_mermaid(&mut self, ctx: &Context) {
        self.mermaid_dirty_at = None;
        match mermaid::decode_with_prior(&self.mermaid_text, Some(self.sheet())) {
            Ok(sheet) => {
                let text = self.mermaid_text.clone();
                self.set_page_from_mermaid(&text, sheet);
                self.fit = true;
                self.mermaid_error = None;
                self.mermaid_open = false;
                self.hint(ctx, "Mermaid imported");
            }
            Err(e) => {
                self.mermaid_error = Some(e);
            }
        }
    }

    pub(super) fn import_mermaid_live(&mut self) {
        self.mermaid_dirty_at = None;
        if !self.has_mermaid_draft() {
            // Typed and taken back, or Live was just switched on.
            self.mermaid_error = self.page_mermaid().problem();
            return;
        }
        match mermaid::decode_with_prior(&self.mermaid_text, Some(self.sheet())) {
            Ok(sheet) => {
                let was_empty = self.sheet().nodes.is_empty();
                let text = self.mermaid_text.clone();
                let selected = self.selected.clone();
                let before = std::mem::take(&mut self.mermaid_synced.names);
                self.set_page_from_mermaid(&text, sheet);
                self.selected = before.follow(&selected, &self.mermaid_synced.names);
                self.mermaid_follow.selection_kept(&self.selected);
                if was_empty {
                    self.fit = true;
                }
                self.mermaid_error = None;
            }
            Err(e) => {
                self.mermaid_error = Some(e);
            }
        }
    }

    /// The Mermaid file this document was opened from.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn opened_mermaid_file(&self) -> Option<&Path> {
        let path = self.watch_file.as_deref()?;
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        matches!(ext.as_str(), "mmd" | "mermaid").then_some(path)
    }
}
