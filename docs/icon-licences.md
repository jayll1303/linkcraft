# Cloud icons and their licences

LinkCraft bundles **no artwork** from AWS, Microsoft or Google. The terms were
read on the vendors' own pages on 24 December 2026:

| Set | Terms | May an app ship the icons? |
|---|---|---|
| [AWS Architecture Icons](https://aws.amazon.com/architecture/icons/) | "We allow customers and partners to use these toolkits and assets to create architecture diagrams." | Not stated. Permission covers making diagrams, not passing the icons on inside software. |
| [Azure architecture icons](https://learn.microsoft.com/en-us/azure/architecture/icons/) | "Microsoft permits the use of these icons in architectural diagrams, training materials, or documentation. You may copy, distribute, and display the icons only for the permitted use unless granted explicit permission by Microsoft. Microsoft reserves all other rights." | No, not without explicit permission. |
| [Google Cloud icons](https://cloud.google.com/icons) | Offered for "your diagrams, technical documentation, and more". No licence is given. | Not stated, so no. |
| [draw.io's copies of these icons](https://github.com/jgraph/drawio) | The code is Apache-2.0, but its README lists extra terms for icon sets and stencils, which belong to third parties. | No, that licence does not cover the vendors' artwork. |

This is a reading of public terms, not legal advice. A written permission from a
vendor would change the answer for its set.

## What LinkCraft ships instead

[`assets/cloud-services/services.tsv`](../assets/cloud-services/services.tsv)
lists 1,184 services (331 AWS, 704 Azure, 149 Google Cloud): the name, draw.io's
id for the icon and, for AWS, the colour of its category. The list was made from
the shape lists in draw.io's Apache-2.0 source. It contains no pictures. Service
names are trademarks of their owners and are used only to name the services.

- LinkCraft draws a coloured tile with the initials of the service.
- The id is saved in the `.drawio` file. draw.io has the icons itself and shows
  the official one for the same shape.
- Icons of these three sets in files made with draw.io are kept the same way,
  including ones that are not in the list.

## Effect on download size

The list is 58 KB of text, 15 KB compressed. Whole feature, code and list, measured
as release builds with and without it:

| Build | Before | After | Difference |
|---|---:|---:|---:|
| Web (`linkcraft.wasm`, before `wasm-bindgen`) | 5,998,623 | 6,088,731 | +90 KB (+1.5%) |
| Web, gzip | 2,231,842 | 2,259,866 | +28 KB (+1.3%) |
| Windows program | 13,121,536 | 13,224,448 | +103 KB (+0.8%) |
| Windows program, gzip | 5,819,060 | 5,854,175 | +35 KB (+0.6%) |

## Adding to the list

A row is `set`, `tile colour` (AWS only), `draw.io id` and `name`, separated by
tabs. Check that draw.io knows the id. Do not add image files from a vendor
unless its terms allow redistribution inside an application, and record those
terms here first.
