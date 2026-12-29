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
mod loss;
pub(super) mod repo_lines;
mod sequence;
mod want;

use super::{
    encode_keyed, flavor_of, has_type,
    source_map::{Stmt, StmtKind},
    text_lines, Flavor,
};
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
    /// Id in the text of every shape and message; only for sequence diagrams.
    steps: Arc<HashMap<Id, Id>>,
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
    /// Writing the change would lose something the canvas does not show, so the
    /// text is still the old one; see [`Patched::lost`].
    Kept,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Patched {
    pub text: String,
    pub scope: Scope,
    /// Canvas id of every written shape and connector, with the id it gets when
    /// the text is read again. What the diagram type cannot write is missing.
    pub ids: HashMap<Id, Id>,
    /// What the text would have lost; only for [`Scope::Kept`].
    pub lost: Vec<String>,
    /// Entities with new colours the text cannot take: Mermaid has no `style` line
    /// for a name that needs quotes.
    pub unstyled: Vec<String>,
}

impl Patched {
    fn new(text: String, scope: Scope, ids: HashMap<Id, Id>) -> Self {
        Self {
            text,
            scope,
            ids,
            lost: vec![],
            unstyled: vec![],
        }
    }

    /// Why the text does not say what the canvas shows, for the user.
    pub fn problem(&self) -> Option<String> {
        let list = |items: &[String]| {
            let more = items.len().saturating_sub(4);
            let shown = items[..items.len() - more].join(", ");
            match more {
                0 => shown,
                n => format!("{shown} and {n} more"),
            }
        };
        let mut out = Vec::new();
        if self.scope == Scope::Kept {
            out.push(format!(
                "This change does not fit into the Mermaid text without losing {}. \
                 The text was left as it was",
                list(&self.lost)
            ));
        }
        if !self.unstyled.is_empty() {
            out.push(format!(
                "Mermaid cannot set the colours or font of {}, because the name needs quotes",
                list(&self.unstyled)
            ));
        }
        (!out.is_empty()).then(|| out.join(". "))
    }
}

/// Written first by some editors, and kept.
const BOM: char = '\u{feff}';

impl Source {
    /// `sheet` must come from decoding `text`; its positions may differ.
    pub fn new(text: &str, sheet: &Sheet) -> Self {
        let view = View::of(text);
        let keys = view.labels.clone();
        let own = &view.parsed.sheet;
        let ids = own.nodes.iter().map(|n| n.id);
        let steps = match view.parsed.rows {
            Some(_) => (ids.chain(own.links.iter().map(|l| l.id)))
                .map(|id| (id, id))
                .collect(),
            None => HashMap::new(),
        };
        Self {
            steps: Arc::new(steps),
            text: text.into(),
            sheet: Arc::new(sheet.clone()),
            keys: Arc::new(keys),
        }
    }

    /// Start from a diagram that has no Mermaid text yet.
    pub fn encode(sheet: &Sheet) -> Self {
        let flavor = flavor_of(sheet);
        let (_, keys) = encode_keyed(sheet, flavor);
        let text = write(String::new(), sheet, flavor).text;
        let steps = match flavor {
            Flavor::Sequence => sequence::ids_in(&text, sheet).unwrap_or_default(),
            _ => HashMap::new(),
        };
        Self {
            steps: Arc::new(steps),
            text: text.into(),
            sheet: Arc::new(sheet.clone()),
            keys: Arc::new(keys),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn flavor(&self) -> Flavor {
        super::scan(&self.text).flavor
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
        let mut new = self.patch_shapes(sheet, unplaced);
        let written = matches!(new.scope, Scope::Minimal | Scope::Rewritten);
        if written && sheet.nodes.is_empty() && !has_type(&new.text) {
            // Nothing is left to tell what the text is.
            new.text = with_header(&new.text, self.flavor(), &self.text);
        }
        if new.scope != Scope::Kept {
            let text = std::mem::take(&mut new.text);
            new.text = repo_lines::sync(text, sheet, &new.ids);
            if new.scope == Scope::Unchanged && new.text != *self.text {
                new.scope = Scope::Minimal;
            }
        }
        new
    }

    fn patch_shapes(&self, sheet: &Sheet, unplaced: &HashSet<Id>) -> Patched {
        if let Some(text) = self.text.strip_prefix(BOM) {
            let bare = Self {
                text: text.into(),
                ..self.clone()
            };
            let mut out = bare.patch_shapes(sheet, unplaced);
            out.text.insert(0, BOM);
            return out;
        }
        let base = Rc::new(View::of(&self.text));
        if sheet.nodes == self.sheet.nodes && sheet.links == self.sheet.links {
            let ids = self.old_ids(&base, sheet);
            return Patched::new(self.text.to_string(), Scope::Unchanged, ids);
        }
        if base.parsed.flavor == Flavor::Sequence {
            return sequence::patch(&base, &self.sheet, &self.steps, sheet, unplaced)
                .unwrap_or_else(|| self.guard(&base, sheet, self.fresh(&base, sheet)));
        }
        let Some(want) = Want::new(&base, &self.sheet, &self.keys, sheet, unplaced) else {
            return self.guard(&base, sheet, self.fresh(&base, sheet));
        };
        let unstyled = want.unstyled.clone();
        if let Some(text) = edit::minimal(&base, &want) {
            let text = layout_lines::update(text, &base, &want);
            if let Some(ids) = want.matches(&text) {
                let scope = if text == *self.text {
                    Scope::Unchanged
                } else {
                    Scope::Minimal
                };
                return Patched {
                    unstyled,
                    ..Patched::new(text, scope, ids)
                };
            }
        }
        let wide = self.rewrite(&base, &want);
        Patched {
            unstyled,
            ..self.guard(
                &base,
                sheet,
                wide.unwrap_or_else(|| self.fresh(&base, sheet)),
            )
        }
    }

    /// The id in the remembered text of every part of `sheet` that is in it.
    fn old_ids(&self, base: &View, sheet: &Sheet) -> HashMap<Id, Id> {
        match base.parsed.flavor {
            Flavor::Sequence => {
                let nodes = sheet.nodes.iter().map(|n| n.id);
                (nodes.chain(sheet.links.iter().map(|l| l.id)))
                    .filter_map(|id| Some((id, *self.steps.get(&id)?)))
                    .collect()
            }
            _ => base.ids_of(sheet, &self.keys),
        }
    }

    /// Take the wider rewrite `new` only if nothing disappears with it.
    fn guard(&self, base: &View, sheet: &Sheet, new: Patched) -> Patched {
        // Without any life line there is no sequence left to lose something from.
        if base.parsed.flavor == Flavor::Sequence && sequence::is_other(sheet) {
            return new;
        }
        let ids = self.old_ids(base, sheet);
        let lost = loss::between(base, &ids, &self.sheet, &new, sheet);
        if lost.is_empty() {
            return new;
        }
        Patched {
            lost,
            ..Patched::new(self.text.to_string(), Scope::Kept, ids)
        }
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
            let line = &mut text.lines[i];
            let kept: Vec<String> = base
                .stmts_in(&line.range)
                .filter_map(|s| disabled(base, s))
                .collect();
            line.drop_code(&self.text);
            if !kept.is_empty() {
                let note = if line.removed { "" } else { line.text.trim() };
                line.text = format!("    {} {note}", kept.join(" ")).trim_end().into();
                line.removed = false;
            }
        }
        text.insert(at, body);
        let text = edit::finish(text.join(), base, want)?;
        let text = layout_lines::update(text, base, want);
        let ids = want.matches(&text)?;
        Some(Patched::new(text, Scope::Rewritten, ids))
    }

    /// Last resort: a new text between the front matter and comments of the old
    /// one and the statements that draw nothing.
    fn fresh(&self, base: &View, sheet: &Sheet) -> Patched {
        let mut top = String::new();
        for line in text_lines::read(&self.text) {
            if line.front {
                top += &self.text[line.range];
                top.push('\n');
                continue;
            }
            let note = line.note(&self.text);
            if !note.is_empty() && !layout_lines::is_layout(&note) {
                top += &format!("{note}\n");
            }
        }
        let mut flavor = base.parsed.flavor;
        // Without any life line left there is no sequence to write.
        if flavor == Flavor::Sequence && sequence::is_other(sheet) {
            flavor = flavor_of(sheet);
        }
        let mut new = write(top, sheet, flavor);
        for s in base.stmts() {
            let kept = match s.kind {
                StmtKind::Refs(_) | StmtKind::Other => Some(base.at(&s.range).to_string()),
                _ => disabled(base, s),
            };
            if let Some(kept) = kept {
                new.text += &format!("    {kept}\n");
            }
        }
        if self.text.contains("\r\n") {
            new.text = new.text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        new
    }
}

/// `text`, which draws nothing, with a first line that names its diagram type. The
/// line ends like those of `old`, the text it was before.
fn with_header(text: &str, flavor: Flavor, old: &str) -> String {
    let header = match flavor {
        Flavor::Flowchart => "flowchart TD",
        Flavor::Er => "erDiagram",
        Flavor::Class => "classDiagram",
        Flavor::Sequence => "sequenceDiagram",
    };
    if text.is_empty() {
        let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
        let end = if old.ends_with('\n') { eol } else { "" };
        return format!("{header}{end}");
    }
    let mut lines = lines::Lines::new(text);
    let read = text_lines::read(text);
    let front = read.iter().take_while(|l| l.front).count();
    lines.insert(front, vec![header.into()]);
    lines.join()
}

/// A statement that only fits the old body, as a comment so that it is not lost.
fn disabled(base: &View, s: &Stmt) -> Option<String> {
    let inside = matches!(s.kind, StmtKind::Refs(_) | StmtKind::Other) && s.parent.is_some();
    let fits_old = matches!(
        s.kind,
        StmtKind::LinkRefs(_) | StmtKind::EdgeRefs { .. } | StmtKind::Direction
    );
    let text = base.at(&s.range).lines();
    (inside || fits_old).then(|| {
        text.map(|l| format!("%% {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// `sheet` as a new Mermaid text.
pub fn write_new(sheet: &Sheet) -> Patched {
    write(String::new(), sheet, flavor_of(sheet))
}

pub(super) fn write(mut text: String, sheet: &Sheet, flavor: Flavor) -> Patched {
    let (body, keys) = encode_keyed(sheet, flavor);
    text.push_str(&body);
    let ids = match flavor {
        Flavor::Sequence => sequence::ids_in(&text, sheet).unwrap_or_default(),
        _ => View::of(&text).ids_of(sheet, &keys),
    };
    let text = repo_lines::sync(text, sheet, &ids);
    Patched::new(text, Scope::Rewritten, ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid::decode;

    const TEXT: &str = "---
title: T
---
%%{init: {}}%%
flowchart LR
    %% why
    A[One] --> B[Two]  %% first
    subgraph S
        direction TB
        accTitle: inside
        C
    end
    classDef hot fill:#f00
    class A hot
    linkStyle 0 stroke:#f00
    ??? unknown
";

    /// Neither fallback is reached by ordinary edits, so they are called directly.
    #[test]
    fn wider_rewrites_lose_no_text() {
        for eol in ["\n", "\r\n"] {
            let text = TEXT.replace('\n', eol);
            let mut sheet = decode(&text).unwrap();
            let source = Source::new(&text, &sheet);
            sheet.nodes[0].text = "Uno".into();
            let base = Rc::new(View::of(&text));
            let none = HashSet::new();
            let want = Want::new(&base, &source.sheet, &source.keys, &sheet, &none).unwrap();
            for new in [
                source.rewrite(&base, &want).unwrap(),
                source.fresh(&base, &sheet),
            ] {
                assert_eq!(new.scope, Scope::Rewritten);
                assert!(new
                    .text
                    .starts_with(&format!("---{eol}title: T{eol}---{eol}")));
                for part in [
                    "%%{init: {}}%%",
                    "%% why",
                    "%% first",
                    "direction TB",
                    "accTitle: inside",
                    "classDef hot fill:#f00",
                    "class A hot",
                    "linkStyle 0 stroke:#f00",
                    "??? unknown",
                ] {
                    assert!(new.text.contains(part), "lost {part}:\n{}", new.text);
                }
                assert_eq!(
                    new.text.matches('\n').count(),
                    new.text.matches(eol).count()
                );
                let back = decode(&new.text).unwrap();
                assert_eq!(back.nodes.len(), sheet.nodes.len(), "{}", new.text);
                assert!(back.nodes.iter().any(|n| n.text == "Uno"));
                assert_eq!(back.links.len(), 1);
                assert_eq!(new.ids.len(), sheet.nodes.len() + sheet.links.len());
            }
        }
    }
    /// What `rewrite` and `fresh` would lose, whatever edit leads to them.
    fn lost(text: &str, edit: impl FnOnce(&mut Sheet)) -> Vec<String> {
        let mut sheet = decode(text).unwrap();
        let source = Source::new(text, &sheet);
        edit(&mut sheet);
        let base = Rc::new(View::of(text));
        let want = Want::new(&base, &source.sheet, &source.keys, &sheet, &HashSet::new()).unwrap();
        let new = source.rewrite(&base, &want).unwrap();
        let out = source.guard(&base, &sheet, new);
        if out.lost.is_empty() {
            assert_eq!(out.scope, Scope::Rewritten);
        } else {
            assert_eq!((out.scope, out.text.as_str()), (Scope::Kept, text));
        }
        let fresh = source.guard(&base, &sheet, source.fresh(&base, &sheet));
        assert!(out.lost.is_empty() || fresh.scope == Scope::Kept);
        out.lost
    }

    #[test]
    fn what_a_wider_rewrite_would_lose_is_listed() {
        let text = "flowchart LR
    A:::hot ==> B>flag]
    A --> A
    A ~~~ B
    A e1@--> C
    B x--x C
    C -- text --> A
    classDef hot fill:#f00
    subgraph S
        direction TB
        style C rx:5,fill:#fff
        D
    end
    click A \"https://x.vn\"
    linkStyle 0 stroke:#f00
";
        let all = lost(text, |s| s.nodes[2].text = "New".into());
        assert_eq!(
            all,
            [
                ":::hot on A",
                "the shape B>]",
                "e1@ on A",
                "the link A ==> B",
                "the link A --> A",
                "the link A ~~~ B",
                "the link B x--x C",
                "the line \"style C rx:5,fill:#fff\"",
                "the line \"linkStyle 0 stroke:#f00\"",
                "the line \"direction TB\"",
            ]
        );
        // Whatever hangs on a deleted shape goes with it.
        let without_a = lost(text, |s| s.remove(&[s.nodes[0].id]));
        assert_eq!(
            without_a,
            [
                "the shape B>]",
                "the link B x--x C",
                "the line \"style C rx:5,fill:#fff\"",
                "the line \"direction TB\"",
            ]
        );
    }

    #[test]
    fn a_wider_rewrite_that_loses_nothing_is_taken() {
        let text = "%% why
flowchart LR
    Đơn[Đặt hàng] -->|ok| api-gw{Kho?}
    api-gw -. no .-> Đơn
    accTitle: words
    classDef hot fill:#f00
    class Đơn hot
    click api-gw \"https://x.vn\"
";
        assert!(lost(text, |s| s.nodes[0].text = "New".into()).is_empty());
        let text = "erDiagram
    CUSTOMER 1 to 1+ \"LINE ITEM\" : places
    \"LINE ITEM\" {
        int id
    }
    style CUSTOMER rx:5
";
        assert!(lost(text, |s| s.links[0].text = "New".into()).is_empty());
        let text = "classDiagram
    Animal \"1\" <|-- \"*\" Duck : is
    class Duck {
        +swim()
    }
    note for Duck \"can fly\"
";
        assert!(lost(text, |s| s.links[0].text = "New".into()).is_empty());
    }
}
