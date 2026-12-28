//! Reading the packages of a repository. Every repository here is written to a
//! temporary folder, so that LinkCraft's own diagram does not show them.

use linkcraft::repo::{scan, Detail, Graph, Options, Part, View};
use std::{fs, path::Path};

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn package(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\n{rest}")
}

fn read(dir: &tempfile::TempDir) -> Graph {
    scan(dir.path(), &Options::default()).unwrap()
}

fn boxes(g: &Graph) -> Vec<String> {
    g.items.keys().map(|k| k.to_string()).collect()
}

fn arrows(g: &Graph) -> Vec<String> {
    let name = |(a, b): &(linkcraft::repo::Key, linkcraft::repo::Key)| {
        format!("{} > {}", a.label(), b.label())
    };
    g.arrows.iter().map(name).collect()
}

#[test]
fn a_workspace_with_every_kind_of_dependency() {
    let dir = repo(&[
        (
            "Cargo.toml",
            r#"
[workspace]
members = ["crates/*", "app"]
[workspace.dependencies]
core = { path = "crates/core", package = "my-core" }
db = { package = "rusqlite", version = "1" }
serde = "1"
[patch.crates-io]
serde = { git = "https://example.com/not/drawn" }
"#,
        ),
        (
            "app/Cargo.toml",
            &package(
                "app",
                r#"
[dependencies]
core.workspace = true
serde.workspace = true
web = { path = "../crates/web" }
sister = { git = "https://user:s3cret@host.example/team/sister.git?key=s3cret", branch = "x" }
near = { path = "../../near" }
[dev-dependencies]
only-tests = { path = "../crates/only-tests" }
[target.'cfg(windows)'.dependencies]
win = { path = "../crates/win" }
"#,
            ),
        ),
        (
            "crates/core/Cargo.toml",
            &package("my-core", "[dependencies]\ndb.workspace = true\n"),
        ),
        ("crates/web/Cargo.toml", &package("web", "")),
        ("crates/win/Cargo.toml", &package("win", "")),
        ("crates/only-tests/Cargo.toml", &package("only-tests", "")),
        ("tests/sample/Cargo.toml", "this is not TOML"),
        ("target/package/x/Cargo.toml", "this is not TOML"),
        (".hidden/x/Cargo.toml", "this is not TOML"),
    ]);
    let g = read(&dir);
    assert_eq!(
        boxes(&g),
        [
            "cargo:app#app",
            "cargo:crates/core#my-core",
            "cargo:crates/only-tests#only-tests",
            "cargo:crates/web#web",
            "cargo:crates/win#win",
            "folder:crates#crates",
            "git:team/sister#sister",
            "outside:.#near",
            "store:sqlite#SQLite",
        ]
    );
    assert_eq!(
        arrows(&g),
        [
            "app > my-core",
            "app > web",
            "app > win",
            "app > sister (team/sister)",
            "app > near",
            "my-core > SQLite",
        ]
    );
    let text = g.describe();
    assert!(text.contains("1 library is not drawn."), "{text}");
    assert!(
        text.contains("tests and examples were left out: 1"),
        "{text}"
    );
    assert!(!format!("{g:?}{text}").contains("s3cret"));
}

#[test]
fn samples_that_belong_to_the_workspace_are_drawn() {
    let dir = repo(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"examples/*\"]\nexclude = [\"examples/no\"]",
        ),
        (
            "examples/a/Cargo.toml",
            &package("a", "[dependencies]\nb = { path = \"../../tests/b\" }"),
        ),
        ("examples/no/Cargo.toml", &package("no", "")),
        ("tests/b/Cargo.toml", &package("b", "")),
    ]);
    assert_eq!(
        boxes(&read(&dir)),
        ["cargo:examples/a#a", "cargo:tests/b#b"]
    );
}

#[test]
fn what_cannot_be_read_is_an_error_without_its_text() {
    for (path, text, want) in [
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\ntoken = s3cret",
            "'a/Cargo.toml' is not valid TOML (line 3)",
        ),
        (
            "a/Cargo.toml",
            "[package]\nversion = \"1\"",
            "a package without a name",
        ),
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"gone\"]",
            "lists the package 'gone'",
        ),
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"b\" }",
            "depends on 'b'",
        ),
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nb = { workspace = true }",
            "takes 'b' from its workspace",
        ),
        ("README.md", "", "No package was found"),
    ] {
        let e = scan(repo(&[(path, text)]).path(), &Options::default()).unwrap_err();
        assert!(e.contains(want), "{e}");
        assert!(e.contains("Nothing was written"), "{e}");
        assert!(!e.contains("s3cret"), "{e}");
    }
    let big = format!("{}\n# {}", package("a", ""), "x".repeat(1024 * 1024));
    let e = scan(repo(&[("Cargo.toml", &big)]).path(), &Options::default()).unwrap_err();
    assert!(e.contains("larger than 1 MB"), "{e}");
}

#[test]
fn a_part_of_the_repository() {
    let dir = repo(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"a/x\", \"b/*\"]\n[workspace.dependencies]\nz = { path = \"b/z\" }"),
        ("a/x/Cargo.toml", &package("x", "[dependencies]\nz.workspace = true")),
        ("b/y/Cargo.toml", &package("y", "[dependencies]\nz.workspace = true")),
        ("b/z/Cargo.toml", &package("z", "")),
        ("bad/Cargo.toml", "not TOML"),
    ]);
    let part = |only: &[&str], exclude: &[&str]| {
        let list = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        let part = Part {
            only: list(only),
            exclude: list(exclude),
        };
        scan(
            dir.path(),
            &Options {
                part: Some(part),
                detail: None,
            },
        )
    };
    assert!(part(&[], &[]).is_err());
    assert_eq!(boxes(&part(&[], &["bad", "b"]).unwrap()), ["cargo:a/x#x"]);
    let b = part(&["b"], &[]).unwrap();
    assert_eq!(boxes(&b), ["cargo:b/y#y", "cargo:b/z#z", "folder:b#b"]);
    assert_eq!(arrows(&b), ["y > z"]);
    assert!(part(&["nowhere"], &[]).unwrap_err().contains("'nowhere'"));
}

#[test]
fn many_packages_become_folders() {
    let dir = repo(&[]);
    for i in 0..41 {
        let dep = format!(
            "[dependencies]\nn = {{ path = \"../../g{}/p{}\" }}",
            (i + 1) % 41 / 10,
            (i + 1) % 41
        );
        write(
            dir.path(),
            &format!("all/g{}/p{i}/Cargo.toml", i / 10),
            &package(&format!("p{i}"), &dep),
        );
    }
    let g = read(&dir);
    assert_eq!(g.view, View::Folders("all".into()));
    assert_eq!(boxes(&g).len(), 5);
    assert_eq!(arrows(&g)[0], "all/g0 > all/g1");
    assert!(g.describe().contains("41 packages are too many"));
    let options = Options {
        detail: Some(Detail::Packages),
        ..Options::default()
    };
    assert_eq!(scan(dir.path(), &options).unwrap().items.len(), 45);
}

#[test]
fn ignored_folders_and_deep_ones() {
    let dir = repo(&[
        (".gitignore", "/out/\n*.tmp\n"),
        ("Cargo.toml", &package("root", "")),
        ("out/Cargo.toml", "not TOML"),
        ("x.tmp/Cargo.toml", "not TOML"),
    ]);
    assert_eq!(boxes(&read(&dir)), ["cargo:.#root"]);
    write(dir.path(), &format!("{}Cargo.toml", "d/".repeat(33)), "");
    let e = scan(dir.path(), &Options::default()).unwrap_err();
    assert!(e.contains("more than 32 folders deep"), "{e}");
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let outside = repo(&[("p/Cargo.toml", &package("secret", ""))]);
    let dir = repo(&[("Cargo.toml", &package("root", ""))]);
    symlink(outside.path().join("p"), dir.path().join("p")).unwrap();
    fs::create_dir(dir.path().join("q")).unwrap();
    symlink(
        outside.path().join("p/Cargo.toml"),
        dir.path().join("q/Cargo.toml"),
    )
    .unwrap();
    let g = read(&dir);
    assert_eq!(boxes(&g), ["cargo:.#root"]);
    assert!(g.describe().contains("not followed: 2"));
    // Nor when a manifest asks for it.
    write(
        dir.path(),
        "Cargo.toml",
        &package("root", "[dependencies]\ns = { path = \"p\" }"),
    );
    assert!(scan(dir.path(), &Options::default()).is_err());
}
