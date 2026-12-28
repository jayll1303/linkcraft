//! `%% @repo` lines: which shapes were drawn from a repository.
//!
//! `%% @repo box KEY NAME [GROUP]` says that the node `KEY` stands for `NAME`, and
//! `%% @repo arrow A B [N]` that the `N`th link from `A` to `B` was generated. `-`
//! in the place of `KEY` or `N` stands for something that was deleted by hand.

use super::lines::Lines;
use crate::{
    model::{Id, Sheet},
    repo_marks::{escape, unescape, Record},
};
use std::collections::HashMap;

const DELETED: &str = "-";

fn entry(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix("%%")?.trim_start();
    rest.strip_prefix("@repo ")
}

pub(super) fn is_repo(line: &str) -> bool {
    entry(line).is_some()
}

/// Mark the shapes of `sheet` that the lines of `source` name.
pub(in crate::mermaid) fn read(source: &str, sheet: &mut Sheet) {
    let mut record: Option<Record> = None;
    let mut arrows: Vec<(String, String, usize)> = vec![];
    for line in source.lines().filter_map(entry) {
        let record = record.get_or_insert_with(Record::default);
        let mut words = line.split_whitespace();
        let word = words.next().unwrap_or("");
        let mut values: Vec<String> = words.map(unescape).collect();
        match (word, values.len()) {
            ("box", 2..) => {
                let node = values.remove(0);
                let node = sheet.nodes.iter_mut().find(|n| n.key == node);
                if let Some(n) = node.filter(|n| !n.key.is_empty() && n.mark.is_empty()) {
                    n.mark = values[0].clone();
                }
            }
            ("arrow", 2) => arrows.push((values[0].clone(), values[1].clone(), 1)),
            ("arrow", 3..) => {
                if let Ok(nth) = values[2].parse() {
                    arrows.push((values[0].clone(), values[1].clone(), nth));
                }
            }
            _ => {}
        }
        record.add(word, &values);
    }
    let marked: HashMap<&str, Id> = (sheet.nodes.iter())
        .filter(|n| !n.mark.is_empty())
        .map(|n| (&n.mark[..], n.id))
        .collect();
    for (a, b, nth) in arrows {
        let (Some(a), Some(b)) = (marked.get(&a[..]), marked.get(&b[..])) else {
            continue;
        };
        let mut links = sheet.links.iter_mut();
        let mut same = links.by_ref().filter(|l| (l.from, l.to) == (*a, *b));
        if let Some(l) = same.nth(nth.max(1) - 1) {
            l.mark = true;
        }
    }
    sheet.repo = record.map(Box::new);
}

/// `text` with the lines `sheet` needs. `ids` gives the id each of its shapes has
/// when `text` is read. Lines that are still right stay where they are.
pub(super) fn sync(text: String, sheet: &Sheet, ids: &HashMap<Id, Id>) -> String {
    let has_lines = text.lines().any(is_repo);
    if sheet.repo.is_none() && !has_lines {
        return text;
    }
    let mut wanted = match &sheet.repo {
        Some(record) => lines(record, sheet, &super::super::scan(&text).sheet, ids),
        None => vec![],
    };
    let mut lines = Lines::new(&text);
    let mut last = None;
    for (i, l) in lines.lines.iter_mut().enumerate() {
        if !is_repo(&l.text) {
            continue;
        }
        match wanted.iter().position(|w| *w == l.text.trim()) {
            Some(at) => {
                wanted.remove(at);
                last = Some(i + 1);
            }
            None => {
                l.removed = true;
                last = last.or(Some(i));
            }
        }
    }
    let at = last.unwrap_or(lines.lines.len());
    lines.insert(at, wanted);
    lines.join()
}

fn lines(record: &Record, sheet: &Sheet, written: &Sheet, ids: &HashMap<Id, Id>) -> Vec<String> {
    // The first shape with a mark is the generated one; others are copies.
    let mut nodes: HashMap<&str, Id> = HashMap::new();
    for n in sheet.nodes.iter().filter(|n| !n.mark.is_empty()) {
        let id = nodes.entry(&n.mark).or_insert(n.id);
        *id = (*id).min(n.id);
    }
    let key = |mark: &str| {
        let id = ids.get(nodes.get(mark)?)?;
        written.node(*id).map(|n| escape(&n.key))
    };
    let nth = |a: &str, b: &str| {
        let ends = (*nodes.get(a)?, *nodes.get(b)?);
        let mut links = sheet.links.iter();
        let link = links.find(|l| l.mark && (l.from, l.to) == ends)?;
        let link = written.link(*ids.get(&link.id)?)?;
        let same = |l: &&crate::model::Link| (l.from, l.to) == (link.from, link.to);
        let at = (written.links.iter().filter(same)).position(|l| l.id == link.id)?;
        Some(match at {
            0 => String::new(),
            n => format!(" {}", n + 1),
        })
    };
    let entries = record.entries().into_iter().map(|(word, values)| {
        let text: Vec<String> = values.iter().map(|v| escape(v)).collect();
        let text = text.join(" ");
        match word {
            "box" => {
                let key = key(&values[0]).unwrap_or(DELETED.into());
                format!("%% @repo box {key} {text}")
            }
            "arrow" => {
                let nth = nth(&values[0], &values[1]).unwrap_or(format!(" {DELETED}"));
                format!("%% @repo arrow {text}{nth}")
            }
            _ => format!("%% @repo {word} {text}"),
        }
    });
    entries.collect()
}
