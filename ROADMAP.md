# LinkCraft Roadmap & Architecture Audit

This document tracks the technical audit of LinkCraft v0.2.0 and the phased plan to evolve it into a full-featured, pure-Rust replacement for Microsoft Visio and draw.io suitable for contribution to the [ArtCraft (`storytold`)](https://github.com/storytold) suite.

---

## Architecture Audit (v0.2.0 Baseline)

### Strengths
- **Lean Pure-Rust Core**: ~4,850 LOC across 12 modular files (`model`, `drawio`, `export`, `ui/*`), zero Electron/webview bloat.
- **Deterministic Geometry**: Unified `Kind::outline` and `Node::anchor` shared across canvas rendering, hit testing, connector attachment, and SVG/PNG export.
- **Headless E2E Testing**: `src/ui/interactions.rs` drives real `egui::Context` frames with pointer/keyboard events off-screen, catching regressions deterministically.
- **Clean `.drawio` Core**: Handles plain and deflate+base64 compressed multi-page XML with Unicode round-trip safety.

### Gaps Identified
| Area | Current State (v0.2.0) | Target for Visio / draw.io Parity & ArtCraft |
| --- | --- | --- |
| **Connector Routing** | Simple L/Z bend between centers; cuts through intermediate shapes; no manual waypoints; end-arrow only. | Obstacle-avoiding orthogonal routing, manual waypoints (`mxPoint` round-trip), bidirectional arrows, curved/Bezier edges. |
| **`.drawio` Compatibility** | Drops nested vertices inside groups/containers (`parent` != layer); ignores `<Array as="points">` waypoints and `startArrow`. | Resolve nested parent coordinates, preserve groups/containers, round-trip waypoints & arrow styles. |
| **Visio Compatibility** | `.vsdx` unsupported. | Read/write `.vsdx` (ZIP + Visio XML `document.xml` / `page*.xml`). |
| **Stencil Library** | 12 flowchart shapes only. | Categorized stencils: Flowchart, Containers/Swimlanes, UML, ERD, Cloud/Network, BPMN, Custom stencils. |
| **Canvas & Editing** | Single layer, flat nodes, no grouping/containers. | Groups, Swimlanes/Containers, Layers panel, smart alignment guides, snap-to-object. |
| **ArtCraft Integration** | `glow` OpenGL backend, standalone binary. | Optional `wgpu` backend, cross-platform CI (Win/Mac/Linux), `craft-launcher` integration & shared theme alignment. |

---

## Phased Delivery Plan

### Phase 1 — Smart Routing, Waypoints & Real-World `.drawio` Import
- [x] **Obstacle-avoiding orthogonal routing**: Automatically route orthogonal connectors around intermediate shapes instead of crossing through them.
- [x] **Manual connector waypoints**: Support `Link::waypoints` with full `.drawio` `<Array as="points"><mxPoint .../></Array>` round-trip.
- [x] **Bidirectional arrows**: Support `start_arrow` on connectors (model, canvas, SVG/PNG export, `.drawio` `startArrow`).
- [x] **Nested `.drawio` group/container import**: Resolve relative coordinates of child cells inside draw.io groups/swimlanes instead of skipping them.

### Phase 2 — Containers, Grouping & Expanded Stencils
- [ ] First-class **Groups & Containers** (`Node::parent: Option<Id>`) with relative movement and swimlane headers.
- [ ] Categorized stencil packs: **UML Class/Sequence**, **ERD**, **Network/Architecture**, **BPMN**.
- [ ] Interactive **waypoint dragging** and **port pinning** (`exitX/exitY`, `entryX/entryY`) on canvas.
- [ ] Smart alignment/distribution guides while dragging shapes.

### Phase 3 — Visio (`.vsdx`) & Multi-Format Export
- [ ] `.vsdx` importer (ZIP archive + `visio/pages/page*.xml` shapes, labels, connectors, geometry).
- [ ] Multi-page **PDF export** and transparent-background PNG export.
- [ ] Clipboard interoperability (copy/paste across pages and SVG/PNG clipboard copy).

### Phase 4 — ArtCraft (`storytold`) Ecosystem Integration
- [ ] Evaluate & enable **`wgpu`** backend alongside `glow` for cross-platform & WASM readiness.
- [ ] Align visual tokens/theming and packaging metadata with `storytold/craft-launcher`.
- [ ] Coordinate with ArtCraft maintainers on Discord / `storytold` issues (`craft-launcher#801`, `artcraft#2334`, `wordcraft#4866`).
