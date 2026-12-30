//! Holds the vendored design system to the release the crates pin: it names that crate, which only a browser build has.

/// The vendored files are the design system's at the release third_party/ pins: after moving that `tag`, copy
/// them again from the design system's `styles/` at it.
#[test]
fn the_vendored_design_system_is_the_pinned_release_s() {
    use design_system_cityloom as release;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/design-system");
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
            "web/design-system/{name} differs from the pinned design system: copy it from the design system's styles/ at the tag in third_party/crates.MODULE.bazel"
        );
    }
}
