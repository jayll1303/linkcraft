# Design for #20: a diagram drawn from a repository, and kept up to date

Status: approved, for issue #20. Based on LinkCraft `bef649d`, APICraft `741e8ac`, ClipCraft `7866c1e`.

Decisions of the owner:

1. The view of Rust modules is part of the first version.
2. A generated box whose code is gone is removed by the next update, without an extra option.
3. After Rust comes JavaScript/TypeScript, through `package.json`.

**In short:** `linkcraft repo <dir> --output docs/architecture.drawio` reads the package manifests and shows what it would draw. `--write` saves it. Running it again adds what is new, removes what is gone from the code and leaves your own work alone. Manifests give good diagrams for APICraft and ClipCraft. LinkCraft is one package, so it also needs a view of its Rust modules.

## 1. What is read

| | Manifests | Source imports |
|---|---|---|
| Accuracy | Exact for declared dependencies between packages; says nothing inside a package | Shows real use, but macros, re-exports and generated code are missed without a compiler |
| New dependencies | TOML: `toml_edit`, already in `Cargo.lock` as a build helper. JSON: our own parser | A parser per language, or a simple text scan |
| Offline | Yes | Yes |

**Recommendation: manifests first, plus one small import scan for Rust modules.**

- **First version:** Cargo (workspaces, `path`, `workspace = true`, renamed and per-platform dependencies), then `package.json` with npm/yarn workspaces.
- **Module view, Rust only:** top-level modules under `src/`, linked by a text scan for `crate::x` that skips comments, strings and test modules. It is approximate, and the output says so.
- **Later:** `go.mod`, `pyproject.toml`, docker-compose and pnpm. The last two need a YAML parser, a new dependency.
- **Not `cargo metadata`:** it needs Cargo installed, may use the network, and obeys toolchain settings in the repository.

## 2. Level of detail

- **Box:** one package. In the module view, one top-level module of one package.
- **Group:** a folder holding two or more packages, such as `crates/`. In the module view, modules that all depend on each other form a group called "use each other".
- **Arrow:** "depends on". Test and build dependencies are not drawn.
- **External boxes:** only (a) dependencies from Git or from a folder outside the repository, usually a team's own code, and (b) databases and queues found through a short fixed list of client libraries (`rusqlite` gives SQLite). Other libraries are only counted in the output.
- **Large repositories:** above 40 boxes, a new diagram has one box per folder, and `--only <folder>` draws one part. The module view also leaves out arrows that follow from others (A→C when A→B→C). The chosen view is saved in the diagram, so a rerun never switches it by itself.

## 3. Updating

**Identity.** Each generated box carries an id made of type, folder and name, e.g. `cargo:crates/core#apicraft-core`. It is matched by folder, then by name if that name is unique. The label is never used.

| Situation | Result |
|---|---|
| Moved, resized, restyled or relabelled box | Kept. A label follows a package rename only if you never changed it |
| Box or arrow you drew yourself | Has no mark, so it is never touched |
| Generated box or arrow you deleted | Stays deleted; the preview mentions it |
| New in the code | Placed next to a neighbour; groups only grow |
| Folder moved **or** package renamed | Recognised; same box |
| Both at once | Shown as one gone and one new, with the likely match and the `--rename old=new` that joins them |
| Gone from the code | Named in the preview and removed by the next write, which says what it removed |
| Hand-made shape in or arrow at something removed | Stays at the same place; the arrow keeps its drawn path |
| Manifest missing, unreadable or over a limit | An error, and nothing is written. It never counts as "gone" |
| Outside `--only` or in `--exclude` | Left alone |
| Copied box | The lowest cell id is the generated one; the copy counts as yours |

**Where it is stored.** `from_mermaid` cannot be reused: it keeps positions but replaces everything else. We need a mark on each box, and one record per page listing what was generated last time (boxes, arrows, view). The record is how a deleted box is told apart from a new one.

- **`.drawio`:** `lcRepo=` in the box style, next to today's `lcKey=`. The record goes in the style of the page's default layer. draw.io keeps it: this was checked by running draw.io's own reader and writer (`mxClient.js` of jgraph/drawio `cdf72ad`) on such a file, with shapes moved and restyled, the layer locked and a second layer added.
- **Mermaid:** `%% @repo` comment lines, like today's `%% @pos` and `%% @icon`. Only changed lines are rewritten, by the existing minimal-diff code.
- **Older LinkCraft versions** drop `lcRepo` when they save a `.drawio`. `--adopt` then finds the boxes again by their names.

**Arrows** have a mark too (`lcRepo=1`, or their place in the `%% @repo arrow` line), so that one drawn by hand between the same boxes is never taken for a generated one.

**A hand-made arrow in Mermaid that loses its end** gets a small dot to end at, because Mermaid has no loose ends.

**Lost in Mermaid:** positions, sizes, bends, colours and font size survive. Label alignment, dashed borders, arrow label position and extra pages do not. **Recommendation: `.drawio` by default, Mermaid when asked.**

**Files last saved by draw.io:** rewriting them loses rich text, custom shape data and pictures. The preview warns, and writing then needs `--allow-loss`.

## 4. Commands and safety

```text
linkcraft repo <dir> --output <file.drawio|.mmd> [--write] [--allow-loss] [--adopt]
               [--detail packages|folders|modules] [--only <folder>] [--exclude <folder>] [--rename old=new]
MCP: diagram_repository { repo, path, detail?, only?, exclude?, rename?, ..., write?: false, preview_id? }
```

- **Preview is the default.** It lists by name what will be added, removed and changed, and which hand-made things lose what held them. An existing file with no marks is refused, unless you choose another name or pass `--adopt`.
- **MCP:** writing needs the `preview_id` from the preview. If the code or the diagram changed since, nothing is written and a new preview comes back.
- **`--root`:** `repo` and `path` both go through `Sandbox::resolve`. Every manifest and member folder is checked again and must be inside the repository, even without `--root`.
- **Skipped:** symlinks, hidden folders, `target`, `node_modules`, `vendor`, `dist`, and common `.gitignore` patterns through a small matcher. Patterns it does not understand are reported.
- **Limits:** 1 MB per file, 2,000 manifests, 5,000 source files, 32 folder levels. Beyond a limit it stops with a message and writes nothing.
- **Never runs anything:** no Cargo, npm, Git, build scripts or network.
- **Secrets:** only names, folders and dependency sources are read from manifests; `.env` files are never opened. Git addresses are cut to `owner/repo`, because they can contain tokens. Parse errors give the file, and for TOML the line number, not the line itself.

## 5. Work

**Files.** New: `src/repo.rs` and `src/repo/`, left out of the web build, and `src/repo_marks.rs`. Changed: `model.rs` (mark and record), `drawio.rs`, `mermaid.rs` and `mermaid/patch/`, `mcp.rs`, `Cargo.toml`, README, `docs/mcp-install.md`, `mcpb/manifest.json`.

| PR | Content | Rough size with tests |
|---|---|---|
| 1 | Read Cargo, build the graph, CLI preview only | 900 lines |
| 2 | Marks in both formats, writing and updating | 1,300 lines |
| 3 | Rust module view | 500 lines |
| 4 | MCP tool, docs, manifest | 400 lines |
| 5 | `package.json` | 350 lines |

**Tests.** Small sample repositories for each manifest feature. Rerun without changes gives a byte-identical file. One test per row of the table in section 3, in both formats. Symlinks, `--root` escapes, limits, and a fake token that must appear nowhere in the output. A property test that hand-made items survive any update. Then a manual run on the three repositories.

**Main risks**
1. **Losing manual work** (most serious): hence the preview, the marks and the tests above.
2. **Arrow drawing.** I laid out the examples with a LinkCraft build from 24 December. No boxes overlap, but in APICraft and ClipCraft several arrows share one line, so it is hard to see where each goes. Better routing is separate work; until then these two need some tidying by hand.
3. **The module scan can miss links** hidden in macros or re-exports.

## The three repositories, by hand

**APICraft: useful.** 9 packages, 1 external box, 11 arrows. The arrows between its own packages match the layer rules in its `xtask`. `xtask` stands alone, correctly.

```mermaid
flowchart TD
    subgraph apps["apps"]
        apicraft["apicraft"]
        apicraft_cli["apicraft-cli"]
    end
    subgraph crates["crates"]
        apicraft_ui_egui["apicraft-ui-egui"]
        apicraft_mcp["apicraft-mcp"]
        apicraft_engine["apicraft-engine"]
        apicraft_http["apicraft-http"]
        apicraft_script["apicraft-script"]
        apicraft_core["apicraft-core"]
    end
    xtask["xtask"]
    craft("craft (storytold/craft-libs)")
    apicraft --> apicraft_ui_egui
    apicraft_cli --> apicraft_engine
    apicraft_cli --> apicraft_mcp
    apicraft_ui_egui --> apicraft_core
    apicraft_ui_egui --> apicraft_engine
    apicraft_ui_egui --> craft
    apicraft_mcp --> apicraft_engine
    apicraft_engine --> apicraft_core
    apicraft_engine --> apicraft_http
    apicraft_engine --> apicraft_script
    apicraft_http --> apicraft_core
```

**ClipCraft: useful but simple.** 6 packages, 1 database, 9 arrows. It does not show the system clipboard or the tray, which matter in this app; you would add those by hand, and they would stay.

```mermaid
flowchart TD
    clipcraft["clipcraft"]
    subgraph crates["crates"]
        clipcraft_ui["clipcraft-ui"]
        clipcraft_storage["clipcraft-storage"]
        clipcraft_platform["clipcraft-platform"]
        clipcraft_win_v["clipcraft-win-v"]
        clipcraft_core["clipcraft-core"]
    end
    sqlite[("SQLite")]
    clipcraft --> clipcraft_core
    clipcraft --> clipcraft_platform
    clipcraft --> clipcraft_storage
    clipcraft --> clipcraft_ui
    clipcraft --> clipcraft_win_v
    clipcraft_platform --> clipcraft_core
    clipcraft_storage --> clipcraft_core
    clipcraft_ui --> clipcraft_core
    clipcraft_storage --> sqlite
```

**LinkCraft: too poor from manifests alone.** This is the whole result:

```mermaid
flowchart TD
    linkcraft_fuzz["linkcraft-fuzz"] --> linkcraft["linkcraft"]
```

With `--detail modules` it becomes useful. A quick script found 14 modules and 43 arrows, unreadable if all are drawn. Grouping the modules that depend on each other and leaving out implied arrows brings it to 10. The large group is a real finding: `model` and `drawio` cannot be separated today.

```mermaid
flowchart TD
    ui["ui"]
    subgraph loop1["use each other"]
        mcp["mcp"]
        diff["diff"]
    end
    mermaid["mermaid"]
    layout["layout"]
    templates["templates"]
    vsdx["vsdx"]
    sandbox["sandbox"]
    subgraph loop2["use each other"]
        cloud["cloud"]
        connector["connector"]
        drawio["drawio"]
        export["export"]
        model["model"]
        sequence["sequence"]
    end
    ui --> mermaid
    ui --> templates
    ui --> vsdx
    loop1 --> mermaid
    loop1 --> sandbox
    loop1 --> vsdx
    mermaid --> layout
    layout --> loop2
    templates --> loop2
    vsdx --> loop2
```
