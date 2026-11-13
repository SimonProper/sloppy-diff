---
name: refs
description: How to point at code, so a reference opens into its lines in place.
always: true
---

Code references render as chips that open into the lines they point at, in their own place in the text. Write them as `path:line` or `path:start-end`, the path relative to the repository root, one for each point you make, starting a list item or on a line of their own rather than mid-sentence. Prefer a range that covers the whole relevant block. The numbers are the file's own lines, never a line of a diff file. Don't paste code a reference already shows, quote only the few lines that make a point on their own. Don't put references in markdown links.
