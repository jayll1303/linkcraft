//! A diagram file opened by a tool, saved back in the format its name asks for.
//!
//! Mermaid files keep their text: an edit changes only the lines it has to.

use crate::{
    drawio,
    mermaid::{self, Patched, Source},
    model::{Id, Node, Sheet},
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
    /// What a draw.io file has that is not on its pages.
    unread: Vec<Vec<drawio::Unread>>,
    /// What the file says and the pages do not show.
    pub notes: Vec<String>,
}

/// What a save did to shape and connector ids.
pub(super) struct Saved {
    ids: Option<HashMap<Id, Id>>,
    /// The page as a Mermaid file gives it back.
    read: Option<Sheet>,
}

impl Saved {
    /// The id to use from now on. Ids in a Mermaid file follow the order of its
    /// text, so they can change when it is saved.
    pub fn id(&self, id: Id) -> Id {
        let ids = self.ids.as_ref();
        ids.and_then(|m| m.get(&id).copied()).unwrap_or(id)
    }

    /// `node` as it is in a Mermaid file, which has fewer shapes than the canvas.
    pub fn written(&self, node: &Node) -> Option<&Node> {
        self.read.as_ref()?.node(self.id(node.id))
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
            unread: vec![],
            notes: vec![],
        }
    }

    /// `sheet` was read from `text`, and may have been arranged since.
    pub fn from_mermaid(text: &str, sheet: Sheet) -> Result<Self, String> {
        let read = mermaid::decode_file(text, None)?;
        Ok(Self {
            source: Some(Source::new(text, &read)),
            ..Self::new(sheet)
        })
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let doc = match extension(path).as_str() {
            "vsdx" => vsdx::load(path)?,
            "vdx" => vsdx::load_vdx(path)?,
            "mmd" | "mermaid" => {
                let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                let sheet = mermaid::decode_file(&text, None)?;
                return Self::from_mermaid(&text, sheet);
            }
            ext if crate::text_import::reads(ext) => {
                crate::text_import::decode(ext, &std::fs::read(path).map_err(|e| e.to_string())?)?
            }
            _ => drawio::load(path)?,
        };
        Ok(Self {
            pages: doc.pages,
            unplaced: HashSet::new(),
            source: None,
            unread: doc.unread,
            notes: doc.notes.unwrap_or_default(),
        })
    }

    /// Does the file say where its shapes are?
    pub fn has_positions(&self) -> bool {
        self.source.as_ref().is_none_or(Source::has_positions)
    }

    /// Is something that page `page` does not show inside or attached to `id`?
    #[cfg(not(target_arch = "wasm32"))]
    pub fn hides_at(&self, page: usize, id: Id) -> bool {
        let unread = self.unread.get(page);
        unread.is_some_and(|all| all.iter().any(|u| u.is_at(id)))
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

    /// Write every page, with what the file it came from hides.
    pub fn write_drawio(&self, path: &Path) -> Result<(), String> {
        let ext = extension(path);
        if crate::text_import::reads(&ext) {
            return Err(format!(
                "A .{ext} file can only be read. Export it to .drawio or .mmd first and edit that file"
            ));
        }
        let xml = drawio::encode_with(&self.pages, &self.unread);
        // Never leave a file behind that LinkCraft itself refuses.
        drawio::decode(&xml).map_err(|e| {
            format!("{e} The change was not saved, because the file could not be opened again")
        })?;
        drawio::write(path, xml.as_bytes())
    }

    /// Write the diagram. A Mermaid file holds one page, `page`.
    pub fn save(&self, path: &Path, page: usize) -> Result<Saved, String> {
        if !is_mermaid(path) {
            self.write_drawio(path)?;
            return Ok(Saved {
                ids: None,
                read: None,
            });
        }
        let sheet = &self.pages[page];
        let new = self.to_mermaid(sheet);
        if let Some(problem) = new.problem() {
            return Err(format!(
                "{problem}. The file was not changed; edit its text, or export it to .drawio first"
            ));
        }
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
        Ok(Saved {
            ids: Some(new.ids),
            read: Some(read),
        })
    }
}
