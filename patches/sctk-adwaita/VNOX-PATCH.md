# sctk-adwaita 0.10.1 compatibility backport

Source: published crate sctk-adwaita 0.10.1; original MIT license retained.

Updates the existing supported crossfont renderer dependency from 0.8 to maintained 0.9 so its fontconfig ABI matches the current Slint 1.19.1 dependency tree. This adaptation is retained from the Slint 1.18.1 backport. No font parser is implemented here. Slint backend selects crossfont instead of the unmaintained ab_glyph→ttf-parser path. Wayland CSD and title rendering remain enabled.

Remove when Winit/Slint support a current upstream sctk-adwaita release.
