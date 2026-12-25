"""The built-in mirai/uzu engine strategy.

uzu (https://github.com/trymirai/uzu) is an Apple-Silicon inference engine. Its CLI, ``mirai``,
is installed by the user (``brew install --cask mirai``), not by Hermes's package manager, and its
server differs from the llama.cpp router in ways boot has to respect:

- ``mirai server --model <repo-or-dir> --host H --port P`` loads ONE model at startup. There is no
  model directory, no ``/models/load``, no presets, no ``/slots`` or ``/metrics``.
- It downloads the model before it binds the port, so a first start can take minutes.
- It has no ``/health`` route and no API key. ``GET /v1/models`` answers once the model is loaded;
  a Bearer header is accepted and ignored, so clients keep sending the managed key unchanged.
- Chat is OpenAI-compatible ``POST /v1/chat/completions`` (streaming and tools), so provider
  resolution reaches it through the same state file as llama.cpp.

The model comes from config: ``local_runtime.uzu.model`` (a mirai repo id such as
``trymirai/Qwen3.5-0.8B-M`` or a local model directory).
"""

from __future__ import annotations

import os
import platform
import shutil
import sys
from pathlib import Path

from hermes_cli.local_runtime.engines.base import EngineSpec, LaunchContext, LaunchPlan
from hermes_cli.local_runtime.engines.registry import register_engine

UZU_ALIASES = frozenset({"uzu", "mirai", "mirai-uzu"})
DEFAULT_UZU_MODEL = "trymirai/Qwen3.5-0.8B-M"

# Where Homebrew puts cask binaries on Apple Silicon and on Intel, checked after PATH because a
# GUI-launched desktop app inherits launchd's minimal PATH, which has neither.
_WELL_KNOWN = (Path("/opt/homebrew/bin/mirai"), Path("/usr/local/bin/mirai"))


class UzuStrategy:
    """mirai/uzu's single-model OpenAI-compatible server."""

    _spec = EngineSpec(
        name="uzu",
        aliases=UZU_ALIASES,
        binary_name="mirai",
        backend_packages={},
        health_route="/v1/models",
        router=False,
        # The server downloads its model before listening; 30 minutes covers a multi-GB first pull.
        startup_timeout_s=30 * 60,
        label="mirai uzu",
    )

    @property
    def spec(self) -> EngineSpec:
        return self._spec

    def locate_binary(self) -> Path | None:
        """``HERMES_MIRAI_BIN`` (explicit override), then PATH, then Homebrew's prefixes."""
        override = os.environ.get("HERMES_MIRAI_BIN", "").strip()
        if override:
            path = Path(override).expanduser()
            return path if path.is_file() and os.access(path, os.X_OK) else None
        found = shutil.which(self._spec.binary_name)
        if found:
            return Path(found)
        return next((p for p in _WELL_KNOWN if p.is_file() and os.access(p, os.X_OK)), None)

    def served_models(self, section: dict) -> list[str]:
        sub = section.get(self._spec.name) if isinstance(section, dict) else None
        model = str((sub or {}).get("model") or "").strip() if isinstance(sub, dict) else ""
        return [model] if model else []

    @staticmethod
    def _brew() -> Path | None:
        found = shutil.which("brew")
        if found:
            return Path(found)
        return next((p for p in (Path("/opt/homebrew/bin/brew"), Path("/usr/local/bin/brew"))
                     if p.is_file() and os.access(p, os.X_OK)), None)

    def install_command(self) -> list[str] | None:
        """``brew install --cask mirai`` on an Apple Silicon Mac with Homebrew; else None.
        ``HERMES_MIRAI_INSTALL`` overrides the command (tests, private mirrors)."""
        override = os.environ.get("HERMES_MIRAI_INSTALL", "").strip()
        if override:
            return override.split()
        if sys.platform != "darwin" or platform.machine() != "arm64":
            return None
        brew = self._brew()
        return [str(brew), "install", "--cask", "mirai"] if brew else None

    def install_hint(self) -> str:
        if sys.platform != "darwin" or platform.machine() != "arm64":
            return ("mirai uzu runs only on Apple Silicon Macs. Switch the inference engine back "
                    "to llama.cpp under Local models.")
        if self._brew() is None:
            return ("The mirai uzu engine needs Homebrew to install. Install Homebrew from "
                    "https://brew.sh, then choose Install here.")
        return "The mirai uzu engine isn't installed yet. Choose Install to add it."

    def build_launch_plan(self, ctx: LaunchContext) -> LaunchPlan:
        if not ctx.model:
            raise ValueError("the uzu engine needs a model: set local_runtime.uzu.model")
        argv = [str(ctx.binary), "server", "--model", ctx.model,
                "--host", ctx.host, "--port", str(ctx.port), *ctx.extra_args]
        return LaunchPlan(argv=argv)


register_engine(UzuStrategy())
