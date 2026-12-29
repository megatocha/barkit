//! Which language to speak. The texts themselves belong to the programs.

use crate::shell;

/// The place in `tags` of the language that a tag of Windows means: `de` and `de-AT` are both German.
pub fn find(tags: &[&str], tag: &str) -> Option<usize> {
    let tag = tag.to_lowercase();
    // Traditional Chinese is a different script, not a flavour of the simplified one.
    if tag.starts_with("zh") && tag.split('-').any(|part| ["hant", "tw", "hk", "mo"].contains(&part)) {
        return None;
    }
    let primary = |tag: &str| tag.split('-').next().unwrap_or_default().to_lowercase();
    let exact = tags.iter().position(|t| t.to_lowercase() == tag);
    exact.or_else(|| tags.iter().position(|t| primary(t) == primary(&tag)))
}

/// The first language from the Windows list that the program speaks.
pub fn preferred(tags: &[&str]) -> Option<usize> {
    shell::languages().iter().find_map(|tag| find(tags, tag))
}

/// Puts values into `{places}` of a text.
pub fn fill<const N: usize>(text: &str, values: [(&str, &str); N]) -> String {
    values.iter().fold(text.into(), |text: String, (place, value)| text.replace(&format!("{{{place}}}"), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_closest_language() {
        let tags = ["en", "pt-BR", "zh-CN", "uk"];
        let found = ["en-GB", "pt-br", "pt-PT", "zh-Hans-SG", "uk-UA"].map(|tag| find(&tags, tag));
        assert_eq!(found, [Some(0), Some(1), Some(1), Some(2), Some(3)]);
        assert_eq!(["zh-TW", "zh-Hant-HK", "fr", "", "system"].map(|tag| find(&tags, tag)), [None; 5]);
    }

    #[test]
    fn fills_places() {
        assert_eq!(fill("{n} of {all}, {n}", [("n", "2"), ("all", "5")]), "2 of 5, 2");
    }
}
