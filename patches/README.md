# Maintained upstream compatibility backports

These patches migrate maintained UI/accessibility callers to maintained zbus 6 after zvariant/zbus_names merged upstream. They preserve accessibility, portal, and Wayland support. They do not vendor unmaintained codecs or suppress RustSec. Each directory retains the source license and VNOX-PATCH.md provenance.

Slint's Wayland CSD selects supported crossfont, adding native FreeType/fontconfig build dependencies on Linux. Use `libfreetype6-dev libfontconfig1-dev` on Debian/Ubuntu.

Current rebased sources are `i-slint-backend-winit 1.19.1`, `accesskit_unix 0.24.2`, and `accesskit_atspi_common 0.21.2`. The Winit patch preserves the local Linux keyboard shortcut helper and Wayland modifier tracking alongside upstream 1.19's `release_modifiers_not_held` fix. Its zbus 6 settings port also covers the new `positive_millis` and double-click `click_interval` paths. AccessKit retains its zbus 6 runtime and AT-SPI wire adaptations. See each `VNOX-PATCH.md` for scope.

All patch changes must be removed when compatible upstream releases incorporate the migration. The compatibility baseline remains the published version, not a forged new version.

## Verification and removal policy

`upstream-sources.json` records the published archive SHA-256, version and upstream revision for each backport. The entries and `changes/*.patch` for the three rebased crates now describe their current bases. These wrappers are local maintenance backports; they do not imply upstream has released these exact changes.

To reproduce any of these three rebased directories, download the recorded archive, verify its SHA-256, and extract its contents into a directory named after the crate (without the version suffix). Omit the archive-only packaging files `.cargo_vcs_info.json`, `Cargo.lock`, and `Cargo.toml.orig`; keep all other files. From the parent directory, run `git apply --check /absolute/path/to/changes/<crate>.patch`, then `git apply /absolute/path/to/changes/<crate>.patch`. The unified patches use `a/<crate>/...` and `b/<crate>/...` paths and include all local differences: manifests, source, added keyboard helper, retained changelogs, licenses and local documentation. Applying them reconstructs the current local directory byte for byte. To regenerate a patch, compare that same normalized upstream directory with the current local directory in sorted path order, using three context lines and `/dev/null` for added or removed files; include documentation changes before regenerating. Older verification counts in `PATCH-VERIFICATION.md` remain historical.

The Slint migration preserves its original Linux-only D-Bus target scope. zbus6 stores invalid builder arguments until build(), owns its runtime, and object_server.at returns None on successful insertion. The AccessKit port respects those semantics.

The former direct `typed-index-collections =3.2.3` constraint has been removed. Slint 1.19.1's compiler resolves compatible 3.5.0, whose optional bincode 2.0.1 dependency is present in Cargo.lock even though the bincode feature is inactive. Cargo audit scans the lockfile and reports three unmaintained packages: bincode, chrono (still required by Slint), and pin-utils (via spin_on in Slint build/macros). `.cargo/audit.toml` keeps `ignore = []` and all three warnings visible, with review due by 2027-03-06 or the next Slint upgrade. These informational warnings do not fail the default CI audit; vulnerabilities do.

Run checks from the client root through Nix: `nix develop --no-write-lock-file --command cargo check --workspace`, `nix develop --no-write-lock-file --command cargo test --workspace --locked`, `nix develop --no-write-lock-file --command cargo clippy --all-targets --locked -- -D warnings`, and `nix develop --no-write-lock-file --command cargo audit --no-fetch` (requires cargo-audit on PATH). Run a real isolated D-Bus integration check with:

```sh
nix develop --no-write-lock-file --command dbus-run-session -- cargo test --manifest-path patches/desktop-smoke/Cargo.toml --target-dir target
```

The smoke check covers maintained runtime progress without manual executor ticks, AT-SPI proxy calls and event serialization, duplicate interface registration, and deferred invalid-path rejection. It does not replace a real assistive-technology or cross-platform acceptance test.

## Preserved upstream tests

Run `nix develop --no-write-lock-file --command uv run --no-project patches/test-upstream.py` to compile and run the full preserved atspi-common library suite from exact patched sources and XML fixtures in a temporary standalone workspace. Cargo otherwise cannot run dev-dependency tests for a dependency excluded from the application workspace. No tests are filtered or ignored. The earlier backport verified **1141 passed, 0 failed, 0 ignored**; this is historical evidence, not a new verification of the Slint/AccessKit rebase. Test-only imports and message builders were migrated to zbus6 rather than hiding their build failures.

Slint's original archive license texts are preserved under its patch's `LICENSES/`; `COPYING` additionally records the exact-revision official GPL3 text selected for this GPL Vnox distribution. See its VNOX-PATCH.md for provenance and checksum.
