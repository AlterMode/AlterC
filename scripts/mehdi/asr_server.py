# /// script
# requires-python = ">=3.10"
# dependencies = ["transformers==5.18.0", "torch", "librosa", "numpy"]
# ///
"""Local Persian (Farsi) speech-to-text server for AlterC.

Uses mehdi-hf/nemotron-asr-streaming-farsi by Mehdi Allahyari
(Apache-2.0; https://github.com/mallahyari/nemotron-asr-streaming-farsi).
Nothing is downloaded until this script is started; the first run downloads
several hundred MB into the Hugging Face cache. Run with uv:

    uv run scripts/mehdi/asr_server.py
    uv run scripts/mehdi/asr_server.py --port 8765 --model mehdi-hf/nemotron-asr-streaming-farsi

Then pick Engine → Local · Nemotron Farsi in AlterC Settings → Voice. AlterC
records a WAV and POSTs the raw WAV bytes (Content-Type: audio/wav) to
http://127.0.0.1:8765/transcribe. The response is {"text": "..."}.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import numpy as np
import torch

SR = 16000
DEFAULT_MODEL = "mehdi-hf/nemotron-asr-streaming-farsi"

_lock = threading.Lock()
_state: dict = {}


def pick_device(name: str) -> str:
    if name != "auto":
        return name
    return "cuda" if torch.cuda.is_available() else "mps" if torch.backends.mps.is_available() else "cpu"


def load_audio(path: Path) -> np.ndarray:
    raw = subprocess.run(
        [
            "ffmpeg", "-nostdin", "-v", "error", "-i", str(path),
            "-ac", "1", "-ar", str(SR), "-f", "f32le", "-",
        ],
        check=True,
        capture_output=True,
    ).stdout
    return np.frombuffer(raw, dtype=np.float32).copy()


def load_model(model_name: str, device_name: str, lookahead: str) -> None:
    if _state.get("model") is not None:
        return
    from transformers import AutoModelForRNNT, AutoProcessor
    from transformers.utils import logging as hf_logging

    hf_logging.set_verbosity_error()
    device = pick_device(device_name)
    print(f"[asr] loading {model_name} ({device}); first run may download weights", flush=True)
    started = time.perf_counter()
    processor = AutoProcessor.from_pretrained(model_name)
    model = AutoModelForRNNT.from_pretrained(model_name).to(device).eval()
    lookahead_frames = {"1.1": 13, "0.6": 6, "0.3": 3, "0.08": 0}
    processor.set_num_lookahead_tokens(lookahead_frames[lookahead])
    _state.update(model=model, processor=processor, device=device)
    print(f"[asr] ready in {time.perf_counter() - started:.0f}s on {device}", flush=True)


def transcribe(audio: np.ndarray) -> str:
    model = _state["model"]
    processor = _state["processor"]
    inputs = processor(audio, sampling_rate=SR, language="fa-IR").to(model.device, dtype=model.dtype)
    with torch.inference_mode():
        out = model.generate(**inputs, return_dict_in_generate=True)
    return processor.batch_decode(out.sequences, skip_special_tokens=True)[0].strip()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):  # quiet request log; startup messages still print
        return

    def _json(self, status: int, payload: dict) -> None:
        data = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path.rstrip("/") in ("", "/health"):
            ready = _state.get("model") is not None
            self._json(200, {"ok": True, "ready": ready, "model": _state.get("name", "")})
            return
        self._json(404, {"error": "not found"})

    def do_POST(self):
        if self.path.rstrip("/") not in ("/transcribe", "/"):
            self._json(404, {"error": "not found"})
            return
        length = int(self.headers.get("content-length") or 0)
        if length <= 0 or length > 200 * 1024 * 1024:
            self._json(400, {"error": "expected raw WAV bytes in the request body"})
            return
        body = self.rfile.read(length)
        temp = tempfile.NamedTemporaryFile(suffix=".wav", delete=False)
        try:
            temp.write(body)
            temp.close()
            audio = load_audio(Path(temp.name))
            if audio.size == 0:
                self._json(200, {"text": ""})
                return
            with _lock:
                text = transcribe(audio)
            self._json(200, {"text": text})
        except subprocess.CalledProcessError as err:
            tail = err.stderr.decode("utf-8", "replace")[-300:]
            self._json(500, {"error": f"ffmpeg could not decode the WAV: {tail}"})
        except Exception as err:  # noqa: BLE001 - report the real local failure to AlterC
            self._json(500, {"error": f"{type(err).__name__}: {err}"})
        finally:
            try:
                os.unlink(temp.name)
            except OSError:
                pass


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--model", default=DEFAULT_MODEL)
    ap.add_argument("--device", default="auto", choices=["auto", "cpu", "mps", "cuda"])
    ap.add_argument("--lookahead", default="1.1", choices=["1.1", "0.6", "0.3", "0.08"])
    args = ap.parse_args()
    _state["name"] = args.model
    load_model(args.model, args.device, args.lookahead)
    server = ThreadingHTTPServer((args.host, args.port), Handler)
    print(f"[asr] listening on http://{args.host}:{args.port}/transcribe — Ctrl+C to stop", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
