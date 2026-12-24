//! The colour tokens the stylesheets declare, read by tests: the contrast the drawings and controls promise
//! (WCAG 1.4.3 for text, 1.4.11 for the rest) is measured from the CSS itself.

/// The design system's CityLoom brand, as the pages load it: `web/design-system/cityloom.css` (every page: the map's
/// tokens, the Forge names and components) and `cityloom-editor.css` (the editors': the street, junction and comparison
/// pages, after it).
const BRAND: &str = include_str!("../../../../web/design-system/cityloom.css");
const EDITOR_BRAND: &str = include_str!("../../../../web/design-system/cityloom-editor.css");

/// What the map's stylesheet says once its tokens are put back: the brand's, then `web/app.css`. A token lookup
/// finds the map's value first, as the cascade does; the editors' override of it is in [`editor_css`].
pub fn app_css() -> &'static str {
    static CSS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CSS.get_or_init(|| format!("{BRAND}\n{}", include_str!("../../../../web/app.css")))
}

/// The same for the editors: the brand's editor tokens, then `web/editor.css`. The editors' values come first, so a
/// token both stylesheets declare reads as the editors' do.
pub fn editor_css() -> &'static str {
    static CSS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CSS.get_or_init(|| format!("{EDITOR_BRAND}\n{}", include_str!("../../../../web/editor.css")))
}

/// A colour's relative luminance, from `#rrggbb` (WCAG 2.x).
pub fn luminance(hex: &str) -> f64 {
    let c = |i: usize| {
        let v = u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap() as f64 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2)
}

pub fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `(light, dark)` of the token `--name` in a stylesheet: `light-dark(#.., #..)`, or one colour for both themes.
/// A value that is no `#rrggbb` (`transparent`) is `None`.
pub fn token(css: &str, name: &str) -> (Option<String>, Option<String>) {
    let at = css.find(&format!("--{name}: ")).unwrap_or_else(|| panic!("--{name}")) + name.len() + 4;
    let value = &css[at..at + css[at..].find(';').unwrap()];
    let hex = |v: &str| Some(v.trim().to_string()).filter(|v| v.starts_with('#') && v.len() == 7);
    match value.strip_prefix("light-dark(") {
        Some(rest) => {
            let mut parts = rest.trim_end_matches(')').split(", ");
            (hex(parts.next().unwrap()), hex(parts.next().unwrap()))
        }
        None => (hex(value), hex(value)),
    }
}

/// `a` laid over `b` at `alpha`.
pub fn blend(a: &str, b: &str, alpha: f64) -> String {
    let c = |h: &str, i: usize| u8::from_str_radix(&h[1 + 2 * i..3 + 2 * i], 16).unwrap() as f64;
    let m = |i: usize| (c(a, i) * alpha + c(b, i) * (1.0 - alpha)).round() as u8;
    format!("#{:02x}{:02x}{:02x}", m(0), m(1), m(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_outline_is_two_tones_and_one_is_3_to_1_against_every_material() {
        let (app, editor) = (app_css(), editor_css());
        let (line, casing) = (token(editor, "iso-sel").0.unwrap(), token(editor, "iso-sel-casing").0.unwrap());
        // The two tones meet each other at 3:1, and whatever the material, one of them stands out from it.
        assert!(contrast(&line, &casing) >= 3.0, "line against casing: {:.2}", contrast(&line, &casing));
        for m in crate::shared::catalogue::MATERIALS {
            let mat = token(app, &format!("mat-{}", m.id)).0.unwrap();
            let best = contrast(&line, &mat).max(contrast(&casing, &mat));
            assert!(best >= 3.0, "{}: {best:.2}", m.id);
        }
        // Both drawn, the casing under the line.
        for rule in [".iso-sel-casing {", ".iso-sel {"] {
            assert!(editor.contains(rule), "{rule}");
        }
    }

    #[test]
    fn the_outline_of_a_rain_garden_is_3_to_1_against_its_fill_in_both_themes() {
        let (app, editor) = (app_css(), editor_css());
        let (edge_light, edge_dark) = token(editor, "iso-green-edge");
        let (fill, _) = token(app, "mat-rain_garden");
        let fill = fill.unwrap();
        for (theme, edge) in [("light", edge_light), ("dark", edge_dark)] {
            let seen = contrast(&edge.unwrap(), &fill);
            assert!(seen >= 3.0, "{theme}: {seen:.2}");
        }
        assert!(editor.contains(".iso-green-edge {"), "the outline is drawn");
    }

    #[test]
    fn the_hover_and_pressed_states_of_a_press_target_are_seen_on_every_material() {
        let (app, editor) = (app_css(), editor_css());
        let (tint, casing) = (token(editor, "iso-sel").0.unwrap(), token(editor, "iso-sel-casing").0.unwrap());
        let opacity = |rule: &str, prop: &str| -> f64 {
            let at = editor.find(rule).unwrap_or_else(|| panic!("{rule}"));
            let body = &editor[at..at + editor[at..].find('}').unwrap()];
            body.split(&format!("{prop}: ")).nth(1).unwrap().split(';').next().unwrap().parse().unwrap()
        };
        let state = |rule: &str| (opacity(rule, "fill-opacity"), opacity(rule, "stroke-opacity"));
        let (hover, pressed) = (state(".iso-hit-area:hover {"), state(".iso-hit-area:active {"));
        assert!(hover.0 > 0.0 && pressed.0 > hover.0 && pressed.1 > hover.1, "{hover:?} {pressed:?}");
        // A state is not text or a control's edge: it has to be seen against the material it lies over, by the tint
        // inside or the dark band round it, whichever shows better there. The ratio to the bare material is at least
        // 1.5 hovered and 2 pressed, on every material.
        let seen = |mat: &str, (fill, stroke): (f64, f64)| contrast(mat, &blend(&tint, mat, fill)).max(contrast(mat, &blend(&casing, mat, stroke)));
        for m in crate::shared::catalogue::MATERIALS {
            let mat = token(app, &format!("mat-{}", m.id)).0.unwrap();
            let (h, p) = (seen(&mat, hover), seen(&mat, pressed));
            assert!(h >= 1.5, "{} hovered: {h:.2}", m.id);
            assert!(p >= 2.0 && p >= h, "{} pressed: {p:.2}", m.id);
        }
        assert!(editor.contains("touch-action: manipulation"));
    }

    #[test]
    fn the_boundaries_of_the_pieces_are_3_to_1_against_the_plate_and_every_lane_fill_in_both_themes() {
        let (app, editor) = (app_css(), editor_css());
        for rule in ["#drawing .iso-flat,\n#drawing .iso-top,\n#drawing .iso-side {"] {
            let at = editor.find(rule).unwrap_or_else(|| panic!("{rule}"));
            let body = &editor[at..at + editor[at..].find('}').unwrap()];
            let alpha: f64 = body.split("stroke-opacity: ").nth(1).unwrap().split(';').next().unwrap().parse().unwrap();
            let (ink_l, ink_d) = token(app, "ink");
            for (theme, ink, pick) in [("light", ink_l.unwrap(), 0), ("dark", ink_d.unwrap(), 1)] {
                for name in ["panel", "k-sidewalk", "k-planting", "k-bike", "k-travel", "k-bus", "k-parking", "k-median", "k-loading", "k-shoulder"] {
                    let t = token(app, name);
                    let under = if pick == 0 { t.0 } else { t.1 }.unwrap();
                    let seen = contrast(&blend(&ink, &under, alpha), &under);
                    assert!(seen >= 3.0, "{rule} {name} {theme}: {seen:.2}");
                }
            }
        }
    }

    #[test]
    fn the_accent_is_4_5_to_1_as_text_on_every_ground_it_is_set_on_and_under_its_ink() {
        let app = app_css();
        let accent = token(app, "accent");
        let ink = token(app, "accent-ink");
        let wash = token(app, "accent-wash");
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let pick = |t: &(Option<String>, Option<String>)| if i == 0 { t.0.clone() } else { t.1.clone() };
            let a = pick(&accent).unwrap();
            let mut grounds = vec![("panel", pick(&token(app, "panel"))), ("land", pick(&token(app, "land"))), ("fill", pick(&token(app, "fill")))];
            // The dark wash is translucent, so it is measured over the panel by the audit; the light one is a colour.
            grounds.push(("accent-wash", pick(&wash)));
            for (name, ground) in grounds {
                if let Some(g) = ground {
                    assert!(contrast(&a, &g) >= 4.5, "accent on {name} {theme}: {:.2}", contrast(&a, &g));
                }
            }
            let on = pick(&ink).unwrap();
            assert!(contrast(&a, &on) >= 4.5, "accent-ink on accent {theme}: {:.2}", contrast(&a, &on));
        }
    }

    #[test]
    fn a_change_s_card_is_4_5_to_1_as_text_on_the_panel_and_on_the_current_step_s_wash() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() };
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let panel = pick(&token(app, "panel"), i).unwrap();
            for name in ["ink", "ink-2", "ink-3"] {
                let c = pick(&token(app, name), i).unwrap();
                assert!(contrast(&c, &panel) >= 4.5, "{name} on the panel {theme}: {:.2}", contrast(&c, &panel));
            }
            // The current step's card is washed; the dark wash is translucent, so it is measured over the panel by the
            // audit, the light one is a colour.
            if let Some(wash) = pick(&token(app, "accent-wash"), i) {
                for name in ["ink", "ink-2"] {
                    let c = pick(&token(app, name), i).unwrap();
                    assert!(contrast(&c, &wash) >= 4.5, "{name} on the wash {theme}: {:.2}", contrast(&c, &wash));
                }
            }
        }
        let card = rule(editor, ".rev-card.now");
        assert!(card.contains("background: var(--accent-wash);") && card.contains("border: 2px solid var(--accent);"), "{card}");
        assert!(rule(editor, ".rev-card.now .rev-step").contains("color: var(--ink-2);"));
        assert!(rule(editor, ".rev-step").contains("color: var(--ink-3);"));
    }

    #[test]
    fn the_transform_dialog_s_text_is_4_5_to_1_on_the_panel_a_pointed_choice_and_a_chosen_one() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() };
        for (theme, i) in [("light", 0), ("dark", 1)] {
            // A choice's name, a tab's count, a family's heading, a template's reason and the captions; the dark wash is
            // translucent, so it is measured over the panel by the audit, the light one is a colour.
            let grounds =
                [("panel", pick(&token(app, "panel"), i)), ("fill", pick(&token(app, "fill"), i)), ("accent-wash", pick(&token(app, "accent-wash"), i))];
            for (ground, g) in grounds {
                let Some(g) = g else { continue };
                for name in ["ink", "ink-2"] {
                    let c = pick(&token(app, name), i).unwrap();
                    assert!(contrast(&c, &g) >= 4.5, "{name} on {ground} {theme}: {:.2}", contrast(&c, &g));
                }
            }
        }
        // The active choice's ring is the accent, 3:1 against what is under it (a non-text contrast).
        assert!(rule(editor, ".transform-list:focus-visible .transform-item.transform-active").contains("outline: 2px solid var(--accent);"));
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let accent = pick(&token(app, "accent"), i).unwrap();
            for ground in ["panel", "fill", "accent-wash"] {
                let Some(g) = pick(&token(app, ground), i) else { continue };
                assert!(contrast(&accent, &g) >= 3.0, "the active ring on {ground} {theme}: {:.2}", contrast(&accent, &g));
            }
        }
        assert!(rule(editor, ".transform-item[aria-selected=\"true\"]").contains("background: var(--accent-wash);"));
        assert!(rule(editor, ".transform-item:hover").contains("background: var(--fill);"));
        assert!(rule(editor, ".template-reason").contains("color: var(--ink-2);"));
        // Apply is the design system's primary button: the accent under its ink, measured with the accent.
        assert!(rule(include_str!("../../../../web/design-system/forge.css"), ".btn--primary").contains("color: var(--accent-ink);"));
    }

    /// The body of the rule whose selector line is `selector`.
    fn rule<'a>(css: &'a str, selector: &str) -> &'a str {
        let at = css.find(&format!("{selector} {{")).unwrap_or_else(|| panic!("{selector}"));
        &css[at..at + css[at..].find('}').unwrap()]
    }

    #[test]
    fn the_scenarios_disclosure_shares_the_standards_one_rule_in_the_accent_measured_on_the_panel() {
        let editor = editor_css();
        assert!(rule(editor, ".standards .fold__summary,\n.scenarios .fold__summary").contains("color: var(--accent);"));
        assert!(rule(editor, ".standards .fold__label,\n.scenarios .fold__label").contains("font-size: 13px;"));
    }

    #[test]
    fn a_disabled_radio_option_does_not_look_pressable_and_keeps_its_checked_fill() {
        let editor = editor_css();
        let rule_of = rule(editor, r#".opt[role="radio"][aria-disabled="true"]"#);
        assert!(rule_of.contains("cursor: default;"), "{rule_of}");
        // The checked fill is declared after the hover fill, so a checked option keeps it under the pointer.
        let (hover, checked) = (editor.find(".opt:hover {").unwrap(), editor.find(r#".opt[aria-checked="true"] {"#).unwrap());
        assert!(hover < checked);
    }

    /// Inside a page's locked controls (`shared::locked`, a disabled fieldset on a page shown read-only), a surface or
    /// curb choice, a field and a junction's turn look disabled: muted ink already pinned on the panel (ink-3, 4.5:1;
    /// the chosen one and a field's value ink-2, 4.5:1; a chosen read-only turn ink-2 on the fill, 4.5:1, as a destination chip holds text), no pointer and no hover fill or accent wash.
    #[test]
    fn a_locked_choice_field_and_turn_look_disabled_in_pinned_inks() {
        let (app, editor) = (app_css(), editor_css());
        let off = rule(editor, ".opt[role=\"radio\"]:disabled");
        assert!(off.contains("color: var(--ink-3);") && off.contains("cursor: default;"), "{off}");
        assert!(rule(editor, ".opt[role=\"radio\"]:disabled:hover").contains("background: transparent;"));
        let chosen = rule(editor, ".opt[role=\"checkbox\"][aria-checked=\"true\"]:disabled,\n.opt[role=\"radio\"][aria-checked=\"true\"]:disabled");
        assert!(chosen.contains("background: transparent;") && chosen.contains("color: var(--ink-2);"), "{chosen}");
        let field = rule(editor, ".wfield input:disabled,\n.var select:disabled,\n.var input[type=\"time\"]:disabled,\n.inspector select:disabled");
        assert!(field.contains("color: var(--ink-2);") && field.contains("cursor: default;") && field.contains("border-color: var(--rule);"), "{field}");
        // A Remove that cannot be pressed is not the red of one that can.
        assert!(app_css().contains(".btn--outline.danger:not(:disabled) {"));
        // A turn's locked look is only a read-only page's (`.turn.read-only`): an editable junction disables a turn it
        // cannot take (an unreachable or fixed street) and keeps its own look for it.
        assert!(!editor.contains(".turn[aria-pressed=\"true\"]:disabled"), "no locked look for every disabled turn");
        assert!(editor.contains(".turn[aria-pressed=\"false\"]:not(:disabled)::after,\n.turn.read-only[aria-pressed=\"false\"]::after {"));
        assert!(editor.contains(".turn.dest[aria-pressed=\"false\"]:not(:disabled)::after,\n.turn.dest.read-only[aria-pressed=\"false\"]::after {"));
        let turn = rule(editor, ".turn.read-only[aria-pressed=\"true\"]");
        assert!(turn.contains("background: var(--fill);") && turn.contains("color: var(--ink-2);"), "{turn}");
        // an unserved turn keeps its warning read-only: one rule with `.turn.bad[aria-pressed="true"]`, so they cannot drift
        let bad = rule(editor, ".turn.bad[aria-pressed=\"true\"],\n.turn.read-only.bad[aria-pressed=\"true\"]");
        assert!(bad.contains("background: var(--warn-wash);") && bad.contains("color: var(--warn);"), "{bad}");
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let (panel, fill) = (pick(&token(app, "panel"), i), pick(&token(app, "fill"), i));
            for name in ["ink-2", "ink-3"] {
                let c = pick(&token(app, name), i);
                assert!(contrast(&c, &panel) >= 4.5, "{name} on the panel {theme}: {:.2}", contrast(&c, &panel));
            }
            let ink = pick(&token(app, "ink-2"), i);
            // a chosen destination chip (`.turn.dest`) carries its street's 13px tag as well as the glyph: text, 4.5:1
            assert!(contrast(&ink, &fill) >= 4.5, "a chosen turn's glyph and tag, ink-2 on the fill {theme}: {:.2}", contrast(&ink, &fill));
        }
    }

    #[test]
    fn the_drawing_group_shows_its_focus_in_the_accent_ring_not_its_faint_line() {
        let editor = editor_css();
        let ring = rule(editor, ".wrap:focus-visible");
        assert!(ring.contains("outline: 2px solid var(--accent);"), "{ring}");
        // The accent is 3:1 against the plate and against the lightest and darkest grounds of the drawing.
        let app = app_css();
        let accent = token(app, "accent");
        for (a, ground) in [
            (&accent.0, token(app, "panel").0),
            (&accent.1, token(app, "panel").1),
            (&accent.0, Some("#e9f3fb".to_string())),
            (&accent.1, Some("#17222e".to_string())),
        ] {
            assert!(contrast(a.as_ref().unwrap(), ground.as_ref().unwrap()) >= 3.0);
        }
    }

    #[test]
    fn the_rows_text_selection_and_edges_are_measured_in_both_themes() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let (ink, sel, edge) = (pick(&token(editor, "zone-ink"), i), pick(&token(editor, "zone-sel"), i), pick(&token(editor, "zone-edge"), i));
            let (fill, panel) = (pick(&token(editor, "zone-fill"), i), pick(&token(app, "panel"), i));
            assert!(contrast(&ink, &fill) >= 4.5, "zone-ink on zone-fill {theme}: {:.2}", contrast(&ink, &fill));
            for (what, c) in [("zone-sel", &sel), ("zone-edge", &edge)] {
                for (name, ground) in [("zone-fill", &fill), ("panel", &panel)] {
                    assert!(contrast(c, ground) >= 3.0, "{what} against {name} {theme}: {:.2}", contrast(c, ground));
                }
            }
        }
        // Forced colours: the system's own colours, the chosen cell in Highlight and the edges in CanvasText.
        let at = editor.find("@media (forced-colors: active) {\n  .curb-cell").expect("forced-colours rules for the rows");
        let block = &editor[at..at + editor[at..].find("\n}\n").unwrap()];
        assert!(block.contains("outline-color: Highlight;") && block.contains("CanvasText"), "{block}");
        assert!(editor.contains("outline: 3px solid var(--zone-sel);"));
    }

    #[test]
    fn the_approach_mark_clears_three_to_one_on_the_road_and_the_ground_it_crosses_in_both_themes() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        let rule = editor.find("#drawing .approach-mark {").expect("the mark has a rule");
        let block = &editor[rule..rule + editor[rule..].find('}').unwrap()];
        assert!(block.contains("stroke: var(--ink-2);") && block.contains("pointer-events: none;"), "{block}");
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let (ink, road) = (pick(&token(app, "ink-2"), i), pick(&token(app, "road"), i));
            assert!(contrast(&ink, &road) >= 3.0, "ink-2 on the road {theme}: {:.2}", contrast(&ink, &road));
            // the marks run across the whole property width, so over the sidewalk and planting fills as well
            for ground in ["k-sidewalk", "k-planting"] {
                let fill = pick(&token(app, ground), i);
                assert!(contrast(&ink, &fill) >= 3.0, "ink-2 on {ground} {theme}: {:.2}", contrast(&ink, &fill));
            }
        }
        let forced = editor.find("  #drawing .approach-mark {\n    stroke: CanvasText;").expect("forced-colours rule");
        assert!(editor[..forced].rfind("@media (forced-colors: active)").is_some());
    }

    #[test]
    fn the_signal_phase_drawings_are_3_to_1_against_their_road_in_both_themes_and_have_forced_colours() {
        let editor = editor_css();
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let road = pick(&token(editor, "ph-road"), i);
            for name in ["ph-lit", "ph-muted"] {
                let ink = pick(&token(editor, name), i);
                assert!(contrast(&ink, &road) >= 3.0, "{name} on the road {theme}: {:.2}", contrast(&ink, &road));
            }
        }
        let forced = editor.find("  .phase-svg .ph-move .ph-line {\n    stroke: Highlight;").expect("forced-colours rule");
        assert!(editor[..forced].rfind("@media (forced-colors: active)").is_some());
        assert!(editor[..forced].contains(".phase-card[aria-current=\"true\"] {\n    outline: 2px solid Highlight;"));
        // The selected card is told apart by more than its colour: a thicker border and a check mark, both in the
        // accent, which is 3:1 against the panel and the wash (measured above).
        let card = rule(editor, ".phase-card[aria-current=\"true\"]");
        assert!(card.contains("border-color: var(--accent);") && card.contains("inset 0 0 0 2px var(--accent)"), "{card}");
        let tick = rule(editor, ".phase-card[aria-current=\"true\"]::after");
        assert!(tick.contains("content: \"\\2713\" / \"\";") && tick.contains("color: var(--accent);"), "{tick}");
        // The mark stands in room every card keeps at its top (so choosing a card moves nothing), clear of the drawing
        // and of its lit strokes: it sits 4px down and a line of the card's font is under 18px, so 22px is enough.
        assert!(tick.contains("inset-block-start: 4px;"), "{tick}");
        let base = rule(editor, ".phase-card");
        assert!(base.contains("padding-block-start: 22px;"), "{base}");
    }

    #[test]
    fn a_movement_that_meets_something_is_3_to_1_on_its_road_and_its_warning_text_4_5_to_1_with_forced_colours() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let (warn, road, panel) = (pick(&token(app, "warn"), i), pick(&token(editor, "ph-road"), i), pick(&token(app, "panel"), i));
            assert!(contrast(&warn, &road) >= 3.0, "warn on the phase road {theme}: {:.2}", contrast(&warn, &road));
            assert!(contrast(&warn, &panel) >= 4.5, "warning text on the panel {theme}: {:.2}", contrast(&warn, &panel));
        }
        let wash = token(app, "warn-wash").0.expect("a light wash");
        let warn = token(app, "warn").0.unwrap();
        assert!(contrast(&warn, &wash) >= 4.5, "warning text on its wash: {:.2}", contrast(&warn, &wash));
        // Dark: the wash is translucent, so it is measured composited over the dark panel it lies on.
        let at = app.find("--warn-wash: ").unwrap();
        let rgb = &app[at..at + app[at..].find(';').unwrap()];
        let rgb = &rgb[rgb.find("rgb(").expect("a translucent dark wash") + 4..];
        let n: Vec<f64> = rgb[..rgb.find(')').unwrap()].split(|c: char| c == ' ' || c == '/').filter(|t| !t.is_empty()).map(|t| t.parse().unwrap()).collect();
        let panel = pick(&token(app, "panel"), 1);
        let under: Vec<f64> = (0..3).map(|k| f64::from(u8::from_str_radix(&panel[1 + 2 * k..3 + 2 * k], 16).unwrap())).collect();
        let washed = format!("#{}", (0..3).map(|k| format!("{:02x}", (n[k] * n[3] + under[k] * (1.0 - n[3])).round() as u8)).collect::<String>());
        let dark_warn = pick(&token(app, "warn"), 1);
        assert!(contrast(&dark_warn, &washed) >= 4.5, "warning text on its wash over the panel, dark: {:.2}", contrast(&dark_warn, &washed));
        let line = rule(editor, ".phase-svg .ph-move.warn .ph-line");
        assert!(line.contains("stroke: var(--warn);"), "{line}");
        let list = rule(editor, ".phase-conflicts");
        assert!(list.contains("color: var(--warn);") && list.contains("background: var(--warn-wash);"), "{list}");
        let forced = editor.find("  .phase-svg .ph-move.warn .ph-line {\n    stroke: Mark;").expect("forced-colours rule");
        assert!(editor[..forced].rfind("@media (forced-colors: active)").is_some());
    }

    #[test]
    fn the_impact_card_s_verdict_is_4_5_to_1_as_text_in_both_themes_and_has_forced_colours() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let panel = pick(&token(app, "panel"), i);
            // The text of each verdict (and of the lines above it), whose bar is drawn in the text's own colour.
            for name in ["ok", "warn", "ink", "ink-2", "ink-3"] {
                let c = pick(&token(app, name), i);
                assert!(contrast(&c, &panel) >= 4.5, "{name} as text on the panel {theme}: {:.2}", contrast(&c, &panel));
            }
        }
        for (class, colour) in [("improved", "var(--ok)"), ("regressed", "var(--warn)"), ("mixed", "var(--ink)")] {
            let r = rule(editor, &format!(".impact-verdict.{class}"));
            assert!(r.contains(&format!("color: {colour};")), "{r}");
        }
        let base = rule(editor, ".impact-verdict");
        assert!(!base.contains("border-inline") && base.contains("color: var(--ink-2);"), "{base}");
        let forced = editor.find("@media (forced-colors: active) {\n  .impact-verdict,").expect("a forced-colours rule for the verdict");
        let forced = &editor[forced..];
        let forced = &forced[..forced.find("\n}\n").unwrap()];
        assert!(forced.contains("color: CanvasText;") && !forced.contains("border-inline"), "{forced}");
    }

    #[test]
    fn a_disabled_template_or_item_to_add_and_its_reason_are_ink_2_on_the_panel_at_4_5_to_1_in_both_themes() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let (ink, panel) = (pick(&token(app, "ink-2"), i), pick(&token(app, "panel"), i));
            assert!(contrast(&ink, &panel) >= 4.5, "ink-2 on the panel {theme}: {:.2}", contrast(&ink, &panel));
        }
        for selector in [".template-item[aria-disabled=\"true\"]", ".template-reason", ".add-item[aria-disabled=\"true\"]", ".add-reason"] {
            assert!(rule(editor, selector).contains("color: var(--ink-2);"), "{selector}");
        }
    }

    #[test]
    fn a_tab_reads_on_its_track_and_the_chosen_one_on_its_own_ground_in_both_themes() {
        let app = app_css();
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        // The design system's tabs under CityLoom's tokens (the notes, the add menu's topics, the Transform groups).
        for (token, value) in
            [("--tabs-bg", "var(--fill)"), ("--tab-color", "var(--ink-2)"), ("--tab-current", "var(--accent)"), ("--tab-current-bg", "var(--panel)")]
        {
            assert!(app.contains(&format!("{token}: {value};")), "{token}");
        }
        for (theme, i) in [("light", 0), ("dark", 1)] {
            for (ink, ground) in [("ink-2", "fill"), ("accent", "panel"), ("ink-2", "panel")] {
                let (ink_colour, ground_colour) = (pick(&token(app, ink), i), pick(&token(app, ground), i));
                let ratio = contrast(&ink_colour, &ground_colour);
                assert!(ratio >= 4.5, "{ink} on {ground} {theme}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn the_outline_of_a_curbside_use_too_near_a_crossing_clears_three_to_one_on_every_use_in_both_themes() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        let rule = editor.find("#drawing .curb-use.curb-use-bad {").expect("the outline has a rule");
        let block = &editor[rule..rule + editor[rule..].find('}').unwrap()];
        assert!(block.contains("stroke: var(--ink);"), "{block}");
        assert!(editor.contains("  #drawing .curb-use.curb-use-bad {\n    stroke: Highlight;"), "forced-colours rule");
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let ink = pick(&token(app, "ink"), i);
            for ground in ["k-parking", "k-loading", "k-planting", "k-terrace", "k-bikerack", "k-sidewalk"] {
                let fill = pick(&token(app, ground), i);
                assert!(contrast(&ink, &fill) >= 3.0, "ink on {ground} {theme}: {:.2}", contrast(&ink, &fill));
            }
        }
    }

    #[test]
    fn the_stop_marks_clear_three_to_one_on_the_road_in_both_themes() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for class in ["stop-pad", "stop-dwell", "stop-run", "stop-post", "stop-shelter"] {
            // the rule that names the class (alone or in a list) up to its closing brace
            let rule = editor.find(&format!("\n#drawing .{class}")).unwrap_or_else(|| panic!("{class} has a rule")) + 1;
            let block = &editor[rule..rule + editor[rule..].find('}').unwrap()];
            assert!(block.contains("pointer-events: none;") && block.contains("var(--accent"), "{class}: {block}");
            let forced = editor.find(&format!("\n  #drawing .{class}")).unwrap_or_else(|| panic!("{class} has a forced-colours rule"));
            assert!(editor[..forced].rfind("@media (forced-colors: active)").is_some_and(|m| !editor[m..forced].contains("\n}\n")), "{class}");
        }
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let (accent, road) = (pick(&token(app, "accent"), i), pick(&token(app, "road"), i));
            assert!(contrast(&accent, &road) >= 3.0, "accent on the road {theme}: {:.2}", contrast(&accent, &road));
            // the wash under the outline (the dark one is translucent over the road, which is measured above)
            let wash = token(app, "accent-wash");
            if let Some(wash) = if i == 0 { wash.0 } else { wash.1 } {
                assert!(contrast(&accent, &wash) >= 3.0, "accent on its wash {theme}: {:.2}", contrast(&accent, &wash));
            }
            for ground in ["k-sidewalk", "k-planting"] {
                let fill = pick(&token(app, ground), i);
                assert!(contrast(&accent, &fill) >= 3.0, "accent on {ground} {theme}: {:.2}", contrast(&accent, &fill));
            }
        }
    }

    #[test]
    fn the_junction_in_2_5d_outlines_its_selection_in_the_two_tones_and_is_pressed_with_a_tap() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        // The outline is the street page's two tones (no new colour): over the panel and every surface the junction
        // lays, one of the two stands out at 3:1, in both themes.
        let (line, casing) = (token(editor, "iso-sel").0.unwrap(), token(editor, "iso-sel-casing").0.unwrap());
        for (theme, i) in [("light", 0), ("dark", 1)] {
            for ground in ["panel", "road", "k-sidewalk", "k-planting", "k-bike", "k-travel", "k-bus", "k-parking", "k-median", "k-loading", "k-shoulder"] {
                let under = pick(&token(app, ground), i);
                let best = contrast(&line, &under).max(contrast(&casing, &under));
                assert!(best >= 3.0, "the selection outline on {ground} {theme}: {best:.2}");
            }
        }
        // It is drawn as the casing under the line, in the system colours when the page's are forced.
        assert!(editor.contains("\n.iso-sel {\n  stroke: var(--iso-sel);") && editor.contains("\n.iso-sel-casing {\n  stroke: var(--iso-sel-casing);"));
        let forced = editor.find("  #drawing .iso-junction .iso-sel {\n    stroke: Highlight;").expect("forced-colours rule for the line");
        assert!(editor[..forced].rfind("@media (forced-colors: active)").is_some_and(|m| !editor[m..forced].contains("\n}\n")));
        assert!(editor.contains("  #drawing .iso-junction .iso-sel-casing,\n  #drawing .iso-junction .iso-casing,"));
        // What is only looked at lets a press through; what is pressed asks for a tap and no double-tap zoom.
        assert!(rule(editor, "#drawing .iso-junction *").contains("pointer-events: none;"));
        let pressed = rule(editor, "#drawing .iso-junction [data-role]");
        assert!(pressed.contains("cursor: pointer;") && pressed.contains("touch-action: manipulation;"), "{pressed}");
        // A lane under the pointer or selected is shaded in the accent's wash, which the accent clears 3:1 on (measured above).
        assert!(rule(editor, "#drawing .lane-hit:hover,\n#drawing .lane-hit.on").contains("fill: var(--accent-wash);"));
    }

    #[test]
    fn the_junction_s_zebra_and_stop_line_are_pavement_paint_that_clears_three_to_one_on_every_material() {
        let (app, editor) = (app_css(), editor_css());
        let rule_of = rule(editor, "#drawing .iso-zebra,\n#drawing .iso-stopline");
        assert!(rule_of.contains("fill: var(--iso-paint-white);") && rule_of.contains("stroke: var(--iso-paint-edge);"), "{rule_of}");
        // The ink-2 they were filled with is below 3:1 on the asphalt in the light theme: the paint's fill, or the hairline round
        // it, stands out from every material in both themes.
        let (white_l, white_d) = token(editor, "iso-paint-white");
        let edge = token(editor, "iso-paint-edge").0.unwrap();
        for m in crate::shared::catalogue::MATERIALS {
            let mat = token(app, &format!("mat-{}", m.id)).0.unwrap();
            for (theme, fill) in [("light", white_l.clone().unwrap()), ("dark", white_d.clone().unwrap())] {
                let best = contrast(&fill, &mat).max(contrast(&edge, &mat));
                assert!(best >= 3.0, "{} {theme}: {best:.2}", m.id);
            }
        }
        let forced = editor.find("  #drawing .iso-zebra,\n  #drawing .iso-stopline {").expect("forced-colours rule");
        assert!(editor[..forced].rfind("@media (forced-colors: active)").is_some_and(|m| !editor[m..forced].contains("\n}\n")));
    }

    #[test]
    fn the_marks_the_2_5d_draws_on_the_ground_clear_three_to_one_on_their_casing_in_both_themes_and_have_forced_colours() {
        let (app, editor) = (app_css(), editor_css());
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        let dark_casing = token(editor, "iso-sel-casing").0.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let panel = pick(&token(app, "panel"), i);
            // A mark lies on any surface, so it is measured against the casing it is drawn on: the panel's colour.
            for name in ["ink", "ink-2", "ink-3", "accent"] {
                let line = pick(&token(app, name), i);
                assert!(contrast(&line, &panel) >= 3.0, "{name} on the panel {theme}: {:.2}", contrast(&line, &panel));
            }
            // A warning is on the dark casing, which the panel's colour would not do for the amber.
            let warn = token(app, "warn-line").0.unwrap();
            assert!(contrast(&warn, &dark_casing) >= 3.0, "warning on its casing {theme}: {:.2}", contrast(&warn, &dark_casing));
        }
        // The casings are the colours said, and the forced colours turn every kind of mark into system colours.
        assert!(rule(editor, "#drawing .iso-junction .iso-casing").contains("stroke: var(--panel);"));
        assert!(rule(editor, "#drawing .iso-junction .iso-casing.warn").contains("stroke: var(--iso-sel-casing);"));
        let forced = editor.find("  #drawing .iso-junction .lane-arrow path:not(.halo),").expect("forced-colours rule for the marks");
        assert!(editor[..forced].rfind("@media (forced-colors: active)").is_some_and(|m| !editor[m..forced].contains("\n}\n")));
        for class in [".mv", ".dim-warn", ".curb-line.bad", ".stop-post circle", ".iso-casing.warn"] {
            assert!(editor[forced - 400..].contains(&format!("#drawing .iso-junction {class}")), "{class}");
        }
    }

    /// The dark value of a `light-dark(…, rgb(r g b / a))` token, as a hex colour and its alpha; fails when the token
    /// is not written so.
    fn translucent_dark(css: &str, name: &str) -> (String, f64) {
        let at = css.find(&format!("--{name}: ")).unwrap_or_else(|| panic!("--{name}"));
        let line = &css[at..at + css[at..].find(';').unwrap()];
        // The dark value is light-dark()'s second, so the last rgb() of the line.
        let rgb = line.rsplit_once("rgb(").map(|(_, r)| r).unwrap_or_else(|| panic!("--{name} has no rgb() value: {line}"));
        let rgb = rgb.split(')').next().unwrap();
        let (channels, alpha) = rgb.split_once('/').unwrap_or_else(|| panic!("--{name} has no alpha: {line}"));
        let c: Vec<u8> = channels.split_whitespace().map(|v| v.parse().unwrap()).collect();
        assert_eq!(c.len(), 3, "{line}");
        (format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]), alpha.trim().parse().unwrap())
    }

    #[test]
    fn the_cleared_edits_notice_is_warn_on_its_wash_over_an_opaque_panel_in_both_themes() {
        let app = app_css();
        // It floats over the map, so its translucent dark wash is laid on the panel's colour, not on whatever is under it.
        let notice = rule(app, ".shell-notice");
        assert!(notice.contains("background: var(--panel);"), "{notice}");
        assert!(app.contains("--notice-warning-bg: var(--warn-wash);"), "the shared notice's warning is on CityLoom's wash");
        // A fork that failed (#223) is said in the same colours, inside the fork's accent notice, so it reads as a failure.
        let failed = rule(app, ".fork-notice .fork-error");
        assert!(failed.contains("background: linear-gradient(var(--warn-wash), var(--warn-wash)), var(--panel);"), "{failed}");
        assert!(failed.contains("color: var(--warn);"), "{failed}");
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let pick = |name: &str| {
                let t = token(app, name);
                if i == 0 { t.0 } else { t.1 }
            };
            let panel = pick("panel").unwrap();
            let wash = match pick("warn-wash") {
                Some(opaque) => opaque,
                None => {
                    let (colour, alpha) = translucent_dark(app, "warn-wash");
                    blend(&colour, &panel, alpha)
                }
            };
            let warn = pick("warn").unwrap();
            assert!(contrast(&warn, &wash) >= 4.5, "warn on its wash over the panel {theme}: {:.2}", contrast(&warn, &wash));
        }
    }

    #[test]
    fn the_list_of_projects_text_fields_and_buttons_clear_aa_in_both_themes() {
        let (app, home) = (app_css(), include_str!("../../../../web/home.css"));
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let pick = |name: &str| {
                let t = token(app, name);
                if i == 0 { t.0 } else { t.1 }
            };
            let panel = pick("panel").unwrap();
            // The dark wash is translucent: it is measured over the panel it sits on.
            let wash = pick("warn-wash").unwrap_or_else(|| blend("#f59e0b", &panel, 0.18));
            let text = [
                ("accent (a project's name) on panel", pick("accent").unwrap(), panel.clone()),
                ("ink-2 (area, date, empty list) on panel", pick("ink-2").unwrap(), panel.clone()),
                ("warn (a refusal) on panel", pick("warn").unwrap(), panel.clone()),
                ("ink (the notice, the question) on warn-wash", pick("ink").unwrap(), wash.clone()),
                ("accent-ink on accent (Create project)", pick("accent-ink").unwrap(), pick("accent").unwrap()),
            ];
            for (what, fg, bg) in text {
                assert!(contrast(&fg, &bg) >= 4.5, "{what} {theme}: {:.2}", contrast(&fg, &bg));
            }
            let edges =
                [("field-line (a name field) on panel", pick("field-line").unwrap()), ("danger (Delete the project) on panel", pick("danger").unwrap())];
            for (what, edge) in edges {
                assert!(contrast(&edge, &panel) >= 3.0, "{what} {theme}: {:.2}", contrast(&edge, &panel));
            }
        }
        // The rules use those tokens.
        assert!(rule(home, ".projects .record__title").contains("color: var(--accent);"));
        assert!(rule(home, ".projects .record__detail").contains("color: var(--ink-2);"));
        assert!(rule(home, ".project-error").contains("color: var(--warn);"));
        // The fields, the notice and the question are the design system's, on CityLoom's tokens.
        assert!(app.contains("--field-error: var(--warn);") && app.contains("--notice-warning-bg: var(--warn-wash);"));
    }

    /// The present page (CLM-126) is light whatever the app's theme: only the light tokens are measured.
    #[test]
    fn the_present_page_s_text_and_edges_clear_aa() {
        let (app, present) = (app_css(), include_str!("../../../../web/present.css"));
        let pick = |name: &str| token(app, name).0.unwrap_or_else(|| panic!("--{name} is no solid colour"));
        let panel = pick("panel");
        for (what, fg, bg) in [
            ("ink (the title, the line) on the stage", pick("ink"), panel.clone()),
            ("ink-2 (captions, the counter) on the stage", pick("ink-2"), panel.clone()),
            ("accent-ink on accent (Start)", pick("accent-ink"), pick("accent")),
            ("ink on warn-wash (a notice)", pick("ink"), pick("warn-wash")),
        ] {
            assert!(contrast(&fg, &bg) >= 4.5, "{what}: {:.2}", contrast(&fg, &bg));
        }
        let edge = contrast(&pick("field-line"), &panel);
        assert!(edge >= 3.0, "the edge of a canvas, a figure and Leave: {edge:.2}");
        declares(present, ".present-stage", &["background: var(--panel);", "color: var(--ink);"]);
        declares(present, ".present-box figcaption,\n.present-counter", &["color: var(--ink-2);"]);
        declares(present, ".present-label", &["background: var(--panel);", "color: var(--ink);"]);
        declares(present, ".present-notice .notice", &["background: var(--warn-wash);", "color: var(--ink);"]);
        declares(present, "#present-leave", &["border-color: var(--field-line);"]);
    }

    /// The plan's two-tone lines, `(line, casing)`, each pair 3:1 to itself and, by one of its two tones, against
    /// every material a band is drawn in and the panel the things beside the bands lie on, in both themes (the
    /// tones, like the materials, are one colour in either theme). The contrast of a mark is carried by these edge
    /// strokes, a light line on a wider dark casing, never by the translucent fills inside them, which only tint.
    fn two_tones_hold_on_the_plan(line: &str, casing: &str) {
        let (app, editor) = (app_css(), editor_css());
        let (line, casing) = (token(editor, line).0.unwrap(), token(editor, casing).0.unwrap());
        assert!(contrast(&line, &casing) >= 3.0, "line against casing: {:.2}", contrast(&line, &casing));
        let (panel_light, panel_dark) = token(app, "panel");
        let mut grounds: Vec<(String, String)> =
            crate::shared::catalogue::MATERIALS.iter().map(|m| (m.id.to_string(), token(app, &format!("mat-{}", m.id)).0.unwrap())).collect();
        grounds.push(("panel light".to_string(), panel_light.unwrap()));
        grounds.push(("panel dark".to_string(), panel_dark.unwrap()));
        for (name, ground) in grounds {
            let best = contrast(&line, &ground).max(contrast(&casing, &ground));
            assert!(best >= 3.0, "{name}: {best:.2}");
        }
    }

    /// `rule` declares each of `declarations`.
    fn declares(css: &str, selector: &str, declarations: &[&str]) {
        let body = rule(css, selector);
        for d in declarations {
            assert!(body.contains(d), "{selector} declares {d}");
        }
    }

    #[test]
    fn plan_pick_edge_has_3_to_1_on_every_band_material() {
        two_tones_hold_on_the_plan("plan-pick-edge", "plan-pick-casing");
        let editor = editor_css();
        // The pick and the chosen thing: the light edge drawn over a casing twice its width, so the casing shows on
        // both sides of it; a handle is the casing edged in the light tone.
        declares(editor, ".plan-pick-casing", &["stroke: var(--plan-pick-casing);", "stroke-width: 4;"]);
        declares(editor, ".plan-pick", &["stroke: var(--plan-pick-edge);", "stroke-width: 2;", "fill: var(--plan-pick-edge);"]);
        declares(editor, ".plan-handle", &["fill: var(--plan-pick-casing);", "stroke: var(--plan-pick-edge);"]);
        declares(editor, ".plan-chosen .plan-thing-casing", &["stroke: var(--plan-pick-casing);", "stroke-width: 4;"]);
        declares(editor, ".plan-chosen .plan-thing-mark", &["stroke: var(--plan-pick-edge);", "stroke-width: 2;"]);
        assert!(!editor.contains("--plan-pick:"), "the tint is the edge's colour, not a token of its own");
    }

    #[test]
    fn the_plans_marks_have_3_to_1_on_every_band_material() {
        two_tones_hold_on_the_plan("plan-mark", "plan-mark-casing");
        let editor = editor_css();
        // Every mark (a boundary, a cut end, a taper, a thing) is the light line over the dark casing, twice as wide.
        declares(
            editor,
            ".plan-boundary-casing,\n.plan-cut-casing,\n.plan-taper-casing,\n.plan-thing-casing",
            &["stroke: var(--plan-mark-casing);", "stroke-width: 4;"],
        );
        declares(editor, ".plan-boundary-line,\n.plan-cut-line", &["stroke: var(--plan-mark);", "stroke-width: 2;"]);
        declares(editor, ".plan-taper", &["stroke: var(--plan-mark);", "stroke-width: 2;"]);
        declares(editor, ".plan-thing-mark", &["stroke: var(--plan-mark);", "stroke-width: 2;"]);
        // No kind of thing has an edge of its own that the pair above does not measure.
        assert_eq!(editor.matches("\n.plan-thing-mark {").count(), 1);
        assert!(!editor.contains(".plan-thing["), "no thing is drawn in colours of its own");
    }

    /// The combobox's list (`cityloom_ui`): its words read at 4.5:1 on the panel and on the wash of the active or pointed
    /// option, and the active option's outline is 3:1 against both, since the wash alone is too faint to show which it is.
    #[test]
    fn a_combobox_s_options_clear_aa_and_the_active_one_is_outlined() {
        let app = app_css();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let pick = |name: &str| {
                let t = token(app, name);
                if i == 0 { t.0 } else { t.1 }
            };
            let panel = pick("panel").unwrap();
            // The dark wash is translucent: it is laid over the panel.
            let wash = pick("accent-wash").unwrap_or_else(|| blend("#8ab4ff", &panel, 0.16));
            for (ground, under) in [("the panel", &panel), ("the wash", &wash)] {
                for name in ["ink", "ink-2"] {
                    let seen = contrast(&pick(name).unwrap(), under);
                    assert!(seen >= 4.5, "{name} on {ground} {theme}: {seen:.2}");
                }
                let seen = contrast(&pick("accent").unwrap(), under);
                assert!(seen >= 3.0, "the outline on {ground} {theme}: {seen:.2}");
            }
        }
        declares(app, ".combo-pop", &["background: var(--panel);", "border: 1px solid var(--field-line);", "color: var(--ink);"]);
        declares(app, ".combo-opt", &["min-height: 44px;"]);
        declares(app, ".combo-opt:hover", &["background: var(--accent-wash);"]);
        declares(app, ".combo-opt[aria-selected=\"true\"]", &["background: var(--accent-wash);", "outline: 2px solid var(--accent);"]);
        declares(app, ".combo-detail", &["color: var(--ink-2);"]);
    }

    /// The share page (#221): its Delete answer is drawn as the home page's, its edge clearing 3:1, and the question
    /// before deleting a link reads at 4.5:1 on its wash, as the home page's does.
    #[test]
    fn the_share_page_s_question_and_its_danger_answer_clear_aa_in_both_themes() {
        let app = app_css();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let pick = |name: &str| {
                let t = token(app, name);
                if i == 0 { t.0 } else { t.1 }
            };
            let panel = pick("panel").unwrap();
            let wash = pick("warn-wash").unwrap_or_else(|| blend("#f59e0b", &panel, 0.18));
            let ink = pick("ink").unwrap();
            assert!(contrast(&ink, &wash) >= 4.5, "ink (the question) on warn-wash {theme}: {:.2}", contrast(&ink, &wash));
            let bad = pick("danger").unwrap();
            assert!(contrast(&bad, &panel) >= 3.0, "danger (Delete the link) on panel {theme}: {:.2}", contrast(&bad, &panel));
            assert!(contrast(&ink, &panel) >= 4.5, "ink (the Delete answer's words) on panel {theme}: {:.2}", contrast(&ink, &panel));
        }
        assert!(app.contains("--notice-warning-bg: var(--warn-wash);"), "the design system's question is on the wash");
    }

    /// A button that removes (`.btn--outline.danger`) is the danger colour as text on the panel and, under the pointer, the
    /// danger colour's ink on a danger fill, as the answer that deletes (the design system's `btn--danger`) always is.
    #[test]
    fn the_danger_button_s_text_and_its_pointed_fill_clear_4_5_to_1_on_the_panel_in_both_themes() {
        let app = app_css();
        let pick = |t: &(Option<String>, Option<String>), i: usize| if i == 0 { t.0.clone() } else { t.1.clone() }.unwrap();
        for (theme, i) in [("light", 0), ("dark", 1)] {
            let (danger, panel) = (pick(&token(app, "danger"), i), pick(&token(app, "panel"), i));
            let seen = contrast(&danger, &panel);
            assert!(seen >= 4.5, "danger on the panel, {theme}: {seen:.2}");
            let seen = contrast(&pick(&token(app, "danger-ink"), i), &danger);
            assert!(seen >= 4.5, "danger-ink on a danger fill, {theme}: {seen:.2}");
        }
        declares(app, ".btn--outline.danger:not(:disabled)", &["color: var(--danger);"]);
        declares(app, ".btn--outline.danger:hover:not(:disabled, [aria-disabled=\"true\"])", &["background: var(--danger);", "color: var(--danger-ink);"]);
    }

    /// The map's attribution links show their focus as a dark ring in a white halo, the same in both themes: the ring
    /// clears 3:1 on its halo and on MapLibre's box, white when compact and half-white otherwise (over black, the
    /// darkest the box gets).
    #[test]
    fn the_attribution_links_focus_ring_clears_3_to_1_on_its_halo_and_on_maplibre_s_pale_box() {
        let app = app_css();
        let (ring, halo) = (token(app, "attrib-ring"), token(app, "attrib-halo"));
        assert!(ring.0.is_some() && ring.0 == ring.1, "one ring for both themes: {ring:?}");
        assert!(halo.0.is_some() && halo.0 == halo.1, "one halo for both themes: {halo:?}");
        let (ring, halo) = (ring.0.unwrap(), halo.0.unwrap());
        for (ground, under) in
            [("its halo", halo), ("the compact box", "#ffffff".to_string()), ("the half-white box over black", blend("#ffffff", "#000000", 0.5))]
        {
            let seen = contrast(&ring, &under);
            assert!(seen >= 3.0, "the attribution's focus ring on {ground}: {seen:.2}");
        }
        declares(app, ".maplibregl-ctrl-attrib a:focus-visible", &["outline: 2px solid var(--attrib-ring);", "box-shadow: 0 0 0 4px var(--attrib-halo);"]);
    }

    /// The vendored files are the design system's at the release `Cargo.toml` pins: after moving that `tag`, copy
    /// them again from the design system's `styles/` at it.
    #[test]
    fn the_vendored_design_system_is_the_pinned_release_s() {
        use design_system_cityloom as release;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/design-system");
        let mut files: Vec<(&str, &[u8])> = vec![
            ("forge.css", release::CSS.as_bytes()),
            ("cityloom.css", release::BRAND_CSS.as_bytes()),
            ("cityloom-editor.css", release::EDITOR_CSS.as_bytes()),
            ("fonts/cityloom.css", release::BRAND_FONTS_CSS.as_bytes()),
        ];
        let fonts: Vec<_> = release::BRAND_FONT_FILES.iter().map(|(name, bytes)| (format!("fonts/{name}"), *bytes)).collect();
        files.extend(fonts.iter().map(|(name, bytes)| (name.as_str(), *bytes)));
        for (name, bytes) in files {
            let ours = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("web/design-system/{name}: {e}"));
            assert!(
                ours == bytes,
                "web/design-system/{name} differs from the pinned design system: copy it from the design system's styles/ at the tag in Cargo.toml"
            );
        }
    }

    /// Every token of the two stylesheets is in the brand, once: the stylesheets no longer declare any.
    #[test]
    fn the_stylesheets_declare_no_token_of_their_own() {
        for (name, css) in [("app.css", include_str!("../../../../web/app.css")), ("editor.css", include_str!("../../../../web/editor.css"))] {
            let declared: Vec<_> = css.lines().filter(|l| l.trim_start().starts_with("--") && l.contains(": light-dark(")).collect();
            assert!(declared.is_empty(), "{name} declares a colour token: {declared:?} (they live in web/design-system/cityloom.css)");
        }
        assert!(BRAND.contains("--accent: light-dark(") && EDITOR_BRAND.contains("--iso-sel:"));
        assert!(EDITOR_BRAND.contains("--panel-w: 300px") && BRAND.contains("--panel-w: 360px"), "the editors override the map's panel width");
    }
}
