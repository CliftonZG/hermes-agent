# engines/ — pluggable local inference engines

Hermes manages one local inference server for the life of a session. **Which** server —
llama.cpp's `llama-server`, [mirai/uzu](https://github.com/trymirai/uzu), or any other
OpenAI-compatible engine — is an `EngineStrategy` selected by name. The supervisor and the binary
resolver drive the selected strategy and know nothing about which engine it is.

Adding an engine of a kind that already exists (router or single-model, below) never edits
`supervisor.py`, `binaries.py`, `bootstrap.py`, `base.py`, or `registry.py`. You write one strategy
class and register it. Supporting uzu, the first single-model engine, extended the contract once
(`EngineSpec.router`, `startup_timeout_s`, `LaunchContext.model`, and the optional hooks).

---

## Layout

```
engines/
├── base.py       EngineStrategy protocol + EngineSpec / LaunchContext / LaunchPlan dataclasses
├── registry.py   register_engine() / get_engine_strategy() / list_engines()  ← extension point
├── llamacpp.py   the built-in llama.cpp strategy (the default engine)
├── uzu.py        the built-in mirai/uzu strategy (single-model, Apple Silicon, user-installed)
└── README.md     this file
```

---

## How it wires in

| Layer | What it reads from the strategy |
|-------|---------------------------------|
| `supervisor.py` | calls `build_launch_plan(ctx)` for the spawn command; reads `spec.health_route` for the readiness probe. The supervisor still owns host/port/key/model-dir policy and hands it over in a `LaunchContext`. |
| `binaries.py` | `backend_packages(engine)` returns the strategy's `spec.backend_packages` (hardware backend → PM package), so binary resolution has no hardcoded engine table. |
| `bootstrap.py` | reads `local_runtime.engine` from config, resolves the strategy via `get_engine_strategy()`, and passes it to the supervisor. |

Config selects the engine. `backend:` stays the **hardware** selector (cuda / vulkan / metal / …)
*within* an engine; `engine:` picks the engine itself:

```yaml
local_runtime:
  enabled: true
  engine: llamacpp   # name or alias; omit or "auto" for the default (llama.cpp)
  backend: auto      # hardware backend within that engine
  uzu:
    model: trymirai/Qwen3.5-0.8B-M   # only read when engine is uzu
```

Chat reaches whichever engine is serving through the same "Local" provider (`provider: llamacpp`)
and the same state file (`runtimes/server.json`, which now records `engine` and `model`). Engine
aliases name engines in `local_runtime.engine`; they are not provider names.

`POST /api/local-models/engine {engine, model?, start?}` saves the choice. When a server is
running, or `start` is true, it restarts the server on the new engine as a job
(`kind: "engine-switch"`), and `start` with a single-model engine also makes its model the
default. `GET /api/local-models/status` reports `available_engines[]` (`installed`,
`install_hint`, `single_model`, `model`) and `serving_engine`/`serving_model`.

---

## The contract

An engine is any object satisfying the `EngineStrategy` protocol (`base.py`):

- **`spec` → `EngineSpec`** — static identity:
  - `name` — canonical lowercase id, e.g. `"uzu"`.
  - `aliases` — every provider string that means "this engine's managed server"
    (`provider: <alias>` with no `base_url` resolves to it). Case-insensitive.
  - `binary_name` — the executable inside the installed engine package.
  - `backend_packages` — `{hardware_backend: pm_package_name}`. A single-build engine may use
    just `{"cpu": "<package>"}`.
  - `health_route` — the HTTP route that returns 200 once the process is up (default `/health`).
  - `router` — `True` (default) for a llama.cpp-style router; `False` for a server that loads one
    model at startup (see below).
  - `startup_timeout_s` — how long boot waits for `health_route` (default 120).
  - `label` — display name for pickers.
- **`build_launch_plan(ctx) → LaunchPlan`** — a *pure* function from the supervisor's
  `LaunchContext` (binary, models dir, host, port, api_key, api_key_file, models_max, preset_path,
  extra_args, model) to the spawn `argv`. Set `reads_key_from_file=True` when the key is passed via a file
  rather than inline, so the supervisor's `ps`/log masking matches.

### Two kinds of engine

1. **Speaks the llama.cpp router's OpenAI-compatible HTTP API** (`/health`, `/models`, `/slots`,
   `/metrics`, `/v1/chat/completions`). This is the common case — most OpenAI-compatible servers,
   and llama.cpp-compatible routers. Subclass `DefaultRouterStrategy` and implement only
   `build_launch_plan`. Every downstream reader (provider resolution, context probes, capability
   lookups) already speaks this API, so there is nothing else to write.
2. **Single-model OpenAI-compatible server** (`router=False`), like `mirai server`. It loads one
   model at startup and serves only `/v1/models` and `/v1/chat/completions`. Boot skips presets,
   the residency cap and the idle sweeper; the supervisor lists models from `GET /v1/models`.
   Optional duck-typed hooks:
   - `locate_binary() -> Path | None` for an engine the user installs (Homebrew, PATH) instead
     of Hermes's package manager;
   - `served_models(section) -> list[str]`, the configured model(s) from `local_runtime`;
   - `install_hint() -> str`, the sentence shown when the binary is missing.

If an engine is not OpenAI-compatible at all, it belongs behind a provider profile
(`providers/`), not here.

---

## Worked example: mirai/uzu (built in, `uzu.py`)

uzu facts, read from its source (`crates/legacy/cli`): `mirai server --model <repo-or-dir> --host H
--port P`; the model downloads before the port binds; no `/health`, no auth (a Bearer header is
ignored), no router endpoints; the request's `model` field is ignored. So the strategy is:

```python
class UzuStrategy:
    _spec = EngineSpec(name="uzu", aliases=frozenset({"uzu", "mirai", "mirai-uzu"}),
                       binary_name="mirai", backend_packages={}, health_route="/v1/models",
                       router=False, startup_timeout_s=30 * 60, label="mirai uzu")

    def locate_binary(self):        # HERMES_MIRAI_BIN, PATH, /opt/homebrew/bin, /usr/local/bin
        ...

    def served_models(self, section):
        return [section["uzu"]["model"]] if ... else []

    def build_launch_plan(self, ctx):
        return LaunchPlan(argv=[str(ctx.binary), "server", "--model", ctx.model,
                                "--host", ctx.host, "--port", str(ctx.port), *ctx.extra_args])


register_engine(UzuStrategy())
```

`tests/hermes_cli/fake_mirai.py` stands in for `mirai` on machines that can't run it, and
`tests/hermes_cli/test_local_runtime_uzu.py` drives boot, chat and the switch route against it.

`register_engine` raises `EngineConflictError` if a name or alias is already taken by a different
engine, so a typo'd alias fails at registration instead of routing requests to the wrong server.
The first engine registered with `default=True` (llama.cpp) stays the default; a plugin cannot
silently displace it.
