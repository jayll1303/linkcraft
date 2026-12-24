//! Write canvas edits back into the Mermaid text they came from, changing only
//! what must change.
//!
//! [`Source`] remembers a text and the sheet that was in sync with it. `patch`
//! compares an edited sheet with that sheet and edits statements in stages
//! (remove, relabel, move, add, style, layout). Every stage reads the text again
//! through the normal parser, so it always works on real source ranges. At the end
//! the result is decoded and compared with the canvas; if they differ, the body is
//! written anew while comments and statements LinkCraft does not draw are kept.
//!
//! Because the patch always starts from the remembered text, undoing every edit
//! gives that text back byte for byte.

mod edit;
mod layout_lines;
mod lines;
mod want;

use super::{encode_keyed, flavor_of, source_map::StmtKind, Flavor};
use crate::model::{Id, Sheet};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};
use want::{View, Want};

/// A Mermaid text and the diagram it describes.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    text: Arc<str>,
    sheet: Arc<Sheet>,
    /// Text key of every node of `sheet`.
    keys: Arc<HashMap<Id, String>>,
}

/// How much of the text a patch rewrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The diagram did not change; the text is returned as it was.
    Unchanged,
    /// Only the statements that had to change.
    Minimal,
    /// The diagram body was written anew. Comments and statements LinkCraft does
    /// not draw are kept, but may have moved.
    Rewritten,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Patched {
    pub text: String,
    pub scope: Scope,
    /// Canvas id of every written shape and connector, with the id it gets when
    /// the text is read again. What the diagram type cannot write is missing.
    pub ids: HashMap<Id, Id>,
}

impl Source {
    /// `sheet` must come from decoding `text`; its positions may differ.
    pub fn new(text: &str, sheet: &Sheet) -> Self {
        let view = View::of(text);
        let keys = view.labels.clone();
        Self {
            text: text.into(),
            sheet: Arc::new(sheet.clone()),
            keys: Arc::new(keys),
        }
    }

    /// Start from a diagram that has no Mermaid text yet.
    pub fn encode(sheet: &Sheet) -> Self {
        let (text, keys) = encode_keyed(sheet, flavor_of(sheet));
        Self {
            text: text.into(),
            sheet: Arc::new(sheet.clone()),
            keys: Arc::new(keys),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Does the text store where its shapes are?
    pub fn has_positions(&self) -> bool {
        layout_lines::has_positions(&self.text)
    }

    /// The text for `sheet`, an edited version of the remembered diagram.
    pub fn patch(&self, sheet: &Sheet) -> Patched {
        self.patch_unplaced(sheet, &HashSet::new())
    }

    /// Like [`Source::patch`], but nobody chose a place for the new shapes in
    /// `unplaced`, so none is written.
    pub fn patch_unplaced(&self, sheet: &Sheet, unplaced: &HashSet<Id>) -> Patched {
        if sheet.nodes == self.sheet.nodes && sheet.links == self.sheet.links {
            let ids = View::of(&self.text).ids_of(sheet, &self.keys);
            return Patched {
                text: self.text.to_string(),
                scope: Scope::Unchanged,
                ids,
            };
        }
        let base = Rc::new(View::of(&self.text));
        let Some(want) = Want::new(&base, &self.sheet, &self.keys, sheet, unplaced) else {
            return self.fresh(sheet, base.parsed.flavor);
        };
        if let Some(text) = edit::minimal(&base, &want) {
            let text = layout_lines::update(text, &base, &want);
            if let Some(ids) = want.matches(&text) {
                let scope = if text == *self.text {
                    Scope::Unchanged
                } else {
                    Scope::Minimal
                };
                return Patched { text, scope, ids };
            }
        }
        self.rewrite(&base, &want)
            .unwrap_or_else(|| self.fresh(sheet, base.parsed.flavor))
    }

    /// Write the body again, keeping everything that is not a node or a link.
    fn rewrite(&self, base: &View, want: &Want) -> Option<Patched> {
        let mut text = lines::Lines::new(&self.text);
        let body = want.body();
        let is_body = |kind: &StmtKind| {
            !matches!(
                kind,
                StmtKind::Header | StmtKind::Refs(_) | StmtKind::Other | StmtKind::Direction
            )
        };
        let mut at = None;
        let mut drop = Vec::new();
        let mut header = None;
        for (i, line) in text.lines.iter().enumerate() {
            let mut stmts = base.stmts_in(&line.range).peekable();
            if stmts.peek().is_none() {
                continue;
            }
            // A line that mixes body and other statements cannot be kept in part.
            if stmts.any(|s| is_body(&s.kind) || s.parent.is_some()) {
                at = at.or(Some(i));
                drop.push(i);
            } else if at.is_none() {
                header = Some(i);
            }
        }
        let at = at.unwrap_or(header.map_or(0, |i| i + 1));
        for i in drop {
            text.lines[i].drop_code(&self.text);
        }
        text.insert(at, body);
        let text = edit::finish(text.join(), want)?;
        let text = layout_lines::update(text, base, want);
        let ids = want.matches(&text)?;
        Some(Patched {
            text,
            scope: Scope::Rewritten,
            ids,
        })
    }

    /// Last resort: a new text, with the comments of the old one on top.
    fn fresh(&self, sheet: &Sheet, flavor: Flavor) -> Patched {
        let comments = self.text.lines().filter(|line| {
            let t = line.trim();
            t.starts_with("%%") && !layout_lines::is_layout(t)
        });
        write(comments, sheet, flavor)
    }
}

/// `sheet` as a new Mermaid text.
pub fn write_new(sheet: &Sheet) -> Patched {
    write(std::iter::empty(), sheet, flavor_of(sheet))
}

fn write<'a>(comments: impl Iterator<Item = &'a str>, sheet: &Sheet, flavor: Flavor) -> Patched {
    let (body, keys) = encode_keyed(sheet, flavor);
    let mut text: String = comments.flat_map(|line| [line, "\n"]).collect();
    text.push_str(&body);
    let ids = View::of(&text).ids_of(sheet, &keys);
    Patched {
        text,
        scope: Scope::Rewritten,
        ids,
    }
}
