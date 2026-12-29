//! Wildcards of workspace members and `.gitignore` lines, on paths with `/`.

/// Does `path` match `pattern`, part by part? `**` stands for any number of parts.
pub(super) fn matches(pattern: &str, path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    // `fits[i]`: the pattern so far matches the first `i` parts.
    let mut fits = vec![false; parts.len() + 1];
    fits[0] = true;
    for p in pattern.split('/') {
        let mut next = vec![false; parts.len() + 1];
        for i in 0..=parts.len() {
            next[i] = if p == "**" {
                fits[i] || (i > 0 && next[i - 1])
            } else {
                i > 0 && fits[i - 1] && part(p, parts[i - 1])
            };
        }
        fits = next;
    }
    fits[parts.len()]
}

/// One name against `*` (any text) and `?` (one character).
fn part(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < n.len() {
        match p.get(i) {
            Some('*') => {
                star = Some((i, j));
                i += 1;
            }
            Some(c) if *c == '?' || *c == n[j] => {
                i += 1;
                j += 1;
            }
            _ => {
                let Some((at, from)) = star else { return false };
                star = Some((at, from + 1));
                (i, j) = (at + 1, from + 1);
            }
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// One line of a `.gitignore` file.
#[derive(Debug)]
pub(super) struct Rule {
    /// Folder of the file, empty for the repository itself.
    base: String,
    pattern: String,
    keep: bool,
}

/// The rules in `text`, and how many lines use something that is not understood.
pub(super) fn rules(base: &str, text: &str) -> (Vec<Rule>, usize) {
    let (mut out, mut unknown) = (vec![], 0);
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.contains(['[', '\\']) {
            unknown += 1;
            continue;
        }
        let (keep, line) = match line.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        let line = line.trim_end_matches('/');
        // A slash inside ties the pattern to the folder of the file.
        let pattern = match line.strip_prefix('/') {
            Some(rest) => rest.to_string(),
            None if line.contains('/') => line.to_string(),
            None => format!("**/{line}"),
        };
        out.push(Rule {
            base: base.to_string(),
            pattern,
            keep,
        });
    }
    (out, unknown)
}

/// The last rule about a folder decides, as in Git.
pub(super) fn ignored(rules: &[Rule], folder: &str) -> bool {
    let hit = rules.iter().rev().find(|r| {
        let inside = match &r.base[..] {
            "" => Some(folder),
            base => folder.strip_prefix(base).and_then(|f| f.strip_prefix('/')),
        };
        inside.is_some_and(|f| matches(&r.pattern, f))
    });
    hit.is_some_and(|r| !r.keep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards() {
        for (pattern, path, want) in [
            ("crates/*", "crates/core", true),
            ("crates/*", "crates/core/sub", false),
            ("crates/**", "crates/a/b", true),
            ("**/gen", "gen", true),
            ("**/gen", "a/b/gen", true),
            ("a/**/z", "a/z", true),
            ("lib-?-*x", "lib-1-abcx", true),
            ("lib-?-*x", "lib-1-abc", false),
            ("*a*a*a*a*b", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", false),
        ] {
            assert_eq!(matches(pattern, path), want, "{pattern} {path}");
        }
    }

    #[test]
    fn ignore_files() {
        let (mut all, unknown) = rules("", "# note\n/out/\ngen\n!keep/gen\na/b\n[ab]c\n");
        assert_eq!(unknown, 1);
        all.extend(rules("sub", "/tmp\n").0);
        for (folder, want) in [
            ("out", true),
            ("x/out", false),
            ("x/gen", true),
            ("keep/gen", false),
            ("a/b", true),
            ("x/a/b", false),
            ("sub/tmp", true),
            ("tmp", false),
        ] {
            assert_eq!(ignored(&all, folder), want, "{folder}");
        }
    }
}
