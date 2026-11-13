//! owner: D3a-WP4 — 30 §6.6 json: `@twinkleplop/json@0.1.4` has no reclassifiers (`reclassifiers = []`).

use super::super::reclass::Pass;

pub(super) fn passes() -> Vec<Pass> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Json, "json");
    }
}
