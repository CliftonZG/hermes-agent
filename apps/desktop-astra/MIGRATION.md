# Hermes desktop on astra-ui

A native Rust desktop for Hermes. It needs `astra-ui` (`main`) checked out next to this repository.

## Run

```sh
# once, at the repository root: the backend this app starts
uv venv -p 3.14 .venv && VIRTUAL_ENV=.venv uv pip install -e ".[web]"

cd apps/desktop-astra && cargo run --release
```

The app runs `hermes serve` itself (from `HERMES_BIN`, `.venv/`, `PATH`, or `~/.local/bin`) and stops
it on exit. To attach to a running backend instead, set `HERMES_API=host:port` and `HERMES_API_KEY`.

## Works against the real backend

- Chat with streamed replies, basic Markdown (headings, lists, quotes, code blocks), a typing
  indicator, stop, saved conversations, approval and single-question prompts.
- Model picker (`/api/model/options`, `/api/model/set`).
- Local models: status, jobs with progress, install, quickstart, start/stop, activate, and the
  inference engine: llama.cpp or mirai uzu.
- Dark/light theme; ⌘N new chat, ⌘1–4 panes, ⌘T theme (macOS menu).

## Local engines

Local Models lists every registered engine with whether it is installed here. Choosing one saves
it and restarts a running server on it. mirai uzu (Apple Silicon only) is user-installed:

```sh
brew install --cask mirai
```

Select **mirai uzu**, type a Mirai model (default `trymirai/Qwen3.5-0.8B-M`) and press
**Start mirai uzu**. The first start downloads the model, which the Activity card shows. The model
becomes the default for new chats under the Local provider. `HERMES_MIRAI_BIN` overrides where
`mirai` is found.

## Not ported

Attachments, tool output cards, inline bold/code styling, sudo/secret/vault prompts,
multi-question clarify, profiles, onboarding, most settings, cron, skills, messaging, tray, deep
links, updater.

## Tests

`cargo test` is headless. The live tests drive the UI against a real backend:

```sh
# chat with whatever model the profile has configured
HERMES_BIN=/path/to/hermes cargo test chats_with_a_real -- --ignored --nocapture
# switch to uzu from the pane and chat through it (a fake mirai works off macOS)
HERMES_BIN=… HERMES_MIRAI_BIN=/path/to/mirai cargo test switches_to_uzu -- --ignored --nocapture
```

`cargo test screenshots -- --ignored` renders the main screens to `screenshots/*.png` on the CPU.
Icons are GPU-only, so they are missing from those images.
