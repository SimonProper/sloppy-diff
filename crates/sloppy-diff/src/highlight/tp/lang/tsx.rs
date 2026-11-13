//! owner: D3a-WP5 — 30 §6.6 tsx reclassifiers (`@twinkleplop/tsx@0.1.4` `src/reclassifiers.ts`): the typescript
//! pipeline, re-exported unchanged.

use super::super::reclass::Pass;

pub(super) fn passes() -> Vec<Pass> {
    super::typescript::passes()
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Tsx, "tsx");
    }
}
