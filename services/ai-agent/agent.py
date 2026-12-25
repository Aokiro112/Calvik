from __future__ import annotations

import asyncio
import os
from dataclasses import dataclass

import httpx
from providers import LlmAdapter, SttAdapter, TtsAdapter
from vad import VoiceActivityDetector


@dataclass
class AgentSessionConfig:
    call_id: str
    tenant_id: str
    agent_name: str = "Calvik Voice Agent"
    system_prompt: str = ""
    stt_provider: str = "deepgram"
    llm_provider: str = "openai"
    llm_model: str = "gpt-4o-mini"
    tts_provider: str = "elevenlabs"
    vad_threshold: float = 0.02
    barge_in_enabled: bool = True


@dataclass
class VoiceTurnResult:
    caller_text: str
    partial_transcripts: list[str]
    agent_reply: str
    tool_called: str | None
    barge_in_interrupted: bool
    handoff_requested: bool
    conversation_ended: bool
    tts_audio_bytes: int
    stt_ms: int
    llm_ttft_ms: int
    tts_ms: int


class VoiceAgentSession:
    """Orchestrates VAD -> barge-in -> STT -> LLM -> TTS -> transcript logging."""

    def __init__(
        self,
        config: AgentSessionConfig,
        api_base: str | None = None,
        api_key: str | None = None,
        tools: dict | None = None,
    ) -> None:
        self.cfg = config
        self.api_base = (api_base or os.getenv("CALVIK_API_URL", "http://127.0.0.1:8080")).rstrip("/")
        self.api_key = api_key
        self.tools = tools or {}
        self.vad = VoiceActivityDetector(threshold=config.vad_threshold)
        self.stt = SttAdapter(config.stt_provider)
        self.llm = LlmAdapter(config.llm_provider, config.llm_model)
        self.tts = TtsAdapter(config.tts_provider)
        self.speaking = False
        self.ended = False
        self.turns: list[VoiceTurnResult] = []

    async def handle_turn(self, caller_text: str | None = None, pcm_frame: bytes | None = None) -> VoiceTurnResult:
        barge_in = False
        if pcm_frame:
            vad_pcm = pcm_frame[44:] if pcm_frame[:4] == b"RIFF" and len(pcm_frame) > 44 else pcm_frame
            vad_res = self.vad.process_pcm16(vad_pcm, agent_currently_speaking=self.speaking)
            if vad_res.barge_in_triggered and self.cfg.barge_in_enabled:
                barge_in = True
                self.speaking = False

        stt_res = await self.stt.transcribe_text_or_audio(caller_text, pcm_frame)
        words = stt_res.transcript.split()
        partials = [" ".join(words[: i + 1]) for i in range(max(0, len(words) - 1))] if len(words) > 1 else []
        llm_res = await self.llm.respond(self.cfg.system_prompt, stt_res.transcript, tools=self.tools)
        self.speaking = True
        tts_res = await self.tts.synthesize(llm_res.reply_text)
        self.speaking = False
        if llm_res.should_end:
            self.ended = True

        turn = VoiceTurnResult(
            caller_text=stt_res.transcript,
            partial_transcripts=partials,
            agent_reply=llm_res.reply_text,
            tool_called=llm_res.tool_called,
            barge_in_interrupted=barge_in,
            handoff_requested=llm_res.handoff_requested,
            conversation_ended=llm_res.should_end,
            tts_audio_bytes=len(tts_res.audio_bytes),
            stt_ms=stt_res.latency_ms,
            llm_ttft_ms=llm_res.ttft_ms,
            tts_ms=tts_res.latency_ms,
        )
        self.turns.append(turn)

        if self.api_key:
            await self._persist_transcripts(turn)

        return turn

    async def _persist_transcripts(self, turn: VoiceTurnResult) -> None:
        headers = {"X-Calvik-Key": self.api_key} if self.api_key else {}
        async with httpx.AsyncClient(timeout=5.0) as client:
            await client.post(
                f"{self.api_base}/v1/calls/{self.cfg.call_id}/transcripts",
                headers=headers,
                json={"speaker": "caller", "text": turn.caller_text, "stt_ms": turn.stt_ms, "llm_ttft_ms": 0, "tts_ms": 0},
            )
            await client.post(
                f"{self.api_base}/v1/calls/{self.cfg.call_id}/transcripts",
                headers=headers,
                json={
                    "speaker": "agent",
                    "text": turn.agent_reply,
                    "stt_ms": turn.stt_ms,
                    "llm_ttft_ms": turn.llm_ttft_ms,
                    "tts_ms": turn.tts_ms,
                },
            )

    def summarize_call(self) -> str:
        if not self.turns:
            return "No spoken turns recorded."
        avg_ttft = sum(t.llm_ttft_ms for t in self.turns) // len(self.turns)
        return f"Completed {len(self.turns)} turns (avg LLM TTFT {avg_ttft}ms)."


async def main() -> None:
    print("calvik-ai-agent runtime ready (LiveKit Agents / WebSocket Relay worker).")
    while True:
        await asyncio.sleep(60)


if __name__ == "__main__":
    asyncio.run(main())
