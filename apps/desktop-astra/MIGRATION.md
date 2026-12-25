# Hermes desktop on astra-ui

A native Rust desktop for Hermes. It needs `astra-ui` (`main`) checked out next to this repository.

## Run

```sh
cd apps/desktop-astra && cargo run --release
```

That is the only command. On first launch the app sets itself up and shows its progress:

1. It looks for `hermes` (`HERMES_BIN`, `<repo>/.venv`, `PATH`, `~/.local/bin`).
2. If there is none, it installs one from this checkout with `uv sync --extra web --frozen`
   (uv downloads Python 3.14). If `uv` is missing it downloads the official release into
   `~/.hermes/desktop/bin`. This happens once.
3. It runs `hermes serve` on a free port and stops it on exit.

If a step fails, the setup screen says why and offers **Try again**. If the backend it started
later exits, the app relaunches it on its own. A leftover backend from a previous run (one
already holding the host) is stopped and replaced automatically rather than blocking startup. Every action (start/stop, install, switch engine,
quickstart) reports its outcome in a banner — a confirmation on success, a plain reason on
failure (a refused connection reads as "the backend isn't running"). To attach to a running
backend instead, set `HERMES_API=host:port` and `HERMES_API_KEY`.

## Local models without a terminal

- With no model configured, the empty chat offers **Set up automatically**: Hermes installs the
  llama.cpp runtime, downloads a model that fits the machine and makes it the default.
- A local default model is started at launch, and a message sent while it is stopped starts it
  and is sent as soon as it is up.
- **mirai uzu** (Apple Silicon): Local Models › Inference engine › **Install mirai uzu** runs
  `brew install --cask mirai` as a job (Homebrew is required), then **Start mirai uzu** with a
  Mirai model (default `trymirai/Qwen3.5-0.8B-M`; the first start downloads it).

## Design

The look comes from a design system (`src/design/`, see its `README.md`). The default is the
Electron desktop's Hermes Portal language: icon rail, chat list panel, rounded workspace frame,
Oswald titles over Mona Sans, navy layers and one brand blue, with eight accents. Classic is the
second built-in. More load from JSON files in `~/.hermes/desktop/design-systems/`. Settings ›
Appearance switches system, dark/light and accent.

The gateway Protocol tracks multiple live sessions at once and tags each outbound event with its
session id, so background conversations keep streaming instead of being dropped (matching the
Electron desktop). The app routes a session-tagged event to the tab that holds that conversation;
connection-global events (Setup/SetupFailed/Connected/Disconnected) stay untagged and apply to
every tab.

## Works against the real backend

- Chat with streamed replies, Markdown (headings, lists, quotes, code), tool-call cards (the
  agent's tool runs shown inline with status and result, failures in red), a working row, stop,
  with motion: a new reply fades and slides in (~260ms), the wait indicator breathes. Approval
  and single-question prompts.
- An agents/devices tree sidebar (the default), replacing the earlier flat recency list. It
  reads two endpoints: `GET /api/gateway-connections` for the devices and
  `GET /api/profiles/sessions/sidebar` for the agents and their chats. The tree is
  device → agent → chat: the registry's primary connection is the local **This device** node,
  its children are the agents (one per distinct `profile` handle across `recents.sessions`, or a
  single default agent when none is tagged), and each agent's children are its chat leaves. Every
  other stored connection appears as a sibling device node. Devices and agents expand/collapse
  (the local device and its agents open by default); clicking a chat leaf opens it as a tab
  (reusing the no-duplicate guard — an already-open chat just gets focus). Each device shows a
  status badge: the local device an online dot + "This device", a remote device a neutral
  saved/kind badge (Cloud/Remote/Saved). The tree reuses the chat row interactions, so
  open/rename/delete/pin still work from a right-click (or the ⋯ button) on a chat leaf.
- Multiple chat tabs: a horizontal strip across the top of the chat stage with one chip per open
  conversation. Click a chip to switch, each chip has its own close ×, and a trailing + opens a
  new chat. Closing a tab keeps the conversation in the sidebar list (only the open view is
  dropped); closing the last tab leaves one empty New chat. Background tabs keep streaming — a
  reply on a tab you are not looking at keeps arriving without yanking the active tab's scroll.
- Model picker (`/api/model/options`, `/api/model/set`).
- Local models: status, jobs with progress, install, quickstart, start/stop, activate, engine
  choice and install.
- ⌘N new chat, ⌘1–4 destinations, ⌘T theme (macOS menu).

## Not ported

Attachments, inline bold/code styling, provider setup (API keys),
sudo/secret/vault prompts, multi-question clarify, most settings, cron, skills,
messaging, tray, deep links, updater.

### Deferred in the agents/devices tree

- **Remote device chat expansion is stubbed.** Only the local device loads its agents and chats
  (from `GET /api/profiles/sessions/sidebar`). A remote device node expands to a single
  placeholder leaf ("Open on this device to load chats"); the app does not fetch a remote
  device's sessions.
- **Live per-device connection status is not shown.** The public `GET /api/gateway-connections`
  read carries no online/connected flag (the Electron "CONNECTED" badge is runtime socket state,
  not part of this read). So a remote device shows a neutral saved/kind badge (Cloud/Remote/Saved)
  rather than a live-connected state; only the local/primary device shows an online dot.

## Tests

`cargo test` is headless (99 tests). Ignored tests need the network or a backend:

```sh
cargo test first_launch -- --ignored --nocapture        # installs Hermes into the checkout
cargo test chats_with_a_real -- --ignored --nocapture    # chat with the configured model
cargo test a_dead_backend_is_relaunched -- --ignored      # kill the backend; the app recovers
HERMES_MIRAI_BIN=/path/to/mirai cargo test switches_to_uzu -- --ignored --nocapture
cargo test screenshots -- --ignored                      # renders screenshots/*.png on the CPU
```
