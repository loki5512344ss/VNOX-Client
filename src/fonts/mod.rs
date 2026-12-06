//! Font preferences installed before Slint initializes its platform.

use slint::fontique_012::fontique::Collection;

/// Prefer the previous Linux sans-serif metrics while retaining script fallbacks.
/// Other platforms keep their native generic family selection.
pub fn apply_preferences(collection: &mut Collection) {
    #[cfg(target_os = "linux")]
    {
        use slint::fontique_012::fontique::GenericFamily;

        let sans: Vec<_> = collection
            .generic_families(GenericFamily::SansSerif)
            .collect();
        let mut preferred = Vec::new();
        for family in collection.family_id("DejaVu Sans").into_iter().chain(sans) {
            if !preferred.contains(&family) {
                preferred.push(family);
            }
        }
        // Slint 1.19 queries SystemUi first. Fontique keeps the OS mappings
        // after these local preferences, and script fallback maps stay intact.
        for generic in [GenericFamily::SansSerif, GenericFamily::SystemUi] {
            collection.set_generic_families(generic, preferred.iter().copied());
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = collection;
}

/// Install a supplied collection on the GUI thread before any Slint platform
/// or component is created. Return Slint's error if initialization is too late.
pub fn configure(mut collection: Collection) -> Result<(), slint::PlatformError> {
    apply_preferences(&mut collection);
    slint::fontique_012::set_shared_collection(collection)
}

/// Set Linux font preferences before platform initialization.
/// Other platforms retain Slint's native system font configuration.
pub fn initialize() -> Result<(), slint::PlatformError> {
    #[cfg(target_os = "linux")]
    {
        use slint::fontique_012::fontique::CollectionOptions;

        configure(Collection::new(CollectionOptions {
            shared: true,
            system_fonts: true,
        }))
    }
    #[cfg(not(target_os = "linux"))]
    Ok(())
}
