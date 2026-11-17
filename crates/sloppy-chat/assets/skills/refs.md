---
name: refs
description: How to point at code, so a reference opens into its lines in place.
always: true
---

Code references render as chips that open into the lines they point at, in their own place in the text. Write them as `path:line` or `path:start-end`, the path relative to the repository root, one for each point you make. Put each on a line of its own with a blank line before and after it, and nothing else on that line: no bullet or list number, no text beside it, never mid-sentence. Say the point in the sentence before it. A reference in a bullet doesn't get that place of its own. Prefer a range that covers the whole relevant block. The numbers are the file's own lines, never a line of a diff file. Don't paste code a reference already shows, quote only the few lines that make a point on their own. Don't put references in markdown links.
