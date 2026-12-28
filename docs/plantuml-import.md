# Import PlantUML files

LinkCraft opens [PlantUML](https://plantuml.com) files (`.puml`, `.plantuml`,
`.pu`, `.iuml`, `.wsd`) as editable diagrams and arranges the shapes itself.
This page lists the part of the language it reads.

Import is one way. LinkCraft does not write PlantUML: save the result as
`.drawio`, or export it to Mermaid or a picture.

Every line falls in one of three groups:

1. **Drawn**: it looks the same or close to it on the canvas.
2. **Left out with a note**: it only changes the look or the arrangement. The
   file opens and a note names the line and what was left out.
3. **Refused**: it changes which shapes or connections there are, so leaving it
   out would show a wrong diagram. The file does not open, and the message names
   the line and the reason.

## Which diagrams

- **Sequence diagrams**
- **Class and object diagrams**
- **Component, deployment and use case diagrams**

PlantUML has no line that names the type, so LinkCraft decides as PlantUML does:
a text that reads as a sequence diagram is one, and anything else is made of
classes or components. `A -> B` alone is a sequence diagram. In a class diagram
`Title --> A` and `Title : text` are about a class with that name, as in PlantUML.

`@startuml` and `@enduml` may be missing. Text outside of them is ignored.

## Drawn in every diagram

| PlantUML | Notes |
| --- | --- |
| `' comment`, `/' block comment '/`, `\` at a line end | |
| `title Text`, `title` ... `end title` | The name of the page. |
| `\n`, `<br>`, `<U+0041>` in a text | |
| `**bold**`, `<b>`, `<color:red>`, `<size:18>` and similar | The marks are taken off, the text stays. |
| `#red`, `#FF0000`, `#F00` after a shape | Colours as `#rgb`, `#rrggbb` or a common CSS name. |

## Drawn in sequence diagrams

| PlantUML | Drawn as |
| --- | --- |
| `participant`, `boundary`, `control`, `entity`, `database`, `collections`, `queue` | Participant |
| `actor` | Participant drawn as a person |
| `participant "Long name" as A`, `A as "Long name"`, `order 10` | |
| `A -> B : text`, `-->`, `->>`, `-->>`, `<-`, `<--`, `<->`, `->x`, `A -> A` | `>>` is an open arrow and `x` a cross. |
| `-[#red]>`, `-[dashed]>` | |
| `activate`, `deactivate`, `destroy`, `return`, `autoactivate on` | |
| `A -> B ++`, `--`, `**`, `!!`, `--++` | |
| `alt`, `opt`, `loop`, `par`, `break`, `critical` with `else` or `also`, `end` | `else` works in `alt`, `par` and `critical`. |
| `group Name [text]`, `partition Name` | Block with that name |
| `note left`, `note right`, `note left of A`, `note over A, B`, `note across`, with `: text` or up to `end note`; also `hnote` and `rnote` | Note |
| `ref over A, B : text` | Note that starts with `ref` |
| `== Title ==`, `... text ...` | Note across all participants |

## Drawn in class and object diagrams

| PlantUML | Notes |
| --- | --- |
| `class`, `abstract`, `abstract class`, `interface`, `enum`, `annotation`, `entity`, `exception`, `metaclass`, `protocol`, `record`, `dataclass`, `stereotype`, `struct`, `object` | A class box. All but `class`, `entity` and `object` show their kind as `<<interface>>`. |
| `class "Long name" as A`, `class List<T>`, `<<stereotype>>` | |
| `extends`, `implements`, with one or more names | |
| Members in `{ }` and as `A : member` | `{field}`, `{method}`, `{static}` and `{abstract}` are taken off. |
| `package`, `namespace`, nested `{ }`, and names such as `shop.web.Cart` | Containers. As in PlantUML, a class declared in two packages is two classes. |
| `set separator none`, `set separator ::` | |
| `A "1" *-- "many" B : has >`, `A [key] --> B` | |

## Drawn in component, deployment and use case diagrams

| PlantUML | Drawn as |
| --- | --- |
| `[Name]`, `component`, `rectangle`, `agent`, `card`, `node`, `folder`, `frame`, `package`, `process`, `action`, `collections` | Process |
| `artifact`, `file` | Document |
| `database`, `storage`, `queue`, `stack` | Database |
| `:Name:`, `actor`, `person` | Actor |
| `(Name)`, `usecase`, `() Name`, `interface`, `circle`, `boundary`, `control`, `entity`, `port`, `portin`, `portout` | Ellipse |
| `cloud`, `hexagon`, `label` | Cloud, Hexagon, Text |
| Any of them with `{ }` | Container |
| `component Name [` ... `]` | The lines between are the label. |

A name that is only used in a connection becomes a class box in a class diagram
and a Process shape here.

## Drawn in both

| PlantUML | Notes |
| --- | --- |
| `--`, `..`, `->`, `-->`, `..>`, `==`, `~~`, longer lines | `..` and `~~` are dashed, `==` is thick. |
| `<\|--`, `<\|..`, `^--` | Hollow triangle |
| `*--`, `o--` | Filled and hollow diamond |
| `x--` | Cross |
| `\|o--`, `\|\|--`, `}o--`, `}\|--` | Crow's feet |
| `-[#red,dashed,thickness=2]->` | Also `bold`, `dotted` and `plain` |
| `note left of A : text`, `note right`, `note "text" as N`, `note as N` ... `end note` | A note, connected to its shape with a dashed line. |
| `left to right direction`, `top to bottom direction` | |
| `together { }` | The shapes, without the wish to keep them together. |

## Left out with a note

- `skinparam`, `<style>`, `!theme`, `!pragma`, `!option`, `skin`, `scale`
- `hide` and `show`, so everything is shown
- `header`, `footer`, `legend`, `caption`, `mainframe`
- Links `[[...]]`, tags `$tag`, stereotypes outside of class boxes, colours that
  are not known
- The direction in an arrow such as `-left->`, and connections with `[hidden]`
- Ends such as `+--`, `#--`, `}--` and `0--` (drawn without a mark)
- Lines between the members of a class such as `--` and `==`
- `note on link`
- The member in `A::id --> B::id`
- In sequence diagrams: `autonumber`, `box`, `create` (the life line starts at
  the top), `newpage`, spaces such as `|||`, `...` without a text, the circle in
  `->o`, half arrow heads such as `-\` (drawn whole), the slope in `->(10)`, the cross
  where `destroy` ends a life line, a `deactivate` without an `activate`, and `&`
  in front of a line
- A connection from a shape to itself, outside of sequence diagrams

## Refused

- Other diagrams: activity, state, timing, mind map, Gantt, JSON, Salt and so on
- The preprocessor: `!include`, `!define`, `!procedure`, `!if`, `!$name = ...`
- More than one diagram in a file
- `remove` and `restore`
- `map` and `json` boxes
- Association classes `(A, B) .. C` and connections between more than two shapes
- Interfaces on a connection such as `-(0-` and `()--`
- Messages from or to the edge of the page such as `[-> A` and `A ->]`, and
  messages to several participants with `&`
- `newpage` outside of sequence diagrams
- `else` in `opt`, `loop`, `break` and `group`
- A line this page does not name
- More than 3,000 shapes and connections, or containers and blocks nested more
  than 64 deep, or names that add up to more than 4 MB with those of their packages
