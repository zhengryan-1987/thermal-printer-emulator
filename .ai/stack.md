# Stack & architecture

Thermal printer emulator, also searched for as **virtual thermal printer**: a desktop
app that emulates an ESC/POS **network** receipt printer. Point-of-sale software sends raw
bytes to TCP port 9100 and the app draws the receipt. It is installed like any app and
never needs a terminal. The idea comes from
[virtual-thermal-printer](https://github.com/FilipChalupa/virtual-thermal-printer), a
web-based emulator; **no code is taken from it** (see `rules.md` § ESC/POS decoder).

## How it works

```
POS ─TCP 9100─▶ listener ─▶ capture ─▶ decoder ─▶ receipts ─event─▶ webview (canvas)
                (Rust)      (one       (parser +   (memory,          draws what Rust
                            connection) printer)   limits)           publishes
```

- **Rust owns everything that matters**: the socket, decoding, receipts in memory,
  settings, the tray. The **webview only draws** what Rust publishes and sends commands.
- **Listener** (`listener.rs`): binds the configured port, retries while it is taken,
  filters non-ESC/POS connections, one task per connection, limits. → `flows/print-job.md`
- **Capture** (`capture.rs`): turns one connection's bytes into receipts, split at cuts.
- **Decoder** (`escpos/`): our own ESC/POS parser and printer state machine, producing a
  print model laid out in printer dots. → `conventions/escpos.md`
- **Receipts** (`receipts.rs`): the history in memory, bounded.
- **Webview**: receipts on paper, the status, the address to print to, settings.
  → `conventions/bridge.md`, `design-system.md`
- **Settings** (`settings.rs`): a JSON file, applied without a restart.
  → `flows/settings.md`
- **App shell**: tray, window, autostart, logs, language. → `flows/app-lifecycle.md`,
  `conventions/i18n.md`

## Features

**Printing**

- Listens on TCP 9100 (configurable), on every network or only on this computer.
- Accepts connections that open with an ESC/POS command (`ESC`, `DLE`, `FS`, `GS`); turns away port
  scanners and other protocols.
- Answers status requests (`DLE EOT`, `GS r`, `GS I`) as an online printer with paper.
- Decodes text styles (fonts A/B, sizes 1–8, bold, underline, reverse, alignment, margins,
  tabs), 9 code pages, raster and column images, graphics, QR codes and 7 barcode
  symbologies, cuts, the cash drawer and the beep.

**Receipts**

- Drawn on paper at the printer's scale (576 dots for 80 mm, 384 for 58 mm), sharp on
  Retina screens; only the ones near the visible area are drawn.
- One receipt per cut; status-only connections leave nothing in the list.
- History in memory: clear it, copy a receipt as text, save its raw bytes as `.bin`, or
  list the ESC/POS commands that printed it.
- Paper zoom (75–200 %), keyboard shortcuts, a count of unseen receipts on the Dock icon
  and the menu bar, a light or dark theme (or the OS's), the version and credits in
  Settings and in the macOS About panel.
- Badges for the cash drawer and the beep; a printing sound for every receipt and the
  beep when asked (`ESC B`).

**App**

- The status (listening / port in use / blocked) in the window and the tray; recovers by
  itself when the port frees up.
- "Point your POS at `ip:port`" with a copy button.
- A test receipt, from the tray or the window, sent through the real socket.
- Settings: port, who can print, paper width, default code page, sound, language.
- English, Spanish and Brazilian Portuguese, following the OS or chosen in settings.
- Runs from the tray, starts at login if asked, one instance only, rotating logs.
- Checks for a new version at launch and daily, and installs it when asked (a `.deb` or
  `.rpm` gets a link to the release page instead).

**Distribution**

- Windows installer for the whole machine, with a Windows Firewall rule for private and
  domain networks only; macOS universal disk image; Linux `.deb`, `.rpm` and AppImage.
- Signed update bundles and `latest.json` attached to each GitHub Release.

## Next

- The first release (v0.1.0): installers tried on real Windows, macOS and Linux machines
  from `build.yml`, then a draft release (`CONTRIBUTING.md` § Releasing).
- The final app icon.
- Packages in winget, Homebrew and Flathub.

## Product decisions

Changing one is a product decision: update this list.

1. **Receipt boundary**: a receipt ends at a cut command or when the connection closes,
   whichever comes first. A connection is only transport: some POS send many receipts over
   one.
2. **Bind address**: every interface by default (POS terminals on other machines); "only
   this computer" (`127.0.0.1`) is a setting.
3. **Preview history**: in memory, newest 100 receipts within 32 MB (raw bytes and print model),
   oldest dropped first. Rust keeps each receipt's raw bytes for export.
4. **Default code page** (no `ESC t` received): **CP437**, Epson's factory default, and a
   setting: Brazilian printers (Elgin, Bematech) usually ship with CP850 and some POS never
   send `ESC t`.
5. **Status replies**: answer `DLE EOT n`, `GS r n` and `GS I n` as an online printer with
   paper, with an honest identity (not a real printer model). The connection filter accepts
   a job that opens with an ESC/POS command (`ESC` except `ESC %`, `DLE`, `FS`, `GS`).
6. **Decoder**: written from scratch in **Rust** from Epson's public ESC/POS command
   reference. Rust interprets, the webview only draws.
7. **Windows installer**: per machine (`C:\Program Files`), asking for admin, so it can add
   the firewall rule (`src-tauri/windows/hooks.nsh`). Trade-off accepted: every update
   shows UAC, and users without admin rights cannot install.
8. **Updates**: `tauri-plugin-updater`, checked at launch and once a day against the
   newest GitHub Release's `latest.json`, signed with a key of our own (no paid
   certificate), installed only when the user asks (`flows/app-lifecycle.md` § Updates).
   Windows, macOS and the AppImage update in place; a `.deb` or `.rpm` belongs to the
   system's package manager, so it gets a link to the release page. Release files keep the
   version in their name, without spaces (`thermal-printer-emulator_0.1.0_x64-setup.exe`),
   and the README links to the release page.

## Tech stack

| Category          | Technology                                                                                                                                                                                                                   |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Shell             | **Tauri v2** (2.12): tray + one window, single process                                                                                                                                                                       |
| Core              | **Rust** (edition 2021), toolchain pinned in `rust-toolchain.toml`                                                                                                                                                           |
| Tauri plugins     | `single-instance`, `log` (rotating files), `autostart` (`--autostart` arg), `opener` and `updater` (Rust side only)                                                                                                          |
| Rust crates       | `tokio` (sockets, timers; Tauri's runtime), `qrcode` (QR encoding, no default features), `base64` (bitmaps to the webview), `sys-locale` (OS language), `serde` + `serde_json` (settings file, merged field by field), `log` |
| Webview           | **React 19** + **TypeScript 6** (strict, `noUncheckedIndexedAccess`)                                                                                                                                                         |
| Bundler           | **Vite 8** (dev server on fixed port 1420)                                                                                                                                                                                   |
| UI                | **Tailwind CSS v4** via `@tailwindcss/vite`, neutral tokens that follow the OS theme                                                                                                                                         |
| Class composition | `clsx` + `tailwind-merge` via `cn()`                                                                                                                                                                                         |
| i18n              | Typed dictionaries (en, es, pt-BR, zh-CN) + `t()`, no library; the locale comes from Rust                                                                                                                                    |
| Tests             | **Vitest** (webview, colocated `*.test.ts`), `cargo test` (Rust)                                                                                                                                                             |
| Quality           | ESLint 10 flat config (typescript-eslint, `@eslint-react`, React Hooks, React Refresh) + Prettier + Husky + lint-staged; `cargo fmt` + `clippy -D warnings`                                                                  |
| Package manager   | **Yarn 4** via Corepack, `nodeLinker: node-modules`                                                                                                                                                                          |

Husky is installed from `postinstall`, not `prepare`: Yarn 2+ does not run `prepare` on
install. That is safe because the package is `private` and never published.

## CI and releases

- `ci.yml`, on every push to `main` and every PR, checks and tests only (the README's
  "tests" badge), read-only permissions:
  - `checks`: `yarn check` on Ubuntu 22.04;
  - `platforms`: `cargo clippy -D warnings` + `cargo test` on macOS and Windows, because
    `checks` never compiles `#[cfg(target_os = "macos")]` / `#[cfg(windows)]` code.
- `build.yml`, only from "Run workflow" (`workflow_dispatch`): unsigned installers for
  the three OSes as workflow artifacts, to try one before tagging. A macOS bundle takes
  ~15 min, so it never runs on push; and on its own, a push can no longer cancel it.
- `release.yml`, on a `v*` tag: runs `ci.yml` first (`workflow_call`: no release from a red
  commit), fails unless the tag equals `v` + the `package.json` version, then
  `tauri-action` builds the installers and attaches them, with the signed update bundles
  and `latest.json`, to a **draft** GitHub Release, published by hand. Update bundles are
  made only there (`--config` turns on `createUpdaterArtifacts`), signed with the
  repository Secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
  (never Variables: those are plain text in logs). A local `tauri build` needs no key.
  File names: `[mainBinaryName]_[version]_[arch][setup][ext]`. Only the release job may
  write to the repository.
- `ci.yml` also runs `yarn build` (the webview bundle). Every job has a timeout. Actions
  are pinned by commit SHA (the version in a comment; Dependabot updates both);
  `rust-cache` keeps the cache on failure, so a red run does not make the next one start
  cold. `.gitattributes` keeps LF everywhere, so a Windows checkout passes `yarn check`.
- **Dependabot** (`.github/dependabot.yml`): weekly; minor + patch grouped into one PR per
  ecosystem (npm, cargo, actions), majors alone; titles `build(deps): …` / `ci(deps): …`.
  Exceptions: `eslint` and `@eslint/*` always come in one PR (they only work together), and
  `@types/node` gets no majors (it follows the Node major CI runs, 24). TypeScript majors
  are ignored until typescript-eslint supports them: check it before removing the rule. The Tauri npm
  packages and crates must stay on matching versions: merge their PRs together.
  `rust-toolchain.toml` is bumped by hand.
- **Version**: `package.json` is the single source (`tauri.conf.json` has
  `"version": "../package.json"`). The crate version in `Cargo.toml` is not shown anywhere.
- **No code signing** (open source, no paid certificates). macOS gets an **ad-hoc**
  signature (`signingIdentity: "-"`): an unsigned app downloaded from the internet is
  reported as "damaged" and can only be fixed from a terminal, while an ad-hoc one gets
  "Open Anyway" in System Settings. Windows shows SmartScreen's "Run anyway". The README
  explains both. CI proves the build, not this first-launch experience: check it by hand
  on real machines before the first public release.

## Layout

```
.ai/                         # AI + contributor context (this folder); AGENTS.md / CLAUDE.md point here
src/                         # Webview (React)
  main.tsx                   # initLocale() → createRoot
  app/index.tsx              # top bar (status, actions, gear), failure hint, receipts, settings panel
  app/status-bar/            # status + address + copy, in one line
  app/listener-status/       # failure hint banner
  app/update-banner/         # "Version X is available": install or download
  screens/receipts/          # receipts on paper: receipt-card/, receipt-paper/, toolbar buttons
  screens/settings/          # settings panel (slides in; saved and applied at once)
  components/ui/             # icon-button, icons (gear, trash, close)
  shared/
    api/                     # the ONLY @tauri-apps/api imports: app.ts, emulator.ts, settings.ts
    interfaces/emulator.ts   # bridge types (mirror of the Rust structs)
    hooks/                   # use-translation, use-synced, use-near-viewport, use-test-receipt,
                             # use-unseen-badge
    utils/                   # format, receipt-layout, receipt-text, ui-error, sounds, paper-feed,
                             # shortcut, zoom (+ tests), draw-receipt (canvas)
    styles/                  # globals.css (tokens), cn.ts, patterns.ts (BUTTON, FIELD)
    translations/            # en.ts (source of truth), es.ts, pt-BR.ts
src-tauri/                   # Rust core
  src/main.rs                # entry (calls lib::run)
  src/lib.rs                 # Builder: plugins, setup, window events, handlers
  src/commands.rs            # the webview's commands, listener restart
  src/shell.rs               # tray, app menu, window show/hide, forwarder of changes
  src/locale.rs              # language setting + OS language → Locale, native menu labels
  src/listener.rs            # TCP: bind, accept, connection filter, one task per connection
  src/capture.rs             # one connection → receipts (split on cut)
  src/receipts.rs            # receipts in memory, limits
  src/settings.rs            # settings.json: defaults, validation, load/save
  src/network.rs             # LAN IPv4 for "point your POS at…"
  src/test_receipt.rs        # sample receipt sent to our own port
  src/updates.rs             # daily update check, install on request
  src/escpos/                # our ESC/POS decoder: parser → command → printer → model;
                             # codepage, bitmap, barcode, inspect; tests in parser/, printer/
  scripts/codepages.py       # generates escpos/codepage_tables.rs
  tests/listener.rs          # the listener against real sockets
  build.rs                   # app command manifest (permissions)
  capabilities/main.json     # what the `main` window may call
  tauri.conf.json            # window, CSP, bundle targets, version source
  Info.plist                 # macOS: LSUIElement, localizations, permission strings
  macos/<lang>.lproj/        # the permission strings in es and pt-BR
  windows/hooks.nsh          # NSIS hooks: the firewall rule
  icons/                     # generated (source in icons/source/icon.svg), plus
                             # tray-template.png: the macOS menu bar icon
.github/                     # workflows (ci.yml, build.yml, release.yml), dependabot.yml, issue
                             # templates (ISSUE_TEMPLATE/), README images (assets/)
README.md                    # for people who use the app: install, quick start, FAQ
CONTRIBUTING.md              # for people who build it: run, scripts, architecture
SECURITY.md                  # private reports, what the open port exposes
rust-toolchain.toml          # pinned Rust; bump it on purpose, in its own commit
```

## App icons

`src-tauri/icons/source/icon.svg` is the only source (provisional: a receipt coming out of
a printer, on the Apple grid with an 824 px body at 100 px on a 1024 canvas, so it also
fills the macOS squircle). Regenerate every icon with
`yarn tauri icon src-tauri/icons/source/icon.svg`, then delete the `android/` and `ios/`
folders it creates (desktop only).

## Where things live

| New thing                 | Where                                                                                                                      |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Networking / OS logic     | Rust, one module per responsibility (`conventions/rust-core.md`)                                                           |
| A command for the UI      | `commands.rs` + `build.rs` + `capabilities/main.json` + `lib.rs` handler + `src/shared/api/` (see `conventions/bridge.md`) |
| A setting                 | `settings.rs` + `ISettings` + the settings screen (see `flows/settings.md`)                                                |
| A screen                  | `src/screens/<name>/index.tsx`                                                                                             |
| Widget used by one screen | `src/screens/<name>/<widget>/index.tsx`                                                                                    |
| Shared UI primitive       | `src/components/ui/<name>/index.tsx`, created on its **second** use                                                        |
| User-facing text          | key in `src/shared/translations/en.ts`, then `es.ts` and `pt-BR.ts`                                                        |
| Native menu label         | `Strings` tables in `src-tauri/src/locale.rs`                                                                              |
| Pure helper               | `src/shared/utils/<name>.ts` + `<name>.test.ts`                                                                            |

GBK uses `encoding_rs` for streaming multibyte decoding and test receipt encoding, which Rust std does not provide.

## Receipt notifications

The main view separates virtual receipts and delivery orders into tabs.
The Rust core keeps up to 50 sanitized delivery records in memory and
publishes a new snapshot when a ticket arrives or gains missing details.
Delivery alerts use the existing Bark queue and the Rust `regex` crate for
printed product columns. On Windows the optional observer uses Tokio process
support and windows-sys to pair the selected Gprinter with USBPcapCMD. The
external driver and helper are installed separately. The emulator owns the
helper lifetime and requires no second tray app.

Opt-in receipt forwarding uses the existing updater dependencies reqwest and rustls directly for HTTPS POST with JSON and system trust. Only the Rust core accesses the network.

## Local orders and reprints

Feishu Base sync uses reqwest, SHA-256 fallback keys and Windows DPAPI. Windows reprints use windows-sys to enumerate installed printers and submit monochrome ESC/POS jobs to the spooler.

## Direct USB printing

Windows direct USB support uses windows-sys Configuration Manager APIs and synchronous writes on the blocking pool. No driver installation is required for devices already using USBPRINT.
