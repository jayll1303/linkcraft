//! The folders of a repository that may be looked at. Nothing outside of them is
//! read, no link is followed and no program is started.

use super::glob::{self, Rule};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_FILE: u64 = 1024 * 1024;
const MAX_MANIFESTS: usize = 2_000;
const MAX_ENTRIES: usize = 200_000;
const MAX_SOURCES: usize = 5_000;
const MAX_DEPTH: usize = 32;
/// Folders of tools and of code that belongs to others.
const SKIPPED: [&str; 4] = ["target", "node_modules", "vendor", "dist"];
/// Packages in these are only drawn when others belong together with them.
const SAMPLES: [&str; 8] = [
    "tests",
    "test",
    "testdata",
    "fixtures",
    "examples",
    "benches",
    "__tests__",
    "__fixtures__",
];
const NOTHING_WRITTEN: &str = "Nothing was written.";

/// The part of the repository a diagram is about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Part {
    pub only: Vec<String>,
    pub exclude: Vec<String>,
}

impl Part {
    /// The part with the folders a user gave. `--only .` is everything.
    pub(crate) fn checked(mut self) -> Result<Self, String> {
        if self.exclude.iter().any(String::is_empty) {
            return Err("The whole repository cannot be left out".into());
        }
        if self.only.iter().any(String::is_empty) {
            self.only.clear();
        }
        Ok(self)
    }

    pub fn is_all(&self) -> bool {
        self.only.is_empty() && self.exclude.is_empty()
    }

    pub fn contains(&self, folder: &str) -> bool {
        (self.only.is_empty() || self.only.iter().any(|o| is_in(folder, o)))
            && !self.excludes(folder)
    }

    fn excludes(&self, folder: &str) -> bool {
        self.exclude.iter().any(|e| is_in(folder, e))
    }

    /// Is `folder` in the part, or on the way to it?
    fn leads_to(&self, folder: &str) -> bool {
        self.contains(folder)
            || (!self.excludes(folder) && self.only.iter().any(|o| is_in(o, folder)))
    }
}

/// Is `folder` the folder `of`, or somewhere in it?
pub(super) fn is_in(folder: &str, of: &str) -> bool {
    of.is_empty()
        || folder
            .strip_prefix(of)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// `path`, seen from `folder`, without `.` and `..`. `None` when it leaves the
/// repository.
pub(super) fn join(folder: &str, path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if path.starts_with('/') || path.contains(':') {
        return None;
    }
    let mut out: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            p => out.push(p),
        }
    }
    Some(out.join("/"))
}

/// Is `folder` written the way this module writes the folders of a repository, so
/// that it cannot lead out of it on any system?
pub(super) fn is_plain(folder: &str) -> bool {
    let is_drive = |p: &str| {
        let mut c = p.chars();
        c.next().is_some_and(|c| c.is_ascii_alphabetic()) && c.next() == Some(':')
    };
    folder.is_empty()
        || folder.split('/').all(|p| {
            // Windows can take spaces after dots away, and a colon for a stream.
            !matches!(p.trim(), "" | "." | "..")
                && !p.contains(['\\', '\0'])
                && !is_drive(p)
                && !(cfg!(windows) && p.contains(':'))
        })
}

pub(super) fn parent(folder: &str) -> &str {
    folder.rsplit_once('/').map_or("", |(up, _)| up)
}

/// `folder` for people: the repository itself has no name.
pub(super) fn shown(folder: &str) -> &str {
    if folder.is_empty() {
        "."
    } else {
        folder
    }
}

pub(super) fn file_in(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

#[derive(Debug)]
pub(super) struct Tree {
    root: PathBuf,
    pub part: Part,
    /// Every manifest found, as (folder, file name).
    pub manifests: Vec<(String, String)>,
    pub notes: Vec<String>,
}

impl Tree {
    /// Look for files called `names` in the chosen part of `root`.
    pub fn read(root: &Path, part: Part, names: &[&str]) -> Result<Self, String> {
        let root = fs::canonicalize(root)
            .map_err(|e| format!("The repository '{}' cannot be read: {e}", root.display()))?;
        if !root.is_dir() {
            return Err(format!("'{}' is not a folder", root.display()));
        }
        let mut tree = Self {
            root,
            part,
            manifests: vec![],
            notes: vec![],
        };
        for folder in &tree.part.only {
            if !tree.is_real(folder, true) {
                return Err(format!(
                    "The folder '{folder}' given with --only is not in the repository. {NOTHING_WRITTEN}"
                ));
            }
        }
        tree.walk(names)?;
        Ok(tree)
    }

    fn walk(&mut self, names: &[&str]) -> Result<(), String> {
        let mut rules: Vec<Rule> = vec![];
        let (mut seen, mut links, mut unknown) = (0, 0, 0);
        let mut todo = vec![(String::new(), 0)];
        while let Some((folder, depth)) = todo.pop() {
            if depth > MAX_DEPTH {
                return Err(self.limit(&folder, "is more than 32 folders deep"));
            }
            if self.is_real(&file_in(&folder, ".gitignore"), false) {
                let (new, odd) = glob::rules(&folder, &self.text(&file_in(&folder, ".gitignore"))?);
                rules.extend(new);
                unknown += odd;
            }
            let failed = |e: std::io::Error| {
                format!(
                    "The folder '{}' cannot be read: {e}. {NOTHING_WRITTEN}",
                    shown(&folder)
                )
            };
            let mut below = vec![];
            for entry in fs::read_dir(self.root.join(&folder)).map_err(failed)? {
                let entry = entry.map_err(failed)?;
                seen += 1;
                if seen > MAX_ENTRIES {
                    return Err(self.limit("", "has more than 200,000 files and folders"));
                }
                let kind = entry.file_type().map_err(failed)?;
                let name = entry.file_name();
                // A name that is not text cannot be a manifest or be written down.
                let Some(name) = name.to_str() else { continue };
                if kind.is_symlink() {
                    links += 1;
                } else if kind.is_dir() {
                    let path = file_in(&folder, name);
                    if !name.starts_with('.')
                        && !SKIPPED.contains(&name)
                        && self.part.leads_to(&path)
                        && !glob::ignored(&rules, &path)
                    {
                        below.push((path, depth + 1));
                    }
                } else if names.contains(&name) && self.part.contains(&folder) {
                    if self.manifests.len() >= MAX_MANIFESTS {
                        return Err(self.limit("", "has more than 2,000 packages"));
                    }
                    self.manifests.push((folder.clone(), name.to_string()));
                }
            }
            todo.extend(below);
        }
        self.manifests.sort();
        if links > 0 {
            self.notes
                .push(format!("Links to other places were not followed: {links}."));
        }
        if unknown > 0 {
            self.notes.push(format!(
                "Lines of .gitignore files that are not understood and were passed over: {unknown}."
            ));
        }
        Ok(())
    }

    fn limit(&self, folder: &str, what: &str) -> String {
        let name = if folder.is_empty() {
            "The repository".to_string()
        } else {
            format!("'{folder}'")
        };
        format!("{name} {what}. Use --only or --exclude to choose a part. {NOTHING_WRITTEN}")
    }

    /// Folders with a manifest called `name`.
    pub fn folders_with(&self, name: &str) -> Vec<&str> {
        let all = self.manifests.iter().filter(|(_, n)| n == name);
        all.map(|(folder, _)| &folder[..]).collect()
    }

    /// Folders of the packages that the workspace in `folder` names in its `file`.
    pub fn members(
        &self,
        file: &str,
        folder: &str,
        members: &[String],
        exclude: &[String],
    ) -> Result<Vec<String>, String> {
        let mut out = vec![];
        let exclude: Vec<String> = exclude.iter().filter_map(|e| join(folder, e)).collect();
        let excluded = |at: &str| {
            let mut all = exclude.iter();
            all.any(|e| is_in(at, e) || glob::matches(e, at))
        };
        for pattern in members.iter().filter_map(|m| join(folder, m)) {
            if pattern.contains(['*', '?', '[', '{', '(']) {
                let all = self.folders_with(file).into_iter();
                let hits = all.filter(|at| glob::matches(&pattern, at) && !excluded(at));
                out.extend(hits.map(String::from));
            } else if self.part.contains(&pattern) && !excluded(&pattern) {
                if !self.is_real(&file_in(&pattern, file), false) {
                    return Err(format!(
                        "'{}' lists the package '{pattern}', where no {file} can be read. \
                         {NOTHING_WRITTEN}",
                        file_in(folder, file)
                    ));
                }
                out.push(pattern);
            }
        }
        Ok(out)
    }

    /// Is `folder` made for tests or examples, and not chosen with `--only`?
    pub fn is_sample(&self, folder: &str) -> bool {
        let chosen = self.part.only.iter().filter(|o| is_in(folder, o));
        let base = chosen.map(|o| o.len()).max().unwrap_or(0);
        folder[base..].split('/').any(|p| SAMPLES.contains(&p))
    }

    /// Is there a file (or folder) that is not reached through a link?
    pub fn is_real(&self, path: &str, folder: bool) -> bool {
        let mut at = self.root.clone();
        let mut last = None;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            at.push(part);
            match fs::symlink_metadata(&at) {
                Ok(m) if !m.file_type().is_symlink() => last = Some(m),
                _ => return false,
            }
        }
        last.map_or(folder, |m| if folder { m.is_dir() } else { m.is_file() })
    }

    /// Is `path`, or a folder on the way to it, a link? Nothing behind it is looked at.
    pub fn is_linked(&self, path: &str) -> bool {
        let mut at = self.root.clone();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            at.push(part);
            match fs::symlink_metadata(&at) {
                Ok(m) if m.file_type().is_symlink() => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
        false
    }

    /// Every Rust file below `folder`, and how many links were passed over.
    pub fn sources(&self, folder: &str) -> Result<(Vec<String>, usize), String> {
        let (mut files, mut links) = (vec![], 0);
        if !self.is_real(folder, true) {
            return Ok((files, links));
        }
        let mut todo = vec![(folder.to_string(), 0)];
        while let Some((at, depth)) = todo.pop() {
            if depth > MAX_DEPTH {
                return Err(format!(
                    "'{at}' is more than 32 folders deep. {NOTHING_WRITTEN}"
                ));
            }
            let failed =
                |e: std::io::Error| format!("'{at}' cannot be read: {e}. {NOTHING_WRITTEN}");
            for entry in fs::read_dir(self.root.join(&at)).map_err(failed)? {
                let entry = entry.map_err(failed)?;
                let kind = entry.file_type().map_err(failed)?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let path = file_in(&at, name);
                if kind.is_symlink() {
                    links += 1;
                } else if kind.is_dir() {
                    todo.push((path, depth + 1));
                } else if name.ends_with(".rs") {
                    files.push(path);
                }
            }
            if files.len() + todo.len() > MAX_SOURCES {
                return Err(format!(
                    "'{folder}' has more than 5,000 Rust files. {NOTHING_WRITTEN}"
                ));
            }
        }
        files.sort();
        Ok((files, links))
    }

    /// Does `folder` still have files that are not leftovers of tools, or is there a
    /// Rust file with its name? What cannot be looked at counts as a file. The caller
    /// has made sure that no link leads to `folder`.
    pub fn has_files(&self, folder: &str) -> bool {
        let beside = fs::symlink_metadata(self.root.join(format!("{folder}.rs")));
        if !folder.is_empty() && beside.is_ok_and(|m| !m.is_dir()) {
            return true;
        }
        let mut todo = vec![self.root.join(folder)];
        while let Some(at) = todo.pop() {
            let entries = match fs::read_dir(&at) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return true,
            };
            for entry in entries {
                let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|k| (e, k))) else {
                    return true;
                };
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') || SKIPPED.contains(&&name[..]) {
                    continue;
                }
                if !kind.is_dir() {
                    return true;
                }
                todo.push(entry.path());
            }
        }
        false
    }

    /// The text of a file of the repository.
    pub fn text(&self, path: &str) -> Result<String, String> {
        let failed = |e: String| format!("'{path}' cannot be read: {e}. {NOTHING_WRITTEN}");
        if !self.is_real(path, false) {
            return Err(failed(
                "it is missing, or reached through a link".to_string(),
            ));
        }
        let file = fs::File::open(self.root.join(path)).map_err(|e| failed(e.to_string()))?;
        let mut bytes = vec![];
        file.take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| failed(e.to_string()))?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(failed("it is larger than 1 MB".to_string()));
        }
        let text = String::from_utf8(bytes).map_err(|_| failed("it is not text".to_string()))?;
        Ok(text.trim_start_matches('\u{feff}').to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_in_the_repository() {
        assert_eq!(join("a/b", "../c"), Some("a/c".into()));
        assert_eq!(join("a", ".."), Some("".into()));
        assert_eq!(join("a", "../.."), None);
        assert_eq!(join("", "/etc"), None);
        assert_eq!(join("", "C:\\x"), None);
        for plain in ["", "a", "a/b c", "C#", "..a", "a..", ".hidden"] {
            assert!(is_plain(plain), "{plain}");
        }
        for other in [
            "..",
            "../a",
            "a/../../b",
            "a/..",
            ".. /a",
            ".",
            "./a",
            "/a",
            "//host/share",
            "a//b",
            "a/",
            "C:",
            "C:/a",
            "c:a",
            "a/C:/b",
            "\\a",
            "\\\\host\\share",
            "a\\..\\b",
            "\\\\?\\C:\\a",
        ] {
            assert!(!is_plain(other), "{other}");
        }
        assert!(is_in("a/b", "a") && is_in("a", "a") && !is_in("ab", "a"));
    }
}
