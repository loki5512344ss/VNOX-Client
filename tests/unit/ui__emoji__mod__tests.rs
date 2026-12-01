
use super::{decode, entries, images, normalize, search};

#[test]
fn every_catalog_row_has_a_decodable_image() {
    assert!(entries().len() > 150);
    for entry in entries() {
        let bytes = images::IMAGES
            .iter()
            .find(|(code, _)| *code == entry.code)
            .unwrap_or_else(|| panic!("image for {}", entry.code))
            .1;
        assert!(decode(bytes).is_some(), "{} must decode", entry.code);
    }
}

#[test]
fn search_understands_english_and_russian() {
    let find = |query: &str| -> Vec<&str> {
        search(-1, query)
            .into_iter()
            .map(|i| entries()[i].glyph)
            .collect()
    };
    assert!(find("fire").contains(&"🔥"));
    assert!(find("огонь").contains(&"🔥"));
    assert!(find("лайк").contains(&"👍"));
    assert!(find("zzzz-no-such-emoji").is_empty());
    assert!(search(1, "").len() < search(-1, "").len());
}

#[test]
fn selector_variants_share_an_image() {
    assert!(entries().iter().any(|e| normalize(e.glyph) == "❤"));
}
