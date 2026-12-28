//! Import of PlantUML (<https://plantuml.com>), one way. The part of the language
//! that is read is written down in `docs/plantuml-import.md`: what only changes the
//! look is left out with a note, what would change the diagram is an error.
//!
//! A text does not say which type of diagram it is. As in PlantUML, the types are
//! tried in turn and the first one that knows every line is taken.

mod sequence;
mod structure;
mod syntax;

use crate::{
    model::{Node, Sheet},
    text_import::{Import, MAX_ITEMS},
};
use std::collections::HashSet;
use syntax::{refuse, Fail, Marks, Res, Source};

pub fn decode(source: &str) -> Result<Import, String> {
    read(source).map_err(|e| match e.line {
        0 => e.what,
        line => format!("Line {line}: {}.", e.what),
    })
}

fn read(source: &str) -> Res<Import> {
    let src = Source::new(source)?;
    let types: [fn(Source) -> Res<Import>; 3] = [
        sequence::read,
        |src| structure::read(src, true),
        |src| structure::read(src, false),
    ];
    let mut furthest: Option<Fail> = None;
    for read in types {
        match read(src.clone()) {
            Err(e) if !e.known => {
                if furthest.as_ref().is_none_or(|f| e.line > f.line) {
                    furthest = Some(e);
                }
            }
            done => return done,
        }
    }
    furthest.map_or_else(nothing, Err)
}

fn nothing<T>() -> Res<T> {
    refuse(
        0,
        "No PlantUML shapes found. Example:\n@startuml\nAlice -> Bob : hello\n@enduml",
    )
}
fn too_many<T>(line: usize) -> Res<T> {
    let what = format!("the file has more than {MAX_ITEMS} shapes and connections");
    refuse(line, what)
}

/// `name`, or with a number behind it when it is taken.
fn unique(taken: &mut HashSet<String>, name: &str) -> String {
    let mut key = name.to_string();
    let mut n = 2;
    while !taken.insert(key.clone()) {
        key = format!("{name}_{n}");
        n += 1;
    }
    key
}

fn paint_node(n: &mut Node, marks: &Marks) {
    n.fill = marks.fill.unwrap_or(n.fill);
    n.stroke = marks.stroke.unwrap_or(n.stroke);
    n.ink = marks.ink.unwrap_or(n.ink);
    n.look.dashed |= marks.dashed;
}

fn done(mut sheet: Sheet, src: Source) -> Import {
    if !src.title.is_empty() {
        sheet.name = src.title;
    }
    Import {
        sheet,
        notes: src.notes.finish(),
    }
}
