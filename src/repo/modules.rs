//! The modules of one Rust package and which of them use each other.
//!
//! This reads the text for `crate::name`, without a compiler. What a macro writes,
//! or a name that the crate root passes on, is not seen.

use super::{
    graph::{Arrows, Boxes, Found, Key, KeyKind, View},
    tree::{file_in, parent, shown, Part, Tree},
};
use std::collections::{BTreeMap, BTreeSet};

/// The package whose modules are drawn: the one that `saved` names, or the only one
/// that is meant.
pub(super) fn choose(found: &Found, saved: Option<&View>, part: &Part) -> Result<Key, String> {
    let all: Vec<&Key> = found
        .packages
        .iter()
        .filter(|p| p.kind == KeyKind::Cargo)
        .collect();
    if let Some(View::Modules { folder, name }) = saved {
        let same = |p: &&&Key| p.place == *folder && p.name == *name;
        let mut named = all.iter().filter(|p| p.name == *name);
        let hit = (all.iter().find(same))
            .or_else(|| named.next().filter(|_| named.next().is_none()))
            .or_else(|| all.iter().find(|p| p.place == *folder));
        return hit.map(|p| (*p).clone()).ok_or_else(|| {
            format!(
                "The package '{name}' that this diagram shows was not found. Nothing was written."
            )
        });
    }
    let chosen = |p: &&&Key| match &part.only[..] {
        [] => p.place.is_empty(),
        only => only.len() == 1 && p.place == only[0],
    };
    match (all.iter().find(chosen), &all[..]) {
        (Some(p), _) | (None, [p]) => Ok((*p).clone()),
        (None, []) => Err("No Rust package was found. Nothing was written.".into()),
        (None, all) => Err(format!(
            "The modules of one package can be drawn, and there are {} packages. Choose one with \
             --only <folder>. Nothing was written.",
            all.len()
        )),
    }
}

/// What was read of a package.
pub(super) struct Modules {
    pub modules: BTreeSet<Key>,
    pub arrows: Arrows,
    /// Modules that are only for tests, which are not drawn.
    pub tests: BTreeSet<String>,
    /// Links that were not followed.
    pub links: usize,
}

/// Read the package in `folder`. `library` is the name its own programs use for it.
pub(super) fn read(tree: &Tree, folder: &str, library: &str) -> Result<Modules, String> {
    let src = file_in(folder, "src");
    let (files, links) = tree.sources(&src)?;
    let mut uses: BTreeMap<String, Uses> = BTreeMap::new();
    let mut tests: BTreeSet<String> = BTreeSet::new();
    for path in &files {
        let found = scan(&tree.text(path)?, library);
        let stem = stem(path);
        // Modules of `lib.rs`, `main.rs` and `mod.rs` are beside the file.
        let inside = match stem.rsplit_once('/') {
            Some((up, "mod")) => up,
            Some((up, "lib" | "main")) if up == src => up,
            _ => stem,
        };
        tests.extend(found.tests.iter().map(|t| file_in(inside, t)));
        uses.insert(path.clone(), found);
    }
    let is_test = |path: &str| {
        let stem = stem(path);
        tests.iter().any(|t| super::tree::is_in(stem, t))
    };
    // `src/name.rs` and `src/name/mod.rs` make a module; `src/bin` holds programs.
    let mut modules: BTreeMap<String, Key> = BTreeMap::new();
    for path in files.iter().filter(|p| !is_test(p)) {
        let stem = stem(path);
        let module = stem.strip_suffix("/mod").unwrap_or(stem);
        let name = module.rsplit('/').next().unwrap_or(module);
        let is_root = ["lib", "main", "mod"].contains(&name);
        if parent(module) == src && !is_root && tree.part.contains(module) {
            modules.insert(name.to_string(), Key::new(KeyKind::Module, module, name));
        }
    }
    if modules.is_empty() {
        return Err(format!(
            "No Rust module was found in '{}'. Nothing was written.",
            shown(&src)
        ));
    }
    let mut arrows = BTreeSet::new();
    for (path, found) in uses.iter().filter(|(p, _)| !is_test(p)) {
        let rest = stem(path)[src.len()..].trim_start_matches('/');
        let mut parts = rest.split('/');
        let Some(from) = parts.next().and_then(|m| modules.get(m)) else {
            continue;
        };
        // Above a module itself is the crate; above a part of it is the module.
        let is_top = matches!((parts.next(), parts.next()), (None | Some("mod"), None));
        let above = found.above.iter().filter(|_| is_top);
        for to in found.names.iter().chain(above) {
            if let Some(to) = modules.get(to).filter(|to| *to != from) {
                arrows.insert((from.clone(), to.clone()));
            }
        }
    }
    Ok(Modules {
        modules: modules.into_values().collect(),
        arrows,
        tests,
        links,
    })
}

fn stem(path: &str) -> &str {
    path.strip_suffix(".rs").unwrap_or(path)
}

/// Boxes with their groups, and the arrows that are left when modules that all
/// depend on each other are one group and arrows that follow from others are gone.
pub(super) fn condense(modules: &BTreeSet<Key>, arrows: &Arrows) -> (Boxes, Arrows) {
    let next = |all: &Arrows, from: &Key| -> Vec<Key> {
        let mine = all.iter().filter(|(a, _)| a == from);
        mine.map(|(_, b)| b.clone()).collect()
    };
    let reach = |all: &Arrows, from: &Key| -> BTreeSet<Key> {
        let mut seen = BTreeSet::new();
        let mut todo = next(all, from);
        while let Some(k) = todo.pop() {
            if seen.insert(k.clone()) {
                todo.extend(next(all, &k));
            }
        }
        seen
    };
    let from: BTreeMap<&Key, BTreeSet<Key>> =
        modules.iter().map(|m| (m, reach(arrows, m))).collect();
    let mut items: Boxes = BTreeMap::new();
    for m in modules {
        let mut circle = modules
            .iter()
            .filter(|o| from[m].contains(o) && from[*o].contains(m));
        // The first module gives the group its name.
        let group = circle.next().filter(|_| from[m].contains(m));
        let group = group.map(|first| Key::new(KeyKind::Loop, &first.place, "use each other"));
        if let Some(g) = &group {
            items.insert(g.clone(), None);
        }
        items.insert(m.clone(), group);
    }
    let whole = |k: &Key| items[k].clone().unwrap_or_else(|| k.clone());
    let between: Arrows = (arrows.iter())
        .map(|(a, b)| (whole(a), whole(b)))
        .filter(|(a, b)| a != b)
        .collect();
    let ends: BTreeSet<&Key> = between.iter().map(|(a, _)| a).collect();
    let far: BTreeMap<&Key, BTreeSet<Key>> =
        ends.iter().map(|k| (*k, reach(&between, k))).collect();
    let follows = |(a, b): &(Key, Key)| {
        let mut others = between.iter().filter(|(x, y)| x == a && y != b);
        others.any(|(_, y)| far.get(y).is_some_and(|f| f.contains(b)))
    };
    let kept = between.iter().filter(|p| !follows(p)).cloned().collect();
    (items, kept)
}

#[derive(Debug, Default)]
struct Uses {
    /// Names after `crate::`.
    names: BTreeSet<String>,
    /// Names after `super::`, outside of modules written in the file itself.
    above: BTreeSet<String>,
    /// Modules in files of their own that are only for tests.
    tests: BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Token<'a> {
    Word(&'a str),
    /// `::`
    Path,
    Sign(char),
}

use Token::{Path, Sign, Word};

fn scan(text: &str, library: &str) -> Uses {
    let tokens = tokens(text);
    let mut out = Uses::default();
    // For every open brace, whether it belongs to a module.
    let mut braces: Vec<bool> = vec![];
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i..] {
            [Sign('#'), Sign('['), ..] => {
                let end = close(&tokens, i + 1);
                if is_for_tests(&tokens[i..end]) {
                    i = skip_item(&tokens, end, &mut out.tests);
                } else {
                    i = end;
                }
                continue;
            }
            [Word("mod"), Word(_), Sign('{'), ..] => {
                braces.push(true);
                i += 3;
                continue;
            }
            [Sign('{'), ..] => braces.push(false),
            [Sign('}'), ..] => {
                braces.pop();
            }
            [Word(root), Path, ..] if i == 0 || tokens[i - 1] != Path => {
                let names = match *root {
                    "super" if !braces.contains(&true) => Some(&mut out.above),
                    "crate" => Some(&mut out.names),
                    r if r == library => Some(&mut out.names),
                    _ => None,
                };
                if let Some(names) = names {
                    names.extend(first_names(&tokens[i + 2..]).map(String::from));
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// The names a path goes on with: one, or several in braces.
fn first_names<'a>(tokens: &'a [Token<'a>]) -> impl Iterator<Item = &'a str> {
    let list = tokens.first() == Some(&Sign('{'));
    let end = if list { close(tokens, 0) } else { 1 };
    let mut depth = 0;
    let mut start = !list;
    tokens.iter().take(end).filter_map(move |t| {
        let first = std::mem::replace(&mut start, false);
        match t {
            Sign('{') => {
                depth += 1;
                start = depth == 1;
            }
            Sign('}') => depth -= 1,
            Sign(',') => start = depth == 1,
            Word(w) if first => return Some(*w),
            _ => {}
        }
        None
    })
}

/// Index after the bracket that closes the one at `at`.
fn close(tokens: &[Token], at: usize) -> usize {
    let mut depth = 0;
    for (i, t) in tokens.iter().enumerate().skip(at) {
        match t {
            Sign('(' | '[' | '{') => depth += 1,
            Sign(')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// `#[cfg(test)]`, also when more must be true: `all(test, not(windows))`.
fn is_for_tests(attribute: &[Token]) -> bool {
    if attribute.get(2) != Some(&Word("cfg")) {
        return false;
    }
    // What the open brackets belong to.
    let mut around: Vec<Token> = vec![];
    for pair in attribute[2..].windows(2) {
        match pair[1] {
            Sign('(') => around.push(pair[0]),
            Sign(')') => {
                around.pop();
            }
            Word("test") => {
                let needed = |t: &Token| [Word("cfg"), Word("all")].contains(t);
                if around.iter().all(needed) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Index after the item that starts at `at`.
fn skip_item(tokens: &[Token], at: usize, tests: &mut BTreeSet<String>) -> usize {
    let mut i = at;
    while i < tokens.len() {
        match &tokens[i..] {
            [Word("mod"), Word(name), Sign(';'), ..] => {
                tests.insert(name.to_string());
                return i + 3;
            }
            [Sign(';'), ..] => return i + 1,
            // `use a::{b, c};` goes on after its braces.
            [Sign('{'), ..] => {
                let end = close(tokens, i);
                if tokens.get(end) != Some(&Sign(';')) {
                    return end;
                }
                i = end;
            }
            [Sign('(' | '['), ..] => i = close(tokens, i),
            _ => i += 1,
        }
    }
    i
}

/// Words and signs, without comments, strings, characters and lifetimes.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let b = text.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    while i < b.len() {
        let rest = &b[i..];
        if rest.starts_with(b"//") {
            i += rest.iter().position(|c| *c == b'\n').unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            let mut depth = 0;
            while i < b.len() {
                if b[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if b[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if let Some(end) = raw_string(b, i) {
            i = end;
        } else if b[i] == b'"' {
            i = quoted(b, i, b'"');
        } else if b[i] == b'\'' {
            i = character(b, i);
        } else if is_word(b[i]) {
            let end = b[i..].iter().position(|c| !is_word(*c));
            let end = end.map_or(b.len(), |n| i + n);
            // `r#name` is the name.
            if &text[i..end] != "r" || b.get(end) != Some(&b'#') {
                out.push(Word(&text[i..end]));
            }
            i = end;
        } else if rest.starts_with(b"::") {
            out.push(Path);
            i += 2;
        } else {
            if !b[i].is_ascii_whitespace() {
                out.push(Sign(b[i] as char));
            }
            i += 1;
        }
    }
    out
}

/// End of the string or character that starts at `at` with `quote`.
fn quoted(b: &[u8], at: usize, quote: u8) -> usize {
    let mut i = at + 1;
    while i < b.len() && b[i] != quote {
        i += if b[i] == b'\\' { 2 } else { 1 };
    }
    (i + 1).min(b.len())
}

/// `'a'` is a character, `'a` a lifetime.
fn character(b: &[u8], at: usize) -> usize {
    if b.get(at + 1) == Some(&b'\\') {
        return quoted(b, at, b'\'');
    }
    // One character of up to four bytes, then the closing quote.
    let end = (at + 2..=at + 5).find(|i| b.get(*i) == Some(&b'\''));
    match end {
        Some(end) if end == at + 2 || b[at + 1] >= 0x80 => end + 1,
        _ => at + 1,
    }
}

/// End of a raw string such as `r#"…"#` or `br"…"` at `at`.
fn raw_string(b: &[u8], at: usize) -> Option<usize> {
    let before = at.checked_sub(1).map(|i| b[i]);
    if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return None;
    }
    let mut i = at + matches!(b[at], b'b' | b'c') as usize;
    if b.get(i) != Some(&b'r') {
        return None;
    }
    i += 1;
    let hashes = b[i..].iter().take_while(|c| **c == b'#').count();
    i += hashes;
    if b.get(i) != Some(&b'"') {
        return None;
    }
    let mut end = vec![b'"'];
    end.resize(hashes + 1, b'#');
    let rest = &b[i + 1..];
    let found = rest.windows(end.len()).position(|w| w == end);
    Some(found.map_or(b.len(), |n| i + 1 + n + end.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        scan(text, "my_app").names.into_iter().collect()
    }

    #[test]
    fn paths_in_code_are_found() {
        let text = r##"
use crate::{a::X, b, c::{d, e as f}, g as h};
use my_app::i::Y;
fn x<'a>(k: &'a crate::j::K) { my_macro!(crate::k::z()); let c = '"'; crate::l() }
pub(crate) fn y() { other::crate_name::no(); a::my_app::no() }
"##;
        assert_eq!(names(text), ["a", "b", "c", "g", "i", "j", "k", "l"]);
    }

    #[test]
    fn text_and_tests_are_not_code() {
        let text = r###"
// crate::a
/* crate::b /* nested */ crate::c */
const S: &str = "crate::d \" crate::e";
const R: &str = r#"crate::f " crate::g"#;
const Q: char = '\''; const T: &[u8] = b"crate::h";
#[cfg(test)]
use crate::{i, j};
#[cfg(all(test, unix))]
#[allow(dead_code)]
mod tests { use crate::k; fn x() {} }
#[cfg(test)]
mod in_a_file;
#[cfg(test)]
fn helper() -> [u8; 2] { crate::l() }
#[cfg(all(test, not(target_arch = "wasm32")))]
fn helper() { crate::n() }
#[cfg(not(test))]
fn real() { crate::m() }
#[cfg(any(test, unix))]
fn real() { crate::o() }
#[cfg(all(unix, not(any(test, windows))))]
fn real() { crate::p() }
"###;
        let found = scan(text, "my_app");
        assert_eq!(found.names.into_iter().collect::<Vec<_>>(), ["m", "o", "p"]);
        assert_eq!(found.tests.into_iter().collect::<Vec<_>>(), ["in_a_file"]);
    }

    #[test]
    fn super_is_the_crate_only_outside_of_inner_modules() {
        let found = scan(
            "use super::a; mod x { use super::b; } fn f() { super::c() }",
            "x",
        );
        assert_eq!(found.above.into_iter().collect::<Vec<_>>(), ["a", "c"]);
    }

    #[test]
    fn odd_endings_do_not_panic() {
        for text in [
            "\"",
            "'",
            "'\\",
            "r#\"",
            "/*",
            "crate::",
            "crate::{",
            "#[",
            "#[cfg(test)]",
            "é'é",
            "mod x",
        ] {
            scan(text, "x");
        }
    }

    #[test]
    fn circles_become_groups_and_implied_arrows_go() {
        let k = |n: &str| Key::new(KeyKind::Module, &format!("src/{n}"), n);
        let pair = |s: &str| (k(&s[..1]), k(&s[1..]));
        let modules = ["a", "b", "c", "d", "e"].map(k).into();
        // a -> b -> c <-> d, a -> c, a -> d, e alone
        let arrows = ["ab", "bc", "cd", "dc", "ac", "ad"].map(pair).into();
        let (items, kept) = condense(&modules, &arrows);
        let group = Key::new(KeyKind::Loop, "src/c", "use each other");
        assert_eq!(items[&k("d")], Some(group.clone()));
        assert_eq!(items[&k("a")], None);
        assert_eq!(items.len(), 6);
        assert_eq!(kept, [pair("ab"), (k("b"), group)].into());
    }
}
