//! Architecture diagrams from the manifests of a repository.
//!
//! Only names, folders and the places dependencies come from are taken out of a
//! manifest. No program of the repository, no build tool and no network is used.

mod cargo;
mod cli;
mod glob;
mod graph;
pub(crate) mod merge;
mod place;
mod services;
mod tree;

pub use crate::mcp::repository::{Plan, Request};
pub use cli::run;
pub use graph::{Detail, Graph, Key, KeyKind, View, MAX_BOXES};
pub use merge::Report;
pub use tree::Part;

use crate::repo_marks::Record;
use std::path::Path;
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
}

impl Repository {
    /// Read the packages of the repository at `root` and how they depend on each
    /// other, for a diagram that remembers `record`.
    pub fn read(root: &Path, options: &Options, record: Option<&Record>) -> Result<Self, String> {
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
        let mut tree = Tree::read(root, part.clone(), &[cargo::FILE])?;
        let known: Vec<String> = (record.iter())
            .flat_map(|r| r.boxes.keys())
            .filter_map(|k| Key::parse(k).ok())
            .filter(|k| k.kind == KeyKind::Cargo)
            .map(|k| k.place)
            .collect();
        let mut found = graph::Found::default();
        cargo::read(&tree, &known, &mut found)?;
        if found.packages.is_empty() && record.is_none() {
            return Err(
                "No package was found. A diagram is drawn from Cargo.toml files. \
                        Nothing was written."
                    .into(),
            );
        }
        found.notes.append(&mut tree.notes);
        Ok(Self {
            graph: found.graph(options.detail, saved, part),
            tree,
        })
    }

    pub fn has_files(&self, folder: &str) -> bool {
        self.tree.has_files(folder)
    }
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
