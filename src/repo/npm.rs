//! JavaScript and TypeScript packages, read from `package.json` files without
//! running a package manager.

use super::{
    graph::{Found, Key, KeyKind},
    services,
    tree::{file_in, is_in, join, parent, shown, Tree},
};
use crate::mcp::{parse_json, Json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const FILE: &str = "package.json";
/// Beside a `package.json`, this makes everything below it one workspace too.
const PNPM: &str = "pnpm-workspace.yaml";

struct Manifest {
    name: Option<String>,
    /// Patterns of the packages that belong to it.
    workspaces: Option<Vec<String>>,
    deps: Vec<Dep>,
    /// Does it do or need anything of its own?
    is_used: bool,
}

struct Dep {
    name: String,
    /// A version, or where the package comes from.
    from: String,
    /// The package expects that others install it.
    peer: bool,
}

/// Where a dependency comes from.
#[derive(Debug, PartialEq)]
enum Source<'a> {
    /// A folder, and whether it must have a `package.json`.
    Folder(&'a str, bool),
    Git(&'a str),
    /// Package of the workspace with this name.
    Workspace(&'a str),
    /// Package with this name, from the workspace or a registry.
    Named(&'a str),
    /// An archive somewhere.
    File,
}

/// Add the packages of `tree` to `found`. Packages in `known` folders are drawn
/// already, so they are read wherever they are.
pub(super) fn read(tree: &Tree, known: &[String], found: &mut Found) -> Result<(), String> {
    let all = tree.folders_with(FILE);
    let (samples, mut todo): (Vec<String>, Vec<String>) =
        (all.iter().map(|f| f.to_string())).partition(|f| tree.is_sample(f));
    let is_there = |folder: &str| tree.is_real(&file_in(folder, FILE), false);
    let drawn = known.iter().filter(|f| tree.part.contains(f));
    todo.extend(drawn.filter(|f| is_there(f)).cloned());

    let mut manifests: BTreeMap<String, Manifest> = BTreeMap::new();
    let mut paths: Vec<(String, String)> = vec![];
    while let Some(folder) = todo.pop() {
        if manifests.contains_key(&folder) {
            continue;
        }
        let path = file_in(&folder, FILE);
        let manifest = parse(&path, &tree.text(&path)?)?;
        if let Some(patterns) = &manifest.workspaces {
            let (out, members): (Vec<String>, Vec<String>) =
                patterns.iter().cloned().partition(|p| p.starts_with('!'));
            let out: Vec<String> = out.iter().map(|p| p[1..].to_string()).collect();
            todo.extend(tree.members(FILE, &folder, &members, &out)?);
        }
        for dep in &manifest.deps {
            let Source::Folder(to, needed) = source(dep) else {
                continue;
            };
            let Some(at) = inside(&folder, to).filter(|at| tree.part.contains(at)) else {
                continue;
            };
            if is_there(&at) {
                paths.push((folder.clone(), at.clone()));
                todo.push(at);
            } else if needed {
                return Err(format!(
                    "'{path}' depends on '{}', where no package.json can be read. Nothing was \
                     written.",
                    shown(&at)
                ));
            }
        }
        manifests.insert(folder, manifest);
    }

    let mut packages: BTreeMap<&str, Key> = BTreeMap::new();
    let mut names: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (folder, m) in &manifests {
        let is_root = m.workspaces.is_some() || tree.is_real(&file_in(folder, PNPM), false);
        // The root of a workspace is often no package but only holds the others.
        let holds = is_root && m.deps.is_empty();
        if holds || (m.name.is_none() && !m.is_used) {
            found.not_drawn.insert((KeyKind::Npm, folder.clone()));
            continue;
        }
        let last = folder.rsplit('/').next().filter(|f| !f.is_empty());
        let name = m.name.as_deref().or(last).unwrap_or("package.json");
        packages.insert(folder, Key::new(KeyKind::Npm, folder, name));
        if let Some(name) = &m.name {
            names.entry(name).or_default().push(folder);
        }
    }
    // Workspaces can start above the chosen part.
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut roots: BTreeSet<&str> = BTreeSet::new();
    for folder in manifests.keys() {
        let mut at = &folder[..];
        while seen.insert(at) {
            let of_npm = match manifests.get(at) {
                Some(m) => m.workspaces.is_some(),
                None if is_there(at) => {
                    let path = file_in(at, FILE);
                    parse(&path, &tree.text(&path)?)?.workspaces.is_some()
                }
                None => false,
            };
            if of_npm || tree.is_real(&file_in(at, PNPM), false) {
                roots.insert(at);
            }
            at = parent(at);
        }
    }
    let workspace_of = |folder: &str| {
        let around = roots.iter().filter(|r| is_in(folder, r));
        around.max_by_key(|r| r.len()).copied()
    };
    let mut missing = BTreeSet::new();
    for (folder, from) in &packages {
        let workspace = workspace_of(folder);
        let local = |name: &str, sure: bool| -> Option<&Key> {
            let all = names.get(name)?;
            let near = all.iter().find(|f| workspace.is_some_and(|w| is_in(f, w)));
            let only = all.first().filter(|_| sure && all.len() == 1);
            packages.get(near.or(only)?)
        };
        for dep in &manifests[*folder].deps {
            let to = match source(dep) {
                Source::Folder(to, _) if inside(folder, to).is_some() => continue,
                Source::Folder(..) => Key::new(KeyKind::Outside, "", &dep.name),
                Source::Git(url) => Key::new(KeyKind::Git, &services::repository(url), &dep.name),
                Source::Workspace(name) => match local(name, true) {
                    Some(key) => key.clone(),
                    None => {
                        missing.insert(name);
                        continue;
                    }
                },
                Source::Named(name) => match (local(name, false), services::javascript(name)) {
                    (Some(key), _) => key.clone(),
                    (None, Some(store)) if !dep.peer => {
                        Key::new(KeyKind::Store, &store.to_ascii_lowercase(), store)
                    }
                    _ => {
                        found.libraries.insert(name.to_string());
                        continue;
                    }
                },
                Source::File => {
                    found.libraries.insert(dep.name.clone());
                    continue;
                }
            };
            if to.kind.is_external() {
                found.externals.insert(to.clone());
            }
            if to != *from {
                found.arrows.insert((from.clone(), to));
            }
        }
    }
    for (from, to) in &paths {
        if let (Some(a), Some(b)) = (packages.get(&from[..]), packages.get(&to[..])) {
            if a != b {
                found.arrows.insert((a.clone(), b.clone()));
            }
        }
    }
    if !missing.is_empty() && tree.part.is_all() {
        found.notes.push(format!(
            "Packages that others take from the workspace and that were not found: {}.",
            missing.len()
        ));
    }
    let left_out = samples.iter().filter(|f| !manifests.contains_key(*f));
    match left_out.count() {
        0 => {}
        n => found.notes.push(format!(
            "JavaScript packages in folders for tests and examples were left out: {n}."
        )),
    }
    found.packages.extend(packages.into_values());
    Ok(())
}

/// The folder at `path`, seen from `folder`. `None` when it is not in the
/// repository.
fn inside(folder: &str, path: &str) -> Option<String> {
    join(folder, path).filter(|_| !path.starts_with('~'))
}

fn source(dep: &Dep) -> Source<'_> {
    let from = dep.from.trim();
    let is_archive = |p: &str| p.ends_with(".tgz") || p.ends_with(".tar.gz");
    let folder = |p, needed| match is_archive(p) {
        true => Source::File,
        false => Source::Folder(p, needed),
    };
    // `name@version`, where the name itself can start with `@`.
    let named = |s: &str| {
        let end = s.get(1..).and_then(|rest| rest.rfind('@'));
        end.map(|i| i + 1)
    };
    if ["./", "../", "~/", "/"].iter().any(|p| from.starts_with(p)) {
        return folder(from, true);
    }
    let Some((scheme, rest)) = from.split_once(':') else {
        // `owner/name` is short for a repository on GitHub.
        let mut parts = from.split('#').next().unwrap_or("").split('/');
        let is_short = parts.by_ref().take(2).filter(|p| !p.is_empty()).count() == 2;
        return if is_short && parts.next().is_none() && !from.contains(' ') {
            Source::Git(from)
        } else {
            Source::Named(&dep.name)
        };
    };
    match scheme {
        "file" => folder(rest, true),
        "link" | "portal" => folder(rest, false),
        "workspace" if rest.starts_with('.') => folder(rest, true),
        "workspace" => Source::Workspace(named(rest).map_or(&dep.name, |end| &rest[..end])),
        "npm" => Source::Named(named(rest).map_or(rest, |end| &rest[..end])),
        "github" | "gitlab" | "bitbucket" | "gist" | "git" => Source::Git(from),
        s if s.starts_with("git+") || s.starts_with("git@") => Source::Git(from),
        "ssh" => Source::Git(from),
        "http" | "https" => {
            let path = rest.split(['#', '?']).next().unwrap_or("");
            match path.ends_with(".git") {
                true => Source::Git(from),
                false => Source::File,
            }
        }
        // `catalog:` and what may come later.
        _ => Source::Named(&dep.name),
    }
}

fn parse(path: &str, text: &str) -> Result<Manifest, String> {
    let json = parse_json(text).ok();
    let Some(json) = json.filter(|j| matches!(j, Json::Obj(_))) else {
        return Err(format!("'{path}' is not valid JSON. Nothing was written."));
    };
    let table = |key: &str| match json.get(key) {
        Some(Json::Obj(all)) => Some(all),
        _ => None,
    };
    let mut deps: Vec<Dep> = vec![];
    for key in ["dependencies", "optionalDependencies", "peerDependencies"] {
        for (name, from) in table(key).into_iter().flatten() {
            let Some(from) = from.as_str() else { continue };
            deps.push(Dep {
                name: name.clone(),
                from: from.into(),
                peer: key == "peerDependencies",
            });
        }
    }
    let workspaces = json.get("workspaces");
    // Yarn also knows `{ "packages": [...] }`.
    let workspaces = workspaces.map(|w| w.get("packages").unwrap_or(w));
    let workspaces = workspaces.and_then(Json::as_arr).map(|all| {
        let texts = all.iter().filter_map(Json::as_str);
        texts.map(String::from).collect()
    });
    let name = json.get("name").and_then(Json::as_str);
    Ok(Manifest {
        name: name.filter(|n| !n.trim().is_empty()).map(String::from),
        is_used: !deps.is_empty()
            || table("devDependencies").is_some()
            || table("scripts").is_some(),
        workspaces,
        deps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_dependencies_come_from() {
        use Source::*;
        for (from, want) in [
            ("^1.2.3", Named("x")),
            ("~1.2.3", Named("x")),
            ("~0.2", Named("x")),
            (">=1 <2", Named("x")),
            (".5", Named("x")),
            ("*", Named("x")),
            ("", Named("x")),
            ("latest", Named("x")),
            ("catalog:default", Named("x")),
            ("npm:pg@^8", Named("pg")),
            ("npm:@a/b@1", Named("@a/b")),
            ("npm:@a/b", Named("@a/b")),
            ("workspace:*", Workspace("x")),
            ("workspace:^1", Workspace("x")),
            ("workspace:@a/b@*", Workspace("@a/b")),
            ("workspace:../b", Folder("../b", true)),
            ("file:../b", Folder("../b", true)),
            ("../b", Folder("../b", true)),
            ("~/b", Folder("~/b", true)),
            ("link:./b", Folder("./b", false)),
            ("file:b.tgz", File),
            ("https://host/a.tgz", File),
            ("github:a/b", Git("github:a/b")),
            ("a/b#main", Git("a/b#main")),
            ("git@host:a/b.git", Git("git@host:a/b.git")),
            ("git+ssh://git@host/a/b", Git("git+ssh://git@host/a/b")),
            (
                "https://k@host/a/b.git#v1",
                Git("https://k@host/a/b.git#v1"),
            ),
        ] {
            let dep = Dep {
                name: "x".into(),
                from: from.into(),
                peer: false,
            };
            assert_eq!(source(&dep), want, "{from}");
        }
    }
}
