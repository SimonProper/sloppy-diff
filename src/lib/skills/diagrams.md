---
name: diagrams
description: Drawing a picture in an answer, an SVG shown inline that the reader can step through and click into the code from. Reviewers understand a change faster from a good picture than from paragraphs, so draw one whenever the answer is about what happens over time or in what order, how data is shaped or moves, how parts sit in a layout or a shape, or what a change does to any of these, and whenever you're asked for a picture, diagram or visual. Answer in words alone for a single line, a name, a yes or no, or something only code shows. Read this before you draw.
---

# Drawing in an answer

An SVG in a fenced ```svg block is shown inline in the app's theme, small beside the code and bigger when it's opened. Never draw for decoration.

## What to draw

Draw what the code works on, and show what the code does to it. Ask what you'd sketch on a whiteboard to explain this to a colleague: the room and its walls, the buffer and its cursor, the screen and the part that moves, two requests racing. That thing is the picture; the code's work is what changes on it, step by step, labelled with the code's real values: its indices, coordinates, sizes, ids.

Before drawing, answer three things:

1. What does this code operate on, and what does that look like? A shape, a list, a tree, a grid of cells, a page, a set of lanes in time.
2. What changes as the code runs: each iteration, each call, each event?
3. What values does it really see? Take them from the code, its tests or its fixtures, never made up.

Then draw 1 as the picture and 2 as its steps, labelled with 3.

If every box is named after a function, file or module, you've drawn a call graph, what the code is made of rather than what it does: start again from what those functions work on. Boxes joined by arrows only when the shape of the flow is itself the point, a branch, a loop, a fan-out, and few of them.

The forms that work:

- An algorithm walking its data: the data drawn as it is, the step lighting the element the loop is on, the loop's variables in the caption.
- Data as it's laid out: the actual array, string, tree, buffer, object or table, its fields, indices and pointers, and what the change does to it.
- Time: a lane for each actor, process, request or thread, events along it in order, the overlap where a race is or the gap where a delay is.
- Space: the UI as it's drawn, a sketch of the screen with what changes marked; geometry, sizes, hit areas and layout to scale.
- One real example going through the code, quantities to scale, or a grid of cases against outcomes.

What the picture says has to be in its shapes, where they are and how big. Code, lines of text, a before and after of code go in a code block, a ```diff block or a table, never set as text in a drawing.

## Layout

This is what makes it look designed.

- viewBox="0 0 640 H", no width or height, H as small as it fits. Every x, y, width and height a multiple of 8, with 24 of margin round the edge.
- Rows 40 apart; a box 32 high, 16 between boxes. A label's y is its box's middle plus 4, with text-anchor="middle" at the box's middle.
- A label takes 7 units a character; make its box that wide plus 16, or shorten the label to two or three words. Never a sentence.
- Type: class="head" for a lane's or row's name, always at the left in a column 88 wide; plain text for labels; class="note" for a small aside; class="mono" for code names. Boxes in a row are the same height.
- Every word in it is about the code. Never a caption about the drawing or how to use it, "click", "switch", "step through": the reader has controls for that.
- Colour: grey only, and class="accent" on the one part to look at. Colour nothing else: parts with a ref are coloured by the app, by how the diff changed their lines.
- class="arrow" on a line or path gives it the app's arrowhead; draw no markers of your own. class="dashed" only for what's absent or pending. class="solid" fills a small shape, a point, with its colour.
- Closed shapes are filled with the background and hide what's behind them: draw lanes, axes and frames first, what sits on them after; fill="none" to see through one.
- Use only rect, circle, ellipse, line, polyline, polygon, path, text, tspan, g, desc and title. Styles, scripts, images, links and animation are removed; fill and stroke take only none or currentColor.

## What the reader can do with it

- data-ref="path:start-end" on a <g> holding a box and its label opens those lines when it's clicked. Put it on the part that the code's lines are doing: the edge the loop is on points at the loop. The numbers are the file's own lines on the new side, never the diff file's; a part showing code that's gone goes without one.
- data-step="1" to "9" shows a sequence one step at a time, the earlier steps set back as it goes; a part without one is always shown. A round trip, something that goes and comes back, is steps, every leg of it, never a before and after.
- Say what each step is in a <desc data-step="n"> of a few words, the loop's variables in it when there's a loop, shown under the drawing as the reader gets to it. Never write step numbers or what a step is into the drawing itself.
- data-overview on the <svg> opens it on the whole picture, every step shown, before the reader steps through how it got there. Use it when where it ends up is the point, a layout, a structure, a shape; leave it off when how it unfolds is, a loop, a race, a request, a round trip, where seeing the end first spoils it.
- data-state="before" or "after" draws a change both ways in one picture, the reader switching between them. Both states share one layout: what stays keeps its place, and where something isn't yet, or isn't any more, a dashed box of its size holds its place, never empty space.
- data-key="name" on the same thing in each state or step, a <g> drawn again where it is then, the same size and label: the app moves it there from where it was, so the reader sees it go. Give the one in the later step the higher data-step; it takes the earlier one's place. Put no transform on a keyed part.
- The same data-group="name" on related parts lights them together on hover.

## Examples to follow

Match the one nearest your problem, its style more than its subject.

### An algorithm walking its data

A loop over a wall's corners, checking each edge against an outlet. Why it works: it draws the wall and the room, not the functions; each step lights the edge the loop is on, with `i` and `j` in the caption; the last step shows the probe the code computes, where it lands. No overview: how the loop goes round is the point.

```svg
<svg viewBox="0 0 640 232">
  <desc data-step="1">i=3, j=0: the closing edge, the last corner back to the first</desc>
  <desc data-step="2">i=0, j=1: along the outside face</desc>
  <desc data-step="3">i=1, j=2: the end of the wall</desc>
  <desc data-step="4">i=2, j=3: the face towards the room, within 6 cm of the outlet</desc>
  <desc data-step="5">the probe 3 cm behind the outlet lands inside the wall: it faces out</desc>
  <rect x="112" y="120" width="416" height="88" fill="none" class="faint"/>
  <text x="320" y="192" text-anchor="middle" class="note">room</text>
  <rect x="112" y="88" width="416" height="32" fill="none"/>
  <g class="mono">
    <text x="112" y="72" text-anchor="middle">ring[0]</text>
    <text x="528" y="72" text-anchor="middle">ring[1]</text>
    <text x="544" y="124">ring[2]</text>
    <text x="96" y="124" text-anchor="end">ring[3]</text>
  </g>
  <circle cx="112" cy="88" r="3" class="solid"/>
  <circle cx="528" cy="88" r="3" class="solid"/>
  <circle cx="528" cy="120" r="3" class="solid"/>
  <circle cx="112" cy="120" r="3" class="solid"/>
  <g data-step="1" data-ref="src/geometry/walls.ts:40-44"><line x1="112" y1="120" x2="112" y2="88" class="arrow fg"/></g>
  <g data-step="2" data-ref="src/geometry/walls.ts:40-44"><line x1="112" y1="88" x2="528" y2="88" class="arrow fg"/></g>
  <g data-step="3" data-ref="src/geometry/walls.ts:40-44"><line x1="528" y1="88" x2="528" y2="120" class="arrow fg"/></g>
  <g data-step="4" data-ref="src/geometry/walls.ts:40-44"><line x1="528" y1="120" x2="112" y2="120" class="arrow fg"/></g>
  <g data-step="5" data-ref="src/geometry/walls.ts:46-58">
    <circle cx="320" cy="144" r="4" class="accent solid"/>
    <text x="336" y="148" class="note">outlet</text>
    <line x1="320" y1="140" x2="320" y2="108" class="arrow accent"/>
    <circle cx="320" cy="104" r="3" class="accent"/>
    <text x="336" y="108" class="note">probe</text>
  </g>
</svg>
```

### Data as it's laid out

A retry queue. Why it works: the queue is drawn as cells with their real ids, head and tail marked; the steps fill it as the code does. It opens on the overview, because how the queue ends up is the point.

```svg
<svg viewBox="0 0 640 128" data-overview="">
  <desc data-step="1">job 3 is at the head</desc>
  <desc data-step="2">job 4 queues behind it</desc>
  <desc data-step="3">job 5 fails and is queued again</desc>
  <text x="24" y="52" class="head">queue</text>
  <g class="mono">
    <g data-step="1"><rect x="112" y="32" width="64" height="32"/><text x="144" y="52" text-anchor="middle">job 3</text></g>
    <g data-step="2"><rect x="176" y="32" width="64" height="32"/><text x="208" y="52" text-anchor="middle">job 4</text></g>
    <g data-step="3"><rect x="240" y="32" width="64" height="32" class="accent"/><text x="272" y="52" text-anchor="middle">job 5</text></g>
    <rect x="304" y="32" width="64" height="32" class="dashed"/>
  </g>
  <text x="144" y="88" text-anchor="middle" class="note">head</text>
  <text x="336" y="88" text-anchor="middle" class="note">tail</text>
  <g data-step="3"><line x1="272" y1="104" x2="272" y2="72" class="arrow accent"/><text x="288" y="112" class="note">retried, not dropped</text></g>
</svg>
```

### Something that moves

Where an element goes when it's opened. Why it works: both states share one layout, a dashed box holds each place the element isn't, and the element is keyed, so switching moves it rather than swapping two pictures.

```svg
<svg viewBox="0 0 640 136">
  <text x="24" y="44" class="head">answer</text>
  <rect x="112" y="24" width="96" height="32"/><text x="160" y="44" text-anchor="middle">paragraph</text>
  <rect x="224" y="24" width="128" height="32" class="dashed" data-state="after"/>
  <rect x="368" y="24" width="96" height="32"/><text x="416" y="44" text-anchor="middle">paragraph</text>
  <text x="24" y="100" class="head">dialog</text>
  <rect x="224" y="80" width="128" height="32" class="dashed" data-state="before"/>
  <g data-key="figure" data-state="before" data-ref="src/lib/view.ts:12-30">
    <rect x="224" y="24" width="128" height="32" class="accent"/>
    <text x="288" y="44" text-anchor="middle" class="mono">figure</text>
  </g>
  <g data-key="figure" data-state="after" data-ref="src/lib/view.ts:12-30">
    <rect x="224" y="80" width="128" height="32" class="accent"/>
    <text x="288" y="100" text-anchor="middle" class="mono">figure</text>
  </g>
</svg>
```

### Two actors over time

A server streaming an answer to a page. Why it works: a lane each, events placed by when they happen, the gap and the handover visible. No overview: how it unfolds is the point.

```svg
<svg viewBox="0 0 640 168">
  <desc data-step="1">the server streams the answer</desc>
  <desc data-step="2">the page holds a placeholder</desc>
  <desc data-step="3">the finished drawing takes its place</desc>
  <text x="24" y="44" class="head">server</text>
  <line x1="112" y1="40" x2="616" y2="40" class="faint"/>
  <text x="24" y="100" class="head">browser</text>
  <line x1="112" y1="96" x2="616" y2="96" class="faint"/>
  <g data-ref="src/server/stream.ts:10-24" data-step="1">
    <rect x="112" y="24" width="272" height="32"/>
    <text x="248" y="44" text-anchor="middle">tokens stream</text>
  </g>
  <g data-ref="src/client/answer.ts:40-52" data-step="2">
    <rect x="136" y="80" width="248" height="32" class="dashed"/>
    <text x="260" y="100" text-anchor="middle">placeholder</text>
  </g>
  <g data-step="3">
    <line x1="392" y1="56" x2="392" y2="80" class="arrow accent"/>
    <rect x="392" y="80" width="160" height="32" class="accent"/>
    <text x="472" y="100" text-anchor="middle">final swapped in</text>
  </g>
  <line x1="112" y1="136" x2="616" y2="136" class="arrow faint"/>
  <text x="616" y="160" text-anchor="end" class="note">time</text>
</svg>
```
