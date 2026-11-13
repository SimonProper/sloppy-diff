//! owner: D2-WP1 — goldens 20 §9.1 (themes.test.ts) and §9.4 (resolution, NEW), plus the themes.json SHA.

use rune::Color;
use rune::color::{hex, srgb_encode};
use sloppy_app::ui::visual::css::{DeclList, color};
use sloppy_app::ui::visual::theme::{
    Radius, Theme, built_ins, cascade, copied, mix, mix_oklab, resolve, theme_def, theme_defs, theme_vars,
};
use sloppy_core::types::highlight::TokenType;

const JSON: &[u8] = include_bytes!("../assets/themes/themes.json");

fn rgb(c: Color) -> [i32; 3] {
    [c.r, c.g, c.b].map(|v| (srgb_encode(v) * 255.0).round() as i32)
}

/// ±1 per channel; `want` is `#rrggbb`.
fn near(what: &str, got: Color, want: &str) {
    let (g, w) = (rgb(got), rgb(hex(want).unwrap()));
    assert!(
        g.iter().zip(w).all(|(a, b)| (a - b).abs() <= 1),
        "{what}: got {}, want {want}",
        got.hex()
    );
}

fn near_a(what: &str, got: Color, want: &str, a: f32) {
    near(what, got, want);
    assert!((got.a - a).abs() < 0.005, "{what}: alpha {} want {a}", got.a);
}

fn custom(of: &str) -> Theme {
    let def = theme_def(of).unwrap();
    resolve("custom-1a2b3c4d", of, Some(&theme_vars(def)), None, None)
}

// ---- 20 §8: the generated asset ------------------------------------------------------------------------------

#[test]
fn themes_json_matches_the_spec_sha() {
    // no hashing crate in the workspace: macOS's shasum (U2, macOS only)
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/themes/themes.json");
    let out = std::process::Command::new("shasum")
        .args(["-a", "256", path])
        .output()
        .unwrap();
    assert_eq!(JSON.len(), 25_464);
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .starts_with("ab7caf13b801d35daf2a26efd25875c46a96d1a1cfa7bce1ed6735460d82ce7c ")
    );
}

// ---- 20 §9.1 themes.test.ts ------------------------------------------------------------------------------------

#[test]
fn mix_goldens() {
    let m = |a: &str, b: &str, t: f32| mix(hex(a).unwrap(), hex(b).unwrap(), t).hex()[..7].to_string();
    assert_eq!(m("#ffffff", "#000000", 0.5), "#808080");
    assert_eq!(m("#8b8b8b", "#101010", 0x94 as f32 / 255.0), "#575757");
    assert_eq!(m("#ff0000", "#0000ff", 1.0), "#ff0000");
    assert_eq!(m("#d8dee9", "#2e3440", 0.65), "#9ca2ae"); // nord muted
    assert_eq!(m("#93a1a1", "#fdf6e3", 0.3), "#dddccf"); // solarized line
    assert_eq!(m("#aeb2c3", "#000000", 0.85), "#9497a6"); // CDE select
    assert_eq!(m("#ffffff", "#000000", 0.7), "#b2b2b2"); // half to even: 178.5 → 178
}

#[test]
fn ids_are_unique_and_kebab() {
    let ids: Vec<&str> = theme_defs().iter().map(|d| d.id).collect();
    assert_eq!(ids.len(), 14);
    for (i, id) in ids.iter().enumerate() {
        assert!(!ids[..i].contains(id), "duplicate {id}");
        let mut cs = id.chars();
        assert!(
            cs.next().unwrap().is_ascii_lowercase() && cs.all(|c| c.is_ascii_lowercase() || c == '-'),
            "{id}"
        );
    }
    let order: Vec<&str> = built_ins().iter().map(|b| b.id).collect();
    assert_eq!(
        order,
        [
            "light",
            "dark",
            "catppuccin-latte",
            "high-contrast-light",
            "neobrutalism",
            "nextstep",
            "rose-pine-dawn",
            "solaris-cde",
            "solarized-light",
            "catppuccin-mocha",
            "gruvbox-dark",
            "high-contrast-dark",
            "kanagawa-dragon",
            "nord",
            "tokyo-night",
            "vesper"
        ]
    );
}

#[test]
fn every_theme_colours_every_token() {
    for def in theme_defs() {
        let vars = theme_vars(def);
        assert!(
            vars.contains("--twp-keyword: #") && vars.contains("--twp-null: #"),
            "{}",
            def.id
        );
        assert!(!vars.contains("undefined") && !vars.contains("NaN"), "{}", def.id);
        let t = resolve(def.id, def.id, None, None, None);
        for ty in TokenType::ALL {
            assert!(t.syntax[ty as usize].is_some(), "{} {}", def.id, ty.as_str());
        }
    }
}

#[test]
fn nextstep_shape() {
    let vars = theme_vars(theme_def("nextstep").unwrap());
    assert!(vars.contains("--radius: 0px") && vars.contains("--canvas: #aaaaaa"));
    let t = resolve("nextstep", "nextstep", None, None, None);
    assert_eq!(t.radius, 0.0);
    near("canvas", t.canvas, "#aaaaaa");
}

#[test]
fn vesper_vars_prefix() {
    let vars = theme_vars(theme_def("vesper").unwrap());
    assert!(vars.starts_with(
        "--canvas: #101010; --surface: #161616; --subtle: #1c1c1c; --line: #282828; --fg: #ffffff; --muted: #a0a0a0; \
         --faint: #505050; --add: #99ffe4; --del: #ff8080; --mod: #ffc799; --twp-boolean: #ffc799; \
         --twp-comment: #575757; --twp-identifier: #ffffff; --twp-keyword: #a0a0a0;"
    ));
    assert!(!vars.contains("--move") && !vars.contains("--sidebar"));
}

// ---- 20 §9.4 resolution (NEW) ----------------------------------------------------------------------------------

/// `github.light` / `github.dark` (20 §6.5.2, §6.5.3), by token name.
fn syntax_table(t: &Theme, table: &[(&str, &str)]) {
    let mut seen = 0;
    for (want, names) in table {
        for name in names.split(' ') {
            let ty = TokenType::from_name(name).unwrap_or_else(|| panic!("{name}"));
            near(name, t.syntax[ty as usize].unwrap(), want);
            seen += 1;
        }
    }
    assert_eq!(seen, TokenType::COUNT);
}

#[test]
fn resolved_light() {
    let t = Theme::light();
    assert_eq!((t.id.as_str(), t.from.as_str(), t.dark), ("light", "light", false));
    for (name, c, want) in [
        ("canvas", t.canvas, "#fafafa"),
        ("surface", t.surface, "#ffffff"),
        ("subtle", t.subtle, "#f4f4f4"),
        ("line", t.line, "#e6e6e6"),
        ("fg", t.fg, "#0a0a0a"),
        ("muted", t.muted, "#6e6e6e"),
        ("faint", t.faint, "#a6a6a6"),
        ("sidebar", t.sidebar, "#ffffff"),
        ("control", t.control, "#ffffff"),
        ("accent", t.accent, "#0a0a0a"),
        ("add", t.add, "#1a7f37"),
        ("del", t.del, "#cf222e"),
        ("mod", t.r#mod, "#9a6700"),
        ("move", t.r#move, "#8250df"),
        ("add-bg", t.add_bg, "#f4f9f5"),
        ("add-gutter", t.add_gutter, "#dceade"),
        ("add-quiet", t.add_quiet, "#f0f6f0"),
        ("add-novel", t.add_novel, "#c7ddc9"),
        ("add-number", t.add_number, "#1c652e"),
        ("del-bg", t.del_bg, "#fff5f4"),
        ("del-gutter", t.del_gutter, "#fde1df"),
        ("del-quiet", t.del_quiet, "#fef1f0"),
        ("del-novel", t.del_novel, "#fbd0cc"),
        ("del-number", t.del_number, "#a32328"),
        ("ink", t.ink, "#0a0a0a"),
    ] {
        near(name, c, want);
    }
    near_a("ink-soft", t.ink_soft, "#0a0a0a", 0.45);
    near_a("ink-wash", t.ink_wash, "#0a0a0a", 0.06);
    near_a("ink-mark", t.ink_mark, "#0a0a0a", 0.62);
    near_a("ink-mark-seen", t.ink_mark_seen, "#0a0a0a", 0.34);
    near_a("selection", t.selection, "#0a0a0a", 0.22);
    assert_eq!(t.radius, 10.0);
    assert_eq!(t.float.len(), 1);
    let f = t.float[0];
    assert_eq!(
        (f.inset, f.x, f.y, f.blur, f.spread, f.fill),
        (false, 0.0, 8.0, 30.0, -12.0, false)
    );
    near_a("float", f.color, "#000000", 0.25);
    assert!(t.raised.is_empty() && t.pressed.is_empty() && t.sunken.is_empty());
    assert!(t.strip.is_empty() && t.card.is_empty());
    assert_eq!(
        t.font_sans.0,
        ["ui-sans-serif", "system-ui", "-apple-system", "Segoe UI", "sans-serif"]
    );
    assert_eq!(
        t.font_mono.0,
        [
            "ui-monospace",
            "SF Mono",
            "JetBrains Mono",
            "Menlo",
            "Consolas",
            "monospace"
        ]
    );
    assert_eq!(
        (t.scrollbar.width, t.page_scrollbar.width, t.scrollbar.track),
        (10.0, 12.0, None)
    );
    near_a("thumb", t.scrollbar.thumb, "#0a0a0a", 0.22);
    near_a("thumb hover", t.scrollbar.thumb_hover, "#0a0a0a", 0.40);
    assert_eq!((t.scrollbar.thumb_inset, t.scrollbar.thumb_radius), (3.0, 999.0));
    assert_eq!(t.selection_fg, None);
    syntax_table(
        &t,
        &[
            (
                "#0550ae",
                "boolean number attribute builtin constant property type variant attr_name entity selector_class selector_id selector_pseudo heading code code_block code_language code_open code_close heading_marker svelte_directive output prompt_prefix bit datetime null",
            ),
            (
                "#6e7781",
                "comment doctype hash label blockquote_marker code_fence front_matter_marker hr hard_break block_scalar_header doc_marker",
            ),
            (
                "#1f2328",
                "identifier punctuation variable bold italic strike bold_open bold_close italic_open italic_close strike_open strike_close prompt raw_code_block raw_front_matter raw_json raw_markup raw_script raw_shell raw_style raw_svelte_expression plain_scalar",
            ),
            (
                "#cf222e",
                "keyword operator lifetime unit expression svelte_block format attr_sigil directive tag",
            ),
            (
                "#0a3069",
                "regex string template autolink link_text url url_link url_title autolink_open autolink_close link_text_open link_text_close",
            ),
            (
                "#953800",
                "class_name namespace parameter css_variable changed changed_marker list_marker",
            ),
            ("#8250df", "decorator function"),
            (
                "#116329",
                "tag_name selector inserted inserted_marker escape string_escape array_table_header",
            ),
            ("#82071e", "deleted deleted_marker"),
            ("#1a7f37", "task_marker"),
        ],
    );
}

#[test]
fn resolved_dark() {
    let t = resolve("dark", "dark", None, None, None);
    assert_eq!((t.from.as_str(), t.dark), ("dark", true));
    for (name, c, want) in [
        ("canvas", t.canvas, "#080808"),
        ("surface", t.surface, "#0d0d0d"),
        ("subtle", t.subtle, "#1a1a1a"),
        ("line", t.line, "#1a1a1a"),
        ("fg", t.fg, "#ececec"),
        ("muted", t.muted, "#8c8c8c"),
        ("faint", t.faint, "#555555"),
        ("sidebar", t.sidebar, "#0d0d0d"),
        ("control", t.control, "#0d0d0d"),
        ("accent", t.accent, "#ececec"),
        ("ink", t.ink, "#ececec"),
        ("add", t.add, "#3fb950"),
        ("del", t.del, "#f85149"),
        ("mod", t.r#mod, "#d29922"),
        ("move", t.r#move, "#ab7df8"),
        ("add-bg", t.add_bg, "#121712"),
        ("add-gutter", t.add_gutter, "#1a2a1b"),
        ("add-quiet", t.add_quiet, "#131a13"),
        ("add-novel", t.add_novel, "#213d23"),
        ("add-number", t.add_number, "#6bc472"),
        ("del-bg", t.del_bg, "#1b1211"),
        ("del-gutter", t.del_gutter, "#331b19"),
        ("del-quiet", t.del_quiet, "#1f1413"),
        ("del-novel", t.del_novel, "#4b231f"),
        ("del-number", t.del_number, "#fb776b"),
    ] {
        near(name, c, want);
    }
    near_a("ink-soft", t.ink_soft, "#ececec", 0.45);
    near_a("ink-wash", t.ink_wash, "#ececec", 0.06);
    near_a("ink-mark", t.ink_mark, "#ececec", 0.62);
    near_a("ink-mark-seen", t.ink_mark_seen, "#ececec", 0.34);
    near_a("selection", t.selection, "#ececec", 0.22);
    near_a("float", t.float[0].color, "#000000", 0.8);
    assert_eq!(t.radius, 10.0);
    syntax_table(
        &t,
        &[
            (
                "#79c0ff",
                "boolean number attribute builtin constant property type variant attr_name entity selector_class selector_id selector_pseudo heading code code_block code_language code_open code_close heading_marker svelte_directive output prompt_prefix bit datetime null",
            ),
            (
                "#8b949e",
                "comment doctype hash label blockquote_marker code_fence front_matter_marker hr hard_break block_scalar_header doc_marker",
            ),
            (
                "#e6edf3",
                "identifier punctuation variable bold italic strike bold_open bold_close italic_open italic_close strike_open strike_close prompt raw_code_block raw_front_matter raw_json raw_markup raw_script raw_shell raw_style raw_svelte_expression plain_scalar",
            ),
            (
                "#ff7b72",
                "keyword operator unit expression svelte_block format attr_sigil directive tag",
            ),
            (
                "#a5d6ff",
                "regex string template autolink link_text url url_link url_title autolink_open autolink_close link_text_open link_text_close",
            ),
            (
                "#ffa657",
                "class_name lifetime namespace parameter css_variable changed changed_marker list_marker",
            ),
            ("#d2a8ff", "decorator function"),
            (
                "#7ee787",
                "tag_name selector inserted inserted_marker escape string_escape array_table_header",
            ),
            ("#ffa198", "deleted deleted_marker"),
            ("#3fb950", "task_marker"),
        ],
    );
}

#[test]
fn derived_tints_per_theme() {
    const TINTS: &str = "\
catppuccin-latte: #e7edeb #d4e5d6 #e3ece8 #c4ddc3 #459042 | #f0e8eb #f0d5d8 #f0e4e7 #f0c4c6 #b93146
high-contrast-light: #f4f6f2 #dce1d6 #f0f2ed #c6cebd #344715 | #fdf4f3 #f7deda #fcf0ee #f2cbc4 #921f18
neobrutalism: #f5faf6 #dff0e3 #f1f8f3 #cae6d2 #02743d | #fff7f6 #ffe7e4 #fff4f3 #ffd9d4 #be3739
nextstep: #f3f7f2 #d8e5d7 #eef3ed #c0d5be #004500 | #fdf4f3 #f8deda #fcf0ee #f3cbc4 #820000
rose-pine-dawn: #f7f5ef #e4e9e5 #f3f3ed #d3dfdd #558392 | #fcf2ed #f5e3e0 #faefea #efd5d5 #9d5d75
solaris-cde: #d2d6db #becac7 #ced4d7 #abbeb4 #144e25 | #dad3db #d7c2c9 #dad0d7 #d4b3b9 #7c1828
solarized-light: #f7f1da #e9e7c5 #f4efd6 #dcdeb3 #7e9439 | #fdedda #fddcc8 #fdead6 #fcccb8 #c84c45
catppuccin-mocha: #262a36 #364145 #292d38 #455752 #aee1b3 | #2b2536 #423143 #2f2738 #583d50 #ee9bb7
gruvbox-dark: #31312b #41432f #33342c #525332 #c2c24e | #362c2a #4e322d #3a2d2b #643730 #fc6e50
high-contrast-dark: #000100 #011601 #000200 #043303 #76ff6e | #010000 #140006 #020001 #2e0015 #ff5da4
kanagawa-dragon: #1e1e1b #292c25 #20201d #343a2f #859f7c | #231a19 #36201f #261b1a #472524 #c8605d
nord: #353d45 #434d4f #373f47 #505d59 #adc59f | #383843 #493d48 #3b3944 #59434d #c77b82
tokyo-night: #1e232e #24323e #1f2531 #2a414d #61a6b9 | #221f29 #2f242f #241f2a #3c2a34 #9d6572
vesper: #1e2322 #2e3d39 #212725 #3e5750 #b1ffe9 | #241d1d #3c2928 #281f1e #543433 #ff9b99";
    for line in TINTS.lines() {
        let (id, rest) = line.split_once(": ").unwrap();
        let want: Vec<&str> = rest.split_whitespace().filter(|w| *w != "|").collect();
        let t = resolve(id, id, None, None, None);
        let got = [
            t.add_bg,
            t.add_gutter,
            t.add_quiet,
            t.add_novel,
            t.add_number,
            t.del_bg,
            t.del_gutter,
            t.del_quiet,
            t.del_novel,
            t.del_number,
        ];
        for (i, (g, w)) in got.into_iter().zip(want).enumerate() {
            near(&format!("{id} #{i}"), g, w);
        }
    }
}

#[test]
fn tweak_propagates_through_var() {
    let t = resolve("light", "light", None, Some("--add: #ff0000"), None);
    assert_eq!(
        t.add_bg,
        mix_oklab(hex("#ff0000").unwrap(), 5.0, hex("#ffffff").unwrap())
    );
    assert_ne!(rgb(t.add_bg), rgb(hex("#f4f9f5").unwrap()));
    assert_ne!(rgb(t.add_number), rgb(Theme::light().add_number));
}

#[test]
fn var_in_custom_vars() {
    let t = custom("nextstep");
    near("control", t.control, "#aaaaaa");
    near("canvas", t.canvas, "#aaaaaa");
    assert_eq!(t.strip.len(), 2);
    let (line, fill) = (t.strip[0], t.strip[1]);
    assert_eq!(
        (line.inset, line.x, line.y, line.blur, line.fill),
        (true, 0.0, 1.0, 0.0, false)
    );
    near("strip line", line.color, "#ffffff");
    assert!(fill.inset && fill.fill);
    near("strip fill", fill.color, "#aaaaaa");
}

#[test]
fn invalid_tweak_falls_back_to_the_default() {
    let t = resolve("light", "light", None, Some("--fg: nonsense"), None);
    near("fg", t.fg, "#0a0a0a");
}

#[test]
fn decl_list() {
    assert_eq!(DeclList::parse("--a: 1; --b:2;--a: 3").serialize(), "--a: 3; --b: 2;");
    assert_eq!(
        DeclList::parse("color: red; --x: ; junk; --y: v").serialize(),
        "--y: v;"
    );
}

#[test]
fn rules_subset() {
    let t = resolve("nextstep", "nextstep", None, None, None);
    assert_eq!(t.scrollbar.width, 13.0);
    near("track", t.scrollbar.track.unwrap(), "#555555");
    near("thumb", t.scrollbar.thumb, "#aaaaaa");
    assert_eq!(t.scrollbar.thumb_shadow.len(), 2);
    assert_eq!(t.page_scrollbar.width, 13.0); // a descendant selector: the page's own too
    let rules = "::selection { background: #ffc799 }";
    let t = resolve("light", "light", None, None, Some(rules));
    near("selection", t.selection, "#ffc799");
    let plain = Theme::light();
    assert_eq!(
        resolve("light", "light", None, None, Some(".foo { color: red }")),
        plain
    );
}

// ---- data the store (D2-WP2) builds on --------------------------------------------------------------------------

#[test]
fn solaris_scrollbars_and_pressed() {
    let t = resolve("solaris-cde", "solaris-cde", None, None, None);
    assert_eq!(t.scrollbar.width, 15.0);
    near("track", t.scrollbar.track.unwrap(), "#9497a6");
    near("corner", t.scrollbar.corner.unwrap(), "#aeb2c3");
    assert_eq!(t.radius, 0.0);
    assert_eq!(t.pressed.len(), 3);
    assert!(t.pressed[2].fill);
    // the rules only apply to their own class
    assert_eq!(resolve("light", "light", None, None, None).scrollbar.width, 10.0);
}

#[test]
fn copied_and_the_light_cascade() {
    let c = copied();
    assert_eq!(c.len(), 11 + 2 + TokenType::COUNT);
    let joined: Vec<String> = c
        .iter()
        .map(|n| format!("{n}: {}", cascade("light", None, None).computed_text(n).unwrap()))
        .collect();
    assert!(joined.join("; ").starts_with(
        "--canvas: #fafafa; --surface: #ffffff; --subtle: #f4f4f4; --line: #e6e6e6; --fg: #0a0a0a; --muted: #6e6e6e; \
         --faint: #a6a6a6; --add: #1a7f37; --del: #cf222e; --mod: #9a6700; --move: #8250df; --radius: 0.625rem; \
         --float: 0 8px 30px -12px rgb(0 0 0 / 0.25); --twp-boolean: #0550ae"
    ));
}

#[test]
fn token_styles_and_order() {
    let t = Theme::light();
    assert!(t.token(TokenType::Bold).bold && t.token(TokenType::Heading).bold && t.token(TokenType::Hr).bold);
    assert!(t.token(TokenType::Italic).italic && t.token(TokenType::Strike).strike);
    assert!(t.token(TokenType::Autolink).underline);
    let k = t.token(TokenType::Keyword);
    assert!(!k.bold && !k.italic && !k.underline && !k.strike);
    assert_eq!(k.color, hex("#cf222e"));
    // themes.json `tokens` is TOKENS order = TokenType::ALL
    let vars = theme_vars(theme_def("nord").unwrap());
    let order: Vec<&str> = vars
        .split("; ")
        .filter_map(|d| d.strip_prefix("--twp-")?.split(':').next())
        .collect();
    assert_eq!(order, TokenType::ALL.map(TokenType::as_str));
    // neobrutalism's DM Sans goes in front of the stack
    let nb = resolve("neobrutalism", "neobrutalism", None, None, None);
    assert_eq!(nb.font_sans.0[..2], ["DM Sans", "ui-sans-serif"]);
    assert_eq!(nb.radius, 5.0);
    assert_eq!(nb.radius(Radius::Xl), 7.5);
    // 20 §6.3 at R = 10
    let scale = [
        Radius::Xs,
        Radius::Sm,
        Radius::Md,
        Radius::Lg,
        Radius::Xl,
        Radius::Xxl,
        Radius::Full,
    ]
    .map(|r| t.radius(r));
    assert_eq!(scale, [2.5, 5.0, 7.5, 10.0, 15.0, 20.0, 9990.0]);
    let calc = |base, minus| {
        t.radius(Radius::Calc {
            base: Box::new(base),
            minus,
        })
    };
    assert_eq!(
        (calc(Radius::Xxl, 8.0), calc(Radius::Md, 1.0), t.radius(Radius::Fixed4)),
        (12.0, 6.5, 4.0)
    );
    assert_eq!(color("color-mix(in oklab, red, blue)").map(|c| c.a), Some(1.0));
}
