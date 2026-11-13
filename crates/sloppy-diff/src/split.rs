//! owner: D3a-WP2 — 30 §6.5 (split.ts)

use sloppy_core::types::{Hunk, LineKind};

/// Indices into `hunk.lines`: a deletion on the left paired with an addition on the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SplitRow {
    pub left: Option<usize>,
    pub right: Option<usize>,
}

/// D3a-R51: context on both sides; within a run of changes the nth deletion faces the nth addition.
pub fn split_rows(hunk: &Hunk) -> Vec<SplitRow> {
    let mut rows = Vec::new();
    let mut dels = Vec::new();
    let mut adds = Vec::new();
    let flush = |rows: &mut Vec<SplitRow>, dels: &mut Vec<usize>, adds: &mut Vec<usize>| {
        for i in 0..dels.len().max(adds.len()) {
            rows.push(SplitRow {
                left: dels.get(i).copied(),
                right: adds.get(i).copied(),
            });
        }
        dels.clear();
        adds.clear();
    };
    for (i, line) in hunk.lines.iter().enumerate() {
        match line.kind {
            LineKind::Ctx => {
                flush(&mut rows, &mut dels, &mut adds);
                rows.push(SplitRow {
                    left: Some(i),
                    right: Some(i),
                });
            }
            LineKind::Del => {
                // a removal after an addition starts a new run
                if !adds.is_empty() {
                    flush(&mut rows, &mut dels, &mut adds);
                }
                dels.push(i);
            }
            LineKind::Add => adds.push(i),
        }
    }
    flush(&mut rows, &mut dels, &mut adds);
    rows
}
