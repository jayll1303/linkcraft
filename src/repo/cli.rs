//! `linkcraft repo`.

use super::{folder, scan, Detail, Options};
use std::path::Path;

const USAGE: &str = "Usage: linkcraft repo <folder> [--detail packages|folders] \
                     [--only <folder>]... [--exclude <folder>]...";

/// Run the command and give its exit code.
pub fn run(args: &[String]) -> i32 {
    let (root, options) = match parse(args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return 2;
        }
    };
    match scan(Path::new(&root), &options) {
        Ok(graph) => {
            print!("{}", graph.describe());
            0
        }
        Err(e) => {
            eprintln!("Error: {e}");
            1
        }
    }
}

fn parse(args: &[String]) -> Result<(String, Options), String> {
    let mut root = None;
    let mut options = Options::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--detail" => options.detail = Some(Detail::parse(value()?)?),
            "--only" => options.part.only.push(folder(value()?)?),
            "--exclude" => options.part.exclude.push(folder(value()?)?),
            a if a.starts_with("--") => return Err(format!("Unknown option '{a}'")),
            a if root.is_none() => root = Some(a.to_string()),
            a => return Err(format!("Unexpected '{a}'")),
        }
    }
    let root = root.ok_or("Which repository?")?;
    if options.part.exclude.iter().any(String::is_empty) {
        return Err("--exclude cannot leave out the whole repository".into());
    }
    // `--only .` is everything.
    if options.part.only.iter().any(String::is_empty) {
        options.part.only.clear();
    }
    Ok((root, options))
}
