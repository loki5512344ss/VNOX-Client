# Maintained upstream compatibility backports

These patches migrate maintained UI/accessibility callers to maintained zbus 6 after zvariant/zbus_names merged upstream. They preserve accessibility, portal, and Wayland support. They do not vendor unmaintained codecs or suppress RustSec. Each directory retains the source license and VNOX-PATCH.md provenance.

Slint's Wayland CSD selects supported crossfont, adding native FreeType/fontconfig build dependencies on Linux. Use `libfreetype6-dev libfontconfig1-dev` on Debian/Ubuntu.

All patch changes must be removed when compatible upstream releases incorporate the migration. The compatibility baseline remains the published version, not a forged new version.

## Verification and removal policy

`upstream-sources.json` records exact published archive digests and upstream revisions; `changes/*.patch` contains concise diffs against those sources. These wrappers are local maintenance backports; they do not imply upstream has released these exact changes.

The Slint migration preserves its original Linux-only D-Bus target scope. zbus6 stores invalid builder arguments until build(), owns its runtime, and object_server.at returns None on successful insertion. The AccessKit port respects those semantics.

`typed-index-collections` is held at compatible 3.2.3 as a build dependency because later compatible releases add unused optional bincode integration to the lockfile. That pin removes an unused capability rather than replacing a serializer or ignoring an advisory.

Run root `cargo check --workspace`, `cargo test --workspace --locked`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo audit --no-fetch`. Run a real isolated D-Bus integration check with:

```sh
dbus-run-session -- cargo test --manifest-path patches/desktop-smoke/Cargo.toml --target-dir target
```

The smoke check covers maintained runtime progress without manual executor ticks, AT-SPI proxy calls and event serialization, duplicate interface registration, and deferred invalid-path rejection. It does not replace a real assistive-technology or cross-platform acceptance test.

## Preserved upstream tests

Run `python3 patches/test-upstream.py` to compile and run the full preserved atspi-common library suite from exact patched sources and XML fixtures in a temporary standalone workspace. Cargo otherwise cannot run dev-dependency tests for a dependency excluded from the application workspace. No tests are filtered or ignored. Verified: **1141 passed, 0 failed, 0 ignored**. Test-only imports and message builders were migrated to zbus6 rather than hiding their build failures.

Slint's original archive license texts are preserved under its patch's `LICENSES/`; `COPYING` additionally records the exact-revision official GPL3 text selected for this GPL Vnox distribution. See its VNOX-PATCH.md for provenance and checksum.
