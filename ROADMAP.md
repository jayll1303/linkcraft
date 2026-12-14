# LinkCraft Roadmap & Architecture Audit

This document tracks the technical positioning of LinkCraft and its phased plan to become the **fastest, cleanest native Rust replacement for draw.io Desktop** (with Visio `.vsdx` import and AI/MCP workflows), aligned for contribution to the [ArtCraft (`storytold`)](https://github.com/storytold) ecosystem.

## Positioning Strategy (Lean & Differentiated)

- **Native `.drawio` First**: While sibling Rust projects (`Tarahi`, `DiaCraft`, `MisterDiagram`) focus heavily on full Visio ShapeSheet parity, LinkCraft differentiates by delivering a **zero-bloat, native `egui` `.drawio` editor** with Visio-familiar Ribbon UX and clean `.vsdx` import.
- **Zero-Bloat Pure Rust Core**: Keep dependencies minimal (no Electron, no heavy runtime), fast cold builds, and deterministic headless UI E2E tests.

---

## Architecture Audit (v0.2.0 Baseline)

### Strengths
- **Lean Pure-Rust Core**: Modular codebase (`model`, `drawio`, `vsdx`, `export`, `ui/*`), zero Electron/webview bloat.
- **Deterministic Geometry**: Unified `Kind::outline` and `Node::anchor` shared across canvas rendering, hit testing, connector attachment, and SVG/PNG export.
- **Headless E2E Testing**: `src/ui/interactions.rs` drives real `egui::Context` frames with pointer/keyboard events off-screen, catching regressions deterministically.
- **Native `.drawio` + `.vsdx` Core**: Handles plain/compressed multi-page `.drawio` XML with nested group coordinate resolution, plus zero-dependency `.vsdx` (ZIP + Visio XML) import.

---

## Phased Delivery Plan

### Phase 1 — Smart Routing, Waypoints & Real-World `.drawio` Import
- [x] **Obstacle-avoiding orthogonal routing**: Automatically route orthogonal connectors around intermediate shapes instead of crossing through them.
- [x] **Manual connector waypoints**: Support `Link::waypoints` with full `.drawio` `<Array as="points"><mxPoint .../></Array>` round-trip.
- [x] **Bidirectional arrows**: Support `start_arrow` on connectors (model, canvas, SVG/PNG export, `.drawio` `startArrow`).
- [x] **Nested `.drawio` group/container import**: Resolve relative coordinates of child cells inside draw.io groups/swimlanes instead of skipping them.

### Phase 2 — Expanded Stencils, Interactive Waypoints & `.vsdx` Import
- [x] **Expanded `.drawio` stencils**: Added `Container` (swimlane), `Class / Entity` (UML/ERD), `Cloud`, `Document`, and `Actor` with full `.drawio` round-trip and search aliases.
- [x] **Interactive canvas waypoint dragging**: Drag any selected connector segment midpoint to insert bends, drag existing waypoints, and one-click `Reset route` in Formatting pane.
- [x] **Lean pure-Rust `.vsdx` importer**: Open Microsoft Visio `.vsdx` archives directly in `File > Open` (pages, shapes, colors, labels, glued connectors, arrows) with zero new dependencies.
- [x] **First-class Groups & Containers** (`Node::parent: Option<Id>`): `Ctrl+G` / `Ctrl+Shift+G` grouping/ungrouping, relative child movement, drag-to-container auto-parenting/detaching, container-aware routing, and `.drawio` relative-coordinate round-trip.
- [x] **Smart alignment & distribution guides**: Live edge/center snap guides and equal-spacing dimension indicators while dragging shapes (bypass with `Alt`).

### Phase 3 — CLI, MCP Server & Multi-Format Export
- [x] **CLI & MCP Server (`linkcraft mcp`)**: Zero-dependency JSON-RPC 2.0 MCP server (`inspect_diagram`, `create_diagram`, `add_nodes`, `add_links`, `update_node`, `group_nodes`, `delete_items`, `export_diagram`) plus `linkcraft inspect` / `linkcraft export` CLI subcommands.
- [x] **Embedded OFL fonts & PDF export**: Automatic embedded font fallback from `egui::FontDefinitions` for zero-OS-font headless rendering, plus zero-dependency PDF 1.4 export in GUI (`File > Export PDF…`, `Export > PDF document`), CLI (`linkcraft export`), and MCP (`export_diagram`).
- [x] **Clipboard interoperability**: Cross-page copy/paste (preserving container hierarchy and exact coordinates across pages), system `.drawio` XML clipboard copy/paste, and `Copy SVG` / `Copy PNG` actions in Export menu.

### Phase 4 — ArtCraft (`storytold`) Ecosystem Integration
- [x] **Optional `wgpu` backend alongside `glow`**: Added Cargo `[features]` (`default = ["glow"]`, `wgpu = ["eframe/wgpu"]`) and runtime `LINKCRAFT_RENDERER=wgpu` selection for cross-platform & WASM readiness.
- [x] **ArtCraft (`storytold/craft-launcher`) alignment**: Enabled `[lints.rust] unsafe_code = "forbid"`, added `[package.metadata.artcraft]` (`com.artcraft.linkcraft`, MIME types, MCP command), added `packaging/com.artcraft.linkcraft.desktop`, and achieved 0 warnings under `cargo clippy --all-targets -- -D warnings`.
- [ ] Coordinate with ArtCraft maintainers on Discord / `storytold` issues (`craft-launcher#801`, `artcraft#2334`, `wordcraft#4866`).
