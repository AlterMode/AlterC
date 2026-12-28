"""Background worker for AlterC's opt-in on-device speech models.

AlterC ships this script and invokes it with `uv run --with ...`; it never
downloads anything unless the user presses Install in Settings → Voice.

Commands:
  voice_worker.py install --model ID --dir DIR
  voice_worker.py transcribe --model ID --dir DIR --wav FILE [--language fa-IR]
  voice_worker.py info --model ID

Output is one JSON object on the last stdout line. Dependencies are imported
lazily per command so `install` only needs huggingface_hub.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

MODELS = {
    "shenava-koochik": {
        "repo": "Reza2kn/Shenava-Koochik-v1.0-sherpa-onnx",
        "allow": ["model.onnx", "tokens.txt", "persian_itn.py", "LICENSE", "README.md"],
    },
    "whisper-small": {
        "repo": "mlx-community/whisper-small-mlx",
        "allow": [
            "config.json",
            "model.safetensors",
            "tokenizer.json",
            "vocab.json",
            "merges.txt",
            "preprocessor_config.json",
            "generation_config.json",
            "LICENSE",
            "README.md",
        ],
    },
    "nemotron-farsi": {
        "repo": "mehdi-hf/nemotron-asr-streaming-farsi",
        "allow": ["*.json", "*.txt", "*.safetensors", "*.model", "*.py", "LICENSE", "NOTICE"],
        "ignore": ["*.nemo", "assets/*"],
    },
}


def emit(payload: dict) -> None:
    print(json.dumps(payload, ensure_ascii=False), flush=True)


def install(model_id: str, target: Path) -> None:
    from huggingface_hub import snapshot_download

    spec = MODELS[model_id]
    target.mkdir(parents=True, exist_ok=True)
    snapshot_download(
        repo_id=spec["repo"],
        local_dir=str(target),
        allow_patterns=spec["allow"],
        ignore_patterns=spec.get("ignore"),
    )
    (target / ".installed").write_text("ok\n", encoding="utf-8")
    emit({"ok": True, "dir": str(target)})


def decode_16k(wav_path: str):
    import numpy as np

    # Our recorder already writes 16 kHz mono PCM WAV; soundfile reads it
    # without shelling out. Fall back to ffmpeg for anything else.
    try:
        import soundfile as sf

        data, sr = sf.read(wav_path, dtype="float32", always_2d=False)
        if getattr(data, "ndim", 1) > 1:
            data = data.mean(axis=1)
        if sr == 16000:
            return np.asarray(data, dtype=np.float32)
        duration = len(data) / float(sr)
        old_x = np.linspace(0.0, duration, num=len(data), endpoint=False)
        new_n = max(1, int(round(duration * 16000)))
        new_x = np.linspace(0.0, duration, num=new_n, endpoint=False)
        return np.interp(new_x, old_x, data).astype(np.float32)
    except Exception:
        raw = subprocess.run(
            ["ffmpeg", "-nostdin", "-v", "error", "-i", wav_path, "-ac", "1", "-ar", "16000", "-f", "f32le", "-"],
            check=True,
            capture_output=True,
        ).stdout
        return np.frombuffer(raw, dtype=np.float32).copy()


def transcribe_shenava(model_dir: Path, wav_path: str) -> str:
    import numpy as np
    import sherpa_onnx

    audio = decode_16k(wav_path)
    recognizer = sherpa_onnx.OfflineRecognizer.from_nemo_ctc(
        model=str(model_dir / "model.onnx"),
        tokens=str(model_dir / "tokens.txt"),
        num_threads=4,
    )
    stream = recognizer.create_stream()
    stream.accept_waveform(16000, np.asarray(audio, dtype=np.float32))
    recognizer.decode_stream(stream)
    text = stream.result.text.strip()
    try:
        sys.path.insert(0, str(model_dir))
        from persian_itn import itn  # type: ignore

        text = itn(text)
    except Exception:
        pass
    return text


def transcribe_whisper(model_dir: Path, wav_path: str, language: str | None) -> str:
    import mlx_whisper

    kwargs = {"path_or_hf_repo": str(model_dir)}
    if language:
        code = language.split("-")[0].lower()
        if code in ("fa", "en"):
            kwargs["language"] = code
    result = mlx_whisper.transcribe(wav_path, **kwargs)
    if isinstance(result, dict):
        return str(result.get("text", "")).strip()
    return str(result).strip()


def transcribe_nemotron(model_dir: Path, wav_path: str) -> str:
    import torch
    from transformers import AutoModelForRNNT, AutoProcessor

    device = "mps" if torch.backends.mps.is_available() else "cpu"
    processor = AutoProcessor.from_pretrained(str(model_dir))
    model = AutoModelForRNNT.from_pretrained(str(model_dir)).to(device).eval()
    audio = decode_16k(wav_path)
    inputs = processor(audio, sampling_rate=16000, language="fa-IR").to(model.device, dtype=model.dtype)
    with torch.inference_mode():
        out = model.generate(**inputs, return_dict_in_generate=True)
    return processor.batch_decode(out.sequences, skip_special_tokens=True)[0].strip()


def transcribe(model_id: str, model_dir: Path, wav_path: str, language: str | None) -> None:
    if model_id == "shenava-koochik":
        text = transcribe_shenava(model_dir, wav_path)
    elif model_id == "whisper-small":
        text = transcribe_whisper(model_dir, wav_path, language)
    elif model_id == "nemotron-farsi":
        text = transcribe_nemotron(model_dir, wav_path)
    else:
        raise ValueError(f"unknown voice model: {model_id}")
    emit({"text": text, "model": model_id})


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("install", "transcribe"):
        sp = sub.add_parser(name)
        sp.add_argument("--model", required=True, choices=sorted(MODELS))
        sp.add_argument("--dir", required=True)
        if name == "transcribe":
            sp.add_argument("--wav", required=True)
            sp.add_argument("--language", default="")
    args = ap.parse_args()
    try:
        if args.cmd == "install":
            install(args.model, Path(args.dir).expanduser())
        elif args.cmd == "transcribe":
            target = Path(args.dir).expanduser()
            if not (target / ".installed").is_file():
                raise RuntimeError(f"model is not installed in {target}")
            transcribe(args.model, target, args.wav, args.language or None)
    except Exception as err:  # noqa: BLE001 - surface the real error to AlterC
        print(json.dumps({"error": f"{type(err).__name__}: {err}"}, ensure_ascii=False), flush=True)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
