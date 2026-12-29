# Review diagrams in pull requests

LinkCraft can show what changed in a diagram between two versions: which nodes
and links were added, removed or changed (moved, resized, relabelled,
restyled, reparented). It works on `.drawio`, Mermaid (`.mmd`), `.vsdx` and
`.vdx` files.

![Rendered diff: added nodes and links in green, changed in amber, removed dashed in red](screenshots/diagram-diff.svg)

The GitHub Action posts the same summary as one comment on the pull request
and updates it on every push:

![Diagram changes comment posted by the action](screenshots/diagram-diff-comment.png)

## Command line

```bash
linkcraft diff old.drawio new.drawio --svg diff.svg --png diff.png --markdown
```

- `--json` prints a machine-readable summary, `--markdown` (the default) a
  table plus the names of what changed. Both can be combined.
- `--svg` / `--png` draw the new version with added items outlined green,
  changed ones amber and removed ones as red dashed ghosts at their old place.
- `--page <index|name>` picks a page of a multi-page file (default: first).
- `/dev/null` stands for a missing side, e.g. a newly added file.
- The exit code is 0 whenever both files could be read, even if they differ:
  this is a report, not a gate.

Boxes that were [drawn from a repository](repository-diagram.md) are matched by
the package, folder or module they stand for, also when several have the same name.
Other nodes are matched by their stable key first (Mermaid node ids, stored in
`.drawio` as `lcKey`), then by `.drawio` cell id for nodes without a key, then
by identical label when that label is unique on both sides. Label-only matches
are listed under `low_confidence_matches` in the JSON, since they can pair the
wrong shapes in files without keys (Visio files, older `.drawio` files).

In the editor, `View > Compare` shows the same comparison on the canvas: open the
new version, choose Compare and pick the old one. Each page is compared with the
page at the same position in the other file. Choose Compare again to stop. A
Mermaid file reloaded from disk keeps the positions on screen, so shapes the
command reports as moved by the automatic layout can stay unmarked there.

AI agents can call the same comparison through the MCP tool `diff_diagrams`
(`old_path`, `new_path`, `page`).

## GitHub Action

```yaml
name: Diagram diff
on:
  pull_request:
    paths: ["**/*.drawio", "**/*.mmd", "**/*.mermaid", "**/*.vsdx", "**/*.vdx"]

permissions:
  contents: read
  pull-requests: write

jobs:
  diagram-diff:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: jayll1303/linkcraft@main
```

For every changed diagram file the action runs `linkcraft diff` between the
PR's base and head commits, uploads the SVG and PNG renders as the
`linkcraft-diagram-diff` artifact, and posts one PR comment (marked
`<!-- linkcraft-diff -->`, updated in place on later pushes) with a summary
table per file and a link to the images. The same text goes to the job
summary.

Inputs:

| Input | Default | Meaning |
| --- | --- | --- |
| `linkcraft-version` | `latest` | Release to download, or `source` to build the action's checkout. A release without `diff` falls back to building from source. |
| `patterns` | `*.drawio *.drawio.xml *.mmd *.mermaid *.vsdx *.vdx` | Git pathspecs of files to compare. |
| `page` | first page | Page index or name for multi-page files. |
| `comment` | `true` | Set `false` to only write the job summary. |
| `github-token` | `github.token` | Token used to read the PR and post the comment. |

Security notes:

- The action needs only `contents: read` and `pull-requests: write`.
- Use it with `pull_request`, never `pull_request_target`: the diagrams come
  from the PR's own code. On pull requests from forks GitHub gives a read-only
  token, so the comment is skipped with a warning and the result stays in the
  job summary.
- Images are not committed anywhere; they live in the workflow artifact.

This repository runs the action on itself
([`.github/workflows/diagram-diff.yml`](../.github/workflows/diagram-diff.yml))
for the diagrams in [`docs/examples/`](examples/).
