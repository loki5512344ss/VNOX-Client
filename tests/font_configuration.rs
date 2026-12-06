//! Independent contract tests from /tmp/opencode/task3-font-api-spec.md.
//! Synthetic IDs test mapping policy, not font rendering or glyph coverage.

use slint::fontique_012::fontique::{
    Collection, CollectionOptions, FallbackKey, FamilyId, GenericFamily, Script,
};
use std::error::Error;
use std::rc::Rc;
use vnox_client::fonts::{apply_preferences, configure, initialize};

fn empty_collection() -> Collection {
    Collection::new(CollectionOptions {
        shared: true,
        system_fonts: false,
    })
}

fn generics(collection: &mut Collection, generic: GenericFamily) -> Vec<FamilyId> {
    collection.generic_families(generic).collect()
}

fn on_fresh_thread(
    action: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<(), Box<dyn Error>> {
    std::thread::spawn(action)
        .join()
        .map_err(|_| std::io::Error::other("font configuration thread panicked"))?
        .map_err(|message| std::io::Error::other(message).into())
}

struct NoWindowPlatform;

impl slint::platform::Platform for NoWindowPlatform {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        Err(slint::PlatformError::NoEventLoopProvider)
    }
}

#[test]
fn empty_collection_preferences_leave_both_primary_lists_empty() {
    let mut collection = empty_collection();
    apply_preferences(&mut collection);
    assert!(generics(&mut collection, GenericFamily::SansSerif).is_empty());
    assert!(generics(&mut collection, GenericFamily::SystemUi).is_empty());
    assert_eq!(collection.family_ids().count(), 0);
}

#[test]
fn configure_accepts_empty_collection_before_platform_initialization() -> Result<(), Box<dyn Error>>
{
    let _: fn() -> Result<(), slint::PlatformError> = initialize;
    on_fresh_thread(|| configure(empty_collection()).map_err(|error| error.to_string()))
}

#[test]
fn configure_returns_error_after_platform_initialization() -> Result<(), Box<dyn Error>> {
    on_fresh_thread(|| {
        slint::platform::set_platform(Box::new(NoWindowPlatform))
            .map_err(|error| error.to_string())?;
        assert!(configure(empty_collection()).is_err());
        Ok(())
    })
}

#[cfg(target_os = "linux")]
#[test]
fn linux_uses_deduplicated_sans_order_for_both_generics_idempotently() {
    let mut collection = empty_collection();
    let first = FamilyId::new();
    let second = FamilyId::new();
    let cjk_primary = FamilyId::new();
    collection.set_generic_families(
        GenericFamily::SansSerif,
        [first, second, first, second].into_iter(),
    );
    collection.set_generic_families(GenericFamily::SystemUi, [cjk_primary].into_iter());

    apply_preferences(&mut collection);

    assert_eq!(
        generics(&mut collection, GenericFamily::SansSerif),
        [first, second]
    );
    assert_eq!(
        generics(&mut collection, GenericFamily::SystemUi),
        [first, second]
    );
    apply_preferences(&mut collection);
    assert_eq!(
        generics(&mut collection, GenericFamily::SansSerif),
        [first, second]
    );
    assert_eq!(
        generics(&mut collection, GenericFamily::SystemUi),
        [first, second]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_does_not_promote_system_ui_when_sans_serif_is_empty() {
    let mut collection = empty_collection();
    collection.set_generic_families(GenericFamily::SystemUi, [FamilyId::new()].into_iter());

    apply_preferences(&mut collection);

    assert!(generics(&mut collection, GenericFamily::SansSerif).is_empty());
    assert!(generics(&mut collection, GenericFamily::SystemUi).is_empty());
}

#[test]
fn preferences_preserve_han_hiragana_katakana_fallbacks_and_unrelated_generics() {
    let mut collection = empty_collection();
    let first = FamilyId::new();
    let second = FamilyId::new();
    let serif = FamilyId::new();
    collection.set_generic_families(GenericFamily::Serif, [serif].into_iter());
    collection.set_generic_families(GenericFamily::SansSerif, [first].into_iter());
    for script in [*b"Hani", *b"Hira", *b"Kana"] {
        assert!(collection.set_fallbacks(
            FallbackKey::new(Script::from_bytes(script), None),
            [second, first].into_iter(),
        ));
    }

    apply_preferences(&mut collection);
    apply_preferences(&mut collection);

    for script in [*b"Hani", *b"Hira", *b"Kana"] {
        assert_eq!(
            collection
                .fallback_families(FallbackKey::new(Script::from_bytes(script), None))
                .collect::<Vec<_>>(),
            [second, first],
        );
    }
    assert_eq!(generics(&mut collection, GenericFamily::Serif), [serif]);
}

#[cfg(target_os = "linux")]
#[test]
fn system_fonts_prefer_dejavu_when_available_and_preserve_registered_families() {
    // Host-dependent extension: DejaVu-specific assertions apply only if installed.
    // Deterministic empty/missing-DejaVu behavior is covered above without host fonts.
    let mut collection = Collection::new(CollectionOptions {
        shared: true,
        system_fonts: true,
    });
    let original_sans = generics(&mut collection, GenericFamily::SansSerif);
    let dejavu = collection.family_id("DejaVu Sans");
    let mut expected = Vec::new();
    for id in dejavu.into_iter().chain(original_sans) {
        if !expected.contains(&id) {
            expected.push(id);
        }
    }
    let mut original_families: Vec<_> = collection.family_ids().collect();
    original_families.sort();

    apply_preferences(&mut collection);

    // Fontique appends the original OS list after the local preference list.
    let preferred_sans = generics(&mut collection, GenericFamily::SansSerif);
    let preferred_system = generics(&mut collection, GenericFamily::SystemUi);
    assert!(preferred_sans.starts_with(&expected));
    assert!(preferred_system.starts_with(&expected));
    if let Some(dejavu) = dejavu {
        assert_eq!(preferred_sans.first(), Some(&dejavu));
        assert_eq!(preferred_system.first(), Some(&dejavu));
    }
    let mut remaining_families: Vec<_> = collection.family_ids().collect();
    remaining_families.sort();
    assert_eq!(remaining_families, original_families);
    apply_preferences(&mut collection);
    assert_eq!(
        generics(&mut collection, GenericFamily::SansSerif),
        preferred_sans
    );
    assert_eq!(
        generics(&mut collection, GenericFamily::SystemUi),
        preferred_system
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn non_linux_preserves_native_generic_order_and_duplicates() {
    let mut collection = empty_collection();
    let sans = FamilyId::new();
    let system = FamilyId::new();
    collection.set_generic_families(GenericFamily::SansSerif, [sans, sans].into_iter());
    collection.set_generic_families(GenericFamily::SystemUi, [system].into_iter());

    apply_preferences(&mut collection);

    assert_eq!(
        generics(&mut collection, GenericFamily::SansSerif),
        [sans, sans]
    );
    assert_eq!(generics(&mut collection, GenericFamily::SystemUi), [system]);
}

#[cfg(not(target_os = "linux"))]
#[test]
fn non_linux_initialize_leaves_platform_installation_available() -> Result<(), Box<dyn Error>> {
    on_fresh_thread(|| {
        initialize().map_err(|error| error.to_string())?;
        slint::platform::set_platform(Box::new(NoWindowPlatform))
            .map_err(|error| error.to_string())?;
        Ok(())
    })
}
