//! owner: D3a-WP4 — 30 §6.6 port rule 4: cpp reclassifiers (guided-diff `src/lib/server/cpp.ts`).

use super::super::reclass::Pass;
use super::super::reclass::prims::{CallVariants, promote_by_upper_snake_case, promote_function_calls};

pub(super) fn passes() -> Vec<Pass> {
    vec![
        promote_function_calls("identifier", "function", CallVariants::PLAIN, &[]),
        promote_by_upper_snake_case("identifier", "constant"),
    ]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Cpp, "cpp");
    }
}
