//! Directory sandbox for the MCP server (`linkcraft mcp --root <dir>`).
//!
//! When at least one root is configured, every path a tool reads or writes is
//! resolved to a canonical absolute path and must sit inside one of the roots.
//! Symlinks are followed before the check, so a link that points outside a root
//! is refused just like a `..` escape or an absolute path elsewhere on disk.
//! Without roots the sandbox is open and paths are used as given.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, Default)]
pub struct Sandbox {
    roots: Vec<PathBuf>,
}

impl Sandbox {
    /// No restriction: paths are passed through unchanged.
    pub fn open() -> Self {
        Self::default()
    }

    /// Restrict access to the given directories. Each must exist and be a directory.
    pub fn with_roots<P: AsRef<Path>>(roots: &[P]) -> Result<Self, String> {
        let mut out = Vec::with_capacity(roots.len());
        for r in roots {
            let r = r.as_ref();
            let canon = fs::canonicalize(r)
                .map_err(|e| format!("--root '{}' cannot be resolved: {e}", r.display()))?;
            if !canon.is_dir() {
                return Err(format!("--root '{}' is not a directory", r.display()));
            }
            if !out.contains(&canon) {
                out.push(canon);
            }
        }
        Ok(Self { roots: out })
    }

    pub fn is_restricted(&self) -> bool {
        !self.roots.is_empty()
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Resolve a path given by an MCP client. Relative paths are taken from the
    /// first root when the sandbox is restricted, so `--root .` plus `flow.drawio`
    /// works whatever directory the client launched the server from.
    ///
    /// The file itself does not need to exist (tools create files), but the part of
    /// the path that does exist is canonicalized, and the part that does not may not
    /// contain `..`.
    pub fn resolve(&self, raw: &str) -> Result<PathBuf, String> {
        if raw.trim().is_empty() {
            return Err("Path is empty".into());
        }
        let Some(first) = self.roots.first() else {
            return Ok(PathBuf::from(raw));
        };
        let given = Path::new(raw);
        let joined = if given.is_absolute() {
            given.to_path_buf()
        } else {
            first.join(given)
        };
        let resolved = canonicalize_lenient(&joined)
            .map_err(|e| format!("Path '{raw}' cannot be resolved: {e}"))?;
        if self.roots.iter().any(|root| resolved.starts_with(root)) {
            Ok(resolved)
        } else {
            Err(format!(
                "Path '{raw}' is outside the allowed root{} {}",
                if self.roots.len() == 1 { "" } else { "s" },
                self.roots
                    .iter()
                    .map(|r| format!("'{}'", r.display()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
    }
}

/// Canonicalize the longest prefix of `path` that exists on disk (following
/// symlinks), then append the missing tail. A dangling symlink in the existing
/// part fails to canonicalize and is refused, so a write cannot be redirected
/// through it.
fn canonicalize_lenient(path: &Path) -> Result<PathBuf, String> {
    let mut existing = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        // symlink_metadata sees a dangling link as present; canonicalize then fails on it.
        if fs::symlink_metadata(&existing).is_ok() {
            break;
        }
        let name = match existing.components().next_back() {
            Some(Component::Normal(n)) => n.to_os_string(),
            Some(Component::ParentDir) => return Err("'..' after a missing directory".into()),
            Some(Component::CurDir) => std::ffi::OsString::new(),
            _ => return Err("no existing parent directory".into()),
        };
        if !name.is_empty() {
            tail.push(name);
        }
        if !existing.pop() {
            return Err("no existing parent directory".into());
        }
    }
    let mut out = fs::canonicalize(&existing).map_err(|e| e.to_string())?;
    for part in tail.into_iter().rev() {
        out.push(part);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("work");
        let outside = base.path().join("secret");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keys.drawio"), "x").unwrap();
        fs::write(root.join("flow.drawio"), "x").unwrap();
        (base, root, outside)
    }

    #[test]
    fn open_sandbox_passes_paths_through() {
        let sb = Sandbox::open();
        assert!(!sb.is_restricted());
        assert_eq!(
            sb.resolve("../anything.drawio").unwrap(),
            PathBuf::from("../anything.drawio")
        );
    }

    #[test]
    fn allows_existing_and_new_files_inside_root() {
        let (_b, root, _o) = setup();
        let sb = Sandbox::with_roots(&[&root]).unwrap();
        let canon = fs::canonicalize(&root).unwrap();
        assert_eq!(
            sb.resolve("flow.drawio").unwrap(),
            canon.join("flow.drawio")
        );
        assert_eq!(
            sb.resolve("sub/new/out.svg").unwrap(),
            canon.join("sub/new/out.svg")
        );
        let abs = root.join("sub/./x.mmd");
        assert_eq!(
            sb.resolve(abs.to_str().unwrap()).unwrap(),
            canon.join("sub/x.mmd")
        );
        // `..` that stays inside the root is fine.
        assert_eq!(
            sb.resolve("sub/../flow.drawio").unwrap(),
            canon.join("flow.drawio")
        );
    }

    #[test]
    fn blocks_parent_dir_escapes() {
        let (_b, root, _o) = setup();
        let sb = Sandbox::with_roots(&[&root]).unwrap();
        for p in [
            "../secret/keys.drawio",
            "sub/../../secret/keys.drawio",
            "../secret/new.drawio",
            "missing/../../secret/new.drawio",
            "..",
        ] {
            let err = sb.resolve(p).unwrap_err();
            assert!(
                err.contains("outside the allowed root") || err.contains(".."),
                "{p}: {err}"
            );
        }
    }

    #[test]
    fn blocks_absolute_paths_outside_root() {
        let (_b, root, outside) = setup();
        let sb = Sandbox::with_roots(&[&root]).unwrap();
        let target = outside.join("keys.drawio");
        assert!(sb.resolve(target.to_str().unwrap()).is_err());
        let fresh = outside.join("new.drawio");
        assert!(sb.resolve(fresh.to_str().unwrap()).is_err());
        // A sibling whose name merely starts with the root's name is still outside.
        let sibling = root.with_file_name("work-evil");
        fs::create_dir_all(&sibling).unwrap();
        assert!(sb
            .resolve(sibling.join("a.drawio").to_str().unwrap())
            .is_err());
        #[cfg(windows)]
        {
            // A path on another drive can never share a prefix with the root.
            let drive = if root.to_string_lossy().starts_with("Z:") {
                "Y:\\x.drawio"
            } else {
                "Z:\\x.drawio"
            };
            assert!(sb.resolve(drive).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn blocks_symlinks_pointing_outside() {
        use std::os::unix::fs::symlink;
        let (_b, root, outside) = setup();
        symlink(&outside, root.join("escape_dir")).unwrap();
        symlink(outside.join("keys.drawio"), root.join("escape_file.drawio")).unwrap();
        symlink(outside.join("ghost.drawio"), root.join("dangling.drawio")).unwrap();
        symlink(root.join("flow.drawio"), root.join("inner_link.drawio")).unwrap();
        let sb = Sandbox::with_roots(&[&root]).unwrap();
        assert!(sb.resolve("escape_dir/keys.drawio").is_err());
        assert!(sb.resolve("escape_dir/new.drawio").is_err());
        assert!(sb.resolve("escape_file.drawio").is_err());
        assert!(sb.resolve("dangling.drawio").is_err());
        assert_eq!(
            sb.resolve("inner_link.drawio").unwrap(),
            fs::canonicalize(root.join("flow.drawio")).unwrap()
        );
    }

    #[test]
    fn several_roots_and_bad_roots() {
        let (_b, root, outside) = setup();
        let sb = Sandbox::with_roots(&[&root, &outside]).unwrap();
        assert!(sb
            .resolve(outside.join("keys.drawio").to_str().unwrap())
            .is_ok());
        assert!(Sandbox::with_roots(&[root.join("nope")]).is_err());
        assert!(Sandbox::with_roots(&[root.join("flow.drawio")]).is_err());
        assert!(sb.resolve("").is_err());
    }
}
