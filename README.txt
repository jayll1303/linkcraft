LinkCraft 0.2.0
Desktop flowchart editor for Windows x64

LinkCraft is an independent prototype for a possible ArtCraft contribution.
It runs locally and uses Rust, eframe and egui. The demonstration is an
editable diagram. The app has no account, network service or launcher dependency.

GET STARTED

Run LinkCraft-0.2.0.exe. To start with an empty drawing, choose File > New
diagram. To open a supported file, choose File > Open, drop it into the
window or pass its path as the first command-line argument.

Drag a shape from Shapes, or click one to place it in an open area. Type
"diamond" in Search shapes to find Decision. Select a shape to see its
connection points. Click a blue triangle to create a connected Process
in that direction. Drag a blue dot to another shape to attach a connector.

Double-click a shape or connector to change its label. Press Enter to finish,
Shift+Enter to insert a line break, or Esc to cancel. The Home tab changes
the font, shape colors and stacking order. Select multiple shapes with
Shift+click or drag a box around them, then use Home > Align.

Use Insert to add a page or a shape. Double-click a page tab for page
properties. Design changes colors or connectors across the current page.
View controls rulers, grid, snapping, AutoConnect and the side panes.
The ruler uses drawing units of 50 coordinate points per division.

KEYBOARD

Ctrl+1 / Ctrl+2 / Ctrl+3    Pointer, text and connector tools
V / T / C / H               Pointer, text, connector and pan tools
F2 / F3                     Edit a label or show the formatting pane
Ctrl+B                      Toggle bold on selected shapes
Ctrl+F1 / F1                Collapse the ribbon or show shortcut help
Space+drag / wheel / F      Pan, zoom at pointer or fit the page
Arrow keys / Shift+arrows   Move by 1 or 10 points
Ctrl+D / Delete             Duplicate shapes or delete the selection
Ctrl+Z / Ctrl+Y             Undo or redo
Ctrl+N / Ctrl+O             New diagram or open a file
Ctrl+S / Ctrl+Shift+S       Save or save as
Ctrl+E / Ctrl+Shift+E       Export current page as SVG or PNG at 2x

FILES AND LIMITS

Save an editable .drawio document to keep the pages together. The importer
supports basic shapes, text and connected arrows in plain or compressed
draw.io files. External diagrams open as copies. Use a new filename when
saving a copy. Groups, embedded images, custom shapes, some styles and
manual connector routes can be simplified or lost. Automatic connectors
can cross other objects in dense drawings. Export writes the current
drawing content without the interface, page grid or rulers.

The interface follows familiar ribbon conventions. Visio .vsd and .vsdx
files are unsupported. The executable is unsigned. No distribution
license has been selected for this prototype.

BUILD AND TEST

Extract the source archive and open a terminal in the linkcraft directory.
Use a stable Rust toolchain with a native linker. This release was tested
with Rust 1.95.0 on x86_64-pc-windows-gnu. Windows systems with the MSVC
toolchain need the matching C++ build tools. Cargo fetches dependencies
during the first build. Keep Cargo.lock alongside Cargo.toml.

  cargo build --release --locked
  cargo run --release --locked
  cargo test --release --locked -- --test-threads=1
  cargo clippy --release --locked --all-targets -- -D warnings
  cargo fmt --all -- --check

The default Windows binary is target/release/linkcraft.exe. PNG export
uses an installed Segoe UI, Arial or DejaVu Sans font. The interaction
tests feed pointer and keyboard events into the editor off screen.

SOURCE MAP

  src/model.rs             Shapes, connectors, geometry and example
  src/drawio.rs            Diagram file reading and writing
  src/export.rs            SVG and PNG
  src/ui.rs                Document state, undo, shortcuts and file commands
  src/ui/ribbon.rs         Tabs and commands
  src/ui/panels.rs         Shape stencils, formatting and inline labels
  src/ui/canvas.rs         Editing gestures, AutoConnect and drawing
  src/ui/paper.rs          Page, rulers and grid
  src/ui/widgets.rs        Fonts, icons and common controls
  src/ui/interactions.rs   End-to-end editor input tests
