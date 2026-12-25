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

1. **No distinct `aria-selected` semantics** (astra-ui `7890666`, dock tests `2010fc9`). The
   `.selected()` modifier was folded into `SemanticsState.checked`, so a selected tab / nav row /
   list item announced as "checked" instead of "selected". Added `SemanticsState.selected:
   Option<bool>` and routed `.selected()` to it. Needed for the nav rail and the Tab/TabList
   widgets. Test: `selected_and_checked_are_distinct_states` in `accessible_commands.rs`.
2. **No view type-erasure for routers** (astra-ui `4316767`). A `match`/router yielding different
   widget types per arm couldn't return `impl View`. Added `impl View for ViewNode` (renumbers its
   id subtree), so returning a `ViewNode` erases heterogeneous arms. Used by the shell content
   dispatch (`features::view_for`). Tests in `widgets/src/core/view.rs`.
3. **Harness couldn't run `on_click` closures** (astra-ui `794e634`). `TestScene` reported a
   click's action id but never invoked the registered closure, so closure-driven UIs weren't
   testable. Added `click_label_action` / `click_action_handler` / `invoke_action`. Test:
   `click_label_action_runs_the_on_click_closure`.
4. **No way to read submitted text input** (astra-ui `986c6f0`). Text input lived only in the app
   field registry with no change/submit callback, so a form or composer couldn't act on typed
   input through `run_app`. Added an `on_text_submit(FnMut(String))` modifier (Enter on a
   single-line field dispatches the current text, mirroring `on_slider_change`) plus `TestScene`
   field accessors (`field_value` / `set_field_value` / `focus_field`). Tests:
   `single_line_field_submits_its_text_on_enter`, `text_handler_registers_invokes_with_value_and_clears`.
6. **No runtime theme switch / custom startup theme for `run_app`** (astra-ui `ac33ab3`).
   `run_app` fixed the theme at startup from a `dark_mode` bool, so a dark/light toggle reskinned
   only the app's explicitly-colored views while widget painting (e.g. `ScrollView`'s
   `theme.surface` fill) stayed on the startup theme — the chat transcript and session list
   painted gray in light mode. Added `set_app_theme(ThemeTokens)` (applied before the next frame)
   and `AppConfig::theme(..)` (start from an explicit palette). The desktop now boots with the
   Hermes palette and re-requests the theme in `root_view` whenever the mode signal changes. Found
   via a screenshot of the running app in light mode. Tests in `astra-app/src/lib.rs`.

5. **Handlers couldn't read/write fields they don't own** (astra-ui `240bc6b`). A click handler
   (e.g. a Send button) could not read the composer text nor clear it, since closures have no host
   reference. Added a per-window field-value bus: the host publishes named field values each frame
   (`current_field_value`) and drains handler-queued writes each frame
   (`request_set_field_value`). Unblocked the chat Send button and composer auto-clear. Tests in
   `callbacks.rs` and `test_scene.rs`.

## Session summary (autonomous run)

Nine increments on `feat/desktop-astra` (63 tests) + six astra-ui gap fixes on
`feat/hermes-desktop-gaps` (26 test suites). Every top-level nav destination (Chat, Models, Local
Models, Settings) is a live, data-bound, accessible pane; the app connects to a real localhost
backend via a dependency-free HTTP transport. All work pushed to the `CliftonZG` forks of both
repos; nothing touches `NousResearch`. Build/clippy/fmt clean throughout.

What a reviewer should know:
- The port is faithful but not complete — it is a working vertical slice (shell + four panes +
  live load), not the full ~1.3M-LOC Electron surface. The remaining big rocks are listed below.
- Six framework gaps were found and fixed *in astra-ui* (see the gaps log above), each with tests:
  these are the most reusable output of the run.
- Build needs the toolchain override in the Build section (the sandbox can't sync the pinned
  `stable`); `cargo fmt` follows `mod`s and reformats pre-existing non-clean files, so per-file
  formatting was applied by hand to keep diffs scoped.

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
- [x] **Chat area** — message model (role/text/timestamp), scrollable transcript of role-styled
  bubbles (user trailing, others leading; each bubble a11y-labeled `"<role>: <text>"`), and a
  composer with **both Enter-to-send and a Send button**, bound to a `messages` signal. The Send
  button reads the live field via the field-value bus; both paths clear the input after sending.
  Submitting appends the user message plus a placeholder assistant reply (real streaming awaits
  the prompt protocol). 10 chat tests + 2 app wiring tests.
- [x] **Session list** — the conversation sidebar. `SessionSummary` model (+`display_title`
  title→preview→fallback) and an `ApiClient::list_sessions` method. A scrollable, selectable list
  (active row `aria-selected`, unread dot, pin marker) laid out left of the transcript, making chat
  a two-column view. 4 list tests + 3 model/client tests + 1 app selection test.
- [ ] Live fetch loop — drive panes from a real `ApiClient` (HTTP transport + refresh tick)
- [ ] Real prompt/stream protocol (gateway WebSocket) for live assistant replies
- [x] **Settings pane (Appearance)** — sectioned settings layout with a working Dark/Light theme
  toggle bound to the app's `mode` signal (flipping it repaints the whole app). 2 tests. Remaining
  settings groups (profiles, general) slot into the same section scaffold.
- [x] **Models pane** — the model picker. `ModelOption` model (`qualified_id` `provider/model`,
  `context_label`) + `ApiClient::model_options`. A selectable catalog list (active model
  `aria-selected`, configured/context caption); selecting sets the active model. 4 pane tests + 2
  model/client tests. Also removed the now-superseded stateless placeholder `view`s and the
  `view_for` dispatcher — every destination routes to a live, data-bound pane via `app::content_for`.
- [x] **Live backend load** — a dependency-free blocking HTTP/1.1 transport (`api::http`) over
  `std::net` for the localhost gateway, and `app::load_into(client, state)` that populates the
  local-models / sessions / models signals (best-effort per domain; a dead endpoint leaves its
  signal unchanged). `main` does a one-shot load when `HERMES_API` (`host:port`, plus optional
  `HERMES_API_KEY`) is set, else opens empty. 4 transport tests + 2 load tests.
- [x] **Background refresh loop** — the reactive runtime is thread-local, so signals must be
  written on the UI thread while blocking HTTP must not. `api::refresh` adds a `Poller` thread that
  fetches `BackendSnapshot`s (plain `Send` data) every interval and sends them over a channel; the
  `run_app` build closure drains the latest with `drain_latest` and applies it via
  `app::apply_snapshot` (UI thread). Per-domain resilience preserved; the poller stops on drop.
  `main` spawns it when `HERMES_API` is set (5s interval). 4 refresh tests + 2 app apply tests.
- [~] **Prompt protocol (logic)** — the socket-free core of live chat: `api::prompt` builds the
  JSON-RPC `prompt.submit` request and decodes streamed `message.start`/`delta`/`complete` events
  into `StreamEvent`s; `chat::message::apply_stream_event` folds those into the transcript
  (start→new assistant msg, delta→append, complete→finalize; other-session events ignored). A
  `PromptTransport` trait is the seam for the WebSocket adapter. 7 tests. **Deferred:** the
  concrete WebSocket transport needs a WS library (RFC 6455 framing is too much to hand-roll
  safely) — a deliberate dependency decision left for review rather than guessed. Once added, it
  implements `PromptTransport` and feeds `apply_stream_event` on the UI thread (same channel
  pattern as the refresh poller).
- [ ] WebSocket transport implementing `PromptTransport` (needs a WS crate)
- [~] **Native host — application menu** — `native` module: a declarative app menu (Hermes/File/
  View with New Chat, per-pane navigation, Toggle Theme, Quit + accelerators), a pure
  `intent_for_action` map to a `Send` `AppIntent`, and `apply_intent` that mutates signals on the
  UI thread (navigate / toggle theme / reset chat / signal quit). Menu clicks arrive on a platform
  thread, so they route through a channel the build closure drains (same pattern as the poller).
  Install is macOS-only (astra-app's menu backend is macOS-only); the mapping/intent logic is
  unit-tested on every platform (5 tests). macOS install path is signature-matched to astra-app but
  not compile-verified in the Linux sandbox.
- [ ] Tray icon, deep-link protocol handler, auto-updater (astra-app has `MacOsTray` /
      `ProtocolRegistry` building blocks to build on)
