//! A diagram file opened by a tool, saved back in the format its name asks for.
//!
//! Mermaid files keep their text: an edit changes only the lines it has to.

use crate::{
    drawio,
    mermaid::{self, Patched, Source},
    model::{Id, Sheet},
    vsdx,
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

pub(super) struct Document {
    pub pages: Vec<Sheet>,
    /// Shapes added without a position. A Mermaid file leaves them to the layout.
    pub unplaced: HashSet<Id>,
    source: Option<Source>,
}

/// What a save did to shape and connector ids.
pub(super) struct Saved(Option<HashMap<Id, Id>>);

impl Saved {
    /// The id to use from now on. Ids in a Mermaid file follow the order of its
    /// text, so they can change when it is saved.
    pub fn id(&self, id: Id) -> Id {
        let ids = self.0.as_ref();
        ids.and_then(|m| m.get(&id).copied()).unwrap_or(id)
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

pub(super) fn is_mermaid(path: &Path) -> bool {
    matches!(extension(path).as_str(), "mmd" | "mermaid")
}

impl Document {
    pub fn new(sheet: Sheet) -> Self {
        Self {
            pages: vec![sheet],
            unplaced: HashSet::new(),
            source: None,
        }
    }

    /// `sheet` was read from `text`, and may have been arranged since.
    pub fn from_mermaid(text: &str, sheet: Sheet) -> Result<Self, String> {
        let read = mermaid::decode(text)?;
        Ok(Self {
            source: Some(Source::new(text, &read)),
            ..Self::new(sheet)
        })
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let pages = match extension(path).as_str() {
            "vsdx" => vsdx::load(path)?.pages,
            "vdx" => vsdx::load_vdx(path)?.pages,
            "mmd" | "mermaid" => {
                let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                let sheet = mermaid::decode(&text)?;
                return Self::from_mermaid(&text, sheet);
            }
            _ => drawio::load(path)?.pages,
        };
        Ok(Self {
            pages,
            unplaced: HashSet::new(),
            source: None,
        })
    }

    /// Does the file say where its shapes are?
    pub fn has_positions(&self) -> bool {
        self.source.as_ref().is_none_or(Source::has_positions)
    }

    /// Diagram type of the Mermaid text it was read from.
    pub fn flavor(&self) -> Option<mermaid::Flavor> {
        self.source.as_ref().map(Source::flavor)
    }

    /// Page `page` as Mermaid, as close to the text it came from as possible.
    pub fn mermaid_text(&self, page: usize) -> String {
        self.to_mermaid(&self.pages[page]).text
    }

    fn to_mermaid(&self, sheet: &Sheet) -> Patched {
        match &self.source {
            Some(s) => s.patch_unplaced(sheet, &self.unplaced),
            None => mermaid::write_new(sheet),
        }
    }

    /// Write the diagram. A Mermaid file holds one page, `page`.
    pub fn save(&self, path: &Path, page: usize) -> Result<Saved, String> {
        if !is_mermaid(path) {
            drawio::write(path, drawio::encode(&self.pages).as_bytes())?;
            return Ok(Saved(None));
        }
        let sheet = &self.pages[page];
        let new = self.to_mermaid(sheet);
        let read = mermaid::decode(&new.text).unwrap_or_else(|_| Sheet::blank(&sheet.name));
        let id = |id: Id| new.ids.get(&id).copied();
        // Position decides what belongs together in a sequence diagram.
        let ordered = mermaid::flavor_of(&read) == mermaid::Flavor::Sequence;
        let same_groups = sheet.nodes.iter().all(|n| {
            let written = id(n.id).and_then(|i| read.node(i));
            written.is_some_and(|w| ordered || w.parent == n.parent.and_then(id))
        });
        if !same_groups || sheet.links.iter().any(|l| id(l.id).is_none()) {
            return Err(format!(
                "This change cannot be written as a Mermaid {}. The file was not changed; \
                 export it to .drawio first to make this edit",
                mermaid::flavor_of(&read).as_str()
            ));
        }
        drawio::write(path, new.text.as_bytes())?;
        Ok(Saved(Some(new.ids)))
    }
}
