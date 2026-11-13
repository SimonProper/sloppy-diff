//! owner: D8-WP3 — 80 D8-R48: slug_of

/// R48: the branch name for what the user asked.
pub fn slug_of(text: &str) -> String {
    let mut slug = String::new();
    for c in sloppy_chat::first_line(text).to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    // all ASCII now, so 40 bytes are 40 chars
    let slug = slug.trim_matches('-');
    let slug = slug[..slug.len().min(40)].trim_end_matches('-');
    if slug.is_empty() { "session" } else { slug }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug_of("Fix the *weird* sidebar!\nand more"), "fix-the-weird-sidebar");
        assert_eq!(slug_of("  --Ünïcode \\*stars\\* ok--"), "n-code-stars-ok");
        assert_eq!(slug_of("!!!"), "session");
        assert_eq!(slug_of(""), "session");
        // 40 chars, then the cut's trailing dash goes
        assert_eq!(
            slug_of("aaaaaaaaaa bbbbbbbbbb cccccccccc ddddddddd eeee"),
            "aaaaaaaaaa-bbbbbbbbbb-cccccccccc-ddddddd"
        );
        assert_eq!(
            slug_of("aaaaaaaaaa bbbbbbbbbb cccccccccc dddddd eeee"),
            "aaaaaaaaaa-bbbbbbbbbb-cccccccccc-dddddd"
        );
    }
}
