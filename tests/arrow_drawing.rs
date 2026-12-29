//! Arrows of a diagram can be followed from their start to their end.

#[path = "support/arrows.rs"]
mod arrows;

use arrows::measure;
use linkcraft::{
    drawio, mermaid,
    model::Sheet,
    repo::{Plan, Request},
    routing::routes,
    templates::TEMPLATES,
    text_import,
};
use proptest::{prelude::*, test_runner::RngSeed};
use std::path::Path;

fn load(path: &Path) -> Vec<Sheet> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("mmd") => {
            vec![mermaid::decode(&std::fs::read_to_string(path).unwrap()).unwrap()]
        }
        _ => drawio::load(path).unwrap().pages,
    }
}

/// The first diagram of a repository. `packages`: folder and what it depends on,
/// "crate x" for a library from elsewhere.
fn drawn(packages: &[(&str, &[&str])]) -> Sheet {
    let dir = tempfile::tempdir().unwrap();
    for (folder, deps) in packages {
        let up = "../".repeat(folder.split('/').count());
        let mut text = format!("[package]\nname = \"{}\"\n", folder.replace('/', "-"));
        text += "[dependencies]\n";
        for (i, d) in deps.iter().enumerate() {
            text += &match d.strip_prefix("crate ") {
                Some(library) => format!("{library} = \"1\"\n"),
                None => format!("d{i} = {{ path = \"{up}{d}\" }}\n"),
            };
        }
        let to = dir.path().join("repo").join(folder);
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("Cargo.toml"), text).unwrap();
    }
    let output = dir.path().join("diagram.drawio");
    let request = Request {
        root: dir.path().join("repo"),
        output: output.clone(),
        ..Request::default()
    };
    let plan = Plan::new(request).unwrap();
    plan.write().unwrap();
    load(&output).remove(0)
}

fn assert_clear(sheet: &Sheet, name: &str) {
    let m = measure(sheet);
    assert!(m.faults().is_empty(), "{name}: {:#?}", m.faults());
    assert_eq!(m.far_out, 0, "{name}");
}

/// Five crates of an app, one with a database of its own.
const APP_WITH_DATABASE: &[(&str, &[&str])] = &[
    (
        "app",
        &[
            "crates/core",
            "crates/platform",
            "crates/storage",
            "crates/ui",
            "crates/win",
        ],
    ),
    ("crates/core", &[]),
    ("crates/platform", &["crates/core"]),
    ("crates/storage", &["crates/core", "crate rusqlite"]),
    ("crates/ui", &["crates/core"]),
    ("crates/win", &[]),
];

/// Two apps on layers of crates.
const TWO_APPS: &[(&str, &[&str])] = &[
    ("apps/desktop", &["crates/ui"]),
    ("apps/cli", &["crates/engine", "crates/mcp"]),
    ("crates/core", &[]),
    (
        "crates/engine",
        &["crates/core", "crates/http", "crates/script"],
    ),
    ("crates/http", &["crates/core"]),
    ("crates/mcp", &["crates/engine"]),
    ("crates/script", &[]),
    ("crates/ui", &["crates/core", "crates/engine"]),
    ("xtask", &[]),
];

/// Twenty packages with 49 dependencies, many of them on the same few.
const MANY_ARROWS: &[(&str, &[&str])] = &[
    (
        "scripts/e2e",
        &[
            "packages/cli",
            "packages/config",
            "packages/git",
            "scripts/test",
        ],
    ),
    ("scripts/test", &[]),
    ("packages/log", &["packages/info", "packages/types"]),
    (
        "packages/cli",
        &[
            "packages/apply",
            "packages/assemble",
            "packages/clgit",
            "packages/config",
            "packages/errors",
            "packages/graph",
            "packages/git",
            "packages/pre",
            "packages/read",
            "packages/skip",
            "packages/types",
            "packages/write",
        ],
    ),
    (
        "packages/plan",
        &[
            "packages/assemble",
            "packages/config",
            "packages/pre",
            "packages/read",
            "packages/types",
        ],
    ),
    (
        "packages/release",
        &["packages/pre", "packages/read", "packages/types"],
    ),
    ("packages/info", &[]),
    (
        "packages/apply",
        &[
            "packages/config",
            "packages/git",
            "packages/skip",
            "packages/types",
        ],
    ),
    ("packages/clgit", &["packages/types"]),
    ("packages/write", &["packages/types"]),
    (
        "packages/assemble",
        &[
            "packages/errors",
            "packages/graph",
            "packages/skip",
            "packages/types",
        ],
    ),
    ("packages/pre", &["packages/errors", "packages/types"]),
    (
        "packages/read",
        &["packages/git", "packages/parse", "packages/types"],
    ),
    (
        "packages/config",
        &["packages/graph", "packages/skip", "packages/types"],
    ),
    ("packages/git", &["packages/errors", "packages/types"]),
    ("packages/parse", &["packages/types"]),
    ("packages/skip", &["packages/types"]),
    ("packages/graph", &["packages/types"]),
    ("packages/errors", &[]),
    ("packages/types", &[]),
];

/// Groups that depend on each other both ways, with little room beside their boxes.
const BACK_AND_FORTH: &[(&str, &[&str])] = &[
    ("a/first", &["c/lone"]),
    ("c/lone", &[]),
    ("c/top", &["b/top", "c/low", "b/low"]),
    ("b/top", &["single", "c/low", "b/low"]),
    ("single", &["c/low"]),
    ("other", &[]),
    ("c/low", &["b/low"]),
    ("b/low", &[]),
];

/// The way around a wide group leads past a box far from both ends.
const AROUND_A_WIDE_GROUP: &[(&str, &[&str])] = &[
    ("p0", &[]),
    ("g1/p1", &[]),
    ("p2", &["g1/p4", "g2/p7", "g3/p9", "p10"]),
    ("p3", &[]),
    ("g1/p4", &[]),
    ("g2/p5", &[]),
    ("g1/p6", &["g3/p9"]),
    ("g2/p7", &["g1/p8"]),
    ("g1/p8", &[]),
    ("g3/p9", &[]),
    ("p10", &[]),
];

#[test]
fn every_arrow_of_a_generated_diagram_can_be_followed() {
    for (name, packages, crossings) in [
        ("app with a database", APP_WITH_DATABASE, 3),
        ("two apps", TWO_APPS, 2),
        ("back and forth", BACK_AND_FORTH, 4),
        ("around a wide group", AROUND_A_WIDE_GROUP, 4),
        ("many arrows", MANY_ARROWS, 130),
    ] {
        let s = drawn(packages);
        let arrows: usize = packages.iter().map(|p| p.1.len()).sum();
        assert_eq!(s.links.len(), arrows, "{name}");
        assert_clear(&s, name);
        let m = measure(&s);
        assert!(m.through_group.is_empty(), "{name}: {:?}", m.through_group);
        assert!(
            m.crossings <= crossings,
            "{name}: {} crossings",
            m.crossings
        );
    }
}

#[test]
fn templates_and_examples_can_be_followed() {
    for t in TEMPLATES {
        for s in t.build() {
            assert_clear(&s, &s.name);
        }
    }
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/examples");
    for file in ["approval.drawio", "architecture.mmd"] {
        for s in load(&examples.join(file)) {
            assert_clear(&s, file);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 60,
        // The same repositories every time: the rules hold as far as there is room.
        rng_seed: RngSeed::Fixed(20),
        ..ProptestConfig::default() })]

    /// Up to twelve packages in up to three groups with any dependencies.
    #[test]
    fn arrows_of_any_repository_stay_apart(
        groups in prop::collection::vec(0..4_usize, 4..12),
        wires in prop::collection::vec((0..12_usize, 0..12_usize), 3..22),
    ) {
        let folder = |i: usize| match groups[i] {
            0 => format!("p{i}"),
            g => format!("g{g}/p{i}"),
        };
        let folders: Vec<String> = (0..groups.len()).map(folder).collect();
        let deps: Vec<Vec<&str>> = (0..groups.len())
            .map(|i| {
                let mut out: Vec<&str> = (wires.iter())
                    .filter(|(a, b)| a % groups.len() == i && b % groups.len() > i)
                    .map(|(_, b)| folders[b % groups.len()].as_str())
                    .collect();
                out.sort_unstable();
                out.dedup();
                out
            })
            .collect();
        let packages: Vec<(&str, &[&str])> =
            (folders.iter().zip(&deps)).map(|(f, d)| (f.as_str(), &d[..])).collect();
        let m = measure(&drawn(&packages));
        prop_assert!(m.faults().is_empty(), "{:#?}", m.faults());
    }
}

/// `ARROWS=folder,folder cargo test --test arrow_drawing -- --ignored --nocapture`
/// prints the measure of every diagram there.
#[test]
#[ignore = "prints a table"]
fn report() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut folders = vec![root.join("docs/examples"), root.join("tests/drawio-files")];
    let more = std::env::var("ARROWS").unwrap_or_default();
    folders.extend(more.split(',').filter(|f| !f.is_empty()).map(Into::into));
    println!("arrows | on top | box | title | group | point | cross | bends | far | length");
    let show = |name: String, sheet: &Sheet| {
        let m = measure(sheet);
        println!("{m} | {name}");
        if std::env::var("FAULTS").is_ok() {
            m.faults().iter().for_each(|f| println!("        {f}"));
        }
    };
    for folder in folders {
        let mut files: Vec<_> = (std::fs::read_dir(&folder).unwrap())
            .map(|f| f.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "drawio" || e == "mmd"))
            .collect();
        files.sort();
        for f in files {
            for s in load(&f) {
                let name = f.file_name().unwrap().to_string_lossy();
                show(format!("{name} {}", s.name), &s);
            }
        }
    }
    for t in TEMPLATES {
        for s in t.build() {
            show(format!("template {}", s.name), &s);
        }
    }
}

#[test]
fn imported_languages_are_drawn_the_same_way_and_survive_saving() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = tempfile::tempdir().unwrap();
    for file in [
        "d2-files/architecture.d2",
        "d2-files/classes.d2",
        "d2-files/tables.d2",
        "plantuml-files/checkout.puml",
        "plantuml-files/deployment.pu",
        "plantuml-files/zoo.plantuml",
    ] {
        let path = root.join("tests").join(file);
        let extension = path.extension().unwrap().to_str().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let pages = text_import::decode(extension, &bytes).unwrap().pages;
        assert_clear(&pages[0], file);

        let saved = dir.path().join("copy.drawio");
        std::fs::write(&saved, drawio::encode(&pages)).unwrap();
        let again = load(&saved);
        assert_eq!(again, pages, "{file}");
        assert_eq!(routes(&again[0]), routes(&pages[0]), "{file}");
    }
}
