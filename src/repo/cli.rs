//! `linkcraft repo`.

use super::{folder, scan, Detail, Part, Plan, Request};

const USAGE: &str = "\
Usage: linkcraft repo <folder> [--output <file.drawio|mmd>] [--write] [options]

Without --output, lists what a diagram of the repository contains.
Without --write, shows what would change in the file.

  --detail packages|folders|modules
                              What a new diagram has a box for. modules are those
                              of one Rust package
  --only <folder>             Draw only this folder (repeatable; . for everything)
  --exclude <folder>          Leave this folder out (repeatable)
  --rename <old>=<new>        Keep the box of a package that was moved and renamed
  --adopt                     Take up a diagram that lost its marks
  --allow-loss                Write a file that draw.io saved, without its rich
                              text, pictures and custom shape data";

/// Run the command and give its exit code.
pub fn run(args: &[String]) -> i32 {
    let (request, write) = match parse(args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return 2;
        }
    };
    match execute(request, write) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(e) => {
            eprintln!("Error: {e}");
            1
        }
    }
}

fn execute(request: Request, write: bool) -> Result<String, String> {
    if request.output.as_os_str().is_empty() {
        return Ok(scan(&request.root, &request.options)?.describe());
    }
    let plan = Plan::new(request)?;
    if write {
        plan.write()?;
        return Ok(plan.describe(true));
    }
    let mut text = plan.describe(false);
    if plan.changes {
        text += "Use --write to save this.\n";
    }
    Ok(text)
}

fn parse(args: &[String]) -> Result<(Request, bool), String> {
    let mut request = Request::default();
    let mut root = None;
    let mut write = false;
    let mut part: Option<Part> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--output" | "-o" => request.output = value()?.into(),
            "--write" => write = true,
            "--adopt" => request.adopt = true,
            "--allow-loss" => request.allow_loss = true,
            "--detail" => request.options.detail = Some(Detail::parse(value()?)?),
            "--only" => {
                let only = folder(value()?)?;
                part.get_or_insert_default().only.push(only);
            }
            "--exclude" => {
                let exclude = folder(value()?)?;
                part.get_or_insert_default().exclude.push(exclude);
            }
            "--rename" => request.renames.push(rename(value()?)?),
            a if a.starts_with('-') => return Err(format!("Unknown option '{a}'")),
            a if root.is_none() => root = Some(a.to_string()),
            a => return Err(format!("Unexpected '{a}'")),
        }
    }
    request.root = root.ok_or("Which repository?")?.into();
    request.options.part = part.map(Part::checked).transpose()?;
    if write && request.output.as_os_str().is_empty() {
        return Err("--write needs --output".into());
    }
    Ok((request, write))
}

/// `old=new`, two folders or names of packages.
pub(crate) fn rename(given: &str) -> Result<(String, String), String> {
    let pair = given.split_once('=');
    let pair = pair.filter(|(a, b)| !a.is_empty() && !b.is_empty());
    let (old, new) = pair.ok_or(format!("'{given}' must be <old>=<new>"))?;
    Ok((old.into(), new.into()))
}
