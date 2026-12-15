<p align="center">
  <img src="assets/icons/linkcraft-512.png" alt="LinkCraft icon" width="128" height="128">
</p>

<h1 align="center">LinkCraft</h1>

<p align="center">
  <strong>Native, local-first diagram &amp; flowchart editor written in pure Rust (<code>eframe</code> / <code>egui</code>).</strong>
</p>

<p align="center">
  <a href="https://jayll1303.github.io/linkcraft/"><img alt="Try LinkCraft in Browser (WASM)" src="https://img.shields.io/badge/Try%20in%20Browser-WebAssembly-14a3b8?style=for-the-badge&logo=webassembly&logoColor=white"></a>
  <a href="https://github.com/jayll1303/linkcraft/releases/latest"><img alt="Download Latest Release" src="https://img.shields.io/badge/Download-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-1d2943?style=for-the-badge"></a>
</p>

<p align="center">
  <img src="docs/screenshots/architecture.jpg" alt="LinkCraft editing a System Architecture diagram with containers, cloud, databases, and orthogonal connectors" width="900">
</p>

LinkCraft is designed as an open-source replacement for Microsoft Visio and draw.io, built as a candidate contribution to the [ArtCraft](https://getartcraft.com/) (`storytold`) creative tool suite. It runs natively on Linux, macOS, and Windows—and directly in your browser via WebAssembly at **[jayll1303.github.io/linkcraft](https://jayll1303.github.io/linkcraft/)**—with zero Electron/webview overhead, no account requirement, and native `.drawio` compatibility.

## Features

- **Visio-style Ribbon UI**: `File`, `Home`, `Insert`, `Design`, and `View` tabs with collapsible ribbon, formatting pane, and built-in **Starter Templates** (`System Architecture`, `Approval Flowchart`, `Swimlane Process`).
- **Smart Diagramming**: 17 built-in shapes (Flowchart, Container/Swimlane, UML Class/Entity, Cloud, Document, Actor) with stencil search aliases, AutoConnect blue arrows, obstacle-avoiding orthogonal routing, interactive waypoint dragging, bidirectional arrows, **first-class Groups & Containers** (`Ctrl+G` / `Ctrl+Shift+G` with relative child movement and drag-to-container auto-parenting), and **smart alignment & equal-spacing guides** while dragging.
- **Native Desktop + Browser (WebAssembly)**: Compiles to `wasm32-unknown-unknown` via Trunk with full client-side `.drawio`/`.vsdx`/`.vdx`/`.mmd` file opening and `.drawio`/Mermaid/SVG/PNG/PDF downloads—no backend server required.
- **2-Way Mermaid & Hierarchical Auto-Layout**: Paste or edit Mermaid `flowchart`/`graph` code (including `subgraph` containers) via `Ctrl+M` (`Insert > Mermaid`), import with automatic cycle-safe hierarchical layout (`Top-Down` / `Left-Right` in `Design > Auto Layout`), or export any diagram back to Mermaid (`.mmd` / `Copy Mermaid`).
- **Multi-Page & Clipboard Interop**: Multi-page `.drawio` documents, cross-page copy/paste preserving container hierarchy, `.drawio` XML system clipboard interop, plus `Copy SVG`, `Copy PNG`, and `Copy Mermaid`.
- **Native `.drawio` + Visio `.vsdx` & Legacy `.vdx` Import**: Opens plain and compressed `.drawio` files (including nested groups, relative container children, and waypoints) as well as Microsoft Visio `.vsdx` (2013+) and legacy `.vdx` (2003–2010 XML) drawings; saves clean `.drawio` XML.
- **Multi-Format Export (Zero OS-Font Dependency)**: Export to SVG, 2x PNG, PDF 1.4, or Mermaid (`.mmd`) with automatic embedded font fallback for headless environments.
- **AI-Native CLI & MCP Server (`linkcraft mcp`)**: Zero-dependency JSON-RPC 2.0 MCP server with 12 tools (`inspect_diagram`, `create_diagram`, `add_nodes`, `add_links`, `update_node`, `group_nodes`, `delete_items`, `export_diagram`, `from_mermaid`, `to_mermaid`, `auto_layout`, `validate_diagram`) plus `linkcraft inspect`, `linkcraft export`, and `linkcraft layout`.
- **Headless E2E UI Tests**: Deterministic input-driven editor tests running off-screen.

<p align="center">
  <img src="docs/screenshots/flowchart.jpg" alt="LinkCraft editing an Approval Flowchart with decision branching and rework loop" width="900">
</p>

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

# Start the MCP JSON-RPC 2.0 server over stdio for AI agents (12 tools)
linkcraft mcp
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
| `src/model.rs` | Shapes, connectors, containers/groups, geometry, obstacle-aware routing |
| `src/drawio.rs` | `.drawio` XML encoding and decoding (plain, compressed, containers, waypoints) |
| `src/vsdx.rs` | Zero-dependency Microsoft Visio `.vsdx` (2013+) and legacy `.vdx` (2003–2010 XML) importer |
| `src/layout.rs` | Deterministic hierarchical Auto-Layout (`TopDown`/`LeftRight`) and diagram validator |
| `src/mermaid.rs` | Two-way Mermaid `flowchart`/`graph` + `subgraph` parser and serializer |
| `src/templates.rs` | Built-in starter diagram templates (`System Architecture`, `Approval Flowchart`, `Swimlane Process`) |
| `src/export.rs` | SVG, 2x PNG, and PDF 1.4 export with embedded font fallback |
| `src/mcp.rs` | Zero-dependency CLI and 12-tool MCP JSON-RPC 2.0 server |
| `src/ui.rs` | Document state, undo/redo, clipboard interop, shortcuts, and file I/O |
| `src/ui/platform.rs` | Desktop (`rfd`/OS) and WebAssembly (`web-sys`) platform bridge |
| `src/ui/ribbon.rs` | Ribbon tabs and commands |
| `src/ui/panels.rs` | Shape stencils, formatting pane, inline label editor, and Mermaid modal |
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
