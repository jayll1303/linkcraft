//! Architecture diagrams from the manifests of a repository.
//!
//! Only names, folders and the places dependencies come from are taken out of a
//! manifest. No program of the repository, no build tool and no network is used.

mod cargo;
mod cli;
mod glob;
mod graph;
mod services;
mod tree;

pub use cli::run;
pub use graph::{Detail, Graph, Key, KeyKind, View, MAX_BOXES};
pub use tree::Part;

use std::path::Path;
use tree::Tree;

/// What to draw.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub detail: Option<Detail>,
    pub part: Part,
}

/// Read the packages of the repository at `root` and how they depend on each other.
pub fn scan(root: &Path, options: &Options) -> Result<Graph, String> {
    let mut tree = Tree::read(root, options.part.clone(), &[cargo::FILE])?;
    let mut found = graph::Found::default();
    cargo::read(&tree, &[], &mut found)?;
    if found.packages.is_empty() {
        return Err(
            "No package was found. A diagram is drawn from Cargo.toml files. Nothing was written."
                .into(),
        );
    }
    found.notes.append(&mut tree.notes);
    Ok(found.graph(options.detail, None, options.part.clone()))
}

/// A folder given by the user, as the rest of this module writes it.
pub fn folder(given: &str) -> Result<String, String> {
    tree::join("", given).ok_or_else(|| {
        format!("'{given}' must be a folder of the repository, written from its root")
    })
}
