//! owner: D2-WP3 — 20 §7.13: text-role helpers
//! The text roles of 20 §7.13. Line height defaults to 1.5 (Tailwind preflight). Colour and
//! uppercase are the call site's (Rune's `TextStyle` has neither). Italic is `.italic()`; Rune
//! has no skew (SP-VIS R12).

use rune::TextStyle;

use super::theme::FontStack;

const fn role(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh(size * 1.5)
}

/// tabular numerals
pub const TNUM: &str = "'tnum' 1";

pub const BADGE: TextStyle = TextStyle::new(9.0, 600.0).mono().lh(9.0);
pub const CHIP_NUM: TextStyle = role(9.5, 500.0).features(TNUM);
pub const TINY: TextStyle = role(10.0, 500.0);
pub const EYEBROW: TextStyle = role(10.5, 500.0).tracking(10.5 * 0.025);
pub const META: TextStyle = role(11.0, 400.0);
pub const SMALL: TextStyle = role(11.5, 400.0);
pub const UI: TextStyle = role(12.0, 400.0);
pub const ROW: TextStyle = role(12.5, 400.0);
/// code: mono 12.5 / 20 px
pub const CODE: TextStyle = TextStyle::new(12.5, 400.0).mono().lh(20.0);
pub const TITLE_S: TextStyle = role(13.0, 500.0);
pub const BODY: TextStyle = TextStyle::new(13.5, 400.0).lh(13.5 * 1.625);
pub const DIALOG_TITLE: TextStyle = role(14.0, 600.0);
pub const SUBJECT: TextStyle = TextStyle::new(14.5, 600.0).tracking(-14.5 * 0.025).lh(14.5 * 1.375);
pub const STEP_TITLE: TextStyle = role(15.0, 600.0).tracking(-15.0 * 0.025);
pub const SECTION: TextStyle = role(16.0, 600.0).tracking(-16.0 * 0.025);
pub const PAGE_TITLE: TextStyle = TextStyle::new(17.0, 600.0).tracking(-17.0 * 0.025).lh(17.0 * 1.375);

/// Line heights in use (multiples of the size, or px).
pub const LEADING_NONE: f32 = 1.0;
pub const LEADING_SNUG: f32 = 1.375;
pub const LEADING_NORMAL: f32 = 1.5;
pub const LEADING_RELAXED: f32 = 1.625;

/// `AppSpec::families` with the default stacks (SP-VIS R15): SF via "System Font", mono set
/// explicitly because Rune's mono slot defaults to Inter.
pub const FAMILIES: (&str, &str) = ("System Font, Inter", "ui-monospace, Menlo");

/// `(sans, mono)` family lists for `AppSpec::families` / `tx.set_font_families` from a theme's
/// stacks: the CSS system names become "System Font", names that only exist off macOS drop out,
/// and the lists end in Inter / Menlo. A theme font ('DM Sans', Helvetica) stays in front.
pub fn families(sans: &FontStack, mono: &FontStack) -> (String, String) {
    // POST-V1(PV5): off macOS the UI font is Inter (or an embedded one), not "System Font".
    let pick = |stack: &FontStack, map: fn(&str) -> Option<&str>, tail: &str| {
        let mut out: Vec<&str> = Vec::new();
        for name in stack.0.iter().filter_map(|n| map(n.trim())).chain([tail]) {
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out.join(", ")
    };
    fn sans_name(n: &str) -> Option<&str> {
        match n {
            "ui-sans-serif" | "system-ui" | "-apple-system" | "BlinkMacSystemFont" => Some("System Font"),
            "Segoe UI" | "Roboto" | "Cantarell" | "sans-serif" | "" => None,
            n => Some(n),
        }
    }
    fn mono_name(n: &str) -> Option<&str> {
        match n {
            "monospace" | "Consolas" | "" => None,
            n => Some(n),
        }
    }
    (pick(sans, sans_name, "Inter"), pick(mono, mono_name, "Menlo"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(s: &[&str]) -> FontStack {
        FontStack(s.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn default_stacks_resolve_to_the_sp_vis_families() {
        let (sans, mono) = families(
            &stack(&["ui-sans-serif", "system-ui", "-apple-system", "Segoe UI", "sans-serif"]),
            &stack(&[
                "ui-monospace",
                "SF Mono",
                "JetBrains Mono",
                "Menlo",
                "Consolas",
                "monospace",
            ]),
        );
        assert_eq!(sans, "System Font, Inter");
        assert_eq!(mono, "ui-monospace, SF Mono, JetBrains Mono, Menlo");
        let (sans, _) = families(&stack(&["DM Sans", "ui-sans-serif", "sans-serif"]), &stack(&[]));
        assert_eq!(sans, "DM Sans, System Font, Inter");
    }
}
