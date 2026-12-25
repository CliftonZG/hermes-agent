"""The mirai/uzu engine end to end, against a stand-in ``mirai`` (``fake_mirai.py``) because the
real one only runs on Apple Silicon: config selects uzu -> boot launches ``mirai server`` with the
configured model -> the state file records the engine -> provider resolution reaches it -> chat
completes. Also the switch route that restarts a running server on the new engine.
"""

from __future__ import annotations

import json
import socket
import stat
import sys
import time
import urllib.request
from pathlib import Path

import pytest

from hermes_cli.local_runtime import binaries, bootstrap
from hermes_cli.local_runtime.engines.base import LaunchContext, locate_binary, served_models
from hermes_cli.local_runtime.engines.registry import get_engine_strategy, resolve_engine_name

pytestmark = pytest.mark.platforms("posix")

FAKE = Path(__file__).with_name("fake_mirai.py")
MODEL = "trymirai/Qwen3.5-0.8B-M"


def _free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@pytest.fixture
def fake_mirai(tmp_path, monkeypatch):
    """An executable named ``mirai`` that runs the stand-in server with this interpreter."""
    bindir = tmp_path / "bin"
    bindir.mkdir()
    exe = bindir / "mirai"
    # A Python shebang, not a sh wrapper that execs Python: the process must be the interpreter
    # from its first instruction, or the state file could record /bin/sh as its executable.
    exe.write_text(f"#!{sys.executable}\nimport runpy\nrunpy.run_path({str(FAKE)!r}, run_name='__main__')\n")
    exe.chmod(exe.stat().st_mode | stat.S_IXUSR)
    monkeypatch.setenv("HERMES_MIRAI_BIN", str(exe))
    monkeypatch.setenv("FAKE_MIRAI_DOWNLOAD_S", "0.3")
    yield exe
    bootstrap.shutdown_local_runtime()


def _section(port: int, **extra) -> dict:
    return {"enabled": True, "engine": "uzu", "port": port, "uzu": {"model": MODEL}, **extra}


# ── strategy ────────────────────────────────────────────────


@pytest.mark.parametrize("alias", ["uzu", "mirai", "Mirai-Uzu"])
def test_uzu_aliases_resolve(alias):
    assert resolve_engine_name(alias) == "uzu"
    assert get_engine_strategy(alias).spec.router is False


def test_uzu_launch_plan_is_mirai_server_with_the_model(tmp_path):
    ctx = LaunchContext(binary=tmp_path / "mirai", models_dir=tmp_path, host="127.0.0.1", port=19002,
                        api_key="k", api_key_file=None, models_max=1, preset_path=None, model=MODEL)
    plan = get_engine_strategy("uzu").build_launch_plan(ctx)
    assert plan.argv == [str(tmp_path / "mirai"), "server", "--model", MODEL,
                         "--host", "127.0.0.1", "--port", "19002"]
    assert "k" not in plan.argv  # mirai has no auth; the key never reaches argv


def test_uzu_launch_plan_requires_a_model(tmp_path):
    ctx = LaunchContext(binary=tmp_path / "mirai", models_dir=tmp_path, host="127.0.0.1", port=1,
                        api_key="k", api_key_file=None, models_max=1, preset_path=None)
    with pytest.raises(ValueError, match="local_runtime.uzu.model"):
        get_engine_strategy("uzu").build_launch_plan(ctx)


def test_uzu_binary_comes_from_override_or_path(fake_mirai, monkeypatch, tmp_path):
    uzu = get_engine_strategy("uzu")
    assert locate_binary(uzu) == fake_mirai
    monkeypatch.delenv("HERMES_MIRAI_BIN")
    monkeypatch.setenv("PATH", str(fake_mirai.parent))
    assert locate_binary(uzu) == fake_mirai
    monkeypatch.setenv("HERMES_MIRAI_BIN", str(tmp_path / "missing"))
    assert locate_binary(uzu) is None
    # llama.cpp is PM-installed, so it has no locate hook.
    assert locate_binary(get_engine_strategy("llamacpp")) is None


def test_served_models_follow_the_engine():
    assert served_models(get_engine_strategy("uzu"), {"uzu": {"model": MODEL}}) == [MODEL]
    assert served_models(get_engine_strategy("uzu"), {}) == []
    assert served_models(get_engine_strategy("llamacpp"), {"uzu": {"model": MODEL}}) is None
    assert bootstrap.servable_model_ids({"local_runtime": {"engine": "uzu", "uzu": {"model": MODEL}}}) == [MODEL]
    assert bootstrap.servable_model_ids({"local_runtime": {"engine": "llamacpp"}}) == bootstrap.staged_model_ids()


def test_missing_engine_hint_names_what_uzu_lacks(fake_mirai, monkeypatch, tmp_path):
    assert binaries.missing_engine_hint({"local_runtime": _section(1)}) is None
    hint = binaries.missing_engine_hint({"local_runtime": {"engine": "uzu"}})
    assert hint and "no model" in hint
    monkeypatch.setenv("HERMES_MIRAI_BIN", str(tmp_path / "missing"))
    hint = binaries.missing_engine_hint({"local_runtime": _section(1)})
    assert hint and ("brew install --cask mirai" in hint or "Apple Silicon" in hint)


# ── boot and chat ───────────────────────────────────────────


def test_boot_serves_the_configured_uzu_model_and_chat_reaches_it(fake_mirai):
    from hermes_cli.local_runtime.endpoint import resolve_llamacpp_endpoint
    from hermes_cli.local_runtime.recovery import read_state

    port = _free_port()
    sup = bootstrap.ensure_local_runtime({"local_runtime": _section(port)})
    assert sup is not None, "uzu boot failed"
    assert sup.base_url == f"http://127.0.0.1:{port}/v1"
    state = read_state()
    assert state["engine"] == "uzu" and state["model"] == MODEL
    assert sup.models() == {MODEL: "loaded"}
    assert sup.ensure_model_ready(MODEL) is True  # touch generation over /v1/chat/completions

    endpoint = resolve_llamacpp_endpoint({"local_runtime": _section(port)}, wait_for_boot_s=0)
    assert endpoint is not None and endpoint["base_url"] == sup.base_url
    req = urllib.request.Request(
        endpoint["base_url"] + "/chat/completions",
        data=json.dumps({"model": "anything", "messages": [{"role": "user", "content": "hi"}]}).encode(),
        headers={"Content-Type": "application/json", "Authorization": f"Bearer {endpoint['api_key']}"})
    with urllib.request.urlopen(req, timeout=10) as r:
        reply = json.loads(r.read())
    assert reply["choices"][0]["message"]["content"] == "uzu says: hi"

    # A second ensure in-process reuses the supervisor; no presets or idle sweeper ran.
    assert bootstrap.ensure_local_runtime({"local_runtime": _section(port)}) is sup
    assert sup.preset_path is None


def test_boot_without_a_model_does_not_spawn(fake_mirai):
    assert bootstrap.ensure_local_runtime({"local_runtime": {"enabled": True, "engine": "uzu"}}) is None
    assert bootstrap.get_supervisor() is None


def test_a_recorded_uzu_server_is_not_adopted_as_llamacpp(fake_mirai, monkeypatch):
    port = _free_port()
    assert bootstrap.ensure_local_runtime({"local_runtime": _section(port)}) is not None
    assert bootstrap._state_runs(get_engine_strategy("uzu"), MODEL)
    assert not bootstrap._state_runs(get_engine_strategy("uzu"), "other/model")
    assert not bootstrap._state_runs(get_engine_strategy("llamacpp"), None)


# ── the desktop's switch route ──────────────────────────────


@pytest.fixture
def api(tmp_path, monkeypatch, fake_mirai):
    from fastapi import FastAPI
    from fastapi.testclient import TestClient

    from hermes_cli.web_routers import local_models as lm

    monkeypatch.setattr(lm, "_JOBS", {})
    monkeypatch.setattr(lm, "_RUNNING", {})
    assigned = []
    monkeypatch.setattr(lm, "_assign_default", lambda job, model_id: assigned.append(model_id))
    app = FastAPI()
    app.include_router(lm.router)
    with TestClient(app) as client:
        client.assigned = assigned
        yield client


def _poll(client, job_id, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        job = client.get(f"/api/local-models/jobs/{job_id}").json()
        if job["status"] in ("done", "error"):
            return job
        time.sleep(0.05)
    raise AssertionError(f"job did not settle: {job}")


def test_switching_to_uzu_with_start_runs_it_and_makes_its_model_default(api):
    from hermes_cli import config as config_mod

    config = config_mod.load_config()
    config.setdefault("local_runtime", {})["port"] = _free_port()
    config_mod.save_config(config)

    response = api.post("/api/local-models/engine", json={"engine": "mirai", "model": MODEL, "start": True})
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["engine"] == "uzu" and body["job_id"]
    job = _poll(api, body["job_id"])
    assert job["status"] == "done", job
    assert api.assigned == [MODEL]

    saved = config_mod.load_config()["local_runtime"]
    assert saved["engine"] == "uzu" and saved["uzu"] == {"model": MODEL} and saved["enabled"] is True

    status = api.get("/api/local-models/status").json()
    assert status["engine"] == "uzu"
    assert status["serving_engine"] == "uzu" and status["serving_model"] == MODEL
    assert status["server_running"] is True
    assert status["loaded_models"] == {MODEL: "loaded"}
    uzu = next(e for e in status["available_engines"] if e["name"] == "uzu")
    assert uzu == {"name": "uzu", "label": "mirai uzu", "installed": True, "install_hint": None,
                   "can_install": False, "single_model": True, "model": MODEL}


def test_switch_without_start_only_saves_when_nothing_runs(api):
    response = api.post("/api/local-models/engine", json={"engine": "uzu", "model": MODEL})
    assert response.status_code == 200 and response.json()["job_id"] is None
    assert bootstrap.get_supervisor() is None


def test_switch_refuses_a_model_for_a_router_engine(api):
    response = api.post("/api/local-models/engine", json={"engine": "llamacpp", "model": MODEL})
    assert response.status_code == 400


def test_switch_to_a_missing_uzu_reports_how_to_install(api, monkeypatch, tmp_path):
    monkeypatch.setenv("HERMES_MIRAI_BIN", str(tmp_path / "missing"))
    response = api.post("/api/local-models/engine", json={"engine": "uzu", "model": MODEL, "start": True})
    assert response.status_code == 409
    assert "mirai" in response.json()["detail"]


def test_gguf_setup_routes_refuse_under_uzu(api):
    api.post("/api/local-models/engine", json={"engine": "uzu", "model": MODEL})
    response = api.post("/api/local-models/activate", json={"model_id": "whatever"})
    assert response.status_code == 409
    assert "llama.cpp" in response.json()["detail"]


def test_the_app_installs_uzu_itself_when_it_can(api, monkeypatch, tmp_path, fake_mirai):
    """No terminal: the install route runs the engine's install command as a job. The stand-in
    "installer" copies the fake mirai into place, like ``brew install --cask mirai`` would."""
    target = tmp_path / "installed" / "mirai"
    installer = tmp_path / "fake-brew"
    installer.write_text(f"#!/bin/sh\necho Downloading mirai\nmkdir -p {target.parent}\n"
                         f"cp {fake_mirai} {target}\necho done\n")
    installer.chmod(0o755)
    monkeypatch.setenv("HERMES_MIRAI_BIN", str(target))
    monkeypatch.setenv("HERMES_MIRAI_INSTALL", str(installer))

    row = next(e for e in api.get("/api/local-models/status").json()["available_engines"]
               if e["name"] == "uzu")
    assert row["installed"] is False and row["can_install"] is True

    response = api.post("/api/local-models/engine/install", json={"engine": "mirai"})
    assert response.status_code == 200, response.text
    job = _poll(api, response.json()["job_id"])
    assert job["status"] == "done", job
    row = next(e for e in api.get("/api/local-models/status").json()["available_engines"]
               if e["name"] == "uzu")
    assert row["installed"] is True


def test_installing_uzu_where_it_cannot_run_says_why(api, monkeypatch):
    monkeypatch.delenv("HERMES_MIRAI_INSTALL", raising=False)
    monkeypatch.setattr("sys.platform", "linux")
    response = api.post("/api/local-models/engine/install", json={"engine": "uzu"})
    assert response.status_code == 409
    assert "Apple Silicon" in response.json()["detail"]
