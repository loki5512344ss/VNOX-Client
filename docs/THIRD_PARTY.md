# Third-party assets

The desktop client bundles two sets of third-party artwork and a set of colour schemes, and generates its own notification sounds. The artwork licenses permit redistribution inside an LGPL-3.0 application as long as the notices below are kept.

## Lucide icons (ISC, partly MIT)

- Source: [Lucide](https://lucide.dev), package `lucide-static` 1.61.0.
- License: ISC, with the icons derived from Feather under the MIT license. The full text is in `src/ui/slint/assets/icons/LICENSE` (copied unchanged from the package).
- Files: `src/ui/slint/assets/icons/*.svg`. The only modification is replacing `currentColor` with black, so that Slint can tint the icon with `colorize` using the active theme colour.
- Use: `Symbol` in `src/ui/slint/theme.slint` selects an icon by name and `ActionButton` uses it for its `icon` property. To add an icon, copy the SVG from the Lucide package, replace `currentColor` with `#000000` and add its name to the `Symbol` list.

## Noto Emoji images (Apache-2.0)

- Source: Google Noto Emoji artwork as published in the npm package `emoji-datasource-google` 16.0.0 (`img/google/64`). The package code is MIT; the images are Google's Noto Emoji artwork, licensed under the Apache License 2.0.
- License: Apache License 2.0, full text in `src/ui/slint/assets/emoji/LICENSE`.
- Files: `src/ui/slint/assets/emoji/*.png` (a subset of about 190 emoji in 64 px), `src/ui/emoji/catalog.tsv` (categories and English and Russian search keywords) and `src/ui/emoji/images.rs` (the list of embedded files).
- Why images: Slint's renderers cannot rely on a colour emoji font being installed, so emoji in the picker and in reaction chips are drawn from these images.
- No modifications were made to the images.
- The offline preview uses these same bundled PNG files for reaction chips and quick reactions; it does not substitute monochrome text symbols or download images at runtime. Reaction actor lists also use the bundled image when available.

## Notification sounds

The notification sounds are not recordings. They are generated at runtime by
`src/audio/sounds/synth.rs` (sine tones with two quiet harmonics, a short attack, an
exponential decay and a fade-out). No third-party audio files, samples or presets are bundled,
so they carry no extra attribution or licence: they are part of VNOX-Client under LGPL-3.0-or-later.

## Colour schemes (MIT)

Most built-in themes are adaptations of published colour schemes. Projects,
copyright holders and the license text are listed in [NOTICE](../NOTICE); the
source colour values are in `src/ui/appearance/catalog/palettes.json`.
