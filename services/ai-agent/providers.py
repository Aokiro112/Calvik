from __future__ import annotations

import io
import os
import struct
import time
import wave
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable
import httpx


@dataclass
class SttOutput:
    transcript: str
    latency_ms: int
    provider_mode: str


@dataclass
class LlmOutput:
    reply_text: str
    tool_called: str | None
    ttft_ms: int
    provider_mode: str
    handoff_requested: bool = False
    should_end: bool = False


@dataclass
class TtsOutput:
    audio_bytes: bytes
    latency_ms: int
    provider_mode: str


def _mock_allowed() -> bool:
    env = os.getenv("CALVIK_ENV", "development").strip().lower()
    if env == "production":
        return False
    return True


def _build_synthetic_wav(duration_ms: int = 120, sample_rate: int = 8000) -> bytes:
    num_samples = max(1, (sample_rate * duration_ms) // 1000)
    pcm = struct.pack(f"<{num_samples}h", *([400 if i % 2 == 0 else -400 for i in range(num_samples)]))
    data_size = len(pcm)
    riff_size = 36 + data_size
    header = struct.pack(
        "<4sI4s4sIHHIIHH4sI",
        b"RIFF",
        riff_size,
        b"WAVE",
        b"fmt ",
        16,
        1,
        1,
        sample_rate,
        sample_rate * 2,
        2,
        16,
        b"data",
        data_size,
    )
    return header + pcm


class SttAdapter:
    """STT adapter (Deepgram Nova-2, OpenAI Whisper, local 'faster_whisper', or 'mock' in non-prod)."""

    _whisper_cache: dict[str, Any] = {}

    def __init__(self, provider: str = "deepgram", api_key: str | None = None, base_url: str | None = None, model_size: str = "tiny.en") -> None:
        self.provider = provider
        self.model_size = model_size
        self.deepgram_key = (api_key if provider == "deepgram" else None) or os.getenv("DEEPGRAM_API_KEY", "").strip()
        self.openai_key = (api_key if provider == "openai" else None) or os.getenv("OPENAI_API_KEY", "").strip()
        self.base_url = base_url.rstrip("/") if (base_url and _mock_allowed()) else None

    async def transcribe_text_or_audio(self, text_hint: str | None, audio: bytes | None = None) -> SttOutput:
        t0 = time.perf_counter()
        if self.provider == "mock":
            if not _mock_allowed():
                raise RuntimeError("Mock STT adapter is disabled in production mode")
            if text_hint:
                transcript = text_hint.strip()
            elif audio:
                transcript = f"[SIMULATED STT {len(audio)} bytes] Hello Calvik support"
            else:
                transcript = "[SIMULATED STT] Empty utterance"
            return SttOutput(
                transcript=transcript,
                latency_ms=max(1, int((time.perf_counter() - t0) * 1000)),
                provider_mode="simulated",
            )

        if text_hint and not audio:
            return SttOutput(transcript=text_hint.strip(), latency_ms=0, provider_mode="text_relay")

        if self.provider == "faster_whisper":
            if not audio:
                raise RuntimeError("Audio bytes are required for faster_whisper STT")
            import numpy as np
            import faster_whisper

            models_dir = os.getenv("CALVIK_AI_MODELS_DIR") or str(Path(__file__).resolve().parent / ".models")
            cache_key = f"{self.model_size}:{models_dir}"
            model = self._whisper_cache.get(cache_key)
            if model is None:
                model = faster_whisper.WhisperModel(
                    self.model_size,
                    device="cpu",
                    compute_type="int8",
                    download_root=models_dir,
                )
                self._whisper_cache[cache_key] = model

            if audio[:4] == b"RIFF":
                with wave.open(io.BytesIO(audio), "rb") as wf:
                    sr = wf.getframerate()
                    pcm_i16 = np.frombuffer(wf.readframes(wf.getnframes()), dtype=np.int16)
            else:
                sr = 16000
                pcm_i16 = np.frombuffer(audio[: (len(audio) // 2) * 2], dtype=np.int16)

            pcm = pcm_i16.astype(np.float32) / 32768.0
            if sr != 16000 and len(pcm) > 1:
                n_out = max(1, int(len(pcm) * 16000 / sr))
                pcm = np.interp(np.linspace(0, len(pcm) - 1, n_out), np.arange(len(pcm)), pcm).astype(np.float32)

            segs, _ = model.transcribe(pcm)
            transcript = " ".join(s.text.strip() for s in segs).strip()
            return SttOutput(
                transcript=transcript,
                latency_ms=int((time.perf_counter() - t0) * 1000),
                provider_mode="local_model",
            )

        if self.provider == "deepgram":
            if not self.deepgram_key:
                raise RuntimeError("DEEPGRAM_API_KEY is required for Deepgram STT")
            if not audio:
                raise RuntimeError("Audio bytes are required for Deepgram transcription")
            async with httpx.AsyncClient(timeout=10.0) as client:
                dg_url = f"{self.base_url}/v1/listen?model=nova-2" if self.base_url else "https://api.deepgram.com/v1/listen?model=nova-2"
                r = await client.post(
                    dg_url,
                    headers={"Authorization": f"Token {self.deepgram_key}", "Content-Type": "audio/wav"},
                    content=audio,
                )
                r.raise_for_status()
                transcript = r.json()["results"]["channels"][0]["alternatives"][0]["transcript"]
                return SttOutput(
                    transcript=transcript,
                    latency_ms=int((time.perf_counter() - t0) * 1000),
                    provider_mode="live_provider",
                )

        if self.provider == "openai":
            if not self.openai_key:
                raise RuntimeError("OPENAI_API_KEY is required for OpenAI Whisper STT")
            if not audio:
                raise RuntimeError("Audio bytes are required for OpenAI transcription")
            async with httpx.AsyncClient(timeout=15.0) as client:
                oa_url = f"{self.base_url}/v1/audio/transcriptions" if self.base_url else "https://api.openai.com/v1/audio/transcriptions"
                r = await client.post(
                    oa_url,
                    headers={"Authorization": f"Bearer {self.openai_key}"},
                    files={"file": ("audio.wav", audio, "audio/wav")},
                    data={"model": "whisper-1"},
                )
                r.raise_for_status()
                return SttOutput(
                    transcript=r.json().get("text", ""),
                    latency_ms=int((time.perf_counter() - t0) * 1000),
                    provider_mode="live_provider",
                )

        raise RuntimeError(f"Unsupported STT provider '{self.provider}'. Use 'deepgram', 'openai', or 'mock'.")


class LlmAdapter:
    """LLM adapter (OpenAI Chat Completions or local deterministic 'mock' in non-prod)."""

    def __init__(self, provider: str = "openai", model: str = "gpt-4o-mini", api_key: str | None = None, base_url: str | None = None) -> None:
        self.provider = provider
        self.model = model
        self.openai_key = api_key or os.getenv("OPENAI_API_KEY", "").strip()
        self.base_url = base_url.rstrip("/") if (base_url and _mock_allowed()) else None

    async def respond(
        self,
        system_prompt: str,
        user_text: str,
        tools: dict[str, Callable[[dict[str, Any]], dict[str, Any]]] | None = None,
    ) -> LlmOutput:
        t0 = time.perf_counter()
        if self.provider == "mock":
            if not _mock_allowed():
                raise RuntimeError("Mock LLM adapter is disabled in production mode")
            low = user_text.strip().lower()
            if "handoff" in low or "human" in low or "representative" in low:
                return LlmOutput(
                    reply_text="Connecting you to a live specialist now. [SIMULATED — NO EXTERNAL AI API USED]",
                    tool_called="agent.handoff",
                    ttft_ms=max(1, int((time.perf_counter() - t0) * 1000)),
                    provider_mode="simulated",
                    handoff_requested=True,
                )
            if "bye" in low or "goodbye" in low or "hangup" in low:
                return LlmOutput(
                    reply_text="Thank you for calling Calvik. Goodbye! [SIMULATED — NO EXTERNAL AI API USED]",
                    tool_called="call.terminate",
                    ttft_ms=max(1, int((time.perf_counter() - t0) * 1000)),
                    provider_mode="simulated",
                    should_end=True,
                )
            if tools:
                for tool_name, fn in tools.items():
                    if tool_name.lower() in low or "order" in low or "balance" in low:
                        result = fn({"query": user_text})
                        return LlmOutput(
                            reply_text=f"Tool '{tool_name}' returned {result}. [SIMULATED — NO EXTERNAL AI API USED]",
                            tool_called=tool_name,
                            ttft_ms=max(1, int((time.perf_counter() - t0) * 1000)),
                            provider_mode="simulated",
                        )
            return LlmOutput(
                reply_text=f"[SIMULATED — NO EXTERNAL AI API USED] Echo ({self.model}): {user_text.strip()}",
                tool_called=None,
                ttft_ms=max(1, int((time.perf_counter() - t0) * 1000)),
                provider_mode="simulated",
            )

        if self.provider == "ollama":
            ollama_base = (self.base_url or os.getenv("OLLAMA_BASE_URL", "http://127.0.0.1:11434")).rstrip("/")
            model_name = self.model or os.getenv("OLLAMA_MODEL", "huihui_ai/qwen3.5-abliterated:4b")
            async with httpx.AsyncClient(timeout=30.0) as client:
                r = await client.post(
                    f"{ollama_base}/api/chat",
                    json={
                        "model": model_name,
                        "stream": False,
                        "think": False,
                        "messages": [
                            {"role": "system", "content": system_prompt},
                            {"role": "user", "content": user_text},
                        ],
                    },
                )
                r.raise_for_status()
                data = r.json()
                msg = data.get("message") or {}
                content = (msg.get("content") or msg.get("thinking") or "").strip()
                return LlmOutput(
                    reply_text=content,
                    tool_called=None,
                    ttft_ms=int((time.perf_counter() - t0) * 1000),
                    provider_mode="local_model",
                )

        if self.provider != "openai":
            raise RuntimeError(f"Unsupported LLM provider '{self.provider}'. Use 'openai', 'ollama', or 'mock'.")
        if not self.openai_key:
            raise RuntimeError("OPENAI_API_KEY is required for OpenAI LLM inference")

        async with httpx.AsyncClient(timeout=20.0) as client:
            llm_url = f"{self.base_url}/v1/chat/completions" if self.base_url else "https://api.openai.com/v1/chat/completions"
            r = await client.post(
                llm_url,
                headers={"Authorization": f"Bearer {self.openai_key}"},
                json={
                    "model": self.model or "gpt-4o-mini",
                    "messages": [
                        {"role": "system", "content": system_prompt},
                        {"role": "user", "content": user_text},
                    ],
                },
            )
            r.raise_for_status()
            content = r.json()["choices"][0]["message"]["content"]
            return LlmOutput(
                reply_text=content,
                tool_called=None,
                ttft_ms=int((time.perf_counter() - t0) * 1000),
                provider_mode="live_provider",
            )


class TtsAdapter:
    """TTS adapter (ElevenLabs, OpenAI Audio Speech, local 'piper', or synthetic WAV 'mock' in non-prod)."""

    _piper_cache: dict[str, Any] = {}

    def __init__(self, provider: str = "elevenlabs", api_key: str | None = None, voice_id: str | None = None, base_url: str | None = None) -> None:
        self.provider = provider
        self.eleven_key = (api_key if provider == "elevenlabs" else None) or os.getenv("ELEVENLABS_API_KEY", "").strip()
        self.openai_key = (api_key if provider == "openai" else None) or os.getenv("OPENAI_API_KEY", "").strip()
        self.voice_id = voice_id or os.getenv("ELEVENLABS_VOICE_ID", "21m00Tcm4TlvDq8ikWAM").strip()
        self.base_url = base_url.rstrip("/") if (base_url and _mock_allowed()) else None

    async def synthesize(self, text: str) -> TtsOutput:
        t0 = time.perf_counter()
        if self.provider == "mock":
            if not _mock_allowed():
                raise RuntimeError("Mock TTS adapter is disabled in production mode")
            return TtsOutput(
                audio_bytes=_build_synthetic_wav(duration_ms=max(80, min(500, len(text) * 8))),
                latency_ms=max(1, int((time.perf_counter() - t0) * 1000)),
                provider_mode="simulated",
            )

        if self.provider == "piper":
            import piper_tts

            models_dir = Path(os.getenv("CALVIK_AI_MODELS_DIR") or (Path(__file__).resolve().parent / ".models"))
            voice_name = self.voice_id if self.voice_id != "21m00Tcm4TlvDq8ikWAM" else "en_US-amy-low"
            onnx_path = Path(voice_name) if voice_name.endswith(".onnx") else (models_dir / f"{voice_name}.onnx")
            if not onnx_path.exists():
                raise RuntimeError(f"Piper voice model not found at {onnx_path}")
            key = str(onnx_path)
            voice = self._piper_cache.get(key)
            if voice is None:
                voice = piper_tts.PiperVoice.load(onnx_path)
                self._piper_cache[key] = voice
            buf = io.BytesIO()
            with wave.open(buf, "wb") as wf:
                voice.synthesize_wav(text, wf)
            return TtsOutput(
                audio_bytes=buf.getvalue(),
                latency_ms=int((time.perf_counter() - t0) * 1000),
                provider_mode="local_model",
            )

        if self.provider == "elevenlabs":
            if not self.eleven_key:
                raise RuntimeError("ELEVENLABS_API_KEY is required for ElevenLabs TTS")
            async with httpx.AsyncClient(timeout=15.0) as client:
                el_url = f"{self.base_url}/v1/text-to-speech/{self.voice_id}" if self.base_url else f"https://api.elevenlabs.io/v1/text-to-speech/{self.voice_id}"
                r = await client.post(
                    el_url,
                    headers={"xi-api-key": self.eleven_key},
                    json={"text": text},
                )
                r.raise_for_status()
                return TtsOutput(
                    audio_bytes=r.content,
                    latency_ms=int((time.perf_counter() - t0) * 1000),
                    provider_mode="live_provider",
                )

        if self.provider == "openai":
            if not self.openai_key:
                raise RuntimeError("OPENAI_API_KEY is required for OpenAI TTS")
            async with httpx.AsyncClient(timeout=15.0) as client:
                r = await client.post(
                    "https://api.openai.com/v1/audio/speech",
                    headers={"Authorization": f"Bearer {self.openai_key}"},
                    json={"model": "gpt-4o-mini-tts", "voice": "alloy", "input": text},
                )
                r.raise_for_status()
                return TtsOutput(
                    audio_bytes=r.content,
                    latency_ms=int((time.perf_counter() - t0) * 1000),
                    provider_mode="live_provider",
                )

        raise RuntimeError(f"Unsupported TTS provider '{self.provider}'. Use 'elevenlabs', 'openai', or 'mock'.")
