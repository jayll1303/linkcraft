//! Draw a repository into a diagram file, or bring that file up to date.

use super::{
    document::{is_mermaid, Document},
    obj, Json,
};
use crate::{
    drawio,
    model::Sheet,
    repo::{
        self,
        merge::{self, Change, Context, Report},
        Detail, Key, Options, Part, Repository,
    },
    repo_marks::Record,
    sandbox::Sandbox,
};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
};

/// As large as a draw.io file may be.
const MAX_FILE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub root: PathBuf,
    pub output: PathBuf,
    pub options: Options,
    /// Old and new name of what was moved and renamed at once.
    pub renames: Vec<(String, String)>,
    /// Take up a diagram that lost its record.
    pub adopt: bool,
    /// Write a file that draw.io saved, although something of it gets lost.
    pub allow_loss: bool,
}

/// An update that was worked out but not written.
pub struct Plan {
    request: Request,
    /// The file as it was read; `None` when there is none yet.
    before: Option<Vec<u8>>,
    document: Document,
    page: usize,
    pub report: Report,
    pub is_new: bool,
    /// Does the diagram change at all?
    pub changes: bool,
    /// Why the file is not written as it is, and which option allows it.
    pub blocked: Option<String>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let failed = |e: std::io::Error| format!("'{}' cannot be read: {e}", path.display());
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(e)),
    };
    let mut bytes = vec![];
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    Ok(Some(bytes))
}

impl Plan {
    pub fn new(request: Request) -> Result<Self, String> {
        let output = &request.output;
        let extension = output.extension().and_then(|e| e.to_str()).unwrap_or("");
        let extension = extension.to_ascii_lowercase();
        if !["drawio", "xml", "mmd", "mermaid"].contains(&&extension[..]) {
            return Err(format!(
                "'{}' must be a .drawio or .mmd file",
                output.display()
            ));
        }
        let before = read(output)?;
        let mut document = match before {
            Some(_) => Document::open(output)?,
            None => Document::new(Sheet::blank("Architecture")),
        };
        let recorded = document.pages.iter().position(|p| p.repo.is_some());
        let page = recorded.unwrap_or(0);
        let mut old = document.pages[page].clone();
        let known: Option<Record> = old.repo.as_deref().cloned();
        let repository = Repository::read(&request.root, &request.options, known.as_ref())?;
        let graph = &repository.graph;
        let is_empty = document.pages.iter().all(|p| p.nodes.is_empty());
        let mut adopted = false;
        let record = match known {
            Some(record) => record,
            None if is_empty && old.links.is_empty() => Record::default(),
            None => {
                let mut again = old.clone();
                let record = merge::adopt(&mut again, graph);
                let Some(record) = record.filter(|_| request.adopt) else {
                    let help = if request.adopt {
                        "None of its boxes has the name of a package. Choose another file."
                    } else {
                        "Choose another file. If it was, and an older LinkCraft or another \
                         program saved it since, --adopt finds its boxes by their names."
                    };
                    return Err(format!(
                        "'{}' was not drawn from a repository, so it is left as it is. {help} \
                         Nothing was written.",
                        output.display()
                    ));
                };
                repo::check_folders(&record)?;
                old = again;
                adopted = true;
                record
            }
        };
        let hides = |id| document.hides_at(page, id);
        let has_files = |key: &Key| repository.has_files(key);
        let context = Context {
            renames: &request.renames,
            holds_hidden: &hides,
            has_files: &has_files,
            loose_ends: !is_mermaid(output),
        };
        let Change {
            sheet,
            added,
            mut report,
        } = merge::merge(&old, &record, graph, &context)?;
        if adopted {
            report.notes.push(format!(
                "Boxes found again by their names: {}.",
                record.boxes.len()
            ));
        }
        let foreign = before.as_deref().is_some_and(|b| {
            !is_mermaid(output) && drawio::saved_elsewhere(&String::from_utf8_lossy(b))
        });
        let changes = before.is_none() || document.pages[page] != sheet;
        let blocked = (foreign && changes && !request.allow_loss).then(|| {
            "The file was last saved by draw.io. LinkCraft cannot keep its rich text, pictures \
             and custom shape data. --allow-loss writes it anyway."
                .to_string()
        });
        let placed = document.has_positions();
        document.pages[page] = sheet;
        if before.is_some() && !placed {
            document.unplaced = added;
        }
        Ok(Self {
            is_new: before.is_none(),
            request,
            before,
            document,
            page,
            report,
            changes,
            blocked,
        })
    }

    /// Names exactly this change of exactly this file.
    pub fn id(&self) -> String {
        let mut h = DefaultHasher::new();
        self.before.hash(&mut h);
        self.request.output.hash(&mut h);
        self.report.hash(&mut h);
        self.request.allow_loss.hash(&mut h);
        format!("{:?}", self.document.pages[self.page]).hash(&mut h);
        format!("{:016x}", h.finish())
    }

    /// Write the file. Nothing happens when it is up to date.
    pub fn write(&self) -> Result<(), String> {
        if let Some(why) = &self.blocked {
            return Err(format!("{why} Nothing was written."));
        }
        if !self.changes {
            return Ok(());
        }
        let output = &self.request.output;
        if read(output)? != self.before {
            return Err(format!(
                "'{}' was changed by somebody else just now. Nothing was written.",
                output.display()
            ));
        }
        self.document.save(output, self.page).map(|_| ())
    }

    /// The change in words. `written` says whether it was made.
    pub fn describe(&self, written: bool) -> String {
        let r = &self.report;
        let mut out = String::new();
        let mut list = |will: &str, did: &str, items: &[String]| {
            if !items.is_empty() {
                let title = if written { did } else { will };
                out += &format!("{title} ({}):\n", items.len());
                for i in items {
                    out += &format!("  {i}\n");
                }
            }
        };
        list("Will be added", "Added", &r.added);
        list("Will be REMOVED", "Removed", &r.removed);
        list("Will change", "Changed", &r.changed);
        list(
            "Hand-made, will stay in place without what held them",
            "Hand-made, stayed in place without what held them",
            &r.detached,
        );
        list(
            "Maybe moved and renamed",
            "Maybe moved and renamed",
            &r.hints,
        );
        if !self.changes {
            out += "The diagram is up to date.\n";
        }
        for n in &r.notes {
            out += &format!("Note: {n}\n");
        }
        if let Some(why) = self.blocked.as_ref().filter(|_| !written) {
            out += &format!("Note: {why}\n");
        }
        let file = self.request.output.display();
        out += &match (written, self.changes) {
            (true, true) => format!("Saved to {file}\n"),
            (true, false) => format!("{file} was left as it is.\n"),
            (false, _) => "Nothing was written.\n".to_string(),
        };
        out
    }
}

/// The MCP tool `diagram_repository`.
pub(super) fn call(args: &Json, sandbox: &Sandbox) -> Result<Json, String> {
    let text = |key: &str| match args.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(s)) => Ok(Some(&s[..])),
        Some(_) => Err(format!("'{key}' must be a text")),
    };
    let flag = |key: &str| match args.get(key) {
        None | Some(Json::Null) => Ok(false),
        Some(Json::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("'{key}' must be true or false")),
    };
    let texts = |key: &str| -> Result<Vec<&str>, String> {
        let wrong = || format!("'{key}' must be a list of texts");
        match args.get(key) {
            None | Some(Json::Null) => Ok(vec![]),
            Some(list) => (list.as_arr().ok_or_else(wrong)?.iter())
                .map(|t| t.as_str().ok_or_else(wrong))
                .collect(),
        }
    };
    let folders = |key: &str| -> Result<Vec<String>, String> {
        texts(key)?.into_iter().map(repo::folder).collect()
    };
    let part = Part {
        only: folders("only")?,
        exclude: folders("exclude")?,
    };
    let renames = texts("rename")?.into_iter().map(repo::rename);
    let plan = Plan::new(Request {
        root: sandbox.resolve(text("repo")?.ok_or("Missing 'repo'")?)?,
        output: sandbox.resolve(text("path")?.ok_or("Missing 'path'")?)?,
        options: Options {
            detail: text("detail")?.map(Detail::parse).transpose()?,
            part: (!part.is_all()).then(|| part.checked()).transpose()?,
        },
        renames: renames.collect::<Result<_, _>>()?,
        adopt: flag("adopt")?,
        allow_loss: flag("allow_loss")?,
    })?;
    let id = plan.id();
    let wanted = flag("write")?;
    let agreed = text("preview_id")? == Some(&id[..]);
    let written = wanted && agreed && plan.changes;
    if written {
        plan.write()?;
    }
    let message = match (plan.changes, written, wanted) {
        (false, ..) => "The diagram is up to date.",
        (_, true, _) => "Saved.",
        (_, _, true) => {
            "Nothing was written: preview_id is missing or belongs to another state of the code \
             or the file. This is the preview of now."
        }
        _ => "Nothing was written. To save this, call again with write: true and this preview_id.",
    };
    let list = |items: &[String]| Json::Arr(items.iter().cloned().map(Json::Str).collect());
    let report = &plan.report;
    let mut out = vec![
        ("message", Json::Str(message.into())),
        ("written", Json::Bool(written)),
        ("new_file", Json::Bool(plan.is_new)),
        ("removed", list(&report.removed)),
        ("added", list(&report.added)),
        ("changed", list(&report.changed)),
        ("hand_made_kept_in_place", list(&report.detached)),
        ("hints", list(&report.hints)),
        ("notes", list(&report.notes)),
    ];
    if let Some(why) = &plan.blocked {
        out.push((
            "blocked",
            Json::Str(why.replace("--allow-loss", "allow_loss")),
        ));
    }
    if plan.changes && !written {
        out.push(("preview_id", Json::Str(id)));
    }
    Ok(obj(out))
}
