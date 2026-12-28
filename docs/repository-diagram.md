# Architecture diagram of a repository

```bash
linkcraft repo . --output docs/architecture.drawio          # show what would be drawn
linkcraft repo . --output docs/architecture.drawio --write  # save it
```

Run the same command again after the code changed. The output can be a
`.drawio` or a `.mmd` file. Without `--output` the command only lists what it
found.

## What is drawn

- **Boxes:** the packages of the repository: Rust packages from `Cargo.toml`, and
  JavaScript and TypeScript packages from `package.json`. A `package.json` that
  only holds a workspace together gets no box.
- **Groups:** folders with two or more packages.
- **Arrows:** a package depends on another one. Dev and build dependencies are
  not drawn. JavaScript packages find each other by name when they are in the same
  npm, Yarn or pnpm workspace.
- **Outside the repository:** databases and queues that a known client library
  belongs to, and packages from another Git repository. Other libraries are only
  counted.

`--detail` chooses what a new diagram has a box for:

| Value | Boxes |
| --- | --- |
| `packages` | One for each package. The default |
| `folders` | One for each folder. The default above 40 packages |
| `modules` | The top-level modules of one Rust package. Choose it with `--only <folder>` if there are several |

The arrows between modules come from the text of the code, so uses through
macros and re-exports can be missing. Modules that all need each other are drawn
as one group, and arrows that follow from others are left out.

`--only <folder>` and `--exclude <folder>` choose a part of the repository. The
diagram remembers the detail and the part. `--only .` goes back to everything.

## What an update does

- New packages and arrows are added near what they belong to. A box that
  was there only moves when its package belongs to another group now.
- Bends you made in an arrow stay, also when one of its boxes moves to another
  group. They may no longer fit then, so the preview names each such arrow for you
  to check. To let LinkCraft choose the way again, right-click the arrow and choose
  *Reset Waypoints*.
- What is gone from the code is removed from the diagram. The preview lists every
  such box and arrow by name, and `--write` says what it removed.
- Only what LinkCraft generated can be removed. Shapes, arrows and notes you drew
  stay in place, also when they were inside or attached to something removed. An
  arrow that loses its end keeps its line; in Mermaid it ends at a small dot.
- Your positions, sizes, colours and texts of generated boxes stay. A generated
  box you delete stays deleted.
- A package that was moved or renamed keeps its box. If both happened at once, the
  preview says so and names the option to use: `--rename old=new`.
- Boxes outside `--only`/`--exclude` are left alone.
- If something cannot be read, is too large, or is missing although its folder
  still has files, the command stops with an error and writes nothing.

LinkCraft keeps this information in the file: in the styles of a `.drawio` file
and in `%% @repo` lines of a Mermaid file. If another program removed it,
`--adopt` finds the boxes by their names.

A `.drawio` file last saved by draw.io can have rich text, pictures and shape
data that LinkCraft cannot keep. Such a file is only written with `--allow-loss`.

## From an AI agent

The MCP tool `diagram_repository` does the same. The first call returns the
change and a `preview_id`. A second call with `write: true` and that
`preview_id` saves it; if the code or the file changed in between, nothing is
saved and a new preview comes back. `--root` confines both the repository and the
output file ([sandbox rules](mcp-install.md#folder-sandbox---root)).

## What is read

Only package manifests and, for `modules`, the Rust files of that package. No
code of the repository and no build tool is run, and no network is used. Links,
hidden folders, `target`, `node_modules`, `vendor`, `dist` and what `.gitignore`
names are passed over. A diagram file that names a folder outside the repository,
or one that is now reached through a link, is refused. Addresses of Git repositories are written without user
names, passwords or tokens.

Limits: 1 MB for a file, 2,000 packages, 5,000 Rust files, 200,000 files and
folders, 32 folders deep, and 3,000 boxes and arrows in the diagram.
