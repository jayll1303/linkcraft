# Import D2 files

LinkCraft opens [D2](https://d2lang.com) files (`.d2`) as editable diagrams and
arranges the shapes itself. This page lists the part of the language it reads.

Import is one way. LinkCraft does not write D2: save the result as `.drawio`, or
export it to Mermaid or a picture.

Every line falls in one of three groups:

1. **Drawn**: it looks the same or close to it on the canvas.
2. **Left out with a note**: it only changes the look or the arrangement. The
   file opens and a note names the line and what was left out.
3. **Refused**: it changes which shapes or connections there are, so leaving it
   out would show a wrong diagram. The file does not open, and the message names
   the line and the reason.

## Drawn

| D2 | Notes |
| --- | --- |
| `# comment`, `""" block comment """`, `;` between statements, `\` at a line end | |
| `x`, `x: Label`, `x: Label { ... }`, `'quoted.name'`, `"quoted name"` | Names ignore upper and lower case, as in D2. |
| Escapes such as `\n`, `\#`, `\:` | |
| `x: \|md ... \|` and other block strings, with any fence such as `\|\|\|` | Written as plain text. Markdown, LaTeX and code are not formatted. |
| Containers: `a.b.c`, nested `{ }`, `_` for the container outside | A container is always drawn as a box with a title. |
| `x -> y`, `<-`, `--`, `<->`, longer shafts, chains `x -> y -> z: label` | Repeating a connection adds another one. |
| `(x -> y)[0].style.stroke: red`, `a.(x -> y)[0]: { ... }` | Changes a connection made earlier. |
| `label`, `shape`, `width`, `height`, `class`, `direction` of the whole file | `up` is drawn as `down` and `left` as `right`. |
| `classes: { ... }` with `class: name` or `class: [a; b]` | |
| `source-arrowhead` and `target-arrowhead`: label, `shape`, `style.filled` | |
| `style.fill`, `stroke`, `stroke-width`, `stroke-dash`, `border-radius`, `font-size`, `font-color`, `bold`, `italic` | Colours as `#rgb`, `#rrggbb` or a common CSS name. |

### Shapes

| D2 shape | Drawn as |
| --- | --- |
| `rectangle`, `square`, `package`, `image` | Process |
| `page`, `document` | Document |
| `parallelogram`, `stored_data` | Data |
| `cylinder`, `queue` | Database |
| `step` | Step |
| `callout`, `code` | Note |
| `person`, `c4-person` | Actor |
| `diamond` | Decision |
| `oval`, `circle` | Ellipse |
| `hexagon`, `cloud`, `text` | Hexagon, Cloud, Text |
| `sql_table` | Entity: a line per column. `primary_key`, `foreign_key` and `unique` become `PK`, `FK` and `UK`. A connection to a column goes to the table. |
| `class` | Class: a line per field and method |

### Arrowheads

`triangle` and `arrow` are a plain arrow, and `triangle` with `style.filled:
false` a hollow one. `diamond` is hollow, or solid with `style.filled: true`.
`cf-one`, `cf-one-required`, `cf-many` and `cf-many-required` are crow's feet,
`cross` is a cross and `none` nothing. As in D2, the shape only shows at an end
that has an arrow; a label always shows.

## Left out with a note

- `icon`, `tooltip`, `link`, `annotation`
- `near`, `top`, `left`, `grid-*`, `vertical-gap`, `horizontal-gap`, `layout`,
  and `direction` of one container
- `style.opacity`, `shadow`, `3d`, `multiple`, `double-border`, `animated`,
  `fill-pattern`, `font`, `underline`, `text-transform`
- Gradients and colour names that are not known
- `circle` and `box` arrowheads (drawn as a plain arrow)
- `vars.d2-config`
- What is inside of a column of a `sql_table` or a field of a `class`
- A connection from a shape to itself

## Refused

- Imports: `@file`, `...@file`
- Variables: `vars` other than `d2-config`, `${name}`
- Globs and filters: `*`, `**`, `&shape: ...`
- Boards: `layers`, `scenarios`, `steps`
- Removing things: `x: null`, `suspend`
- `shape: sequence_diagram`, `shape: hierarchy` and any shape not listed above
- Lists of names: `[a; b]: ...`, `[a; b] -> c`
- A property this page does not name
- More than 3,000 shapes and connections, or containers nested more than 64 deep,
  or names and labels that add up to more than 4 MB
