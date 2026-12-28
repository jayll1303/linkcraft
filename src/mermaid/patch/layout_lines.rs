//! `%% @pos`, `%% @route` and `%% @icon` lines: one line changes per shape that
//! moved or became another cloud service.
//!
//! A text without layout lines gets them once something was placed by hand; until
//! then its diagram is laid out automatically every time it is read.

use super::{
    lines::{Line, Lines},
    want::{View, Want},
};
use crate::mermaid::{
    decode, fmt_num, icon_line, pos_line, route_line, Flavor, SavedLayout, LAYOUT_NOTE,
};
use eframe::egui::Rect;
use std::collections::{HashMap, HashSet};

enum Entry {
    Pos(String),
    Route(String, String),
    Icon(String),
}

fn entry(line: &str) -> Option<Entry> {
    let mut words = line.trim().strip_prefix("%%")?.split_whitespace();
    match words.next()? {
        "@pos" => Some(Entry::Pos(words.next()?.into())),
        "@icon" => Some(Entry::Icon(words.next()?.into())),
        "@route" => Some(Entry::Route(words.next()?.into(), words.next()?.into())),
        _ => None,
    }
}

pub(super) fn is_layout(line: &str) -> bool {
    entry(line).is_some()
        || super::repo_lines::is_repo(line)
        || line.contains("@type ")
        || line.trim() == LAYOUT_NOTE
}

pub(super) fn has_positions(text: &str) -> bool {
    (Lines::new(text).lines.iter()).any(|l| matches!(entry(&l.text), Some(Entry::Pos(_))))
}

/// Same rectangle once written with one decimal.
fn same(a: Rect, b: Rect) -> bool {
    let t = |r: Rect| [r.min.x, r.min.y, r.width(), r.height()].map(fmt_num);
    t(a) == t(b)
}

fn reindent(line: &Line, new: &str) -> String {
    let indent = line.text.len() - line.text.trim_start().len();
    format!("{}{new}", &line.text[..indent])
}

/// Follow namespaces to their new names.
pub(super) fn rename(text: String, renamed: &HashMap<String, String>) -> String {
    if renamed.is_empty() {
        return text;
    }
    let mut lines = Lines::new(&text);
    for l in &mut lines.lines {
        if let Some(Entry::Pos(key)) = entry(&l.text) {
            if let Some(new) = renamed.get(&key) {
                l.text = l.text.replacen(&key, new, 1);
            }
        }
    }
    lines.join()
}

/// Take the layout lines of `full` over into `text`, which may already have some.
/// Lines about names that are not `known` are left alone.
pub(super) fn replace(text: String, full: &str, known: &dyn Fn(&str) -> bool) -> String {
    let new: Vec<&str> = (full.lines())
        .skip_while(|l| l.trim() != LAYOUT_NOTE)
        .collect();
    let mut lines = Lines::new(&text);
    if !has_positions(&text) {
        for l in &mut lines.lines {
            l.removed = matches!(entry(&l.text), Some(Entry::Route(..)));
        }
        if !new.is_empty() {
            let end = lines.lines.len();
            let block = std::iter::once("").chain(new).map(String::from).collect();
            lines.insert(end, block);
        }
        return lines.join();
    }
    let mut wanted: Vec<(String, &str)> = Vec::new();
    let mut routes: Vec<&str> = Vec::new();
    for l in new {
        match entry(l) {
            Some(Entry::Pos(key)) => wanted.push((key, l)),
            Some(Entry::Route(..)) => routes.push(l),
            Some(Entry::Icon(_)) | None => {}
        }
    }
    let mut last = 0;
    for (i, l) in lines.lines.iter_mut().enumerate() {
        let Some(Entry::Pos(key)) = entry(&l.text) else {
            continue;
        };
        last = i + 1;
        match wanted.iter().position(|(k, _)| *k == key) {
            Some(w) => {
                let (_, new) = wanted.remove(w);
                let saved = |l: &str| positions(l).pos.remove(&key);
                let same = saved(&l.text)
                    .zip(saved(new))
                    .is_some_and(|(a, b)| same(a, b));
                if !same {
                    l.text = reindent(l, new);
                }
            }
            None => l.removed = known(&key),
        }
    }
    let missing = wanted.into_iter().map(|(_, l)| l.to_string()).collect();
    lines.insert(last, missing);
    let text = lines.join();

    // Routes count in reading order: keep the longest part that is still right.
    let mut lines = Lines::new(&text);
    let own: Vec<usize> = (lines.lines.iter().enumerate())
        .filter(|(_, l)| match entry(&l.text) {
            Some(Entry::Route(a, b)) => known(&a) && known(&b),
            _ => false,
        })
        .map(|(i, _)| i)
        .collect();
    let end = (lines.lines.iter())
        .rposition(|l| entry(&l.text).is_some())
        .map_or(lines.lines.len(), |i| i + 1);
    let same = |i: usize, j: usize| lines.lines[own[i]].text.trim() == routes[j];
    let mut head = 0;
    while head < own.len().min(routes.len()) && same(head, head) {
        head += 1;
    }
    let mut tail = 0;
    while tail < own.len().min(routes.len()) - head
        && same(own.len() - 1 - tail, routes.len() - 1 - tail)
    {
        tail += 1;
    }
    let (old, new) = (
        &own[head..own.len() - tail],
        &routes[head..routes.len() - tail],
    );
    let both = old.len().min(new.len());
    let at = match (both.checked_sub(1), head.checked_sub(1)) {
        (Some(k), _) => old[k] + 1,
        (None, Some(h)) => own[h] + 1,
        (None, None) => own.first().copied().unwrap_or(end),
    };
    for (i, new) in old.iter().zip(new) {
        lines.lines[*i].text = reindent(&lines.lines[*i], new);
    }
    for i in &old[both..] {
        lines.lines[*i].removed = true;
    }
    lines.insert(at, new[both..].iter().map(|l| l.to_string()).collect());
    lines.join()
}

pub(super) fn update(text: String, base: &View, want: &Want) -> String {
    sync_icons(update_places(text, base, want), base, want)
}

/// Cloud services are remembered with or without positions.
pub(super) fn sync_icons(text: String, base: &View, want: &Want) -> String {
    let mut lines = Lines::new(&text);
    let mut wanted: Vec<(&str, String)> = (want.nodes.iter())
        .filter(|n| !n.icon.is_empty())
        .map(|n| (n.key.as_str(), icon_line(&n.key, &n.icon)))
        .collect();
    let mut last = None;
    for (i, l) in lines.lines.iter_mut().enumerate() {
        let found = entry(&l.text);
        if found.is_some() {
            last = Some(i + 1);
        }
        let Some(Entry::Icon(key)) = found else {
            continue;
        };
        match wanted.iter().position(|(k, _)| *k == key) {
            Some(w) => {
                let new = wanted.remove(w).1;
                if l.text.trim() != new {
                    l.text = reindent(l, &new);
                }
            }
            None => l.removed = base.ids.contains_key(&key) && !want.kept.contains(&key),
        }
    }
    let at = last.unwrap_or(lines.lines.len());
    lines.insert(at, wanted.into_iter().map(|(_, l)| l).collect());
    lines.join()
}

fn update_places(text: String, base: &View, want: &Want) -> String {
    let mut lines = Lines::new(&text);
    let entries: Vec<Option<Entry>> = lines.lines.iter().map(|l| entry(&l.text)).collect();
    let has_layout = has_positions(&text);
    let placed = want.nodes.iter().any(|n| {
        n.moved || n.is_new && !n.unplaced && n.node.kind != crate::model::Kind::Container
    }) || want.links.iter().any(|l| l.rerouted);
    let routes = wanted_routes(want);

    if !has_layout {
        if !placed || want.nodes.is_empty() {
            return text;
        }
        // Stray routes without positions had no effect.
        for (l, e) in lines.lines.iter_mut().zip(&entries) {
            l.removed = matches!(e, Some(Entry::Route(..)));
        }
        let mut block = vec![String::new(), LAYOUT_NOTE.to_string()];
        if want.flavor != Flavor::Flowchart {
            block.push(format!("%% @type {}", want.flavor.as_str()));
        }
        let view = want.read(&text);
        for n in &view.parsed.sheet.nodes {
            if let Some(w) = want.node(&n.key) {
                block.push(pos_line(&n.key, w.node.rect));
            }
        }
        block.extend(routes.into_values().flatten());
        let end = lines.lines.len();
        lines.insert(end, block);
        return lines.join();
    }

    // Forget shapes and pairs that are gone; leave unknown names alone.
    let pairs: HashSet<(&str, &str)> = (want.pairs.keys())
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let known = |key: &str| base.ids.contains_key(key);
    for (l, e) in lines.lines.iter_mut().zip(&entries) {
        l.removed = match e {
            Some(Entry::Pos(key)) => {
                known(key) && want.node(key).is_none() && !want.kept.contains(key)
            }
            Some(Entry::Route(a, b)) => {
                known(a) && known(b) && !pairs.contains(&(a.as_str(), b.as_str()))
            }
            Some(Entry::Icon(_)) | None => false,
        };
    }
    let text = sync_routes(lines, &routes, want);
    sync_positions(text, base, want)
}

/// Route lines per pair, for pairs whose waypoints changed. An empty list means
/// the pair needs none. Ordered so that new lines come out the same every time.
fn wanted_routes(want: &Want) -> std::collections::BTreeMap<(String, String), Vec<String>> {
    (want.pairs.iter())
        .filter(|(_, list)| {
            let grown = list.iter().any(|&i| want.links[i].base.is_none());
            let routed = list
                .iter()
                .any(|&i| !want.links[i].link.waypoints.is_empty());
            list.iter().any(|&i| want.links[i].rerouted) || grown && routed
        })
        .map(|((a, b), list)| {
            let links = list.iter().map(|&i| &want.links[i].link);
            let routed = links.clone().any(|l| !l.waypoints.is_empty());
            let lines = links.map(|l| route_line(a, b, &l.waypoints));
            (
                (a.clone(), b.clone()),
                if routed { lines.collect() } else { vec![] },
            )
        })
        .collect()
}

fn sync_routes(
    mut lines: Lines,
    routes: &std::collections::BTreeMap<(String, String), Vec<String>>,
    want: &Want,
) -> String {
    let mut extra = Vec::new();
    for ((a, b), new) in routes {
        let own: Vec<usize> = (lines.lines.iter().enumerate())
            .filter(|(_, l)| !l.removed)
            .filter(
                |(_, l)| matches!(entry(&l.text), Some(Entry::Route(x, y)) if x == *a && y == *b),
            )
            .map(|(i, _)| i)
            .collect();
        for (k, i) in own.iter().enumerate() {
            let line = &mut lines.lines[*i];
            match new.get(k) {
                Some(n) if line.text.trim() != n => line.text = reindent(line, n),
                Some(_) => {}
                None => line.removed = true,
            }
        }
        extra.extend(new.iter().skip(own.len()).cloned());
    }
    // Fewer links in a pair than route lines: drop the surplus.
    let mut count: HashMap<(String, String), usize> = HashMap::new();
    for l in lines.lines.iter_mut().filter(|l| !l.removed) {
        if let Some(Entry::Route(a, b)) = entry(&l.text) {
            let pair = (a, b);
            if let Some(list) = want.pairs.get(&pair) {
                let n = count.entry(pair).or_default();
                *n += 1;
                l.removed = *n > list.len();
            }
        }
    }
    append(&mut lines, extra);
    lines.join()
}

/// Add lines after the last layout line.
fn append(lines: &mut Lines, new: Vec<String>) {
    if new.is_empty() {
        return;
    }
    let last = lines
        .lines
        .iter()
        .rposition(|l| entry(&l.text).is_some())
        .map_or(lines.lines.len(), |i| i + 1);
    lines.insert(last, new);
}

/// Shapes without a position line are placed by their neighbours, so writing one
/// line can shift others; repeat until the text gives the canvas positions.
fn sync_positions(mut text: String, base: &View, want: &Want) -> String {
    let same_shapes = want.nodes.iter().all(|n| !n.is_new && !n.moved)
        && want.nodes.len() == base.parsed.sheet.nodes.len()
        && want.links.iter().all(|l| l.base.is_some() && !l.reversed)
        && want.links.len() == base.parsed.sheet.links.len();
    if same_shapes {
        return text;
    }
    for _ in 0..4 {
        let Ok(now) = decode(&text) else {
            return text;
        };
        let saved = positions(&text);
        let wrong: Vec<(String, String)> = (now.nodes.iter())
            .filter_map(|n| {
                let w = want.node(&n.key).filter(|w| !w.unplaced)?;
                let stored = saved.pos.get(&n.key).is_some_and(|r| same(*r, w.node.rect));
                (!stored && !same(n.rect, w.node.rect))
                    .then(|| (n.key.clone(), pos_line(&n.key, w.node.rect)))
            })
            .collect();
        if wrong.is_empty() {
            return text;
        }
        let mut lines = Lines::new(&text);
        let mut new = Vec::new();
        for (key, line) in wrong {
            let own = (lines.lines.iter())
                .rposition(|l| matches!(entry(&l.text), Some(Entry::Pos(k)) if k == key));
            match own {
                Some(i) => lines.lines[i].text = reindent(&lines.lines[i], &line),
                None => new.push(line),
            }
        }
        let last = (lines.lines.iter())
            .rposition(|l| matches!(entry(&l.text), Some(Entry::Pos(_))))
            .map_or(lines.lines.len(), |i| i + 1);
        if !new.is_empty() {
            lines.insert(last, new);
        }
        text = lines.join();
    }
    text
}

fn positions(text: &str) -> SavedLayout {
    let mut saved = SavedLayout::default();
    for line in text.lines() {
        if let Some(d) = line.trim().strip_prefix("%%") {
            saved.parse_line(d.trim());
        }
    }
    saved
}
