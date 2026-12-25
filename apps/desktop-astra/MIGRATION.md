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

- Chat with streamed replies, stop, saved conversations, approval and single-question prompts.
- Model picker (`/api/model/options`, `/api/model/set`).
- Local models: status, jobs, install, quickstart, start/stop, activate, engine choice.
- Dark/light theme.

## Not ported

Markdown rendering, attachments, tool output cards, sudo/secret/vault prompts, multi-question
clarify, profiles, onboarding, most settings, cron, skills, messaging, tray, deep links, updater.

Only the `llamacpp` inference engine is registered. A mirai uzu strategy has not been written.

## Tests

`cargo test` is headless. The live test drives the UI against a real backend with a working model:

```sh
HERMES_BIN=/path/to/hermes cargo test -- --ignored --nocapture
```
