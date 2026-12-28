//! Architecture diagrams from the manifests of a repository.
//!
//! Only names, folders and the places dependencies come from are taken out of a
//! manifest. No program of the repository, no build tool and no network is used.

mod cargo;
mod cli;
mod glob;
mod graph;
pub(crate) mod merge;
mod modules;
mod npm;
mod place;
mod services;
mod tree;

pub use crate::mcp::repository::{Plan, Request};
pub(crate) use cli::rename;
pub use cli::run;
pub use graph::{Detail, Graph, Key, KeyKind, View, MAX_BOXES};
pub use merge::Report;
pub use tree::Part;

use crate::repo_marks::Record;
use std::{collections::BTreeSet, path::Path};
use tree::Tree;

/// What to draw.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// `None` keeps what an existing diagram shows.
    pub detail: Option<Detail>,
    pub part: Option<Part>,
}

/// A repository as it is now.
pub(crate) struct Repository {
    pub graph: Graph,
    tree: Tree,
    /// Kind and folder of what is there and is left out on purpose.
    not_drawn: BTreeSet<(KeyKind, String)>,
}

impl Repository {
    /// Read the packages of the repository at `root` and how they depend on each
    /// other, for a diagram that remembers `record`.
    pub fn read(root: &Path, options: &Options, record: Option<&Record>) -> Result<Self, String> {
        if let Some(record) = record {
            check_folders(record)?;
        }
        let saved = record.map(merge::view_of).transpose()?;
        if let (Some(view), Some(detail)) = (&saved, options.detail) {
            if view.detail() != detail {
                return Err(format!(
                    "The diagram shows {}. Use another file to show {}. Nothing was written.",
                    view.detail().as_str(),
                    detail.as_str()
                ));
            }
        }
        let part = options.part.clone().unwrap_or_else(|| {
            record.map_or(Part::default(), |r| Part {
                only: r.only.clone(),
                exclude: r.exclude.clone(),
            })
        });
        let wanted = saved.as_ref().map(View::detail).or(options.detail);
        let of_modules = wanted == Some(Detail::Modules);
        let files = [cargo::FILE, npm::FILE];
        let files = &files[..if of_modules { 1 } else { 2 }];
        let mut tree = Tree::read(root, part.clone(), files)?;
        let known = |kind: KeyKind| -> Vec<String> {
            let all = record.iter().flat_map(|r| r.boxes.keys());
            let keys = all.filter_map(|k| Key::parse(k).ok());
            keys.filter(|k| k.kind == kind).map(|k| k.place).collect()
        };
        let mut found = graph::Found::default();
        cargo::read(&tree, &known(KeyKind::Cargo), &mut found)?;
        if !of_modules {
            npm::read(&tree, &known(KeyKind::Npm), &mut found)?;
        }
        if found.packages.is_empty() && record.is_none() {
            return Err(
                "No package was found. A diagram is drawn from Cargo.toml and \
                        package.json files. Nothing was written."
                    .into(),
            );
        }
        if of_modules {
            return Self::modules(tree, &found, saved, part);
        }
        found.notes.append(&mut tree.notes);
        let not_drawn = std::mem::take(&mut found.not_drawn);
        Ok(Self {
            graph: found.graph(options.detail, saved, part),
            tree,
            not_drawn,
        })
    }

    fn modules(
        tree: Tree,
        found: &graph::Found,
        saved: Option<View>,
        part: Part,
    ) -> Result<Self, String> {
        let package = modules::choose(found, saved.as_ref(), &part)?;
        let library = &found.crate_names[&package.place];
        let read = modules::read(&tree, &package.place, library)?;
        let (items, arrows) = modules::condense(&read.modules, &read.arrows);
        let mut notes = vec![format!(
            "{} uses between modules are drawn as {} arrows. The others follow from these or are \
             inside a group. They come from the text of the code, so uses through macros and \
             re-exports can be missing.",
            read.arrows.len(),
            arrows.len()
        )];
        if read.links > 0 {
            notes.push(format!(
                "Links to other places were not followed: {}.",
                read.links
            ));
        }
        Ok(Self {
            graph: Graph {
                view: View::Modules {
                    folder: package.place,
                    name: package.name,
                },
                part,
                items,
                arrows,
                notes,
            },
            tree,
            not_drawn: (read.tests.into_iter())
                .map(|t| (KeyKind::Module, t))
                .collect(),
        })
    }

    /// Is there still something where `key` was, that was not understood?
    pub fn has_files(&self, key: &Key) -> Result<bool, String> {
        if self.tree.is_linked(&key.place) {
            return Err(not_plain(&key.place));
        }
        let read = (key.kind, key.place.clone());
        Ok(!self.not_drawn.contains(&read) && self.tree.has_files(&key.place))
    }
}

/// Refuse a record that names a folder outside the repository. Anybody can write a
/// diagram file, so this comes before anything is looked up on the disk.
pub(crate) fn check_folders(record: &Record) -> Result<(), String> {
    let view = match View::parse(&record.view) {
        Some(View::Folders(folder) | View::Modules { folder, .. }) => Some(folder),
        _ => None,
    };
    let groups = record.boxes.values().flatten();
    let ends = record.arrows.iter().flat_map(|(a, b)| [a, b]);
    // A name that is no key stops the update later and is never looked up.
    let keys = (record.boxes.keys().chain(groups).chain(ends))
        .filter_map(|k| Key::parse(k).ok())
        .filter(|k| !k.kind.is_external())
        .map(|k| k.place);
    let part = record.only.iter().chain(&record.exclude).cloned();
    match (view.into_iter().chain(part).chain(keys)).find(|f| !tree::is_plain(f)) {
        Some(folder) => Err(not_plain(&folder)),
        None => Ok(()),
    }
}

fn not_plain(folder: &str) -> String {
    let shown = folder.chars().filter(|c| !c.is_control()).take(200);
    format!(
        "The diagram names the folder '{}', which is not a plain folder inside the repository or \
         is reached through a link. It was not read. Nothing was written.",
        shown.collect::<String>()
    )
}

/// What a new diagram of the repository at `root` contains.
pub fn scan(root: &Path, options: &Options) -> Result<Graph, String> {
    Repository::read(root, options, None).map(|r| r.graph)
}

/// A folder given by the user, as the rest of this module writes it.
pub fn folder(given: &str) -> Result<String, String> {
    tree::join("", given).ok_or_else(|| {
        format!("'{given}' must be a folder of the repository, written from its root")
    })
}
