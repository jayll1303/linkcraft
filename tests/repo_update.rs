//! Bringing a diagram up to date with its repository, in both file formats.
//! Repositories and diagrams are written to temporary folders.

use eframe::egui::{pos2, vec2, Rect};
use linkcraft::{
    drawio, mermaid,
    model::{End, Id, Kind, Link, Node, Sheet},
    repo::{Detail, Options, Part, Plan, Request},
};
use proptest::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

const FORMATS: [&str; 2] = ["drawio", "mmd"];

/// A repository with a diagram beside it.
struct Case {
    dir: tempfile::TempDir,
    file: PathBuf,
}

impl Case {
    /// `packages`: folder, name and the folders of what it depends on.
    fn new(format: &str, packages: &[(&str, &str, &[&str])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("repo")).unwrap();
        let file = dir.path().join(format!("diagram.{format}"));
        let case = Self { dir, file };
        for (folder, name, deps) in packages {
            case.package(folder, name, deps);
        }
        case
    }

    /// The same with a first diagram.
    fn drawn(format: &str, packages: &[(&str, &str, &[&str])]) -> Self {
        let case = Self::new(format, packages);
        case.update();
        case
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn package(&self, folder: &str, name: &str, deps: &[&str]) {
        let up = "../".repeat(folder.split('/').count());
        let mut text = format!("[package]\nname = \"{name}\"\n[dependencies]\n");
        for (i, d) in deps.iter().enumerate() {
            text += &match d.strip_prefix("crate ") {
                Some(library) => format!("{library} = \"1\"\n"),
                None => format!("d{i} = {{ path = \"{up}{d}\" }}\n"),
            };
        }
        self.write(&format!("{folder}/Cargo.toml"), &text);
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn delete(&self, folder: &str) {
        fs::remove_dir_all(self.root().join(folder)).unwrap();
    }

    fn request(&self) -> Request {
        Request {
            root: self.root(),
            output: self.file.clone(),
            ..Request::default()
        }
    }

    fn plan(&self) -> Plan {
        Plan::new(self.request()).unwrap()
    }

    fn update(&self) -> Plan {
        let plan = self.plan();
        plan.write().unwrap();
        plan
    }

    fn bytes(&self) -> Vec<u8> {
        fs::read(&self.file).unwrap()
    }

    fn sheet(&self) -> Sheet {
        load(&self.file)
    }

    /// Change the diagram the way the editor does and save it.
    fn edit(&self, change: impl FnOnce(&mut Sheet)) {
        if is_mermaid(&self.file) {
            let text = fs::read_to_string(&self.file).unwrap();
            let mut sheet = mermaid::decode(&text).unwrap();
            let source = mermaid::Source::new(&text, &sheet);
            change(&mut sheet);
            let new = source.patch(&sheet);
            assert_eq!(new.problem(), None);
            fs::write(&self.file, new.text).unwrap();
        } else {
            let mut doc = drawio::load(&self.file).unwrap();
            change(&mut doc.pages[0]);
            let xml = drawio::encode_with(&doc.pages, &doc.unread);
            fs::write(&self.file, xml).unwrap();
        }
    }
}

fn is_mermaid(path: &Path) -> bool {
    path.extension().unwrap() == "mmd"
}

fn load(path: &Path) -> Sheet {
    if is_mermaid(path) {
        mermaid::decode(&fs::read_to_string(path).unwrap()).unwrap()
    } else {
        drawio::load(path).unwrap().pages.remove(0)
    }
}

fn find<'a>(s: &'a Sheet, text: &str) -> &'a Node {
    let mut all = s.nodes.iter().filter(|n| n.text == text);
    let first = all.next();
    let first = first.unwrap_or_else(|| panic!("no '{text}' in {:?}", texts(s)));
    assert!(all.next().is_none(), "two of '{text}'");
    first
}

fn find_mut<'a>(s: &'a mut Sheet, text: &str) -> &'a mut Node {
    let id = find(s, text).id;
    s.nodes.iter_mut().find(|n| n.id == id).unwrap()
}

fn texts(s: &Sheet) -> Vec<&str> {
    let mut out: Vec<&str> = s.nodes.iter().map(|n| &n.text[..]).collect();
    out.sort_unstable();
    out
}

/// Every arrow as `from>to`.
fn arrows(s: &Sheet) -> Vec<String> {
    let text = |id: Id| s.node(id).map_or("?", |n| &n.text[..]);
    let mut out: Vec<String> = (s.links.iter())
        .map(|l| format!("{}>{}", text(l.from), text(l.to)))
        .collect();
    out.sort_unstable();
    out
}

fn draw(s: &mut Sheet, text: &str, rect: Rect, parent: Option<Id>) -> Id {
    let id = s.next();
    let mut n = Node::new(id, Kind::Round, pos2(0., 0.), 3);
    n.text = text.into();
    n.rect = rect;
    n.parent = parent;
    s.nodes.push(n);
    id
}

fn join(s: &mut Sheet, from: Id, to: Id, text: &str) -> Id {
    let mut l = Link::new(s.next(), from, to);
    l.text = text.into();
    let id = l.id;
    s.links.push(l);
    id
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

fn is_same_path(a: &[eframe::egui::Pos2], b: &[eframe::egui::Pos2]) -> bool {
    // Points on a straight line may be left out or added.
    let on = |p: &eframe::egui::Pos2, line: &[eframe::egui::Pos2]| {
        line.windows(2).any(|w| {
            let d = w[1] - w[0];
            let t = ((*p - w[0]).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.);
            (w[0] + d * t).distance(*p) < 1.5
        })
    };
    a.len() > 1 && b.len() > 1 && a.iter().all(|p| on(p, b)) && b.iter().all(|p| on(p, a))
}

const APP: [(&str, &str, &[&str]); 4] = [
    ("app", "app", &["libs/core", "libs/web"]),
    ("libs/core", "core", &["crate rusqlite", "crate serde"]),
    ("libs/web", "web", &["libs/core"]),
    ("libs/old", "old", &["libs/core"]),
];

#[test]
fn a_new_diagram_and_the_same_again() {
    for format in FORMATS {
        let case = Case::new(format, &APP);
        let plan = case.plan();
        assert!(plan.is_new && plan.changes);
        assert!(!case.file.exists(), "a preview writes nothing");
        plan.write().unwrap();
        let s = case.sheet();
        assert_eq!(texts(&s), ["SQLite", "app", "core", "libs", "old", "web"]);
        assert_eq!(
            arrows(&s),
            ["app>core", "app>web", "core>SQLite", "old>core", "web>core"]
        );
        assert_eq!(find(&s, "core").parent, Some(find(&s, "libs").id));
        assert_eq!(find(&s, "SQLite").kind, Kind::Store);
        assert!(linkcraft::layout::validate_sheet(&s).is_clean());
        let before = case.bytes();
        let again = case.update();
        assert!(!again.changes);
        assert_eq!(case.bytes(), before);
    }
}

#[test]
fn manual_work_stays() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.edit(|s| {
            let core = find_mut(s, "core");
            core.text = "The core".into();
            core.fill = 0x123456;
            core.rect = rect(900., 700., 240., 90.);
            find_mut(s, "web").rect = rect(1300., 700., 156., 68.);
            let (app, old) = (find(s, "app").id, find(s, "old").id);
            let mine = draw(s, "Mine", rect(1500., 100., 120., 60.), None);
            join(s, mine, app, "by hand");
            // Deleted: one box, and one arrow.
            s.remove(&[old]);
            let web = find(s, "web").id;
            s.links.retain(|l| (l.from, l.to) != (app, web));
        });
        case.package("libs/new", "new", &["libs/web"]);
        let plan = case.update();
        assert_eq!(
            plan.report.added,
            [
                "box new (libs/new)",
                "arrow new (libs/new) -> web (libs/web)"
            ]
        );
        assert!(plan.report.removed.is_empty(), "{:?}", plan.report);
        let s = case.sheet();
        let core = find(&s, "The core");
        assert_eq!(
            (core.fill, core.rect),
            (0x123456, rect(900., 700., 240., 90.))
        );
        assert_eq!(find(&s, "web").rect, rect(1300., 700., 156., 68.));
        assert_eq!(find(&s, "Mine").rect, rect(1500., 100., 120., 60.));
        assert_eq!(
            texts(&s),
            ["Mine", "SQLite", "The core", "app", "libs", "new", "web"]
        );
        assert_eq!(
            arrows(&s),
            [
                "Mine>app",
                "The core>SQLite",
                "app>The core",
                "new>web",
                "web>The core"
            ]
        );
        // The new box is in its group and covers nothing.
        let (new, libs) = (find(&s, "new"), find(&s, "libs"));
        assert_eq!(new.parent, Some(libs.id));
        assert!(libs.rect.contains_rect(new.rect));
        let others = s.nodes.iter().filter(|n| n.id != new.id && n.id != libs.id);
        assert!(others.into_iter().all(|n| !n.rect.intersects(new.rect)));
        assert!(!case.update().changes);
    }
}

#[test]
fn a_moved_or_renamed_package_is_the_same_box() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.edit(|s| {
            find_mut(s, "web").text = "Website".into();
            find_mut(s, "old").rect = rect(1200., 900., 200., 80.);
        });
        // One moves, two are renamed.
        case.delete("app");
        case.package("bin/app", "app", &["libs/core", "libs/web"]);
        case.package("libs/old", "older", &["libs/core"]);
        case.package("libs/web", "web2", &["libs/core"]);
        let plan = case.update();
        assert_eq!(
            plan.report.changed,
            [
                "app is now app (bin/app)",
                "old (libs/old) is now older (libs/old)",
                "\"Website\" (web (libs/web)) is now web2 (libs/web)"
            ]
        );
        assert!(plan.report.added.is_empty() && plan.report.removed.is_empty());
        let s = case.sheet();
        assert_eq!(find(&s, "older").rect, rect(1200., 900., 200., 80.));
        find(&s, "Website");
        assert!(!case.update().changes);
    }
}

#[test]
fn moved_and_renamed_at_once() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.edit(|s| find_mut(s, "old").rect = rect(1200., 900., 200., 80.));
        case.delete("libs/old");
        case.package("tools/old-report", "report", &["libs/core"]);
        let plan = case.plan();
        assert_eq!(plan.report.hints.len(), 1);
        let hint = &plan.report.hints[0];
        assert!(
            hint.contains("--rename libs/old=tools/old-report"),
            "{hint}"
        );
        assert!(plan.report.removed.contains(&"box old (libs/old)".into()));

        let mut request = case.request();
        request.renames = vec![("libs/old".into(), "tools/old-report".into())];
        let plan = Plan::new(request.clone()).unwrap();
        assert!(plan.report.removed.is_empty(), "{:?}", plan.report);
        plan.write().unwrap();
        let s = case.sheet();
        let report = find(&s, "report");
        assert_eq!(report.rect.size(), vec2(200., 80.));
        assert_eq!(report.parent, None);
        assert!(arrows(&s).contains(&"report>core".into()));

        request.renames = vec![("nothing".into(), "report".into())];
        let e = Plan::new(request).err().unwrap();
        assert!(e.contains("nothing called 'nothing'"), "{e}");
    }
}

#[test]
fn what_is_gone_is_named_and_removed() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        let before = case.bytes();
        case.delete("libs/old");
        case.package("app", "app", &["libs/core"]);
        let plan = case.plan();
        let gone = [
            "box old (libs/old)",
            "arrow app -> web (libs/web)",
            "arrow old (libs/old) -> core (libs/core)",
        ];
        assert_eq!(plan.report.removed, gone);
        let text = plan.describe(false);
        assert!(gone.iter().all(|g| text.contains(g)), "{text}");
        assert!(text.contains("Will be REMOVED (3)"), "{text}");
        assert_eq!(case.bytes(), before);
        plan.write().unwrap();
        assert!(plan.describe(true).contains("Removed (3)"));
        let s = case.sheet();
        assert_eq!(texts(&s), ["SQLite", "app", "core", "libs", "web"]);
        assert_eq!(arrows(&s), ["app>core", "core>SQLite", "web>core"]);
    }
}

#[test]
fn hand_made_things_stay_when_what_held_them_goes() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.edit(|s| {
            let (old, web, libs) = (find(s, "old").id, find(s, "web").id, find(s, "libs").id);
            let r = find(s, "libs").rect;
            find_mut(s, "libs").rect = Rect::from_min_max(r.min, r.max + vec2(400., 400.));
            let inside = draw(
                s,
                "Note",
                rect(r.max.x + 50., r.max.y + 50., 90., 50.),
                Some(libs),
            );
            let mine = draw(s, "Mine", rect(1700., 90., 120., 60.), None);
            join(s, mine, old, "x");
            join(s, web, mine, "y");
            join(s, web, old, "z");
            join(s, inside, libs, "g");
            // A copy of a generated box is a box of the user.
            let mut copy = find(s, "old").clone();
            copy.id = s.next();
            copy.key = String::new();
            copy.parent = None;
            copy.rect = rect(1700., 600., 156., 68.);
            copy.text = "Copy".into();
            s.nodes.push(copy);
        });
        let before = case.sheet();
        let path = |s: &Sheet, text: &str| {
            let l = s.links.iter().find(|l| l.text == text).unwrap();
            l.path(s)
        };
        // Everything in the group goes, so the group goes too.
        for folder in ["libs/old", "libs/web", "libs/core"] {
            case.delete(folder);
        }
        case.package("app", "app", &[]);
        let plan = case.update();
        assert!(plan.report.removed.contains(&"group libs".into()));
        assert_eq!(plan.report.detached.len(), 5, "{:?}", plan.report.detached);
        let s = case.sheet();
        let mut left = texts(&s);
        left.retain(|t| *t != "·");
        assert_eq!(left, ["Copy", "Mine", "Note", "app"]);
        for text in ["Copy", "Mine", "Note"] {
            assert_eq!(find(&s, text).rect, find(&before, text).rect, "{text}");
            assert_eq!(find(&s, text).parent, None);
        }
        assert_eq!(s.links.len(), 4);
        for text in ["x", "y", "z", "g"] {
            let (was, is) = (path(&before, text), path(&s, text));
            assert!(is_same_path(&was, &is), "{format} {text}: {was:?} {is:?}");
        }
        if format == "drawio" {
            let z = s.links.iter().find(|l| l.text == "z").unwrap();
            assert!(z.ends.iter().all(|e| matches!(e, End::Free(_))));
        }
        assert!(!case.update().changes);
    }
}

#[test]
fn an_arrow_drawn_by_hand_beside_a_generated_one_stays() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.edit(|s| {
            let (app, web, old) = (find(s, "app").id, find(s, "web").id, find(s, "old").id);
            join(s, app, web, "mine");
            join(s, web, old, "mine too");
        });
        // One arrow goes; the other is now in the code as well.
        case.package("app", "app", &["libs/core"]);
        case.package("libs/web", "web", &["libs/core", "libs/old"]);
        let plan = case.update();
        assert_eq!(plan.report.removed, ["arrow app -> web (libs/web)"]);
        assert!(plan.report.added.is_empty(), "{:?}", plan.report.added);
        let texts = |s: &Sheet| {
            let mut all: Vec<String> = s.links.iter().map(|l| l.text.clone()).collect();
            all.retain(|t| !t.is_empty());
            all.sort();
            all
        };
        assert_eq!(texts(&case.sheet()), ["mine", "mine too"]);
        case.package("libs/web", "web", &["libs/core"]);
        case.update();
        assert_eq!(texts(&case.sheet()), ["mine", "mine too"]);
    }
}

#[test]
fn what_cannot_be_read_is_not_gone() {
    for format in FORMATS {
        let big = "#".repeat(1024 * 1024 + 1);
        type Break<'a> = &'a dyn Fn(&Case);
        let breaks: [(&str, Break); 6] = [
            ("missing", &|c| {
                fs::rename(
                    c.root().join("libs/old/Cargo.toml"),
                    c.root().join("libs/old/x"),
                )
                .unwrap()
            }),
            ("not TOML", &|c| c.write("libs/old/Cargo.toml", "[")),
            ("no text", &|c| {
                fs::write(c.root().join("libs/old/Cargo.toml"), [0xff, 0xfe]).unwrap()
            }),
            ("too large", &|c| c.write("libs/old/Cargo.toml", &big)),
            ("too deep", &|c| {
                c.write(&format!("{}x", "d/".repeat(33)), "")
            }),
            ("named but missing", &|c| {
                c.delete("libs/old");
                c.write("Cargo.toml", "[workspace]\nmembers = [\"libs/old\"]")
            }),
        ];
        for (name, damage) in breaks {
            let case = Case::drawn(format, &APP);
            let before = case.bytes();
            damage(&case);
            let e = Plan::new(case.request())
                .err()
                .unwrap_or_else(|| panic!("{name}"));
            assert!(e.contains("Nothing was written"), "{name}: {e}");
            assert_eq!(case.bytes(), before);
        }
        // A folder with nothing but the leftovers of tools is gone.
        let case = Case::drawn(format, &APP);
        case.delete("libs/old");
        case.write("libs/old/target/x", "");
        assert_eq!(case.plan().report.removed[0], "box old (libs/old)");
    }
}

#[test]
fn boxes_outside_the_chosen_part_are_left_alone() {
    for format in FORMATS {
        for part in [
            Part {
                only: vec!["app".into()],
                exclude: vec![],
            },
            Part {
                only: vec![],
                exclude: vec!["libs".into()],
            },
        ] {
            let case = Case::drawn(format, &APP);
            case.delete("libs/old");
            case.write("libs/web/Cargo.toml", "not TOML");
            let mut request = case.request();
            request.options = Options {
                part: Some(part),
                detail: None,
            };
            case.package("app/sub", "sub", &["app"]);
            let plan = Plan::new(request).unwrap();
            assert!(plan.report.removed.is_empty(), "{:?}", plan.report.removed);
            plan.write().unwrap();
            let s = case.sheet();
            assert_eq!(
                texts(&s),
                ["SQLite", "app", "core", "libs", "old", "sub", "web"]
            );
            assert_eq!(arrows(&s).len(), 6);
            // The part is remembered until another one is chosen.
            assert!(!case.update().changes);
            case.package("libs/web", "web", &["libs/core"]);
            let mut request = case.request();
            request.options.part = Some(Part::default());
            let plan = Plan::new(request).unwrap();
            assert_eq!(
                plan.report.removed,
                [
                    "box old (libs/old)",
                    "arrow old (libs/old) -> core (libs/core)"
                ]
            );
        }
    }
}

#[test]
fn boxes_follow_their_folder_into_another_group() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.delete("libs/web");
        case.package("web/site", "web", &["libs/core"]);
        case.package("web/api", "api", &["libs/core"]);
        case.package("app", "app", &["libs/core", "web/site"]);
        case.update();
        let s = case.sheet();
        // The new group is called like one of its boxes.
        let boxes = s.nodes.iter().filter(|n| n.text == "web");
        let (groups, boxes): (Vec<&Node>, Vec<&Node>) =
            boxes.partition(|n| n.kind == Kind::Container);
        assert_eq!((groups.len(), boxes.len()), (1, 1));
        assert_eq!(boxes[0].parent, Some(groups[0].id));
        assert_eq!(find(&s, "api").parent, Some(groups[0].id));
        assert!(linkcraft::layout::validate_sheet(&s)
            .overlapping_pairs
            .is_empty());
        assert!(!case.update().changes);
    }
}

#[test]
fn a_diagram_from_elsewhere_is_refused() {
    for format in FORMATS {
        let case = Case::new(format, &APP);
        let mut s = Sheet::blank("Mine");
        draw(&mut s, "Something", rect(10., 10., 100., 50.), None);
        let text = match format {
            "mmd" => mermaid::encode(&s),
            _ => drawio::encode(&[s]),
        };
        fs::write(&case.file, &text).unwrap();
        for adopt in [false, true] {
            let mut request = case.request();
            request.adopt = adopt;
            let e = Plan::new(request).err().unwrap();
            assert!(e.contains("not drawn from a repository"), "{e}");
        }
        assert_eq!(case.bytes(), text.as_bytes());
    }
}

#[test]
fn a_diagram_that_lost_its_marks_can_be_adopted() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.edit(|s| {
            // As an older LinkCraft saves it.
            s.repo = None;
            s.nodes.iter_mut().for_each(|n| n.mark.clear());
            s.links.iter_mut().for_each(|l| l.mark = false);
            find_mut(s, "web").rect = rect(1300., 700., 156., 68.);
        });
        let e = Plan::new(case.request()).err().unwrap();
        assert!(e.contains("--adopt"), "{e}");
        let mut request = case.request();
        request.adopt = true;
        let plan = Plan::new(request).unwrap();
        assert!(plan.report.added.is_empty(), "{:?}", plan.report);
        plan.write().unwrap();
        case.delete("libs/old");
        assert_eq!(case.update().report.removed.len(), 2);
        assert_eq!(
            find(&case.sheet(), "web").rect,
            rect(1300., 700., 156., 68.)
        );
    }
}

#[test]
fn a_file_changed_after_the_preview_is_not_overwritten() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.delete("libs/old");
        let plan = case.plan();
        assert_eq!(plan.id(), case.plan().id());
        case.edit(|s| find_mut(s, "web").text = "Now".into());
        assert_ne!(plan.id(), case.plan().id());
        let before = case.bytes();
        assert!(plan
            .write()
            .unwrap_err()
            .contains("changed by somebody else"));
        assert_eq!(case.bytes(), before);
    }
}

#[test]
fn a_file_saved_by_draw_io_needs_a_yes() {
    let case = Case::drawn("drawio", &APP);
    let xml = String::from_utf8(case.bytes()).unwrap();
    let xml = xml.replace("host=\"LinkCraft\"", "host=\"app.diagrams.net\"");
    fs::write(&case.file, xml).unwrap();
    // Nothing to change is nothing to lose.
    assert_eq!(case.plan().blocked, None);
    case.delete("libs/old");
    let plan = case.plan();
    assert!(plan.describe(false).contains("--allow-loss"));
    assert!(plan.write().unwrap_err().contains("--allow-loss"));
    let mut request = case.request();
    request.allow_loss = true;
    let plan = Plan::new(request).unwrap();
    assert_eq!(plan.report.removed.len(), 2);
    plan.write().unwrap();
    assert!(case.plan().blocked.is_none());
}

#[test]
fn hidden_shapes_keep_what_they_are_attached_to() {
    for on_arrow in [false, true] {
        let case = Case::drawn("drawio", &APP);
        let s = case.sheet();
        let old = find(&s, "old").id;
        let arrow = s.links.iter().find(|l| l.from == old).unwrap().id;
        let to = if on_arrow { arrow } else { old };
        let xml = String::from_utf8(case.bytes()).unwrap();
        let hidden = format!(
            r#"<mxCell id="secret" parent="{to}" vertex="1" visible="0" value="Hidden" style="edgeLabel;"><mxGeometry x="1" y="1" width="9" height="9" as="geometry"/></mxCell></root>"#
        );
        fs::write(&case.file, xml.replace("</root>", &hidden)).unwrap();
        case.delete("libs/old");
        let plan = case.plan();
        assert!(
            plan.describe(false).contains("hidden shapes"),
            "{}",
            plan.describe(false)
        );
        plan.write().unwrap();
        assert!(String::from_utf8(case.bytes()).unwrap().contains("Hidden"));
        find(&case.sheet(), "old");
    }
}

#[test]
fn javascript_packages_follow_the_same_rules() {
    for format in FORMATS {
        let draw = || {
            let case = Case::new(format, &[]);
            case.write("package.json", r#"{"workspaces": ["packages/*"]}"#);
            case.write(
                "packages/app/package.json",
                r#"{"name": "app", "dependencies": {"core": "*", "old": "*"}}"#,
            );
            case.write("packages/core/package.json", r#"{"name": "core"}"#);
            case.write("packages/old/package.json", r#"{"name": "old"}"#);
            case.update();
            case
        };
        let case = draw();
        assert_eq!(arrows(&case.sheet()), ["app>core", "app>old"]);
        assert!(!case.update().changes);
        case.edit(|s| {
            find_mut(s, "core").rect = rect(1200., 900., 200., 80.);
            let old = find(s, "old").id;
            let note = draw_note(s);
            join(s, note, old, "mine");
        });

        // One is renamed, one is gone.
        case.write("packages/core/package.json", r#"{"name": "@me/core"}"#);
        case.write(
            "packages/app/package.json",
            r#"{"name": "app", "dependencies": {"@me/core": "*"}}"#,
        );
        case.delete("packages/old");
        let plan = case.update();
        assert_eq!(
            plan.report.removed,
            [
                "box old (packages/old)",
                "arrow app (packages/app) -> old (packages/old)"
            ]
        );
        assert_eq!(plan.report.detached, ["arrow \"note\" -> \"old\""]);
        let s = case.sheet();
        assert_eq!(
            find(&s, "@me/core").rect.size(),
            rect(1200., 900., 200., 80.).size()
        );
        find(&s, "note");
        assert!(s.links.iter().any(|l| l.text == "mine"));

        // What cannot be read is not gone.
        type Break<'a> = &'a dyn Fn(&Case);
        let breaks: [Break; 4] = [
            &|c| c.write("packages/old/package.json", "{"),
            &|c| {
                c.write("packages/old/index.js", "");
                fs::remove_file(c.root().join("packages/old/package.json")).unwrap();
            },
            &|c| {
                let big = " ".repeat(1024 * 1024 + 1);
                c.write("packages/old/package.json", &big)
            },
            &|c| {
                c.delete("packages/old");
                c.write("package.json", r#"{"workspaces": ["packages/old"]}"#)
            },
        ];
        for damage in breaks {
            let case = draw();
            let before = case.bytes();
            damage(&case);
            let e = Plan::new(case.request()).err().unwrap();
            assert!(e.contains("Nothing was written"), "{e}");
            assert_eq!(case.bytes(), before);
        }
        // A package that became the root of a workspace was read.
        let case = draw();
        case.write("packages/old/package.json", r#"{"workspaces": []}"#);
        assert_eq!(case.plan().report.removed[0], "box old (packages/old)");
        // Outside of the chosen part nothing is said about it.
        let case = draw();
        case.delete("packages/old");
        let mut request = case.request();
        request.options.part = Some(Part {
            only: vec![],
            exclude: vec!["packages/old".into()],
        });
        let plan = Plan::new(request).unwrap();
        assert!(plan.report.removed.is_empty(), "{:?}", plan.report);
    }
}

fn draw_note(s: &mut Sheet) -> Id {
    draw(s, "note", rect(1500., 100., 80., 40.), None)
}

/// A package of six modules, drawn as modules.
fn modules(format: &str) -> Case {
    let case = Case::new(format, &[]);
    case.write("Cargo.toml", "[package]\nname = \"my-app\"\n");
    case.write("src/lib.rs", "mod ui; mod model; #[cfg(test)] mod check;");
    case.write("src/main.rs", "fn main() { my_app::ui::run() }");
    case.write("src/ui.rs", "use crate::{model::Sheet, file};\nmod button;");
    case.write("src/ui/button.rs", "use super::super::util; use super::x;");
    case.write("src/model/mod.rs", "// crate::ui\nuse super::util;");
    case.write("src/file.rs", "use my_app::model; use crate::net;");
    case.write("src/net.rs", "use crate::file;");
    case.write("src/util.rs", "#[cfg(test)] mod tests { use crate::ui; }");
    case.write("src/check.rs", "use crate::ui;");
    let mut request = case.request();
    request.options.detail = Some(Detail::Modules);
    Plan::new(request).unwrap().write().unwrap();
    case
}

#[test]
fn modules_of_a_package() {
    for format in FORMATS {
        let case = modules(format);
        let s = case.sheet();
        assert_eq!(
            texts(&s),
            ["file", "model", "net", "ui", "use each other", "util"]
        );
        let group = find(&s, "use each other").id;
        assert_eq!(find(&s, "file").parent, Some(group));
        assert_eq!(find(&s, "net").parent, Some(group));
        // ui -> model follows from the other two.
        assert_eq!(
            arrows(&s),
            ["model>util", "ui>use each other", "use each other>model"]
        );
        // The view is remembered.
        assert!(!case.update().changes);
        let mut request = case.request();
        request.options.detail = Some(Detail::Packages);
        let e = Plan::new(request).err().unwrap();
        assert!(e.contains("shows modules"), "{e}");

        // A module moves into a folder and another one is gone.
        case.edit(|s| find_mut(s, "util").rect = rect(1200., 900., 200., 80.));
        fs::remove_file(case.root().join("src/net.rs")).unwrap();
        fs::remove_file(case.root().join("src/util.rs")).unwrap();
        case.write("src/util/mod.rs", "");
        case.write("src/file.rs", "use my_app::model;");
        let plan = case.update();
        assert_eq!(
            plan.report.removed[..2],
            ["box net (src/net)", "group use each other (src/file)"]
        );
        let s = case.sheet();
        assert_eq!(texts(&s), ["file", "model", "ui", "util"]);
        assert_eq!(find(&s, "util").rect, rect(1200., 900., 200., 80.));
        assert_eq!(arrows(&s), ["file>model", "model>util", "ui>file"]);
        assert!(!case.update().changes);
    }
}

#[test]
fn modules_that_cannot_be_read_are_not_gone() {
    for format in FORMATS {
        type Break<'a> = &'a dyn Fn(&Case);
        let breaks: [(&str, Break); 5] = [
            ("no text", &|c| {
                fs::write(c.root().join("src/net.rs"), [0xff, 0xfe]).unwrap()
            }),
            ("too large", &|c| {
                c.write("src/net.rs", &" ".repeat(1024 * 1024 + 1))
            }),
            ("only a part of it is left", &|c| {
                fs::remove_file(c.root().join("src/net.rs")).unwrap();
                c.write("src/net/part.rs", "");
            }),
            ("no sources", &|c| c.delete("src")),
            ("no package", &|c| {
                c.write("Cargo.toml", "[workspace]\nmembers = []")
            }),
        ];
        for (name, damage) in breaks {
            let case = modules(format);
            let before = case.bytes();
            damage(&case);
            let e = Plan::new(case.request())
                .err()
                .unwrap_or_else(|| panic!("{name}"));
            assert!(e.contains("Nothing was written"), "{name}: {e}");
            assert_eq!(case.bytes(), before);
        }
        // One that is only for tests now was read, so it can go.
        let case = modules(format);
        case.write("src/lib.rs", "#[cfg(test)] mod net;");
        let removed = case.update().report.removed;
        assert!(removed.contains(&"box net (src/net)".into()), "{removed:?}");

        // Modules outside of the chosen part stay.
        let case = modules(format);
        fs::remove_file(case.root().join("src/util.rs")).unwrap();
        let mut request = case.request();
        request.options.part = Some(Part {
            only: vec![],
            exclude: vec!["src/util".into()],
        });
        let plan = Plan::new(request).unwrap();
        assert!(plan.report.removed.is_empty(), "{:?}", plan.report);
        plan.write().unwrap();
        find(&case.sheet(), "util");
    }
}

#[test]
fn the_package_whose_modules_are_drawn() {
    for format in FORMATS {
        let case = Case::new(format, &APP);
        case.write("libs/core/src/lib.rs", "");
        case.write("libs/core/src/one.rs", "use crate::two;");
        case.write("libs/core/src/two.rs", "");
        let mut request = case.request();
        request.options.detail = Some(Detail::Modules);
        let e = Plan::new(request.clone()).err().unwrap();
        assert!(e.contains("there are 4 packages"), "{e}");
        request.options.part = Some(Part {
            only: vec!["libs/core".into()],
            exclude: vec![],
        });
        Plan::new(request).unwrap().write().unwrap();
        assert_eq!(texts(&case.sheet()), ["one", "two"]);

        // The package moves; its modules are the same.
        let moved = case.root().join("core");
        fs::rename(case.root().join("libs/core"), moved).unwrap();
        for folder in ["app", "libs/old", "libs/web"] {
            case.package(folder, "x", &[]);
        }
        let mut request = case.request();
        request.options.part = Some(Part::default());
        let plan = Plan::new(request).unwrap();
        assert!(plan.report.removed.is_empty(), "{:?}", plan.report);
        assert!(plan.report.added.is_empty(), "{:?}", plan.report);
    }
}

/// Which package depends on which, as bits.
fn packages(bits: u32) -> Vec<(usize, Vec<usize>)> {
    (0..5)
        .filter(|i| bits >> i & 1 == 1)
        .map(|i| {
            let on = (i + 1..5).filter(|j| bits >> j & 1 == 1 && bits >> (5 + i * 5 + j) & 1 == 1);
            (i, on.collect())
        })
        .collect()
}

fn lay(case: &Case, bits: u32) {
    let _ = fs::remove_dir_all(case.root());
    fs::create_dir(case.root()).unwrap();
    let folder = |i: usize| format!("{}/p{i}", ["a", "b"][i % 2]);
    for (i, on) in packages(bits | 1) {
        let on: Vec<String> = on.into_iter().map(folder).collect();
        let on: Vec<&str> = on.iter().map(|s| &s[..]).collect();
        case.package(&folder(i), &format!("p{i}"), &on);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Whatever happens in the code, nothing drawn by hand moves or goes away.
    #[test]
    fn hand_made_things_survive_every_update(
        first: u32,
        second: u32,
        third: u32,
        links in proptest::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>()), 0..4),
        home: prop::sample::Index,
        mermaid: bool,
    ) {
        let case = Case::new(FORMATS[mermaid as usize], &[]);
        lay(&case, first);
        case.update();
        case.edit(|s| {
            let generated: Vec<Id> = s.nodes.iter().map(|n| n.id).collect();
            let groups: Vec<Id> = s.nodes.iter().filter(|n| n.kind == Kind::Container).map(|n| n.id).collect();
            let at = s.bounds().max;
            let parent = (!groups.is_empty()).then(|| *home.get(&groups));
            let a = draw(s, "hand a", rect(at.x + 90., at.y + 90., 80., 40.), None);
            let b = draw(s, "hand b", rect(at.x + 290., at.y + 90., 80., 40.), parent);
            for (i, (from, to)) in links.iter().enumerate() {
                let to = *to.get(&generated);
                let from = [a, b, *from.get(&generated)][i % 3];
                if from != to && !s.is_ancestor(to, from) && !s.is_ancestor(from, to) {
                    join(s, from, to, &format!("hand {i}"));
                }
            }
        });
        for bits in [second, third] {
            let before = case.sheet();
            lay(&case, bits);
            case.update();
            let after = case.sheet();
            for n in before.nodes.iter().filter(|n| n.text.starts_with("hand") || n.text == "·") {
                prop_assert!(after.nodes.iter().any(|m| m.text == n.text && m.rect == n.rect), "{} moved", n.text);
            }
            for l in before.links.iter().filter(|l| l.text.starts_with("hand")) {
                let now = after.links.iter().find(|m| m.text == l.text);
                prop_assert!(now.is_some(), "{} is gone", l.text);
                let now = now.unwrap();
                let alive = |s: &Sheet, id: Id| s.node(id).is_some_and(|n| n.text != "·");
                let lost = alive(&before, l.from) != alive(&after, now.from) || alive(&before, l.to) != alive(&after, now.to);
                if lost {
                    let (was, is) = (l.path(&before), now.path(&after));
                    let place = |s: &Sheet, id: Id| s.node(id).map(|n| n.rect);
                    // An end follows its box when that goes to another group.
                    let moved = |then: Id, now: Id| alive(&after, now) && place(&before, then) != place(&after, now);
                    let (start, end) = (moved(l.from, now.from), moved(l.to, now.to));
                    if start || end {
                        let (a, b) = if start { (was.last(), is.last()) } else { (was.first(), is.first()) };
                        prop_assert!(a.unwrap().distance(*b.unwrap()) < 1.5, "{}: {:?} {:?}", l.text, was, is);
                    } else {
                        prop_assert!(is_same_path(&was, &is), "{}: {:?} {:?}", l.text, was, is);
                    }
                }
            }
            // What is generated is what the code says.
            let boxes = after.nodes.iter().filter(|n| !n.mark.is_empty() && n.kind != Kind::Container).count();
            prop_assert_eq!(boxes, packages(bits | 1).len());
            prop_assert!(!case.plan().changes);
        }
    }
}

#[test]
fn the_preview_names_what_the_update_does_and_hand_written_text_stays() {
    for format in FORMATS {
        let case = Case::drawn(format, &APP);
        case.edit(|s| {
            let mine = draw(s, "Mine: 50%% off", rect(1500., 100., 160., 60.), None);
            let core = find(s, "core").id;
            join(s, mine, core, "by hand");
        });
        let by_hand =
            "accDescr {\n    app --> nothing\n}\nextra e1@--> extra2\ne1@{ animate: true }\n";
        if format == "mmd" {
            let text = fs::read_to_string(&case.file).unwrap() + by_hand;
            fs::write(&case.file, text).unwrap();
        }
        let before = case.sheet();
        case.delete("libs/old");
        case.package("libs/new", "new", &["libs/core"]);

        let plan = case.plan();
        let bytes = case.bytes();
        assert!(plan.describe(false).ends_with("Nothing was written.\n"));
        assert_eq!(case.bytes(), bytes);
        plan.write().unwrap();
        let after = case.sheet();
        let done = linkcraft::diff::diff(&before, &after);
        let names = |s: &Sheet, ids: &[Id]| -> Vec<String> {
            ids.iter()
                .map(|id| s.node(*id).unwrap().text.clone())
                .collect()
        };
        assert_eq!(names(&after, &done.added_nodes), ["new"]);
        assert_eq!(names(&before, &done.removed_nodes), ["old"]);
        assert_eq!((done.added_links.len(), done.removed_links.len()), (1, 1));
        let r = &plan.report;
        assert_eq!(
            (&r.added[..], &r.removed[..]),
            (
                &[
                    "box new (libs/new)".to_string(),
                    "arrow new (libs/new) -> core (libs/core)".to_string()
                ][..],
                &[
                    "box old (libs/old)".to_string(),
                    "arrow old (libs/old) -> core (libs/core)".to_string()
                ][..]
            )
        );
        assert_eq!(
            find(&after, "Mine: 50%% off").rect,
            find(&before, "Mine: 50%% off").rect
        );
        assert!(arrows(&after).contains(&"Mine: 50%% off>core".into()));
        if format == "mmd" {
            let text = fs::read_to_string(&case.file).unwrap();
            assert!(
                by_hand.lines().all(|l| text.lines().any(|t| t == l)),
                "{text}"
            );
            assert!(arrows(&after).contains(&"extra>extra2".into()));
        }
        assert!(!case.update().changes);
    }
}

#[test]
fn who_saved_a_file_is_not_asked_of_endless_xml() {
    assert!(!drawio::saved_elsewhere(&"<a>".repeat(200_000)));
}

const KEPT: &str = "The bends of the arrow";

#[test]
fn bends_stay_when_a_box_moves_to_another_group() {
    for format in FORMATS {
        let case = Case::drawn(
            format,
            &[
                ("app", "app", &["crates/core", "tool"]),
                ("crates/core", "core", &[]),
                ("tool", "tool", &[]),
            ],
        );
        let bends = vec![pos2(500., 100.), pos2(500., 300.)];
        case.edit(|s| {
            let [app, core, tool] = ["app", "core", "tool"].map(|t| find(s, t).id);
            for l in &mut s.links {
                l.waypoints = bends.clone();
            }
            // In the way of a new group around the box.
            let near = find(s, "core").rect.right_top() + vec2(10., 10.);
            let note = draw(s, "note", Rect::from_min_size(near, vec2(80., 40.)), None);
            let by_hand = join(s, note, core, "by hand");
            let link = s.links.iter_mut().find(|l| l.id == by_hand).unwrap();
            link.waypoints = bends.clone();
            assert!(app != core && core != tool);
        });
        let before = case.sheet();
        case.package("crates/extra", "extra", &[]);
        let plan = case.plan();
        let kept: Vec<&String> = (plan.report.notes.iter())
            .filter(|n| n.starts_with(KEPT))
            .collect();
        // Not the arrow to the tool: neither of its boxes moves.
        assert_eq!(kept.len(), 2, "{format} {:?}", plan.report);
        assert!(kept[0].contains("app -> core (crates/core) were kept"));
        assert!(kept[1].contains("\"note\" -> core (crates/core) were kept"));
        assert!(plan.describe(false).contains(kept[0]));
        plan.write().unwrap();

        let after = case.sheet();
        assert_ne!(find(&before, "core").rect, find(&after, "core").rect);
        assert!(find(&after, "core").parent.is_some());
        let same = |s: &Sheet| {
            let bent = s.links.iter().filter(|l| l.waypoints == bends);
            assert_eq!(bent.count(), 3, "{format}");
        };
        same(&after);
        // Saved again by the editor, and brought up to date again.
        case.edit(|s| find_mut(s, "note").text = "a note".into());
        same(&case.sheet());
        assert!(!case.update().changes);
        case.package("crates/more", "more", &["crates/core"]);
        let plan = case.update();
        assert!(!plan.report.notes.iter().any(|n| n.starts_with(KEPT)));
        same(&case.sheet());
    }
}

#[test]
fn a_loose_arrow_keeps_its_bends_when_every_box_is_new() {
    let case = Case::drawn("drawio", &[("a", "a", &[])]);
    let bends = vec![pos2(700., 40.), pos2(700., 90.)];
    case.edit(|s| {
        let id = s.next();
        let mut l = Link::new(id, 0, 0);
        l.ends = [pos2(600., 40.), pos2(800., 90.)].map(End::Free);
        l.waypoints = bends.clone();
        s.links.push(l);
    });
    case.delete("a");
    case.package("b/c", "c", &[]);
    case.package("b/d", "d", &["b/c"]);
    // Not the same package under another name.
    case.package("b/e", "e", &[]);
    case.update();
    let s = case.sheet();
    assert_eq!(texts(&s), ["b", "c", "d", "e"]);
    let loose = s.links.iter().find(|l| !l.mark).unwrap();
    assert_eq!(loose.waypoints, bends);
}

#[test]
fn everything_a_person_did_stays() {
    // Always the same numbers, so that a failure can be looked at again.
    let mut seed = 4242u32;
    let mut r = move |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let mut kept = 0;
    for step in 0..80 {
        let format = FORMATS[step % 2];
        let case = Case::new(format, &[]);
        let n = 4 + r(5);
        let folder = |i: usize| format!("{}p{i}", ["libs/", "apps/", "", "libs/deep/"][i % 4]);
        let lay = |count: usize| {
            for i in 0..count {
                let on: Vec<String> = (0..i)
                    .filter(|j| (i * 3 + j) % 2 == 0)
                    .map(folder)
                    .collect();
                let on: Vec<&str> = on.iter().map(|s| &s[..]).collect();
                case.package(&folder(i), &format!("p{i}"), &on);
            }
        };
        lay(n - 1);
        case.update();
        let other = Sheet::demo();
        case.edit(|s| {
            for _ in 0..6 {
                change_something(s, step, &mut r);
            }
        });
        if format == "drawio" {
            let mut doc = drawio::load(&case.file).unwrap();
            doc.pages.push(other);
            fs::write(&case.file, drawio::encode_with(&doc.pages, &doc.unread)).unwrap();
        }
        let pages = || match format {
            "drawio" => drawio::load(&case.file).unwrap().pages,
            _ => vec![case.sheet()],
        };
        let (bytes, before) = (case.bytes(), pages());
        assert!(!case.update().changes, "{step}: the code is the same");
        assert_eq!(case.bytes(), bytes);

        lay(n);
        let plan = case.update();
        let after = pages();
        assert_eq!(before[1..], after[1..], "{step}: another page");
        let (b, a) = (&before[0], &after[0]);
        let is_same = |x: &Node, y: &Node| match x.mark.is_empty() {
            true => y.mark.is_empty() && x.text == y.text && x.key == y.key,
            false => x.mark == y.mark,
        };
        let regrouped = plan.report.changed.iter().any(|c| c.contains("moves"));
        let mut moved: Vec<Id> = vec![];
        for x in &b.nodes {
            let y = a.nodes.iter().find(|y| is_same(x, y));
            let y = y.unwrap_or_else(|| panic!("{step}: {x:?} is gone"));
            let mut now = y.clone();
            (now.id, now.parent) = (x.id, x.parent);
            if x.kind == Kind::Container || regrouped {
                now.rect = x.rect;
            }
            assert_eq!(&now, x, "{step}");
            if x.kind != Kind::Container && x.rect != y.rect {
                moved.push(x.id);
            }
        }
        let name = |s: &Sheet, id: Id| s.node(id).map(|n| (n.mark.clone(), n.text.clone()));
        for x in &b.links {
            let is_there = a.links.iter().any(|y| {
                let mut now = y.clone();
                (now.id, now.from, now.to) = (x.id, x.from, x.to);
                now == *x && name(b, x.from) == name(a, y.from) && name(b, x.to) == name(a, y.to)
            });
            assert!(is_there, "{step} {format}: {x:?} is not the same");
        }
        let bent = b.links.iter().filter(|l| !l.waypoints.is_empty());
        let to_check = bent.filter(|l| moved.contains(&l.from) || moved.contains(&l.to));
        let named = plan.report.notes.iter().filter(|n| n.starts_with(KEPT));
        let (to_check, named) = (to_check.count(), named.count());
        assert!(named >= to_check, "{step}: {:?}", plan.report);
        kept += to_check;
        assert!(!case.plan().changes, "{step}: a second update");
    }
    assert!(kept > 0, "no bent arrow had a box that moved");
}

/// One thing a person can do to a diagram.
fn change_something(s: &mut Sheet, step: usize, r: &mut impl FnMut(usize) -> usize) {
    let k = r(s.nodes.len());
    let l = r(s.links.len().max(1));
    let node = &mut s.nodes[k];
    match r(12) {
        0 => node.text = format!("renamed {step} & <x>"),
        1 => node.fill = 0x123456,
        2 => node.rect = node.rect.translate(vec2(r(300) as f32, r(300) as f32)),
        3 => node.rect.max += vec2(30., 20.),
        4 => node.size = 20.,
        5 if node.kind != Kind::Container => node.kind = Kind::Cloud,
        6 => {
            let parent = (node.kind == Kind::Container).then_some(node.id);
            let text = format!("hand {}", s.next());
            let at = rect(r(900) as f32, r(900) as f32, 90., 50.);
            draw(s, &text, at, parent);
        }
        11 => {
            let (a, b) = (s.nodes[k].id, s.nodes[r(s.nodes.len())].id);
            if a != b && !s.is_ancestor(a, b) && !s.is_ancestor(b, a) {
                let text = format!("by hand {}", s.next());
                join(s, a, b, &text);
            }
        }
        what => {
            let Some(link) = s.links.get_mut(l) else {
                return;
            };
            match what {
                7 => link.waypoints = vec![pos2(700., 40.), pos2(700., 90.)],
                8 => link.text = format!("label {step}"),
                9 => (link.color, link.width) = (0xff0000, 4.),
                10 => link.dashed = true,
                _ => {}
            }
        }
    }
}
