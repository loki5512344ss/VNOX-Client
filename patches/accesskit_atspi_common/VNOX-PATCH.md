# Vnox maintenance patch: accesskit_atspi_common 0.21.2

Source: published crates.io accesskit_atspi_common 0.21.2, rebased from the earlier 0.19.1 backport; original licenses included.

This is a maintained-parent compatibility backport, not a fork of an unmaintained D-Bus codec. Vnox updates dependencies/imports to maintained zbus 6, which merged zvariant and zbus_names. The original package version identifies its API baseline; no version is spoofed to suppress RustSec.

The rebase retains the action/rectangle wire adaptations to zbus 6: `zbus::wire::Type` and the `Variant`/`OwnedVariant` aliases replace the former zvariant imports. These changes preserve the AT-SPI wire representation for the updated AccessKit baseline.

Remove this patch once upstream publishes the equivalent migration. Changes must be tested with full client build, native rendering, accessibility/portal interfaces and RustSec audit.
