# SPDX-License-Identifier: AGPL-3.0-or-later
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
        "revision": "8ec923790853cc3e516cbca048dfb8a5b10592d5",
        "allow": ["model.onnx", "tokens.txt", "persian_itn.py", "LICENSE", "README.md"],
    },
    "whisper-large-v3-turbo": {
        "repo": "mlx-community/whisper-large-v3-turbo-q4",
        "revision": "660c343bbf4e52ac257f0b7d952e5388e6f93bef",
        "allow": ["config.json", "weights.npz", "model.safetensors", "README.md", "LICENSE"],
    },
    "whisper-small": {
        "repo": "mlx-community/whisper-small-mlx",
        "revision": "45f3915923c7a79a5a5b5a7d909d39aeb0e5630e",
        "allow": [
            "config.json",
            "weights.npz",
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
        "revision": "b70aff58c22da79ba7139ff13af7ba58a15cbeb9",
        "allow": ["*.json", "*.txt", "*.safetensors", "*.model", "*.py", "LICENSE", "NOTICE"],
        "ignore": ["*.nemo", "assets/*"],
    },
    "tiny-ava": {"kind": "tts"},
}


def emit(payload: dict) -> None:
    print(json.dumps(payload, ensure_ascii=False), flush=True)


def install(model_id: str, target: Path) -> None:
    target.mkdir(parents=True, exist_ok=True)
    if model_id == "tiny-ava":
        install_tiny_ava(target)
    else:
        from huggingface_hub import snapshot_download

        spec = MODELS[model_id]
        snapshot_download(
            repo_id=spec["repo"],
            revision=spec["revision"],
            local_dir=str(target),
            allow_patterns=spec["allow"],
            ignore_patterns=spec.get("ignore"),
        )
    (target / ".installed").write_text("ok\n", encoding="utf-8")
    emit({"ok": True, "dir": str(target)})


def install_tiny_ava(target: Path) -> None:
    """Download the tiny-ava v2 ONNX model + Persian G2P + English lexicon.

    Weights: mehdi-hf/tiny-ava (CC BY 4.0), code/assets: mallahyari/tiny-ava
    (Apache-2.0). Everything lands under the user's AlterC models directory.
    """
    import urllib.request

    from huggingface_hub import hf_hub_download

    # Pinned commits: never download weights or assets from a moving branch.
    tiny_ava_commit = "188fd27c7df8a3672f06ccc172885916256b87e6"
    tiny_ava_weights_revision = "3640815e1b1b428421b48f4a4b760e678f27dd39"
    repo_root = f"https://raw.githubusercontent.com/mallahyari/tiny-ava/{tiny_ava_commit}/demo/assets"
    files = [
        ("tiny-ava-v2.onnx", f"{repo_root}/tiny-ava-v2.onnx"),
        ("g2p_encoder.onnx", f"{repo_root}/g2p/g2p_encoder.onnx"),
        ("g2p_decoder.onnx", f"{repo_root}/g2p/g2p_decoder.onnx"),
        ("lexicon_en.tsv", f"{repo_root}/lexicon_en.tsv"),
    ]
    for name, url in files:
        dest = target / name
        if dest.is_file() and dest.stat().st_size > 0:
            continue
        tmp = target / (name + ".part")
        with urllib.request.urlopen(url, timeout=120) as response, open(tmp, "wb") as out:
            while True:
                chunk = response.read(1024 * 1024)
                if not chunk:
                    break
                out.write(chunk)
        tmp.replace(dest)
    config = hf_hub_download(
        repo_id="mehdi-hf/tiny-ava",
        filename="onnx/tiny-ava-v2.json",
        revision=tiny_ava_weights_revision,
    )
    (target / "tiny-ava-v2.json").write_bytes(Path(config).read_bytes())
    license_path = hf_hub_download(
        repo_id="mehdi-hf/tiny-ava",
        filename="LICENSE",
        revision=tiny_ava_weights_revision,
    )
    (target / "LICENSE-tiny-ava-weights.txt").write_bytes(Path(license_path).read_bytes())
    (target / "SOURCE.txt").write_text(
        "tiny-ava v2 — Mehdi Allahyari (mallahyari)\n"
        "Model weights: https://huggingface.co/mehdi-hf/tiny-ava (CC BY 4.0)\n"
        "Code, G2P ONNX, English lexicon: https://github.com/mallahyari/tiny-ava (Apache-2.0)\n",
        encoding="utf-8",
    )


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
        if code in ("fa", "en", "ar", "zh"):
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
    elif model_id in ("whisper-large-v3-turbo", "whisper-small"):
        text = transcribe_whisper(model_dir, wav_path, language)
    elif model_id == "nemotron-farsi":
        text = transcribe_nemotron(model_dir, wav_path)
    else:
        raise ValueError(f"unknown voice model: {model_id}")
    emit({"text": text, "model": model_id})


# --- tiny-ava v2 bilingual TTS (ported from demo/worker.js) -----------------

TTS_SAMPLE_RATE = 24000
TTS_PEAK = 0.99
SYMBOLS = [
    "<pad>", "<bos>", "<eos>", "<sp>", "<unk>",
    ",", ".", "?", "!", ";", ":", '"', "'", "(", ")", "—", "…",
    "p", "b", "t", "d", "k", "ɡ", "f", "v", "θ", "ð", "s", "z", "ʃ", "ʒ", "h",
    "m", "n", "ŋ", "l", "ɹ", "j", "w", "tʃ", "dʒ", "ɾ", "ʔ", "q", "x", "r",
    "ə", "ɐ", "ɚ", "ᵻ", "ɪ", "i", "iː", "ɛ", "æ", "ʌ", "ɑː", "ɔ", "ɔː", "ʊ", "uː", "ɜː",
    "eɪ", "aɪ", "ɔɪ", "oʊ", "aʊ", "iə", "oː",
    "ɑːɹ", "ɔːɹ", "oːɹ", "ɪɹ", "ɛɹ", "ʊɹ", "aɪɚ", "aɪə", "əl", "n̩",
    "a", "e", "o", "u", "ɑ",
]
BOS, EOS, SP, UNK = "<bos>", "<eos>", "<sp>", "<unk>"
PUNCTUATION = set(", . ? ! ; : \" ' ( ) — …".split())
SYMBOL_TO_ID = {s: i for i, s in enumerate(SYMBOLS)}
PHONE_SET = set(SYMBOLS[17:])
VOWELS = set(SYMBOLS[46:])
TTS_VOICES = ["parisa", "voa_man", "mana", "en_f2"]
REPR1_TO_IPA = {
    "a": "a", "A": "ɑ", "e": "e", "o": "o", "i": "i", "u": "u",
    "p": "p", "b": "b", "t": "t", "d": "d", "k": "k", "g": "ɡ", "q": "q", "?": "ʔ",
    "f": "f", "v": "v", "s": "s", "z": "z", "S": "ʃ", "Z": "ʒ", ";": "ʒ", "x": "x", "h": "h",
    "C": "tʃ", "j": "dʒ", "m": "m", "n": "n", "l": "l", "r": "r", "y": "j",
}
CHAR_MAP = {
    "\u064a": "\u06cc", "\u0649": "\u06cc", "\u0643": "\u06a9", "\u0629": "\u0647",
    "\u06c0": "\u0647", "\u0623": "\u0627", "\u0625": "\u0627", "\u0671": "\u0627",
    "\u0640": "", "\u200b": "", "\u200d": "", "\ufeff": "", "\u00a0": " ",
    "،": ",", "؟": "?", "؛": ";", "«": '"', "»": '"',
    "‘": "'", "’": "'", "“": '"', "”": '"', "–": "—", "―": "—",
}
EN_LETTERS = {
    "a": "ˈeɪ", "b": "b ˈiː", "c": "s ˈiː", "d": "d ˈiː", "e": "ˈiː", "f": "ˈɛ f",
    "g": "dʒ ˈiː", "h": "ˈeɪ tʃ", "i": "ˈaɪ", "j": "dʒ ˈeɪ", "k": "k ˈeɪ", "l": "ˈɛ l",
    "m": "ˈɛ m", "n": "ˈɛ n", "o": "ˈoʊ", "p": "p ˈiː", "q": "k j ˈuː", "r": "ˈɑːɹ",
    "s": "ˈɛ s", "t": "t ˈiː", "u": "j ˈuː", "v": "v ˈiː", "w": "d ˈʌ b əl j uː",
    "x": "ˈɛ k s", "y": "w ˈaɪ", "z": "z ˈiː",
}
FA_RE = __import__("re").compile(r"[\u0600-\u06FF]")
EN_RE = __import__("re").compile(r"[A-Za-z]")
LETTER_OR_DIGIT = __import__("re").compile(r"[^\W_]", __import__("re").UNICODE)


def _normalize_text(text: str) -> str:
    import re

    s = __import__("unicodedata").normalize("NFC", text)
    out = "".join(CHAR_MAP.get(ch, ch) for ch in s)
    out = re.sub(r"[\u064b-\u064d\u0652-\u065f\u0670]", "", out)
    out = re.sub(r"\.{3,}", "…", out)
    out = re.sub(r"-{2,}|\s-\s", "—", out)
    out = re.sub(r"\u200c+", "\u200c", out)
    out = re.sub(r"\s+\u200c|\u200c\s+", " ", out)
    return re.sub(r"\s+", " ", out).strip()


def _split_sentences(text: str) -> list[str]:
    import re

    cleaned = re.sub(r"[\s\ufeff]+", " ", text).strip()
    if not cleaned:
        return []
    raw = [part.strip() for part in re.split(r"(?<=[.!؟?…])\s+", cleaned)]
    raw = [part for part in raw if LETTER_OR_DIGIT.search(part)]
    out: list[str] = []
    for sentence in raw:
        if len(sentence) <= 95:
            out.append(sentence)
            continue
        clauses = [c.strip() for c in re.split(r"(?<=[،,؛;:—])\s+", sentence)]
        clauses = [c for c in clauses if LETTER_OR_DIGIT.search(c)]
        out.extend(clauses if len(clauses) > 1 else [sentence])
    return out


def _ensure_mark(text: str) -> str:
    s = text.strip()
    if not s:
        return s
    return s if s[-1] in ".!؟?…،,;؛:" else s + "."


def _split_punct_chunks(text: str) -> list[tuple[bool, str]]:
    pieces: list[tuple[bool, str]] = []
    start = 0
    for i, ch in enumerate(text):
        if ch not in PUNCTUATION:
            continue
        prev = text[i - 1] if i > 0 else ""
        nxt = text[i + 1] if i + 1 < len(text) else ""
        if ch == "'" and prev.isalnum() and nxt.isalnum():
            continue
        if ch in ".,:" and prev.isdigit() and nxt.isdigit():
            continue
        seg = text[start:i].strip()
        if seg:
            pieces.append((False, seg))
        pieces.append((True, ch))
        start = i + 1
    tail = text[start:].strip()
    if tail:
        pieces.append((False, tail))
    return pieces


def _split_lang_spans(piece: str) -> list[tuple[str, str]]:
    has_fa = bool(FA_RE.search(piece))
    has_en = bool(EN_RE.search(piece))
    if has_fa and not has_en:
        return [("fa", piece)]
    if has_en and not has_fa:
        return [("en", piece)]
    if not has_fa and not has_en:
        return [("fa", piece)]
    spans: list[tuple[str, list[str]]] = []
    cur: str | None = None
    buf: list[str] = []
    for tok in piece.split():
        lang = "fa" if FA_RE.search(tok) else ("en" if EN_RE.search(tok) else (cur or "fa"))
        if cur and lang != cur:
            spans.append((cur, buf))
            buf = []
        cur, buf = lang, buf + [tok]
    if buf and cur:
        spans.append((cur, buf))
    return [(lang, " ".join(words)) for lang, words in spans]


def _byt5_encode(text: str):
    import numpy as np

    data = text.encode("utf-8")
    arr = np.array([b + 3 for b in data] + [1], dtype=np.int64).reshape(1, -1)
    return arr


def _byt5_decode(ids: list[int]) -> str:
    data = bytes([i - 3 for i in ids if 3 <= i <= 258])
    return data.decode("utf-8", "replace").strip()


class _TinyAva:
    def __init__(self, model_dir: Path):
        import onnxruntime as ort

        self.enc = ort.InferenceSession(str(model_dir / "g2p_encoder.onnx"), providers=["CPUExecutionProvider"])
        self.dec = ort.InferenceSession(str(model_dir / "g2p_decoder.onnx"), providers=["CPUExecutionProvider"])
        self.tts = ort.InferenceSession(str(model_dir / "tiny-ava-v2.onnx"), providers=["CPUExecutionProvider"])
        self.enc_out = self.enc.get_outputs()[0].name
        self.dec_out = next(o.name for o in self.dec.get_outputs() if "logit" in o.name or len(self.dec.get_outputs()) == 1)
        self.tts_out = next(o.name for o in self.tts.get_outputs() if "audio" in o.name or len(self.tts.get_outputs()) == 1)
        self.en_lex: dict[str, str] = {}
        with open(model_dir / "lexicon_en.tsv", encoding="utf-8", errors="replace") as handle:
            for line in handle:
                tab = line.find("\t")
                if tab > 0:
                    self.en_lex[line[:tab]] = line[tab + 1 :].strip()

    def _fa_g2p(self, clause: str, max_len: int = 256) -> str:
        import numpy as np

        ids = _byt5_encode(clause)
        src_len = ids.shape[1]
        attn = np.ones((1, src_len), dtype=np.int64)
        enc_hidden = self.enc.run([self.enc_out], {"input_ids": ids, "attention_mask": attn})[0]
        dec_ids = [0]
        for _ in range(max_len):
            d_arr = np.array([dec_ids], dtype=np.int64)
            logits = self.dec.run(
                [self.dec_out],
                {"decoder_input_ids": d_arr, "encoder_hidden_states": enc_hidden, "encoder_attention_mask": attn},
            )[0]
            if logits.ndim == 3:
                row = logits[0, -1, :]
            else:
                row = logits[-1]
            best = int(row.argmax())
            if best == 1:
                break
            dec_ids.append(best)
        return _byt5_decode(dec_ids[1:])

    @staticmethod
    def _repr1_to_words(repr1: str):
        import re

        words = []
        for raw in repr1.strip().split():
            if not raw:
                continue
            m = re.match(r"^(.*?)-(ye|e)$", raw)
            stem = m.group(1).replace("-", "") if (m and m.group(1)) else raw.replace("-", "")
            ez = m.group(2) if (m and m.group(1)) else ""
            if len(stem) >= 2 and stem[0] == "?" and stem[1] in "aAeoiu":
                stem = stem[1:]
            phones: list[list] = []
            i = 0
            while i < len(stem):
                if i + 1 < len(stem) and stem[i] == "z" and stem[i + 1] == "h":
                    phones.append(["ʒ", 0]); i += 2; continue
                ipa = REPR1_TO_IPA.get(stem[i])
                if ipa:
                    phones.append([ipa, 0])
                i += 1
            for idx in range(len(phones) - 1, -1, -1):
                if phones[idx][0] in VOWELS:
                    phones[idx][1] = 1
                    break
            for ch in ez:
                ipa = REPR1_TO_IPA.get(ch)
                if ipa:
                    phones.append([ipa, 2 if ipa in VOWELS else 0])
            if phones:
                words.append(phones)
        return words

    @staticmethod
    def _en_rule_fallback(word: str) -> str:
        out: list[str] = []
        i = 0
        single = {"a": "æ", "b": "b", "c": "k", "d": "d", "e": "ɛ", "f": "f", "g": "ɡ", "h": "h",
                  "i": "ɪ", "j": "dʒ", "k": "k", "l": "l", "m": "m", "n": "n", "o": "ɑː", "p": "p",
                  "q": "k", "r": "ɹ", "s": "s", "t": "t", "u": "ʌ", "v": "v", "w": "w", "x": "k s",
                  "y": "j", "z": "z"}
        rules = [("tion", ["ʃ", "ə", "n"]), ("ch", ["tʃ"]), ("sh", ["ʃ"]), ("th", ["θ"]),
                 ("ph", ["f"]), ("ng", ["ŋ"]), ("ee", ["iː"]), ("ea", ["iː"]), ("oo", ["uː"]),
                 ("ou", ["aʊ"]), ("ow", ["aʊ"]), ("ai", ["eɪ"]), ("ay", ["eɪ"]), ("ck", ["k"])]
        while i < len(word):
            rest = word[i:]
            matched = False
            for pat, phones in rules:
                if rest.startswith(pat):
                    out.extend(phones); i += len(pat); matched = True; break
            if matched:
                continue
            m = single.get(word[i])
            if m:
                out.extend(m.split(" "))
            i += 1
        return " ".join(out)

    def _english_to_words(self, span: str):
        import re

        spaced = re.sub(r"([a-z])([A-Z])", r"\1 \2", span)
        words = []
        acronyms = {"AI", "UI", "UX", "ID", "OS", "TV", "PC", "OK", "FT"}
        for match in re.finditer(r"[A-Za-z]+(?:'[A-Za-z]+)?", spaced):
            w = match.group(0)
            low = w.lower()
            ipa = self.en_lex.get(low)
            if not ipa:
                if (w.isupper() and w not in acronyms and 2 <= len(w) <= 4 and not any(v in w for v in "AEIOU")) or w in acronyms:
                    ipa = " ".join(EN_LETTERS.get(c, "") for c in low).strip()
                elif low.endswith("s") and low[:-1] in self.en_lex:
                    ipa = self.en_lex[low[:-1]] + " z"
                elif low.endswith("ing") and (low[:-3] in self.en_lex or (low[:-3] + "e") in self.en_lex):
                    ipa = (self.en_lex.get(low[:-3]) or self.en_lex.get(low[:-3] + "e")) + " ɪ ŋ"
                elif low.endswith("ed") and (low[:-2] in self.en_lex or (low[:-2] + "e") in self.en_lex):
                    ipa = (self.en_lex.get(low[:-2]) or self.en_lex.get(low[:-2] + "e")) + " d"
                else:
                    ipa = self._en_rule_fallback(low)
            units = []
            for unit in ipa.split():
                if not unit:
                    continue
                lvl = 0
                if unit.startswith("ˈ"):
                    lvl, unit = 1, unit[1:]
                elif unit.startswith("ˌ"):
                    lvl, unit = 2, unit[1:]
                if unit in PHONE_SET:
                    units.append([unit, lvl])
            if units:
                words.append(units)
        return words

    def phonemize(self, sentence: str):
        norm = _normalize_text(_ensure_mark(sentence))
        chunks = _split_punct_chunks(norm)
        syms = [BOS]
        stress = [0]
        for is_punct, val in chunks:
            if is_punct:
                if syms[-1] != val and val in SYMBOL_TO_ID:
                    syms.append(val); stress.append(0)
                continue
            for lang, span in _split_lang_spans(val):
                words = self._repr1_to_words(self._fa_g2p(span)) if lang == "fa" else self._english_to_words(span)
                for word in words:
                    if syms[-1] in PHONE_SET or syms[-1] == UNK:
                        syms.append(SP); stress.append(0)
                    for phone, lvl in word:
                        syms.append(phone if phone in PHONE_SET else UNK)
                        stress.append(lvl if phone in PHONE_SET else 0)
        syms.append(EOS); stress.append(0)
        if not any(s in PHONE_SET for s in syms):
            return None
        return {"syms": syms, "ids": [SYMBOL_TO_ID.get(s, SYMBOL_TO_ID[UNK]) for s in syms], "stress": stress}

    def speak(self, text: str, voice: str, out_path: str, speed: float = 1.0):
        import wave

        import numpy as np

        if voice == "auto":
            voice = "parisa" if FA_RE.search(text) else "en_f2"
        voice_id = max(0, TTS_VOICES.index(voice) if voice in TTS_VOICES else 0)
        waves = []
        for sentence in _split_sentences(text):
            ph = self.phonemize(sentence)
            if not ph:
                continue
            feeds = {
                "tokens": np.array([ph["ids"]], dtype=np.int64),
                "stress": np.array([ph["stress"]], dtype=np.int64),
                "voice": np.array([voice_id], dtype=np.int64),
                "speed": np.array([speed], dtype=np.float32),
                "pitch_shift": np.array([0.0], dtype=np.float32),
                "pitch_range": np.array([1.05], dtype=np.float32),
            }
            audio = self.tts.run([self.tts_out], feeds)[0]
            wave_audio = np.asarray(audio, dtype=np.float32).reshape(-1)
            peak = float(np.max(np.abs(wave_audio))) if wave_audio.size else 0.0
            if peak > TTS_PEAK and peak > 0:
                wave_audio = wave_audio * (TTS_PEAK / peak)
            waves.append(wave_audio)
        if not waves:
            raise RuntimeError("Nothing pronounceable found in the text.")
        gap = np.zeros(int(TTS_SAMPLE_RATE * 0.10), dtype=np.float32)
        chunks = []
        for idx, w in enumerate(waves):
            chunks.append(w)
            if idx < len(waves) - 1:
                chunks.append(gap)
        full = np.concatenate(chunks)
        pcm = np.clip(full * 32767.0, -32768, 32767).astype("<i2")
        with wave.open(out_path, "wb") as wav:
            wav.setnchannels(1)
            wav.setsampwidth(2)
            wav.setframerate(TTS_SAMPLE_RATE)
            wav.writeframes(pcm.tobytes())
        emit({"ok": True, "wav": out_path, "voice": voice, "seconds": round(float(full.size) / TTS_SAMPLE_RATE, 2)})


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("install", "transcribe", "speak"):
        sp = sub.add_parser(name)
        sp.add_argument("--model", required=True, choices=sorted(MODELS))
        sp.add_argument("--dir", required=True)
        if name == "transcribe":
            sp.add_argument("--wav", required=True)
            sp.add_argument("--language", default="")
        if name == "speak":
            sp.add_argument("--text", required=True)
            sp.add_argument("--out", required=True)
            sp.add_argument("--voice", default="auto")
    args = ap.parse_args()
    try:
        if args.cmd == "install":
            install(args.model, Path(args.dir).expanduser())
        elif args.cmd == "transcribe":
            target = Path(args.dir).expanduser()
            if not (target / ".installed").is_file():
                raise RuntimeError(f"model is not installed in {target}")
            transcribe(args.model, target, args.wav, args.language or None)
        elif args.cmd == "speak":
            target = Path(args.dir).expanduser()
            if not (target / ".installed").is_file():
                raise RuntimeError(f"model is not installed in {target}")
            engine = _TinyAva(target)
            engine.speak(args.text, args.voice, args.out)
    except Exception as err:  # noqa: BLE001 - surface the real error to AlterC
        print(json.dumps({"error": f"{type(err).__name__}: {err}"}, ensure_ascii=False), flush=True)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
