//! What the terminal is drawn with where the user's Ghostty config says: its font, size and colours. Without
//! one (or in fixture mode) every field is empty and the widget draws with the app's theme.
// ponytail: `config-file` includes, named (X11) colours and cursor-style aren't read; the config is read once
// a launch

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sloppy_term::Rgb;

/// The fonts the app registers at launch (`AppSpec::fonts`): the symbols font, and the files of the Ghostty
/// config's `font-family`, since Rune draws an installed family only from a file it's given.
// ponytail: found by file name ("JetBrains Mono" in JetBrainsMono-Bold.ttf) in the two Fonts folders; a family
// whose files are named otherwise falls back to the app's mono font
pub fn fonts() -> &'static [&'static [u8]] {
    let mut fonts: Vec<&'static [u8]> = vec![sloppy_term::SYMBOLS_FONT];
    let squash = |s: &str| s.to_lowercase().replace(|c: char| !c.is_alphanumeric(), "");
    if let Some(family) = ghostty(true).font.map(squash) {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let dirs = [home.join("Library/Fonts"), "/Library/Fonts".into()];
        let files = dirs
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flatten()
            .flatten();
        let named = files.map(|f| f.path()).filter(|p| {
            let font = matches!(p.extension().and_then(|e| e.to_str()), Some("ttf" | "otf" | "ttc"));
            font && p
                .file_stem()
                .is_some_and(|n| squash(&n.to_string_lossy()).starts_with(&family))
        });
        // every weight and style of it, within reason
        fonts.extend(named.take(40).filter_map(|p: PathBuf| read_font(&p)));
    }
    fonts.leak()
}

fn read_font(path: &Path) -> Option<&'static [u8]> {
    std::fs::read(path).ok().map(|bytes| &*bytes.leak())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// the first `font-family`
    pub font: Option<&'static str>,
    /// points
    pub size: Option<f32>,
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub cursor: Option<Rgb>,
    /// of the 256 colours, a later entry over an earlier one
    pub palette: Vec<(u8, Rgb)>,
}

/// The user's Ghostty look for a dark or a light app theme (`theme = light:A,dark:B` picks by it).
pub fn ghostty(dark: bool) -> &'static Look {
    static LOOKS: [OnceLock<Look>; 2] = [OnceLock::new(), OnceLock::new()];
    LOOKS[usize::from(dark)].get_or_init(|| {
        if sloppy_core::fixtures::enabled() {
            return Look::default();
        }
        let dirs = dirs();
        let config: String = dirs
            .iter()
            .flat_map(|d| ["config", "config.ghostty"].map(|f| d.join(f)))
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .collect::<Vec<_>>()
            .join("\n");
        read(&config, dark, |name| {
            let bundled = std::env::var_os("GHOSTTY_RESOURCES_DIR").map_or(
                "/Applications/Ghostty.app/Contents/Resources/ghostty".into(),
                PathBuf::from,
            );
            let themes = dirs.iter().chain([&bundled]).map(|d| d.join("themes").join(name));
            // an absolute path joins as itself
            themes.into_iter().find_map(|p| std::fs::read_to_string(p).ok())
        })
    })
}

/// Where Ghostty reads its config on macOS, the later over the earlier.
fn dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return vec![];
    };
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map_or(home.join(".config"), PathBuf::from);
    vec![
        xdg.join("ghostty"),
        home.join("Library/Application Support/com.mitchellh.ghostty"),
    ]
}

/// `config`'s look over its theme's; `theme` gives a theme's file by name.
fn read(config: &str, dark: bool, theme: impl Fn(&str) -> Option<String>) -> Look {
    let mut look = Look::default();
    let named = pairs(config).filter(|(k, _)| *k == "theme").last().map(|(_, v)| {
        // "light:A,dark:B", or one name for both
        let pick = if dark { "dark:" } else { "light:" };
        v.split(',')
            .find_map(|part| part.trim().strip_prefix(pick))
            .unwrap_or(v)
            .trim()
    });
    if let Some(text) = named.filter(|n| !n.contains(':')).and_then(theme) {
        apply(&text, &mut look);
    }
    apply(config, &mut look);
    look
}

/// `key = value` lines, a value's quotes dropped.
fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let (k, v) = line.split_once('=')?;
        let k = k.trim();
        (!k.starts_with('#')).then(|| (k, v.trim().trim_matches('"')))
    })
}

fn apply(text: &str, look: &mut Look) {
    for (k, v) in pairs(text) {
        match k {
            // leaked: a text style names its family for the life of the program, and this runs twice at most
            "font-family" if look.font.is_none() && !v.is_empty() => look.font = Some(v.to_string().leak()),
            "font-size" => look.size = v.parse().ok().filter(|s| (6.0..=40.0).contains(s)).or(look.size),
            "foreground" => look.fg = hex(v).or(look.fg),
            "background" => look.bg = hex(v).or(look.bg),
            "cursor-color" => look.cursor = hex(v).or(look.cursor),
            "palette" => {
                let entry = v
                    .split_once('=')
                    .and_then(|(i, c)| Some((i.trim().parse().ok()?, hex(c)?)));
                look.palette.extend(entry);
            }
            _ => {}
        }
    }
}

/// "#rrggbb" or "rrggbb"
fn hex(v: &str) -> Option<Rgb> {
    let v = v.trim().trim_start_matches('#');
    let n = u32::from_str_radix(v, 16).ok().filter(|_| v.len() == 6)?;
    Some(Rgb {
        r: (n >> 16) as u8,
        g: (n >> 8) as u8,
        b: n as u8,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_over_its_theme() {
        let config = "# mine\nfont-family = \"Berkeley Mono\"\nfont-family = Menlo\nfont-size = 14\n\
                      theme = light:Day,dark:Night\npalette = 1=#ff0000\nbackground = 101010\nforeground = red\n";
        let theme = |name: &str| {
            (name == "Night").then(|| "palette = 0=#000001\npalette = 1=#aa0000\nbackground = #222222\n".into())
        };
        let look = read(config, true, theme);
        assert_eq!((look.font, look.size), (Some("Berkeley Mono"), Some(14.0)));
        assert_eq!(
            look.bg,
            Some(Rgb { r: 16, g: 16, b: 16 }),
            "the config's over the theme's"
        );
        assert_eq!(look.fg, None, "a named colour isn't read");
        assert_eq!(
            look.palette.last(),
            Some(&(1, Rgb { r: 255, g: 0, b: 0 })),
            "the config's entry lands last"
        );
        assert_eq!(look.palette.len(), 3);
        assert_eq!(
            read(config, false, theme).palette.len(),
            1,
            "no Day theme: the config alone"
        );
        assert_eq!(read("", true, theme), Look::default());
    }
}
