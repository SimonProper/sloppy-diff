//! Characters the terminal draws itself, as Ghostty does, instead of taking them from a font: box-drawing
//! lines, block elements and the powerline shapes. A font's glyph is as tall as the font says, so it leaves
//! seams between cells; these fill the cell they're in.
// ponytail: double lines (U+2550–256C) and diagonals stay the font's, dashed lines are drawn solid and rounded
// corners square; one canvas a cell, so a screen full of borders is a few hundred elements

use rune::{Color, Path, Shape};

/// How far a shape runs past its cell where it meets the next one, so two antialiased edges don't show the
/// background between them.
const OVER: f32 = 0.5;

/// Light and heavy strokes up, right, down and left of the cell's middle (0 none, 1 light, 2 heavy), from
/// U+2500 on.
const LINES: &[u8] = b"\
0101 0202 1010 2020 0101 0202 1010 2020 0101 0202 1010 2020 0110 0210 0120 0220 \
0011 0012 0021 0022 1100 1200 2100 2200 1001 1002 2001 2002 1110 1210 2110 1120 \
2120 2210 1220 2220 1011 1012 2011 1021 2021 2012 1022 2022 0111 0112 0211 0212 \
0121 0122 0221 0222 1101 1102 1201 1202 2101 2102 2201 2202 1111 1112 1211 1212 \
2111 1121 2121 2112 2211 1122 1221 2212 1222 2122 2221 2222 0101 0202 1010 2020 ";
/// The same for U+256D–2570 (the rounded corners) and U+2574–257F (the half lines).
const CORNERS: [&[u8; 4]; 4] = [b"0110", b"0011", b"1001", b"1100"];
const HALVES: [&[u8; 4]; 12] = [
    b"0001", b"1000", b"0100", b"0010", b"0002", b"2000", b"0200", b"0020", b"0201", b"1020", b"0102", b"2010",
];

fn arms(c: char) -> Option<[f32; 4]> {
    let at = |from: char| c as usize - from as usize;
    let digits: &[u8] = match c {
        '\u{2500}'..='\u{254f}' => &LINES[at('\u{2500}') * 5..][..4],
        '\u{256d}'..='\u{2570}' => CORNERS[at('\u{256d}')],
        '\u{2574}'..='\u{257f}' => HALVES[at('\u{2574}')],
        _ => return None,
    };
    Some([0, 1, 2, 3].map(|i| f32::from(digits[i] - b'0')))
}

/// `c` drawn in `ink` for a cell `w` by `h`, in the cell's own points; `None` for a character that's text.
pub fn shape(c: char, w: f32, h: f32, ink: Color) -> Option<Shape> {
    let rect =
        |sh: Shape, [x0, y0, x1, y1]: [f32; 4], ink: Color| sh.fill(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], ink);
    let tri = |points: [[f32; 2]; 3]| Shape::new().fill(points.to_vec(), ink);
    let light = (h / 16.0).round().max(1.0);
    let (cx, cy, far, low) = (w / 2.0, h / 2.0, w + OVER, h + OVER);
    let n = |from: char| (c as u32 - from as u32) as f32;
    Some(match c {
        '\u{2500}'..='\u{257f}' => {
            let [u, r, d, l] = arms(c)?.map(|weight| weight * light);
            // an arm starts at the far side of the stroke it crosses, which makes the corner square
            let (across, along) = (u.max(d) / 2.0, l.max(r) / 2.0);
            let mut sh = Shape::new();
            for (on, at) in [
                (u, [cx - u / 2.0, -OVER, cx + u / 2.0, cy + along]),
                (r, [cx - across, cy - r / 2.0, far, cy + r / 2.0]),
                (d, [cx - d / 2.0, cy - along, cx + d / 2.0, low]),
                (l, [-OVER, cy - l / 2.0, cx + across, cy + l / 2.0]),
            ] {
                if on > 0.0 {
                    sh = rect(sh, at, ink);
                }
            }
            sh
        }
        '\u{2580}' => rect(Shape::new(), [-OVER, -OVER, far, cy], ink),
        '\u{2581}'..='\u{2588}' => rect(Shape::new(), [-OVER, h - h * n('\u{2580}') / 8.0, far, low], ink),
        '\u{2589}'..='\u{258f}' => rect(Shape::new(), [-OVER, -OVER, w * (8.0 - n('\u{2588}')) / 8.0, low], ink),
        '\u{2590}' => rect(Shape::new(), [cx, -OVER, far, low], ink),
        '\u{2591}'..='\u{2593}' => rect(
            Shape::new(),
            [-OVER, -OVER, far, low],
            ink.alpha(ink.a * (n('\u{2590}')) / 4.0),
        ),
        '\u{2594}' => rect(Shape::new(), [-OVER, -OVER, far, h / 8.0], ink),
        '\u{2595}' => rect(Shape::new(), [w * 7.0 / 8.0, -OVER, far, low], ink),
        '\u{2596}'..='\u{259f}' => {
            // upper left 1, upper right 2, lower left 4, lower right 8
            let quadrants = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14][n('\u{2596}') as usize];
            let corners = [
                [-OVER, -OVER, cx, cy],
                [cx, -OVER, far, cy],
                [-OVER, cy, cx, low],
                [cx, cy, far, low],
            ];
            let on = corners.iter().enumerate().filter(|(i, _)| quadrants & (1 << i) != 0);
            on.fold(Shape::new(), |sh, (_, at)| rect(sh, *at, ink))
        }
        // powerline: the solid and the outlined arrows, the half discs and the four slants
        '\u{e0b0}' => tri([[-OVER, 0.0], [w, cy], [-OVER, h]]),
        '\u{e0b2}' => tri([[far, 0.0], [0.0, cy], [far, h]]),
        '\u{e0b1}' => Shape::new().stroke(vec![[0.0, 0.0], [w, cy], [0.0, h]], light, ink),
        '\u{e0b3}' => Shape::new().stroke(vec![[w, 0.0], [0.0, cy], [w, h]], light, ink),
        // a cubic whose controls are 4/3 of the way out bulges to the cell's far edge
        '\u{e0b4}' => {
            let bulge = w * 4.0 / 3.0;
            let disc = Path::new()
                .move_to([-OVER, 0.0])
                .cubic_to([bulge, 0.0], [bulge, h], [-OVER, h])
                .close();
            Shape::new().fill_path(&disc, ink)
        }
        '\u{e0b6}' => {
            let bulge = -w / 3.0;
            let disc = Path::new()
                .move_to([far, 0.0])
                .cubic_to([bulge, 0.0], [bulge, h], [far, h])
                .close();
            Shape::new().fill_path(&disc, ink)
        }
        '\u{e0b8}' => tri([[-OVER, 0.0], [w, h], [-OVER, h]]),
        '\u{e0ba}' => tri([[far, 0.0], [far, h], [0.0, h]]),
        '\u{e0bc}' => tri([[-OVER, 0.0], [w, 0.0], [-OVER, h]]),
        '\u{e0be}' => tri([[0.0, 0.0], [far, 0.0], [far, h]]),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_blocks_and_arrows_are_drawn_and_text_is_not() {
        let drawn = |c: char| shape(c, 7.0, 16.0, Color::WHITE).is_some_and(|sh| !sh.is_empty());
        let all = ('\u{2500}'..='\u{254f}')
            .chain('\u{256d}'..='\u{2570}')
            .chain('\u{2574}'..='\u{259f}');
        for c in all.chain("\u{e0b0}\u{e0b1}\u{e0b2}\u{e0b3}\u{e0b4}\u{e0b6}\u{e0b8}\u{e0ba}\u{e0bc}\u{e0be}".chars()) {
            assert!(drawn(c), "U+{:04X}", c as u32);
        }
        for c in "a \u{2550}\u{2571}\u{f418}".chars() {
            assert!(!drawn(c), "U+{:04X} is the font's", c as u32);
        }
        // up, right, down, left
        assert_eq!(arms('\u{250c}'), Some([0.0, 1.0, 1.0, 0.0]), "a corner: right and down");
        assert_eq!(arms('\u{2525}'), Some([1.0, 0.0, 1.0, 2.0]), "a tee, heavy to the left");
        assert_eq!(
            arms('\u{254b}'),
            Some([2.0; 4]),
            "the heavy cross, the table's last but four"
        );
        assert_eq!(LINES.len(), 80 * 5);
    }
}
