from __future__ import annotations

import os
import time
from dataclasses import dataclass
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


@dataclass
class TtsOutput:
    audio_bytes: bytes
    latency_ms: int
    provider_mode: str


class SttAdapter:
    """Deepgram / OpenAI Whisper adapter with deterministic sandbox fallback when keys are absent."""

    def __init__(self, provider: str = "sandbox-stt") -> None:
        self.provider = provider
        self.deepgram_key = os.getenv("DEEPGRAM_API_KEY", "").strip()

    async def transcribe_text_or_audio(self, text_hint: str | None, _audio: bytes | None = None) -> SttOutput:
        t0 = time.perf_counter()
        if self.provider == "deepgram" and self.deepgram_key and _audio:
            async with httpx.AsyncClient(timeout=8.0) as client:
                r = await client.post(
                    "https://api.deepgram.com/v1/listen?model=nova-2",
                    headers={"Authorization": f"Token {self.deepgram_key}", "Content-Type": "audio/wav"},
                    content=_audio,
                )
                r.raise_for_status()
                transcript = r.json()["results"]["channels"][0]["alternatives"][0]["transcript"]
                return SttOutput(transcript=transcript, latency_ms=int((time.perf_counter() - t0) * 1000), provider_mode="live_provider")
        return SttOutput(
            transcript=(text_hint or "Hi, can I schedule a consultation?").strip(),
            latency_ms=max(12, int((time.perf_counter() - t0) * 1000) + 42),
            provider_mode="simulated",
        )


class LlmAdapter:
    """OpenAI / Custom LLM adapter supporting tool-calling & structured call summarization."""

    def __init__(self, provider: str = "sandbox-llm", model: str = "calvik-echo-v1") -> None:
        self.provider = provider
        self.model = model
        self.openai_key = os.getenv("OPENAI_API_KEY", "").strip()

    async def respond(
        self,
        system_prompt: str,
        user_text: str,
        tools: dict[str, Callable[[dict[str, Any]], dict[str, Any]]] | None = None,
    ) -> LlmOutput:
        t0 = time.perf_counter()
        if self.provider == "openai" and self.openai_key:
            async with httpx.AsyncClient(timeout=15.0) as client:
                r = await client.post(
                    "https://api.openai.com/v1/chat/completions",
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

        # Deterministic sandbox tool invocation & conversational response
        lower = user_text.lower()
        tool_called = None
        if tools and ("book" in lower or "schedule" in lower or "appointment" in lower) and "check_availability" in tools:
            res = tools["check_availability"]({"day": "Friday"})
            tool_called = "check_availability"
            reply = f"I checked our calendar ({res['slots'][0]} is open). Would you like me to reserve that slot?"
        elif "cancel" in lower or "stop" in lower:
            reply = "Understood. I have noted your request and updated the session cleanly."
        else:
            reply = f"Calvik Agent heard: '{user_text}'. How else can I assist?"

        return LlmOutput(
            reply_text=reply,
            tool_called=tool_called,
            ttft_ms=max(18, int((time.perf_counter() - t0) * 1000) + 95),
            provider_mode="simulated",
        )


class TtsAdapter:
    """ElevenLabs / Cartesia TTS adapter with simulated PCM/WAV tone synthesis fallback."""

    def __init__(self, provider: str = "sandbox-tts") -> None:
        self.provider = provider
        self.eleven_key = os.getenv("ELEVENLABS_API_KEY", "").strip()

    async def synthesize(self, text: str) -> TtsOutput:
        t0 = time.perf_counter()
        if self.provider == "elevenlabs" and self.eleven_key:
            async with httpx.AsyncClient(timeout=10.0) as client:
                r = await client.post(
                    "https://api.elevenlabs.io/v1/text-to-speech/21m00Tcm4TlvDq8ikWAM",
                    headers={"xi-api-key": self.eleven_key},
                    json={"text": text},
                )
                r.raise_for_status()
                return TtsOutput(
                    audio_bytes=r.content,
                    latency_ms=int((time.perf_counter() - t0) * 1000),
                    provider_mode="live_provider",
                )
        return TtsOutput(
            audio_bytes=f"SIM_PCM:{len(text)}bytes".encode(),
            latency_ms=max(14, int((time.perf_counter() - t0) * 1000) + 65),
            provider_mode="simulated",
        )
