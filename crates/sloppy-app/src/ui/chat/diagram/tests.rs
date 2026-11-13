use super::*;

/// the `d########-arrow` id `svg`'s marker has
fn arrow_id(svg: &str) -> String {
    let at = svg.find("<marker id=\"").unwrap() + 12;
    let id = &svg[at..at + 15];
    assert!(id.starts_with('d') && id[1..9].bytes().all(|b| b.is_ascii_hexdigit()) && id.ends_with("-arrow"));
    id.to_string()
}

#[test]
fn keeps_shapes_text_and_the_case_of_their_attributes() {
    let d = render_diagram(
        r#"<svg viewBox="0 0 100 40" width="900"><rect x="1" y="1" width="40" height="20" class="accent wash"/><text x="5" y="15">cache</text></svg>"#,
    )
    .unwrap();
    assert!(d.svg.contains(r#"viewBox="0 0 100 40""#));
    assert!(!d.svg.contains(r#"width="900""#));
    assert!(d.svg.contains(r#"class="accent wash""#));
    assert!(d.svg.contains(">cache</text>"));
}

#[test]
fn drops_scripts_handlers_styles_foreign_content_and_outside_loads() {
    let d = render_diagram(
        r##"<svg viewBox="0 0 10 10" onload="alert(1)">
				<script>alert(1)</script>
				<style>body{display:none}</style>
				<rect class="add del mod move"/>
				<foreignObject><div>hi</div></foreignObject>
				<a href="javascript:alert(1)"><text>x</text></a>
				<image href="https://evil.test/?q=secret"/>
				<use href="https://evil.test/a.svg#x"/>
				<rect fill="url(https://evil.test/x)" stroke="#f00" style="fill:red" onclick="x()" class="fixed inset-0 accent"/>
				<animate attributeName="href" to="javascript:alert(1)"/>
			</svg>"##,
    )
    .unwrap();
    for bad in [
        "script",
        "alert",
        "<style",
        "style=\"fill",
        "display",
        "foreignObject",
        "evil",
        "onclick",
        "#f00",
        "fixed",
        "animate",
        "add",
        "move",
        "<a",
    ] {
        assert!(!d.svg.contains(bad), "{bad}");
    }
    assert!(d.svg.contains(r#"class="accent""#));
}

#[test]
fn gives_its_ids_a_prefix_of_its_own_and_what_points_at_them() {
    let d = render_diagram(
        r##"<svg viewBox="0 0 10 10"><defs><marker id="arrow"><path d="M0 0L1 1"/></marker></defs><line marker-end="url(#arrow)"/><use href="#arrow"/></svg>"##,
    )
    .unwrap();
    let id = arrow_id(&d.svg);
    assert!(d.svg.contains(&format!("marker-end=\"url(#{id})\"")));
    assert!(d.svg.contains(&format!("href=\"#{id}\"")));
}

#[test]
fn makes_parts_with_a_valid_ref_buttons_and_counts_the_steps() {
    let d = render_diagram(
        r#"<svg viewBox="0 0 10 10"><g data-ref="src/lib/a.ts:3-9" data-step="2"><rect/></g><g data-ref="nope" data-step="x"/></svg>"#,
    )
    .unwrap();
    assert!(
        d.svg
            .contains(r#"data-ref="src/lib/a.ts:3-9" tabindex="0" role="button" data-name="a.ts""#)
    );
    assert!(!d.svg.contains("nope"));
    assert_eq!(d.steps, 2);
    // it starts at the first step, the later ones hidden
    assert_eq!(d.first, 1);
    assert!(d.svg.contains(r#"data-step="2" class="diagram-later""#));
}

#[test]
fn starts_after_the_change_its_before_hidden_until_asked_for() {
    let d = render_diagram(
        r#"<svg viewBox="0 0 10 10"><rect data-state="before" class="faint"/><rect data-state="after"/><rect data-state="later"/></svg>"#,
    )
    .unwrap();
    assert!(d.svg.contains(r#"data-state="before" class="faint diagram-off""#));
    assert!(d.states);
    assert!(!d.svg.contains("later"));
}

#[test]
fn gives_an_arrow_the_apps_head_and_caps_how_big_it_gets_by_its_viewbox() {
    let d = render_diagram(r#"<svg viewBox="0 0 480 80"><line class="arrow" x1="0" x2="8"/></svg>"#).unwrap();
    let id = arrow_id(&d.svg);
    assert!(d.svg.contains(&format!("marker-end=\"url(#{id})\"")));
    assert_eq!(d.width, 480.0);
}

#[test]
fn opens_on_the_whole_of_it_when_asked_never_for_a_single_step() {
    let d = render_diagram(
        r#"<svg viewBox="0 0 10 10" data-overview=""><desc data-step="1">one</desc><rect data-step="1"/><rect data-step="2"/></svg>"#,
    )
    .unwrap();
    assert_eq!((d.first, d.steps, d.overview), (0, 2, true));
    assert!(!d.svg.contains("diagram-later"));
    assert!(d.svg.contains(r#"<desc data-step="1">one</desc>"#));
    let single = render_diagram(r#"<svg viewBox="0 0 10 10" data-overview=""><rect data-step="1"/></svg>"#).unwrap();
    assert_eq!((single.first, single.steps, single.overview), (1, 1, false));
}

#[test]
fn leaves_what_is_not_a_drawing_to_be_shown_as_its_code() {
    assert!(render_diagram("<div>hi</div>").is_none());
    assert!(render_diagram(&format!("<svg>{}</svg>", "x".repeat(70_000))).is_none());
    assert!(render_diagram(r#"<svg viewBox="0 0 1 1"><rect/></svg>"#).is_some());
}

#[test]
fn the_diagrams_skill_only_shows_examples_the_app_draws_as_written() {
    let body = &sloppy_chat::SKILLS.iter().find(|s| s.name == "diagrams").unwrap().body;
    let examples: Vec<&str> = body
        .split("```svg\n")
        .skip(1)
        .map(|s| s.split("```").next().unwrap())
        .collect();
    assert!(examples.len() >= 4);
    for svg in examples {
        let d = render_diagram(svg).unwrap();
        // every element the example uses survives
        for t in svg.split('<').skip(1) {
            let tag: String = t
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !tag.is_empty() {
                assert!(d.svg.contains(&format!("<{tag}")), "{tag}");
            }
        }
    }
}
