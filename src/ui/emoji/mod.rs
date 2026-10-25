//! Emoji picker data: a bundled catalog of Noto Emoji images (Apache-2.0, see
//! `docs/THIRD_PARTY.md`) with English and Russian search keywords.
//!
//! Colour emoji are drawn from the embedded PNG images rather than from a system font. Many
//! machines have no colour emoji font and Slint's renderers would then show empty boxes.
mod images;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};

use crate::ui::slint::{EmojiCatalog, EmojiItem, MainWindow};

/// One catalog row of `catalog.tsv`: code, category, glyph, English keywords, Russian keywords.
struct Entry {
    code: &'static str,
    category: i32,
    glyph: &'static str,
    keywords: String,
}

fn entries() -> &'static [Entry] {
    use std::sync::OnceLock;
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        include_str!("catalog.tsv")
            .lines()
            .filter_map(|line| {
                let mut cols = line.split('\t');
                Some(Entry {
                    code: cols.next()?,
                    category: cols.next()?.parse().ok()?,
                    glyph: cols.next()?,
                    keywords: format!("{} {}", cols.next()?, cols.next().unwrap_or(""))
                        .to_lowercase(),
                })
            })
            .collect()
    })
}

/// Removes the emoji presentation selector so that `❤` and `❤️` identify the same image.
fn normalize(glyph: &str) -> String {
    glyph.chars().filter(|c| *c != '\u{fe0f}').collect()
}

thread_local! {
    static CACHE: RefCell<HashMap<&'static str, Image>> = RefCell::new(HashMap::new());
}

fn decode(bytes: &[u8]) -> Option<Image> {
    let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    );
    Some(Image::from_rgba8(buffer))
}

fn image_of(entry: &'static Entry) -> Option<Image> {
    CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(entry.code) {
            return Some(image.clone());
        }
        let bytes = images::IMAGES
            .iter()
            .find(|(code, _)| *code == entry.code)
            .map(|(_, bytes)| *bytes)?;
        let image = decode(bytes)?;
        cache.borrow_mut().insert(entry.code, image.clone());
        Some(image)
    })
}

/// The bundled image for `glyph`, when the catalog contains it.
pub fn image_for_glyph(glyph: &str) -> Option<Image> {
    let wanted = normalize(glyph);
    entries()
        .iter()
        .find(|entry| normalize(entry.glyph) == wanted)
        .and_then(image_of)
}

/// Indexes of catalog entries for a category (`-1` meaning all) and a free text query.
fn search(category: i32, query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    entries()
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            if query.is_empty() {
                category < 0 || entry.category == category
            } else {
                // A query searches every category.
                entry
                    .keywords
                    .split_whitespace()
                    .any(|word| word.starts_with(&query))
                    || entry.keywords.contains(&query)
            }
        })
        .map(|(index, _)| index)
        .collect()
}

fn items(category: i32, query: &str) -> Vec<EmojiItem> {
    search(category, query)
        .into_iter()
        .filter_map(|index| {
            let entry = &entries()[index];
            Some(EmojiItem {
                glyph: SharedString::from(entry.glyph),
                image: image_of(entry)?,
                name: SharedString::from(entry.keywords.split(' ').next().unwrap_or("")),
            })
        })
        .collect()
}

/// Fills the shared picker model and answers search or category changes from the picker.
pub fn wire(window: &MainWindow) {
    let catalog = window.global::<EmojiCatalog>();
    catalog.set_shown(Rc::new(VecModel::from(items(0, ""))).into());
    let weak = window.as_weak();
    catalog.on_query(move |category, text| {
        if let Some(window) = weak.upgrade() {
            window
                .global::<EmojiCatalog>()
                .set_shown(Rc::new(VecModel::from(items(category, text.as_str()))).into());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
