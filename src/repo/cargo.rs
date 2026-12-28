//! Rust packages, read from `Cargo.toml` files without running Cargo.

use super::{
    glob,
    graph::{Found, Key, KeyKind},
    services,
    tree::{file_in, is_in, join, parent, shown, Tree},
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use toml_edit::{DocumentMut, Item, TableLike};

pub(super) const FILE: &str = "Cargo.toml";

struct Manifest {
    name: Option<String>,
    library: Option<String>,
    deps: Vec<Dep>,
    workspace: Option<Workspace>,
}

#[derive(Clone)]
struct Workspace {
    members: Vec<String>,
    exclude: Vec<String>,
    deps: BTreeMap<String, Dep>,
}

#[derive(Clone, Default)]
struct Dep {
    /// Name in the registry, or of the package at `path`.
    package: String,
    path: Option<String>,
    git: Option<String>,
    features: Vec<String>,
    inherited: bool,
}

/// Add the Rust packages of `tree` to `found`. Packages in `known` folders are
/// drawn already, so they are read wherever they are.
pub(super) fn read(tree: &Tree, known: &[String], found: &mut Found) -> Result<(), String> {
    let mut cargo = Reader {
        tree,
        manifests: HashMap::new(),
    };
    let all: Vec<&str> = (tree.manifests.iter())
        .filter(|(_, name)| name == FILE)
        .map(|(folder, _)| &folder[..])
        .collect();
    let mut todo: Vec<String> = Vec::new();
    let mut samples = BTreeSet::new();
    for folder in &all {
        if tree.is_sample(folder) {
            samples.insert(*folder);
        } else {
            todo.push(folder.to_string());
        }
    }
    for folder in known.iter().filter(|f| tree.part.contains(f)) {
        if tree.is_real(&file_in(folder, FILE), false) {
            todo.push(folder.clone());
        }
    }
    let mut packages: BTreeMap<String, Key> = BTreeMap::new();
    let mut paths: Vec<(String, String)> = Vec::new();
    let mut done = BTreeSet::new();
    while let Some(folder) = todo.pop() {
        if !done.insert(folder.clone()) {
            continue;
        }
        let manifest = cargo.manifest(&folder)?;
        if let Some(w) = manifest.workspace.clone() {
            todo.extend(members(tree, &folder, &w, &all)?);
        }
        let manifest = cargo.manifest(&folder)?;
        let Some(name) = manifest.name.clone() else {
            continue;
        };
        let deps = manifest.deps.clone();
        let library = manifest
            .library
            .clone()
            .unwrap_or_else(|| name.replace('-', "_"));
        found.crate_names.insert(folder.clone(), library);
        let from = Key::new(KeyKind::Cargo, &folder, &name);
        packages.insert(folder.clone(), from.clone());
        for (dep, base) in cargo.resolved(&folder, deps)? {
            let to = if let Some(path) = &dep.path {
                match join(&base, path) {
                    Some(at) if tree.part.contains(&at) => {
                        if !tree.is_real(&file_in(&at, FILE), false) {
                            return Err(format!(
                                "'{}' depends on '{}', where no Cargo.toml can be read. \
                                 Nothing was written.",
                                file_in(&folder, FILE),
                                shown(&at)
                            ));
                        }
                        paths.push((folder.clone(), at.clone()));
                        todo.push(at);
                        continue;
                    }
                    // Another part of the repository.
                    Some(_) => continue,
                    None => Key::new(KeyKind::Outside, "", &dep.package),
                }
            } else if let Some(url) = &dep.git {
                Key::new(KeyKind::Git, &services::repository(url), &dep.package)
            } else {
                let used = services::rust(&dep.package, &dep.features);
                if used.is_empty() {
                    found.libraries.insert(dep.package.clone());
                }
                for name in used {
                    let store = Key::new(KeyKind::Store, &name.to_ascii_lowercase(), name);
                    found.externals.insert(store.clone());
                    found.arrows.insert((from.clone(), store));
                }
                continue;
            };
            found.externals.insert(to.clone());
            found.arrows.insert((from.clone(), to));
        }
    }
    samples.retain(|folder| !done.contains(*folder));
    if !samples.is_empty() {
        found.notes.push(format!(
            "Rust packages in folders for tests and examples were left out: {}.",
            samples.len()
        ));
    }
    for (from, to) in paths {
        if let (Some(a), Some(b)) = (packages.get(&from), packages.get(&to)) {
            if a != b {
                found.arrows.insert((a.clone(), b.clone()));
            }
        }
    }
    found.packages.extend(packages.into_values());
    Ok(())
}

/// Folders of the packages that belong to the workspace in `folder`.
fn members(tree: &Tree, folder: &str, w: &Workspace, all: &[&str]) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let excluded = |at: &str| {
        let mut all = w.exclude.iter().filter_map(|e| join(folder, e));
        all.any(|e| is_in(at, &e))
    };
    for member in &w.members {
        let Some(pattern) = join(folder, member) else {
            continue;
        };
        if pattern.contains(['*', '?', '[']) {
            let hits = all.iter().filter(|at| glob::matches(&pattern, at));
            out.extend(hits.filter(|at| !excluded(at)).map(|at| at.to_string()));
        } else if tree.part.contains(&pattern) && !excluded(&pattern) {
            if !tree.is_real(&file_in(&pattern, FILE), false) {
                return Err(format!(
                    "'{}' lists the package '{pattern}', where no Cargo.toml can be read. \
                     Nothing was written.",
                    file_in(folder, FILE)
                ));
            }
            out.push(pattern);
        }
    }
    Ok(out)
}

struct Reader<'a> {
    tree: &'a Tree,
    manifests: HashMap<String, Manifest>,
}

impl Reader<'_> {
    fn manifest(&mut self, folder: &str) -> Result<&Manifest, String> {
        if !self.manifests.contains_key(folder) {
            let path = file_in(folder, FILE);
            let new = parse(&path, &self.tree.text(&path)?)?;
            self.manifests.insert(folder.to_string(), new);
        }
        Ok(&self.manifests[folder])
    }

    /// `deps` with what they take over from the workspace, each with the folder
    /// its path starts from.
    fn resolved(&mut self, folder: &str, deps: Vec<Dep>) -> Result<Vec<(Dep, String)>, String> {
        let mut out = vec![];
        for dep in deps {
            if !dep.inherited {
                out.push((dep, folder.to_string()));
                continue;
            }
            let Some((at, w)) = self.workspace_of(folder)? else {
                return Err(self.no_workspace(folder, &dep.package));
            };
            let Some(shared) = w.deps.get(&dep.package) else {
                return Err(self.no_workspace(folder, &dep.package));
            };
            let mut shared = shared.clone();
            shared.features.extend(dep.features);
            out.push((shared, at));
        }
        Ok(out)
    }

    fn no_workspace(&self, folder: &str, dep: &str) -> String {
        format!(
            "'{}' takes '{dep}' from its workspace, which does not have it. Nothing was written.",
            file_in(folder, FILE)
        )
    }

    /// The closest workspace around `folder`, also when it is not in the chosen part.
    fn workspace_of(&mut self, folder: &str) -> Result<Option<(String, Workspace)>, String> {
        let mut at = folder.to_string();
        loop {
            if self.tree.is_real(&file_in(&at, FILE), false) {
                if let Some(w) = &self.manifest(&at)?.workspace {
                    return Ok(Some((at, w.clone())));
                }
            }
            if at.is_empty() {
                return Ok(None);
            }
            at = parent(&at).to_string();
        }
    }
}

fn parse(path: &str, text: &str) -> Result<Manifest, String> {
    let doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
        // The parser quotes the line, which may hold something private.
        let at = e.span().map_or(0, |s| s.start).min(text.len());
        let line = text.as_bytes()[..at]
            .iter()
            .filter(|b| **b == b'\n')
            .count()
            + 1;
        format!("'{path}' is not valid TOML (line {line}). Nothing was written.")
    })?;
    let mut deps = vec![];
    collect(doc.get("dependencies"), &mut deps);
    if let Some(targets) = doc.get("target").and_then(Item::as_table_like) {
        for (_, target) in targets.iter() {
            let table = target.as_table_like();
            collect(table.and_then(|t| t.get("dependencies")), &mut deps);
        }
    }
    let package = doc.get("package").and_then(Item::as_table_like);
    let name = package.map(|p| match p.get("name").and_then(Item::as_str) {
        Some(name) => Ok(name.to_string()),
        None => Err(format!(
            "'{path}' has a package without a name. Nothing was written."
        )),
    });
    let library = doc.get("lib").and_then(Item::as_table_like);
    let library = library.and_then(|l| l.get("name")).and_then(Item::as_str);
    let workspace = doc.get("workspace").and_then(Item::as_table_like);
    Ok(Manifest {
        library: library.map(String::from),
        name: name.transpose()?,
        deps: deps.into_iter().map(|(_, d)| d).collect(),
        workspace: workspace.map(|w| {
            let mut shared = vec![];
            collect(w.get("dependencies"), &mut shared);
            Workspace {
                members: strings(w, "members"),
                exclude: strings(w, "exclude"),
                deps: shared.into_iter().collect(),
            }
        }),
    })
}

fn strings(table: &dyn TableLike, key: &str) -> Vec<String> {
    let list = table.get(key).and_then(Item::as_array);
    (list.into_iter().flatten())
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}

/// The dependencies in `table`, with the name each has in the manifest.
fn collect(table: Option<&Item>, out: &mut Vec<(String, Dep)>) {
    let Some(table) = table.and_then(Item::as_table_like) else {
        return;
    };
    for (name, item) in table.iter() {
        let mut dep = Dep {
            package: name.to_string(),
            ..Dep::default()
        };
        if let Some(t) = item.as_table_like() {
            let text = |key: &str| t.get(key).and_then(Item::as_str).map(String::from);
            dep.path = text("path");
            dep.git = text("git");
            dep.features = strings(t, "features");
            dep.inherited = t.get("workspace").and_then(Item::as_bool) == Some(true);
            if let Some(package) = text("package").filter(|_| !dep.inherited) {
                dep.package = package;
            }
        }
        out.push((name.to_string(), dep));
    }
}
