# VNOX - Client

> Native desktop client for VNOX. Voice, text, no cloud.

[![License: LGPL-3.0](https://img.shields.io/badge/license-LGPL--3.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.100%2B-orange.svg)](https://www.rust-lang.org/)
[![Status: Phase 1](https://img.shields.io/badge/status-phase%201%20%E2%80%94%20implemented-yellow.svg)](docs/00-status.md)

---

## What is this?

The official desktop client for [VNOX](https://github.com/loki5512344ss/VNOX-Server) - a self-hosted voice and text communication platform. Connects to a VNOX server over the LNEx protocol.

- Connects to gateway via **TCP** (text, auth, channels, guilds, DMs)
- Connects to voice node via **UDP** (encrypted Opus voice packets)
- Opus audio encoding/decoding with adaptive jitter buffer
- Native UI built with **Slint** - no Electron, no web views

---

## Features

### Implemented
- **Auth:** Ed25519 keypair generation, challenge-response login, reconnect with exponential backoff
- **Server restoration:** The last successfully connected server is restored after Central sign-in when automatic reconnect is enabled. Manual disconnect suppresses restoration until the next successful explicit connection. Connection preferences live in `vnox/connection.json` under the system configuration directory; typed address drafts are never persisted.
- **Encryption:** TLS 1.3 (rustls) on the control connection with certificate pinning (trust on first use), ChaCha20-Poly1305 on UDP voice
- **Text chat:** Persistent history, reactions, replies, edit, delete, typing indicators, read receipts
- **Channel management:** Join, leave, create, delete; text and voice channels
- **Guilds:** Create, list, leave, member list with roles, kick, audit log viewer
- **Roles:** Role list, assign/unassign with permission checks
- **Direct Messages:** 1:1 DMs with persistent history, unread badges, search
- **Friends:** Requests, accept/decline, Online/All/Pending/Blocked tabs
- **Presence:** Online/Idle/DND/Invisible, custom status text, activity display
- **Voice:** PTT / VAD / always-on modes, configurable bitrate, per-user volume
- **Jitter buffer:** Adaptive mode, configurable target latency
- **Noise suppression:** RNNoise (feature-gated, off by default)
- **Identity vault:** Optional Argon2id + ChaCha20-Poly1305 encrypted keyfile
- **Keyfile export/import:** Encrypted or plain JSON with passphrase
- **Bookmarks:** Save/remove server nodes in connect screen

### Planned
- In-game overlay (Phase 2)
- Federation support (Phase 3)
- Mobile client (Phase 3)

---

## Status

Current client work is tracked in [TODO.md](TODO.md), with the original
user-reported defects in [the UX checklist](docs/maintenance/ux-defects-2026-10-24.md).

Phase 1 is implemented. Not production ready.

| Feature              | Status                     |
|----------------------|----------------------------|
| Connect to server    | ✅ Working                  |
| Text chat            | ✅ Working                  |
| Channel management   | ✅ Working                  |
| Guilds & roles       | ✅ Working                  |
| Direct Messages      | ✅ Working                  |
| Friends & presence   | ✅ Working                  |
| Voice (send/receive) | 🔧 Partial (audio pipeline) |
| Encryption           | ✅ TLS 1.3 (TCP) + ChaCha20-Poly1305 (voice) |
| In-game overlay      | 🔲 Phase 2                  |
| Mobile client        | 🔲 Phase 3                  |

See [docs/00-status.md](docs/00-status.md) for a full breakdown.

---

## Quick start

**Requirements:** Rust 1.100+ (Nix pins 1.100.1), a running [VNOX Server](https://github.com/loki5512344ss/VNOX-Server)

Linux builds also need audio/protocol prerequisites and FreeType/fontconfig development libraries (`libfreetype6-dev libfontconfig1-dev` on Ubuntu); native file selection uses the desktop portal.

```bash
# Terminal 1 - gateway
cargo run -p vnox-gateway -- --config dev/config.toml

# Terminal 2 - voice node
cargo run -p vnox-voice-node -- --config dev/config.toml

# Terminal 3 - client
cargo run -p vnox-client
```

The client connects to `127.0.0.1:7600` by default. You can change the address in the UI on the connect screen.

### Structure checks

Run `bash scripts/check-structure.sh` for GitHub errors and a per-rule summary,
and `bash tests/check-structure.sh` for isolated checker fixtures (Bash, find and
Perl required). Violations fail by default, as they do in CI; set
`VNOX_STRUCTURE_MODE=warn` for an explicit diagnostic-only run.
`VNOX_MAX_FILE_LINES` defaults to 300 and `VNOX_MAX_FILES_PER_DIR` to 4.
The checker scans `.rs`, `.slint` and `.proto`, excluding `assets/`, `target/`,
`patches/` and hidden directories. Line limits apply to Rust and Slint;
directory counts include all three extensions. Rust attributes are checked across
lines for unjustified `allow` and test modules outside `tests/`: only external
declarations with `#[path]` are accepted.
Source TODO/FIXME markers need a `(TODO.md)` link. Documentation and `.tsv` data
are outside the scan; `examples/ui_preview/` is included.

### Offline UI preview

The preview opens the existing Slint window with in-memory fixtures, without starting
networking, Central authentication, audio, or loading the user's profile:

```bash
cargo build --example ui_preview
cargo run --example ui_preview -- --screen chat
scripts/ui-screenshot.sh chat /tmp/vnox/shots/chat.png
```

Screens: `connect`, `home`, `chat`, `dm`, `voice`, `forum`, `settings`.
For automated GUI checks, use the screenshot script: it starts a private Xvfb display,
isolates HOME/XDG directories, waits for rendering, captures a PNG, and cleans up.
It obtains Xvfb/ImageMagick and libxkbcommon (including X11 support) through Nix when
available; if Cargo has no configured toolchain, it enters the project's Nix devShell.
On other Linux systems, provide Cargo, Xvfb, ImageMagick, and the X11 runtime libraries.

### Opus on Windows

`audiopus_sys` builds libopus from source via CMake. CMake 4.x policy flag is already set in `.cargo/config.toml` - no manual steps needed.

---

## Tech stack

| Layer       | Technology                     |
|-------------|--------------------------------|
| UI          | Slint                          |
| Networking  | Tokio (async TCP + UDP)        |
| Audio       | cpal + rodio + opus + rnnoise  |
| Identity    | ed25519-dalek + x25519-dalek   |
| Crypto      | ChaCha20-Poly1305 + Argon2id   |
| Protocol    | LNEx v1 (JSON, Phase 1)        |

---

## Project structure

```
src/
├── main.rs             # Entry point
├── ui/                 # Slint UI (slint files + Rust glue)
├── net/                # LNEx TCP + UDP networking
│   ├── crypto/         # Session encryption
│   ├── framing/        # Packet read/write
│   ├── voice/          # UDP voice send/recv
│   └── session/        # Connection lifecycle, reconnection
├── audio/              # Audio pipeline
│   ├── capture.rs      # Mic → Opus encode
│   ├── playback.rs     # Opus decode → speaker
│   ├── config.rs       # Bitrate, VAD, jitter settings
│   └── processing/     # VAD, noise suppression
├── identity_vault.rs   # Argon2id-encrypted keyfile
├── app.rs              # UI state and event dispatch
└── jitter/             # Jitter buffer
```

---

## License

Client code: **LGPL-3.0-or-later** - see [LICENSE](LICENSE)  
LNEx protocol specification: **CC0** (public domain)
