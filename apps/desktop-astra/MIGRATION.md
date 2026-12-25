# Hermes Desktop → astra-ui port

A native-Rust replacement for `apps/desktop` (Electron + React), built on the
[astra-ui](https://github.com/CliftonZG/astra-ui) retained-mode framework.

This is a from-scratch reimplementation of the desktop UI, ported feature area by feature
area. Each increment compiles and ships tests. The Electron app stays in place as the
behavioral reference and the source of the backend API contract; it is not modified.

## Why

The Electron renderer is ~1.3M LOC of React/TS across ~286 components, with ~223K LOC of
Electron main-process TypeScript handling OS integration. The port replaces the renderer with
astra-ui views and the main process with a thin native host (window, tray, protocol handlers,
updater) once the UI reaches parity. It also stress-tests astra-ui: gaps found during the port
are filled in the astra-ui repo (`feat/hermes-desktop-gaps` branch) with tests, then consumed here.

## Build

The workspace pins `stable` via `rust-toolchain.toml`, which cannot sync in this sandbox
(read-only rustup home). Use an installed toolchain and writable cargo dirs:

```sh
export RUSTUP_TOOLCHAIN=1.92.0
export CARGO_HOME=/projects/sandbox/.cargo
export CARGO_TARGET_DIR=/projects/sandbox/.cargo-target
cargo build -p hermes-desktop-astra
cargo test  -p hermes-desktop-astra
```

## Architecture

```
apps/desktop-astra/
├── Cargo.toml              its own workspace (astra-ui as a path dependency)
├── src/
│   ├── main.rs             run_app entry (native window)
│   ├── app.rs              root view: shell + navigation
│   ├── api/                backend API client (ports apps/desktop/src/api/*)
│   │   ├── mod.rs
│   │   ├── model.rs        request/response types (serde)
│   │   └── client.rs       HTTP + gateway socket transport
│   ├── shell/              app chrome: sidebar, titlebar, pane layout
│   ├── features/           one module per ported feature area
│   │   ├── chat/
│   │   ├── models/
│   │   ├── local_models/
│   │   ├── settings/
│   │   └── …
│   └── theme.rs            Hermes design tokens mapped to astra ThemeTokens
└── tests/                  per-feature integration tests via astra::testing::TestScene
```

Tests use `astra::testing::TestScene` — the real layout/paint/input paths, headless, no GPU.
Every feature module gets a `tests/<feature>.rs` covering its view contract (what renders, what
hit targets exist, what actions fire).

## Port order (each a compiling increment)

1. **Foundation** — crate, theme tokens, app shell (sidebar + titlebar + content area), nav state. ✅ in progress
2. **API client** — transport + typed models for sessions, models, system status.
3. **Chat** — conversation list, transcript, composer. The core screen.
4. **Models / Local Models** — model picker, local runtime pane (ties into the engine work earlier).
5. **Settings / Profiles** — config panes.
6. **Onboarding** — first-run flow.
7. **Command center / palette, cron, library, learning, messaging, agents** — remaining areas.
8. **Native host** — window lifecycle, tray, deep links, updater (replaces the Electron main process).

## astra-ui gaps log

Filled on the astra-ui `feat/hermes-desktop-gaps` branch as discovered. Each entry: what was
missing, what was added, the test that proves it.

1. **No distinct `aria-selected` semantics** (astra-ui `7890666`). The `.selected()` modifier
   was folded into `SemanticsState.checked`, so a selected tab / nav row / list item announced as
   "checked" instead of "selected". Added `SemanticsState.selected: Option<bool>` and routed
   `.selected()` to it. Needed for the nav rail and the Tab/TabList widgets. Test:
   `selected_and_checked_are_distinct_states` in `crates/astra/tests/accessible_commands.rs`.

## Status

- [x] Branches created (`hermes-agent-fork:feat/desktop-astra`, `astra-ui:feat/hermes-desktop-gaps`)
- [x] astra-ui builds in-sandbox
- [x] **Foundation increment** — crate, theme palette (dark/light), nav model, sidebar rail,
  app shell, four feature areas (placeholder), reactive app root, native entry point. 14 tests.
  Three astra-ui gaps found and fixed (aria-selected, `impl View for ViewNode`, TestScene closure
  invocation).
- [x] **API client increment** — typed models (`StatusResponse`, `LocalModelsStatus`) ported from
  the TS types, a `Transport` seam with `ApiClient` and a hermetic `FakeTransport`, coarse
  `ApiError` (transport / status / decode). 8 tests. REST request/response only; the gateway's
  WebSocket canonical/prompt protocol (chat streaming) is a later increment.
- [x] **Local Models pane** — first data-backed pane. Renders `LocalModelsStatus`: readiness pill,
  build/backend/endpoint/active-model rows, and the state-driven primary action
  (Install/Start/Stop/Apply update). Wired into the app via a `local_models` status signal
  (loading → loaded); actions apply optimistic local transitions until the mutating API endpoints
  land. 7 pane tests + 2 app wiring tests.
- [ ] Live fetch loop — drive panes from a real `ApiClient` (HTTP transport + refresh tick)
- [ ] Chat area (transcript, composer, session list) — the core screen
