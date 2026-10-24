# Vnox maintenance patch: i-slint-backend-winit 1.18.1

Source: published crates.io i-slint-backend-winit 1.18.1, upstream revision `372cf0ee5577c3dfec309a45e7b778ba4e81b734`. The published archive includes the original license texts in `LICENSES/` (not root `LICENSE*` files). They are preserved without alteration.

For this GPL-licensed Vnox distribution, this backport uses the upstream **GPL-3.0-only** option. `COPYING` is copied from the official exact-revision GPL text below and was byte-compared with the archive's `LICENSES/GPL-3.0-only.txt`. This does not grant or claim a commercial Slint license.

Official license source: https://raw.githubusercontent.com/slint-ui/slint/372cf0ee5577c3dfec309a45e7b778ba4e81b734/LICENSES/GPL-3.0-only.txt
SHA-256: `b6a8bf63ae2c95b0aa256ee774680d7bd18f21f457da75466f7610b3b16acc4e`.

This is a maintained-parent compatibility backport, not a fork of an unmaintained D-Bus codec. Vnox updates dependencies/imports to maintained zbus 6, which merged zvariant and zbus_names. The original package version identifies its API baseline; no version is spoofed to suppress RustSec.

The Slint Winit patch additionally uses Winit's supported crossfont CSD backend to avoid the unmaintained ttf-parser chain while retaining Wayland client-side title decorations.

Remove this patch once upstream publishes the equivalent migration. Changes must be tested with full client build, native rendering, accessibility/portal interfaces and RustSec audit.
