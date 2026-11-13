//! owner: P0 (C-WP1) — 02 §3.1 (chunk.ts)

/// `items` in runs of `size`, the last one shorter; none for an empty input.
pub fn chunk<T: Clone>(items: &[T], size: usize) -> Vec<Vec<T>> {
    items.chunks(size).map(<[T]>::to_vec).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs() {
        assert_eq!(chunk(&[1, 2, 3, 4, 5], 2), vec![vec![1, 2], vec![3, 4], vec![5]]);
        assert_eq!(chunk(&[1, 2], 5), vec![vec![1, 2]]);
        assert!(chunk::<i32>(&[], 3).is_empty());
    }
}
