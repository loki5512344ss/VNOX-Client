# Vnox maintenance patch: i-slint-backend-winit 1.19.1

Source: published crates.io i-slint-backend-winit 1.19.1, upstream revision `5d235f5fbf237c74d18c1c6af4dd1821fe46acd0`, rebased from the earlier 1.18.1 backport. The published archive includes the original license texts in `LICENSES/` (not root `LICENSE*` files). They are preserved without alteration.

For this GPL-licensed Vnox distribution, this backport uses the upstream **GPL-3.0-only** option. `COPYING` is copied from the official exact-revision GPL text below and was byte-compared with the archive's `LICENSES/GPL-3.0-only.txt`. This does not grant or claim a commercial Slint license.

Official license source: https://raw.githubusercontent.com/slint-ui/slint/5d235f5fbf237c74d18c1c6af4dd1821fe46acd0/LICENSES/GPL-3.0-only.txt
SHA-256: `b6a8bf63ae2c95b0aa256ee774680d7bd18f21f457da75466f7610b3b16acc4e`.

This is a maintained-parent compatibility backport, not a fork of an unmaintained D-Bus codec. Vnox updates dependencies/imports to maintained zbus 6, which merged zvariant and zbus_names. The original package version identifies its API baseline; no version is spoofed to suppress RustSec.

The Slint Winit patch additionally uses Winit's supported crossfont CSD backend to avoid the unmaintained ttf-parser chain while retaining Wayland client-side title decorations.

The local Linux `keyboard_shortcuts` helper preserves logical Latin shortcuts and maps standard Ctrl shortcuts on non-Latin layouts to physical letters, without rewriting ordinary text or Alt/AltGr/Meta combinations. Linux Wayland `ModifiersChanged` tracking and synthesized modifier events are retained alongside upstream 1.19's `release_modifiers_not_held` fix; the rebase keeps both behaviors.

The desktop settings watcher remains on zbus 6 `wire::OwnedVariant`. Its new upstream cursor-blink and double-click timing paths are ported too: `positive_millis` accepts positive GNOME integer or KDE string values, and `apply_click_interval` updates the shared click interval.

Remove this patch once upstream publishes the equivalent migration. Changes must be tested with full client build, native rendering, accessibility/portal interfaces and RustSec audit.
