"""A stand-in for mirai/uzu's ``mirai server`` that runs anywhere (the real one is Apple-Silicon
only). It mirrors the surface Hermes depends on, as read from uzu's ``crates/legacy/cli`` source:
``server --model M --host H --port P``, a model "download" before the port binds, ``GET /models``
and ``GET /v1/models`` listing the one model, and OpenAI ``POST /v1/chat/completions`` (JSON or
SSE when ``stream`` is true) that ignores the request's ``model`` field. No auth, no ``/health``.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="mirai")
    sub = parser.add_subparsers(dest="command", required=True)
    server = sub.add_parser("server")
    server.add_argument("--model", required=True)
    server.add_argument("--host", default="127.0.0.1")
    server.add_argument("--port", type=int, default=8000)
    server.add_argument("--prefix-cache", action="store_true")
    server.add_argument("--no-prefix-cache", action="store_true")
    args = parser.parse_args(argv)

    # The real server resolves and downloads the model before it listens.
    time.sleep(float(os.environ.get("FAKE_MIRAI_DOWNLOAD_S", "0.5")))
    model = args.model.rstrip("/").split("/")[-1] if os.path.isdir(args.model) else args.model
    print(f"Loaded: {model}", flush=True)

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *a):  # quiet
            pass

        def _json(self, status: int, body: dict) -> None:
            raw = json.dumps(body).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def do_GET(self):
            if self.path in ("/models", "/v1/models"):
                return self._json(200, {"object": "list", "data": [
                    {"id": model, "object": "model", "created": 0, "owned_by": "uzu"}]})
            return self._json(404, {"error": {"message": "not found"}})

        def do_POST(self):
            if self.path not in ("/chat/completions", "/v1/chat/completions"):
                return self._json(404, {"error": {"message": "not found"}})
            body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
            last = (body.get("messages") or [{}])[-1].get("content") or ""
            text = "Paris" if "capital of France" in str(last) else f"uzu says: {last}"
            if not body.get("stream"):
                return self._json(200, {
                    "id": "chatcmpl-uzu", "object": "chat.completion", "model": model,
                    "choices": [{"index": 0, "finish_reason": "stop",
                                 "message": {"role": "assistant", "content": text}}],
                    "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}})
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            for i, piece in enumerate([text[: len(text) // 2], text[len(text) // 2:]]):
                chunk = {"id": "chatcmpl-uzu", "object": "chat.completion.chunk", "model": model,
                         "choices": [{"index": 0, "delta": ({"role": "assistant"} if i == 0 else {})
                                      | {"content": piece}, "finish_reason": None}]}
                self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
            done = {"id": "chatcmpl-uzu", "object": "chat.completion.chunk", "model": model,
                    "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}
            self.wfile.write(f"data: {json.dumps(done)}\n\ndata: [DONE]\n\n".encode())

    ThreadingHTTPServer((args.host, args.port), Handler).serve_forever()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
