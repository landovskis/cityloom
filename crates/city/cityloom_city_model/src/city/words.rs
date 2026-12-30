use cityloom_util_text_model::i18n::Resources;

/// What the city says (the names it invents), in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };
