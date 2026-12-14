# LinkCraft

**Native, local-first diagram & flowchart editor written in pure Rust (`eframe` / `egui`).**

LinkCraft is designed as an open-source replacement for Microsoft Visio and draw.io, built as a candidate contribution to the [ArtCraft](https://getartcraft.com/) (`storytold`) creative tool suite. It runs completely locally with zero Electron/webview overhead, no account requirement, and native `.drawio` compatibility.

## Features

- **Visio-style Ribbon UI**: `File`, `Home`, `Insert`, `Design`, and `View` tabs with collapsible ribbon and formatting pane.
- **Smart Diagramming**: 17 built-in shapes (Flowchart, Container/Swimlane, UML Class/Entity, Cloud, Document, Actor) with stencil search aliases (e.g. `"diamond"`, `"cyl"`, `"cloud"`, `"swimlane"`, `"uml"`), AutoConnect blue arrows, obstacle-avoiding orthogonal routing, interactive waypoint dragging, bidirectional arrows, snap-to-grid, rulers, multi-select, and alignment tools.
- **Multi-Page Documents**: Create, rename, and switch between diagram pages inside a single `.drawio` file.
- **Native `.drawio` + Visio `.vsdx` Import**: Opens plain and compressed `.drawio` files (including nested groups and waypoints) as well as Microsoft Visio `.vsdx` diagrams; saves clean `.drawio` XML.
- **Vector & Raster Export**: Export the active page to SVG or 2x PNG without UI chrome.
- **Headless E2E UI Tests**: Deterministic input-driven editor tests running off-screen.

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Pointer, text, and connector tools |
| `V` / `T` / `C` / `H` | Pointer, text, connector, and pan tools |
| `F2` / `F3` | Edit selected label / toggle formatting pane |
| `Ctrl+B` | Toggle bold on selected shapes |
| `Ctrl+F1` / `F1` | Collapse ribbon / show shortcut help |
| `Space+drag` / Wheel / `F` | Pan, zoom at pointer, or fit page |
| `Arrow` / `Shift+Arrow` | Move selection by 1 or 10 units |
| `Ctrl+D` / `Delete` | Duplicate or delete selection |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+N` / `Ctrl+O` | New diagram / open file |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / save as |
| `Ctrl+E` / `Ctrl+Shift+E` | Export current page as SVG or PNG (2x) |

## Build & Test

Requires a stable Rust toolchain:

```bash
cargo build --release --locked
cargo run --release --locked
cargo test --release --locked -- --test-threads=1
cargo clippy --release --locked --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Source Map

| Path | Responsibility |
| --- | --- |
| `src/model.rs` | Shapes, connectors, geometry, routing, and demo sheet |
| `src/drawio.rs` | `.drawio` XML encoding and decoding (plain, compressed, nested groups, waypoints) |
| `src/vsdx.rs` | Lean pure-Rust Microsoft Visio `.vsdx` archive importer |
| `src/export.rs` | SVG and 2x PNG export |
| `src/ui.rs` | Document state, undo/redo, shortcuts, and file I/O |
| `src/ui/ribbon.rs` | Ribbon tabs and commands |
| `src/ui/panels.rs` | Shape stencils, formatting pane, and inline label editor |
| `src/ui/canvas.rs` | Canvas gestures, AutoConnect, hit testing, and rendering |
| `src/ui/paper.rs` | Page sheet, rulers, and grid |
| `src/ui/widgets.rs` | Fonts, custom icons, and shared UI controls |
| `src/ui/interactions.rs` | Headless end-to-end UI interaction tests |

## Roadmap & ArtCraft Alignment

See [ROADMAP.md](ROADMAP.md) for the architecture audit and phased plan toward full Visio/draw.io parity and ArtCraft (`storytold`) integration.

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

at your option, matching the licensing standard of the [ArtCraft (`storytold`)](https://github.com/storytold) ecosystem.
