<p align="center">
  <img src="assets/icons/linkcraft-512.png" alt="LinkCraft icon" width="128" height="128">
</p>

<h1 align="center">LinkCraft</h1>

<p align="center">
  <strong>Lightweight, native pure-Rust <code>.drawio</code>-first &amp; AI-native diagram editor (<code>eframe</code> / <code>egui</code>).</strong>
</p>

<p align="center">
  <a href="https://jayll1303.github.io/linkcraft/"><img alt="Try LinkCraft in Browser (WASM)" src="https://img.shields.io/badge/Try%20in%20Browser-WebAssembly-14a3b8?style=for-the-badge&logo=webassembly&logoColor=white"></a>
  <a href="https://github.com/jayll1303/linkcraft/releases/latest"><img alt="Download Latest Release" src="https://img.shields.io/badge/Download-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-1d2943?style=for-the-badge"></a>
</p>

<p align="center">
  <img src="docs/screenshots/architecture.jpg" alt="LinkCraft Fluent 365 UI editing a System Architecture diagram with containers, cloud, databases, and orthogonal connectors" width="900">
</p>

LinkCraft is a fast, zero-bloat native desktop and browser diagram editor (~12K LOC pure Rust, single binary for GUI + CLI + MCP) built as a candidate contribution to the [ArtCraft](https://getartcraft.com/) (`storytold`) creative tool suite. It replaces ~300 MB Electron diagram apps with a crisp Fluent 365 native UI, **native `.drawio` XML** as its first-class format, **2-way Mermaid + hierarchical Auto-Layout**, **Live Reload for AI coding agents**, and zero-dependency Visio `.vsdx`/`.vdx` import—running locally on Linux, macOS, Windows, and in any browser via WebAssembly at **[jayll1303.github.io/linkcraft](https://jayll1303.github.io/linkcraft/)**.

## Features

- **2-Way Mermaid & Hierarchical Auto-Layout**: Paste or edit Mermaid `flowchart`/`graph` code (including `subgraph` containers) in the docked `Ctrl+M` panel (`Insert > Mermaid`), import with automatic cycle-safe hierarchical layout (`Top-Down` / `Left-Right` in `Design > Auto Layout`), or export any diagram back to Mermaid (`.mmd` / `Copy Mermaid`). Manual layout survives the round-trip: exported Mermaid keeps the original node keys plus `%% @pos` / `%% @route` comment lines, so you can drag nodes, let an AI edit the text, and re-import without losing positions (new nodes are placed beside their neighbours).
- **Mermaid ER & Class Diagrams**: Paste an `erDiagram` (entities with `PK`/`FK`/`UK` attributes and comments, crow's-foot cardinalities, dashed non-identifying relationships) or a `classDiagram` (members, `<<interface>>` annotations, inheritance, composition, aggregation, `"1" --> "*"` multiplicities, namespaces) and get an editable, laid-out diagram; it exports back to the same diagram type with the layout kept. For example `CUSTOMER ||--o{ ORDER : places` becomes two entity boxes joined by a one-to-zero-or-many crow's foot.
- **Minimal Mermaid Diffs**: Open a `.mmd` file (or import code in the `Ctrl+M` panel) and edit on the canvas; `Export > Mermaid`, `Copy Mermaid` and the MCP tools change only the lines that must change. Comments, blank lines, indentation, order, line endings and syntax LinkCraft does not draw stay byte for byte, and undo restores the original text. This holds for every diagram type, sequence diagrams included: moving a message moves its line. A cloud service is kept in a `%% @icon` comment, so it survives in the text too. An edit that cannot be written without losing such syntax is not written at all: the text stays as it was and LinkCraft says what would be lost, while the canvas keeps the edit. With **Live** on, canvas edits also appear in the code panel.
- **Code and Canvas Selection in Step**: With the `Ctrl+M` panel open, selecting shapes marks every line about them and scrolls to the first. Putting the cursor on a name, arrow, member, message, note or `subgraph`/`loop` line selects that shape, connector or group, or the nearest one on the line; comments, empty lines and unknown syntax leave the selection alone.
- **Compare Two Versions on the Canvas**: `View > Compare` picks another version of the open diagram (`.drawio`, `.mmd`, `.vsdx`, `.vdx`) and marks what changed since: added in green, changed in amber, removed in dashed red. The result is that of `linkcraft diff`, it follows your edits, and it is never saved or exported.
- **Live Reload for AI & Code Workflows**: Open any `.drawio`, `.mmd`, `.vsdx`, or `.vdx` file and watch LinkCraft auto-reload on the fly (`● Live` in the status bar, toggleable in `View > Live Reload`) whenever an external tool (Claude Code, Cursor, Codex, or `linkcraft mcp`) edits the file on disk—while safely protecting unsaved local edits with a one-click `Disk changed · Reload` prompt.
- **Fluent 365 Ribbon UI**: Clean `File`, `Home`, `Insert`, `Design`, and `View` tabs with collapsible ribbon, floating card chrome, live shape dimension readout, formatting pane, and built-in **Starter Templates** (`System Architecture`, `Approval Flowchart`, `Swimlane Process`).
- **Smart Diagramming**: 23 built-in shapes (Flowchart, Container/Swimlane, UML Class/Entity, Cloud, Document, Actor) with stencil search aliases, AutoConnect blue arrows, orthogonal routing around obstacles that keeps connectors apart, interactive waypoint dragging, bidirectional arrows, **first-class Groups & Containers** (`Ctrl+G` / `Ctrl+Shift+G` with relative child movement and drag-to-container auto-parenting), and **smart alignment & equal-spacing guides** while dragging.
- **Mermaid Sequence Diagrams**: Paste a `sequenceDiagram` with participants and actors, every message arrow (`->>`, `-->>`, `-x`, `-)`, `<<->>`, ...), self messages, `activate`/`deactivate` or `+`/`-`, notes and `loop`/`alt`/`opt`/`par`/`critical`/`break`/`rect` blocks. Top to bottom on the canvas is the order in the text: drag a message, note or block and export the new order. Shapes a sequence diagram has no word for, such as a cloud service, stay on the canvas and are left out of the text with a notice. Unchanged text restores every position; after a text edit the columns stay and the rows are laid out again. Syntax that is not supported (`autonumber`, `box`, `create`/`destroy`, `title`, links, half arrows, `@{ }` participant types) stops the import with the line number and the reason instead of being dropped.
- **D2 Import**: Open a `.d2` file and get editable shapes, containers, tables, classes and connections, arranged automatically. What only changes the look is left out with a note; syntax that would change the diagram, such as imports, variables and globs, stops the import with the line number and the reason. The supported part of the language is in [docs/d2-import.md](docs/d2-import.md).
- **PlantUML Import**: Open a `.puml` file (also `.plantuml`, `.pu`, `.iuml`, `.wsd`) with a sequence, class, object, component, deployment or use case diagram and get editable shapes, arranged automatically. The same rule holds: what only changes the look is left out with a note, and `!include`, other preprocessor lines and other diagram types stop the import with the line number and the reason. The supported part of the language is in [docs/plantuml-import.md](docs/plantuml-import.md).
- **Native Desktop + Browser (WebAssembly)**: Compiles to `wasm32-unknown-unknown` via Trunk (~4.8 MB) with full client-side `.drawio`/`.vsdx`/`.vdx`/`.mmd` file opening and `.drawio`/Mermaid/SVG/PNG/PDF downloads—no backend server required.
- **Multi-Page & Clipboard Interop**: Multi-page `.drawio` documents, cross-page copy/paste preserving container hierarchy, `.drawio` XML system clipboard interop, plus `Copy SVG`, `Copy PNG`, and `Copy Mermaid`.
- **Native `.drawio` + Visio `.vsdx` & Legacy `.vdx` Import**: Opens plain and compressed `.drawio` files (including nested groups, relative container children, and waypoints) as well as Microsoft Visio `.vsdx` (2013+) and legacy `.vdx` (2003–2010 XML) drawings; saves clean `.drawio` XML.
- **Cloud Services**: Search 1,184 AWS, Azure and Google Cloud services in the Shapes pane, or name one in the MCP `icon` field. LinkCraft draws a tile with the service's initials; draw.io shows the official icon for the same file. The vendors' icons are not bundled because their terms do not allow it ([details](docs/icon-licences.md)).
- **Real-World draw.io Files**: Files made in draw.io keep their look: text alignment, spacing and label position, swim lanes, fixed connector ends and connectors attached to nothing, elbow and right-angled routes, hidden fills and borders, opacity, corner radius, turned shapes, tables and labels filled from shape data. Checked against draw.io's own pictures of the files in `tests/drawio-files/`.
- **Multi-Format Export (Zero OS-Font Dependency)**: Export to SVG, 2x PNG, PDF 1.4, or Mermaid (`.mmd`) with automatic embedded font fallback for headless environments.
- **AI-Native CLI & MCP Server (`linkcraft mcp`)**: Zero-dependency JSON-RPC 2.0 MCP server with 14 tools (`inspect_diagram`, `create_diagram`, `add_nodes`, `add_links`, `update_node`, `group_nodes`, `delete_items`, `export_diagram`, `from_mermaid`, `to_mermaid`, `auto_layout`, `validate_diagram`, `diff_diagrams`, `diagram_repository`) plus `linkcraft inspect`, `linkcraft export`, `linkcraft layout`, `linkcraft diff`, and `linkcraft repo`.
- **Repository Diagrams**: `linkcraft repo` and the MCP tool `diagram_repository` draw the packages of a repository, or the modules of one Rust package, and what depends on what. Run it again after the code changed: new parts are added, parts that are gone are named and removed, and your own shapes, positions, texts and colours stay ([details](docs/repository-diagram.md)).
- **Headless E2E UI Tests**: Deterministic input-driven editor tests running off-screen.
- **Fuzzed, Property-Tested Parsers**: Mermaid, D2, PlantUML, `.drawio`, `.vsdx`/`.vdx` and MCP JSON-RPC parsers are fuzzed weekly with `cargo fuzz` (`fuzz/`), and `proptest` round-trip properties check that encode/decode and auto-layout keep nodes, links, nesting and positions intact.

<p align="center">
  <img src="docs/screenshots/mermaid.jpg" alt="LinkCraft 2-way Mermaid Code to Diagram panel with Auto-Layout and Live Reload indicator" width="900">
</p>

<p align="center">
  <img src="docs/screenshots/flowchart.jpg" alt="LinkCraft editing an Approval Flowchart with decision branching and rework loop" width="900">
</p>

## Use with AI agents

[![LinkCraft MCP server](https://mcprush.com/badge/linkcraft-mcp/card.svg)](https://mcprush.com/to/linkcraft-mcp?ref=badge)

LinkCraft ships an MCP server in the same binary. Point your agent at it and confine it to the project folder with `--root`:

```bash
claude mcp add linkcraft -- linkcraft mcp --root .
```

Claude Desktop (`claude_desktop_config.json`) or Cursor (`.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "linkcraft": { "command": "linkcraft", "args": ["mcp", "--root", "/path/to/project"] }
  }
}
```

Codex (`~/.codex/config.toml`):

```toml
[mcp_servers.linkcraft]
command = "linkcraft"
args = ["mcp", "--root", "/path/to/project"]
```

Claude Desktop users can instead double-click the `linkcraft-<os>-<arch>.mcpb` bundle attached to each release. Then ask, for example: *"Draw this repo's architecture with `diagram_repository` into `docs/architecture.drawio`."* More clients, the sandbox rules and registry details: [docs/mcp-install.md](docs/mcp-install.md).

<p align="center">
  <img src="docs/screenshots/ai-demo.gif" alt="MCP tool calls draw, extend, group and validate a checkout diagram while the open LinkCraft editor live-reloads each change" width="900">
</p>

## Review diagrams in pull requests

`linkcraft diff old.drawio new.drawio --png diff.png` lists the nodes and links that were added, removed or changed and draws them in green, amber and dashed red. The bundled GitHub Action posts that summary as one comment on every PR that touches a `.drawio`, `.mmd`, `.vsdx` or `.vdx` file:

```yaml
permissions: { contents: read, pull-requests: write }
steps:
  - uses: actions/checkout@v4
  - uses: jayll1303/linkcraft@main
```

<p align="center">
  <img src="docs/screenshots/diagram-diff.svg" alt="Rendered diagram diff with added nodes in green, changed in amber and removed dashed in red" width="700">
</p>

Details, inputs and the matching rules: [docs/diagram-diff-action.md](docs/diagram-diff-action.md).

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Pointer, text, and connector tools |
| `V` / `T` / `C` / `H` | Pointer, text, connector, and pan tools |
| `F2` / `F3` | Edit selected label / toggle formatting pane |
| `Ctrl+G` / `Ctrl+Shift+G` | Group into container / ungroup or detach |
| `Ctrl+M` | Open Mermaid Code ↔ Diagram modal |
| `Ctrl+B` | Toggle bold on selected shapes |
| `Ctrl+F1` / `F1` | Collapse ribbon / show shortcut help |
| `Space+drag` / Wheel / `F` | Pan, zoom at pointer, or fit page |
| `Arrow` / `Shift+Arrow` | Move selection by 1 or 10 units |
| `Alt+drag` | Bypass grid and smart-guide snapping |
| `Ctrl+D` / `Delete` | Duplicate or delete selection |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+N` / `Ctrl+O` | New diagram / open file |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / save as |
| `Ctrl+E` / `Ctrl+Shift+E` | Export current page as SVG or PNG (2x) |

## CLI & MCP Server

```bash
# Inspect any .drawio, .vsdx, .vdx, or .mmd file as structured JSON
linkcraft inspect workflow.drawio

# Export to SVG, 2x PNG, PDF, Mermaid (.mmd), or convert .vsdx/.vdx/.mmd -> .drawio
linkcraft export diagram.vdx diagram.drawio
linkcraft export workflow.drawio output.pdf --page "Page 1"
linkcraft export workflow.drawio workflow.mmd

# Apply hierarchical auto-layout (td = top-down, lr = left-right)
linkcraft layout messy.drawio clean.drawio --direction lr

# Compare two versions of a diagram (exit code 0 even when they differ)
linkcraft diff old.drawio new.drawio --svg diff.svg --markdown

# Draw the architecture of a repository, or update its diagram
# (without --write only the change is shown)
linkcraft repo . --output docs/architecture.drawio --write

# Start the MCP JSON-RPC 2.0 server over stdio for AI agents (14 tools);
# --root (repeatable) confines every tool path to the given folder(s)
linkcraft mcp --root .
```

## Build & Test

Requires a stable Rust toolchain (`unsafe_code = "forbid"`):

```bash
cargo build --release --locked
cargo run --release --locked
cargo test --release --locked -- --test-threads=1
cargo clippy --release --locked --all-targets -- -D warnings
cargo fmt --all -- --check

# WebAssembly (browser) build
rustup target add wasm32-unknown-unknown
trunk build --release

# Optional wgpu GPU backend
cargo check --no-default-features --features wgpu
LINKCRAFT_RENDERER=wgpu cargo run --features wgpu
```

## Source Map

| Path | Responsibility |
| --- | --- |
| `src/model.rs` | Shapes, connectors, containers/groups, geometry |
| `src/routing.rs` | Paths of all right-angled connectors of a page together: around boxes and titles, side by side, separate connection points |
| `src/drawio.rs` | `.drawio` XML encoding and decoding (plain, compressed, containers, waypoints) |
| `src/drawio/html.rs` | Text, size and colour of draw.io's rich labels |
| `src/cloud.rs` | AWS, Azure and Google Cloud services: search, draw.io ids and tiles |
| `src/connector.rs` | Paths of connectors with fixed or free ends, and draw.io's connector corners |
| `src/vsdx.rs` | Zero-dependency Microsoft Visio `.vsdx` (2013+) and legacy `.vdx` (2003–2010 XML) importer |
| `src/layout.rs` | Deterministic hierarchical Auto-Layout (`TopDown`/`LeftRight`) and diagram validator |
| `src/mermaid.rs` | Two-way Mermaid `flowchart`/`graph` + `subgraph` parser and serializer; dispatches `erDiagram` to `src/mermaid/er.rs`, `classDiagram` to `src/mermaid/class.rs` and `sequenceDiagram` to `src/mermaid/sequence.rs` |
| `src/sequence.rs` | Sequence diagram geometry: reading order, message paths, and auto-layout |
| `src/mermaid/source_map.rs`, `src/mermaid/patch.rs` | Which bytes of a Mermaid text belong to which shape, and the writer that patches canvas edits into that text |
| `src/templates.rs` | Built-in starter diagram templates (`System Architecture`, `Approval Flowchart`, `Swimlane Process`) |
| `src/export.rs` | SVG, 2x PNG, and PDF 1.4 export with embedded font fallback |
| `src/diff.rs` | Diagram diff (`linkcraft diff`, `diff_diagrams`) and its SVG overlay |
| `src/text_import.rs`, `src/d2.rs`, `src/plantuml.rs` | One-way import of D2 and PlantUML text |
| `src/mcp.rs` | Zero-dependency CLI and 14-tool MCP JSON-RPC 2.0 server |
| `src/repo.rs`, `src/repo/` | Reads the manifests of a repository and brings its diagram up to date (`linkcraft repo`, `diagram_repository`) |
| `src/repo_marks.rs` | The record of what was generated, kept in the diagram file |
| `src/sandbox.rs` | `linkcraft mcp --root` folder sandbox (canonical paths, symlink-aware) |
| `mcpb/manifest.json`, `server.json` | MCP Bundle manifest and MCP Registry entry |
| `src/ui.rs` | Document state, undo/redo, clipboard interop, shortcuts, and file I/O |
| `src/ui/platform.rs` | Desktop (`rfd`/OS) and WebAssembly (`web-sys`) platform bridge |
| `src/ui/compare.rs` | Marks of a comparison with another version, on the canvas |
| `src/ui/ribbon.rs` | Ribbon tabs and commands |
| `src/ui/panels.rs` | Shape stencils, formatting pane, inline label editor, and Mermaid modal |
| `src/ui/mermaid_sync.rs` | Keeps each page's Mermaid text in step with canvas edits and undo |
| `src/ui/mermaid_select.rs` | Marks the code of selected shapes and selects the shape under the text cursor |
| `src/ui/canvas.rs` | Canvas gestures, AutoConnect, smart guides, container drop, and rendering |
| `src/ui/paper.rs` | Page sheet, rulers, and grid |
| `src/ui/widgets.rs` | Embedded icon, fonts, custom icons, and shared UI controls |
| `src/ui/interactions.rs` | Headless end-to-end UI interaction tests |
| `packaging/com.artcraft.linkcraft.desktop` | Linux desktop integration metadata (`com.artcraft.linkcraft`) |

## Roadmap & ArtCraft Alignment

See [ROADMAP.md](ROADMAP.md) for the architecture audit and phased plan toward full Visio/draw.io parity and ArtCraft (`storytold`) integration.

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

at your option, matching the licensing standard of the [ArtCraft (`storytold`)](https://github.com/storytold) ecosystem.
