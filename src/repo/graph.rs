//! What a repository is made of: boxes, the groups around them, and which box
//! depends on which.

use super::tree::{is_in, parent, shown, Part};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

/// Above this many boxes a new diagram shows folders instead of packages.
pub const MAX_BOXES: usize = 40;

/// What a box stands for, written `type:place#name`.
///
/// The place is a folder of the repository, or the owner and name of another one.
/// Together with the name it finds the box again after one of them changed.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub kind: KeyKind,
    pub place: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyKind {
    /// Rust package.
    Cargo,
    /// JavaScript or TypeScript package.
    Npm,
    /// All packages below a folder, as one box.
    Area,
    /// Group around the packages in a folder.
    Folder,
    /// Module of a Rust package.
    Module,
    /// Group around modules that all need each other.
    Loop,
    /// Code from another Git repository.
    Git,
    /// Code from a folder outside the repository.
    Outside,
    /// Database or queue.
    Store,
}

const KINDS: [(KeyKind, &str); 9] = [
    (KeyKind::Cargo, "cargo"),
    (KeyKind::Npm, "npm"),
    (KeyKind::Area, "area"),
    (KeyKind::Folder, "folder"),
    (KeyKind::Module, "rust"),
    (KeyKind::Loop, "loop"),
    (KeyKind::Git, "git"),
    (KeyKind::Outside, "outside"),
    (KeyKind::Store, "store"),
];

impl KeyKind {
    fn as_str(self) -> &'static str {
        KINDS.iter().find(|(k, _)| *k == self).map_or("", |k| k.1)
    }
    /// Something the code of the repository has, not a way to show it.
    pub fn is_code(self) -> bool {
        matches!(self, Self::Cargo | Self::Npm | Self::Area | Self::Module)
    }
    pub fn what(self) -> &'static str {
        if self.is_group() {
            "group"
        } else {
            "box"
        }
    }
    pub fn is_group(self) -> bool {
        matches!(self, Self::Folder | Self::Loop)
    }
    /// Not part of the repository.
    pub fn is_external(self) -> bool {
        matches!(self, Self::Git | Self::Outside | Self::Store)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}#{}",
            self.kind.as_str(),
            shown(&self.place),
            self.name
        )
    }
}

impl Key {
    pub fn new(kind: KeyKind, place: &str, name: &str) -> Self {
        Self {
            kind,
            place: clean(place),
            name: clean(name),
        }
    }

    /// The opposite of `to_string`.
    pub fn parse(s: &str) -> Result<Self, String> {
        let read = || {
            let (kind, rest) = s.split_once(':')?;
            let (place, name) = rest.rsplit_once('#')?;
            let kind = KINDS.iter().find(|(_, k)| *k == kind)?.0;
            let place = if place == "." { "" } else { place };
            Some(Self::new(kind, place, name))
        };
        read().ok_or_else(|| format!("'{s}' is not the name of a box"))
    }

    /// The name with the folder it is in, for people.
    pub fn full(&self) -> String {
        if self.kind.is_external() || self.place.is_empty() || self.place == self.name {
            self.label()
        } else {
            format!("{} ({})", self.name, self.place)
        }
    }

    /// What `--rename` takes for it.
    pub fn handle(&self) -> String {
        let s = if self.place.is_empty() {
            &self.name
        } else {
            &self.place
        };
        if s.contains(' ') {
            format!("\"{s}\"")
        } else {
            s.clone()
        }
    }

    /// The text a new box gets.
    pub fn label(&self) -> String {
        match self.kind {
            KeyKind::Git => format!("{} ({})", self.name, self.place),
            _ => self.name.clone(),
        }
    }
}

/// Names come from files anybody can write: no control characters, no novels.
fn clean(s: &str) -> String {
    let line = s.chars().filter(|c| !c.is_control());
    line.take(200).collect::<String>().trim().to_string()
}

/// Every box and group, with the group it is in.
pub type Boxes = BTreeMap<Key, Option<Key>>;
pub type Arrows = BTreeSet<(Key, Key)>;

/// How much of the repository one box is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Packages,
    /// One box for each folder directly in this one.
    Folders(String),
    /// The modules of the Rust package in this folder.
    Modules {
        folder: String,
        name: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Packages,
    Folders,
    Modules,
}

impl Detail {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Packages => "packages",
            Self::Folders => "folders",
            Self::Modules => "modules",
        }
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "packages" => Ok(Self::Packages),
            "folders" => Ok(Self::Folders),
            "modules" => Ok(Self::Modules),
            _ => Err(format!(
                "Unknown detail '{s}'. Use packages, folders or modules"
            )),
        }
    }
}

impl fmt::Display for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Packages => write!(f, "packages"),
            Self::Folders(base) => write!(f, "folders:{base}"),
            Self::Modules { folder, name } => write!(f, "modules:{folder}#{name}"),
        }
    }
}

impl View {
    /// The opposite of `to_string`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.split_once(':') {
            None if s == "packages" => Some(Self::Packages),
            Some(("folders", base)) => Some(Self::Folders(base.into())),
            Some(("modules", package)) => {
                let (folder, name) = package.rsplit_once('#')?;
                Some(Self::Modules {
                    folder: folder.into(),
                    name: name.into(),
                })
            }
            _ => None,
        }
    }

    pub fn detail(&self) -> Detail {
        match self {
            Self::Packages => Detail::Packages,
            Self::Folders(_) => Detail::Folders,
            Self::Modules { .. } => Detail::Modules,
        }
    }
}

/// Everything the manifests say, before a view is chosen.
#[derive(Debug, Default)]
pub(super) struct Found {
    /// Packages of the repository; their place is their folder.
    pub packages: BTreeSet<Key>,
    pub externals: BTreeSet<Key>,
    pub arrows: Arrows,
    /// Ordinary libraries, which are only counted.
    pub libraries: BTreeSet<String>,
    /// The name Rust code uses for the package in a folder.
    pub crate_names: BTreeMap<String, String>,
    /// Kind and folder of what was read and is left out on purpose.
    pub not_drawn: BTreeSet<(KeyKind, String)>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Graph {
    pub view: View,
    pub part: Part,
    pub items: Boxes,
    pub arrows: Arrows,
    pub notes: Vec<String>,
}

impl Found {
    /// The diagram of the packages found. `saved` is the view of an existing diagram.
    pub fn graph(mut self, detail: Option<Detail>, saved: Option<View>, part: Part) -> Graph {
        let view = match (saved, detail) {
            (Some(view), None) => view,
            (Some(view), Some(d)) if view.detail() == d => view,
            (_, Some(Detail::Packages | Detail::Modules)) => View::Packages,
            (_, Some(Detail::Folders)) => View::Folders(self.common_folder()),
            (None, None) if self.packages.len() > MAX_BOXES => {
                self.notes.push(format!(
                    "{} packages are too many for one readable diagram, so each folder is one box. \
                     Use --only <folder> to draw one part in detail.",
                    self.packages.len()
                ));
                View::Folders(self.common_folder())
            }
            (None, None) => View::Packages,
        };
        if view == View::Packages && self.packages.len() > MAX_BOXES {
            self.notes.push(format!(
                "This diagram has {} packages. A new diagram with --detail folders, or --only \
                 <folder>, is easier to read.",
                self.packages.len()
            ));
        }
        match self.libraries.len() {
            0 => {}
            1 => self.notes.push("1 library is not drawn.".into()),
            n => self.notes.push(format!("{n} libraries are not drawn.")),
        }
        let (items, arrows) = match &view {
            View::Packages | View::Modules { .. } => self.packages_with_groups(),
            View::Folders(base) => self.folders(base),
        };
        Graph {
            view,
            part,
            items,
            arrows,
            notes: self.notes,
        }
    }

    fn packages_with_groups(&self) -> (Boxes, Arrows) {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for p in self.packages.iter().filter(|p| !p.place.is_empty()) {
            *count.entry(parent(&p.place)).or_default() += 1;
        }
        let groups: BTreeSet<&str> = (count.iter())
            .filter(|(folder, n)| !folder.is_empty() && **n > 1)
            .map(|(folder, _)| *folder)
            .collect();
        let group_of = |folder: &str| {
            let mut at = folder;
            while !at.is_empty() {
                at = parent(at);
                if groups.contains(at) {
                    return Some(Key::new(KeyKind::Folder, at, at));
                }
            }
            None
        };
        let mut items: Boxes = (groups.iter())
            .map(|g| (Key::new(KeyKind::Folder, g, g), group_of(g)))
            .collect();
        items.extend(
            self.packages
                .iter()
                .map(|p| (p.clone(), group_of(&p.place))),
        );
        items.extend(self.externals.iter().map(|e| (e.clone(), None)));
        (items, self.arrows.clone())
    }

    /// The innermost folder that holds all packages.
    fn common_folder(&self) -> String {
        let mut places = (self.packages.iter())
            .filter(|p| !p.place.is_empty())
            .map(|p| parent(&p.place));
        let Some(first) = places.next() else {
            return String::new();
        };
        let mut common = first;
        for p in places {
            while !is_in(p, common) {
                common = parent(common);
            }
        }
        common.to_string()
    }

    fn folders(&self, base: &str) -> (Boxes, Arrows) {
        let area = |k: &Key| {
            if k.kind.is_external() || !is_in(&k.place, base) || k.place == base {
                return k.clone();
            }
            let rest = k.place[base.len()..].trim_start_matches('/');
            let first = rest.split('/').next().unwrap_or(rest);
            let folder = super::tree::file_in(base, first);
            Key::new(KeyKind::Area, &folder, &folder)
        };
        let items = (self.packages.iter().chain(&self.externals))
            .map(|k| (area(k), None))
            .collect();
        let arrows = (self.arrows.iter())
            .map(|(a, b)| (area(a), area(b)))
            .filter(|(a, b)| a != b)
            .collect();
        (items, arrows)
    }
}

impl Graph {
    /// A list of everything in the diagram, for people.
    pub fn describe(&self) -> String {
        let mut out = String::new();
        let (groups, boxes): (Vec<_>, Vec<_>) =
            self.items.iter().partition(|(k, _)| k.kind.is_group());
        out += &format!(
            "{} boxes, {} groups, {} arrows\n",
            boxes.len(),
            groups.len(),
            self.arrows.len()
        );
        for (k, group) in &boxes {
            let place = match (group, k.kind) {
                (Some(g), _) => format!(" (in {})", g.name),
                (None, KeyKind::Store) => " (database or queue)".into(),
                (None, kind) if kind.is_external() => " (outside this repository)".into(),
                _ => String::new(),
            };
            out += &format!("  {}{place}\n", k.label());
        }
        for (a, b) in &self.arrows {
            out += &format!("  {} -> {}\n", a.label(), b.label());
        }
        for n in &self.notes {
            out += &format!("Note: {n}\n");
        }
        out
    }
}
