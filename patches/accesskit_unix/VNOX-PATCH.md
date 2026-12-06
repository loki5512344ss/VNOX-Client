# Vnox maintenance patch: accesskit_unix 0.24.2

Source: published crates.io accesskit_unix 0.24.2, rebased from the earlier 0.22.1 backport; original licenses included.

This is a maintained-parent compatibility backport, not a fork of an unmaintained D-Bus codec. Vnox updates dependencies/imports to maintained zbus 6, which merged zvariant and zbus_names. The original package version identifies its API baseline; no version is spoofed to suppress RustSec.

The rebase retains the zbus 6 runtime and wire adaptations: connection tasks use zbus's maintained default runtime without manual executor ticks, deferred builder errors are checked at `build()`, and `object_server().at()` returning `None` means a newly inserted interface. Object addresses, paths, signatures and variants use `zbus::wire` while preserving AT-SPI serialization.

Remove this patch once upstream publishes the equivalent migration. Changes must be tested with full client build, native rendering, accessibility/portal interfaces and RustSec audit.
