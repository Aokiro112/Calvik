import asyncio
import os
import struct
import unittest
from agent import AgentSessionConfig, VoiceAgentSession
from vad import VoiceActivityDetector


class TestVoiceAiRuntime(unittest.TestCase):
    def test_vad_detects_barge_in_when_agent_speaking(self) -> None:
        vad = VoiceActivityDetector(threshold=0.02)
        loud_pcm = struct.pack("<160h", *([8000] * 160))
        res = vad.process_pcm16(loud_pcm, agent_currently_speaking=True)
        self.assertTrue(res.speech_detected)
        self.assertTrue(res.barge_in_triggered)

        silence = struct.pack("<160h", *([0] * 160))
        quiet_vad = VoiceActivityDetector(threshold=0.02)
        res2 = quiet_vad.process_pcm16(silence, agent_currently_speaking=True)
        self.assertFalse(res2.speech_detected)
        self.assertFalse(res2.barge_in_triggered)

    def test_missing_provider_keys_raise_explicitly(self) -> None:
        cfg = AgentSessionConfig(call_id="call_test_1", tenant_id="ten_1", system_prompt="Be concise.")
        sess = VoiceAgentSession(cfg)
        sess.llm.openai_key = ""
        with self.assertRaises(RuntimeError) as ctx:
            asyncio.run(sess.handle_turn("Hello"))
        self.assertIn("OPENAI_API_KEY", str(ctx.exception))

    def test_mock_ai_pipeline_turns_tools_handoff_and_termination(self) -> None:
        os.environ["CALVIK_ENV"] = "development"
        cfg = AgentSessionConfig(
            call_id="call_mock_1",
            tenant_id="ten_mock",
            system_prompt="Help callers.",
            stt_provider="mock",
            llm_provider="mock",
            llm_model="calvik-mock-v1",
            tts_provider="mock",
            barge_in_enabled=True,
        )
        sess = VoiceAgentSession(
            cfg,
            tools={"lookup_order": lambda args: {"order": "ORD-123", "status": "shipped"}},
        )
        # Turn 1: tool call with simulated audio + barge-in while speaking
        sess.speaking = True
        loud_pcm = struct.pack("<160h", *([8000] * 160))
        t1 = asyncio.run(sess.handle_turn(caller_text="Check my order status", pcm_frame=loud_pcm))
        self.assertTrue(t1.barge_in_interrupted)
        self.assertEqual(t1.tool_called, "lookup_order")
        self.assertGreater(t1.tts_audio_bytes, 44)

        # Turn 2: agent handoff
        t2 = asyncio.run(sess.handle_turn(caller_text="Please handoff to a human"))
        self.assertTrue(t2.handoff_requested)
        self.assertEqual(t2.tool_called, "agent.handoff")

        # Turn 3: conversation termination
        t3 = asyncio.run(sess.handle_turn(caller_text="Goodbye"))
        self.assertTrue(t3.conversation_ended)
        self.assertTrue(sess.ended)
        self.assertIn("Completed 3 turns", sess.summarize_call())
        self.assertTrue(len(t1.partial_transcripts) >= 1)

    def test_live_provider_http_contracts_against_local_server(self) -> None:
        import json
        import threading
        from http.server import BaseHTTPRequestHandler, HTTPServer
        from providers import LlmAdapter, SttAdapter, TtsAdapter, _build_synthetic_wav

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self):
                length = int(self.headers.get("Content-Length", "0"))
                _ = self.rfile.read(length)
                if self.path.startswith("/v1/listen"):
                    body = json.dumps({"results": {"channels": [{"alternatives": [{"transcript": "Hello from Deepgram contract"}]}]}}).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.end_headers()
                    self.wfile.write(body)
                elif self.path == "/v1/chat/completions":
                    body = json.dumps({"choices": [{"message": {"content": "OpenAI contract reply"}}]}).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.end_headers()
                    self.wfile.write(body)
                elif self.path.startswith("/v1/text-to-speech/"):
                    wav = _build_synthetic_wav(80)
                    self.send_response(200)
                    self.send_header("Content-Type", "audio/wav")
                    self.end_headers()
                    self.wfile.write(wav)
                else:
                    self.send_response(404)
                    self.end_headers()
            def log_message(self, *args):
                pass

        srv = HTTPServer(("127.0.0.1", 0), Handler)
        t = threading.Thread(target=srv.serve_forever, daemon=True)
        t.start()
        base = f"http://127.0.0.1:{srv.server_address[1]}"
        try:
            stt = SttAdapter("deepgram", api_key="dg_test", base_url=base)
            llm = LlmAdapter("openai", api_key="oa_test", base_url=base)
            tts = TtsAdapter("elevenlabs", api_key="el_test", base_url=base)
            s_out = asyncio.run(stt.transcribe_text_or_audio(None, _build_synthetic_wav(80)))
            l_out = asyncio.run(llm.respond("Be brief", s_out.transcript))
            t_out = asyncio.run(tts.synthesize(l_out.reply_text))
            self.assertEqual(s_out.transcript, "Hello from Deepgram contract")
            self.assertEqual(l_out.reply_text, "OpenAI contract reply")
            self.assertTrue(t_out.audio_bytes.startswith(b"RIFF"))
        finally:
            srv.shutdown()
            srv.server_close()

    def test_local_models_end_to_end_audio_io_pipeline(self) -> None:
        from pathlib import Path
        import urllib.request
        from providers import TtsAdapter

        models_dir = Path(__file__).resolve().parent / ".models"
        piper_model = models_dir / "en_US-amy-low.onnx"
        if not piper_model.exists():
            self.skipTest("Local Piper voice model not present")
        try:
            with urllib.request.urlopen("http://127.0.0.1:11434/api/tags", timeout=2) as r:
                tags = r.read().decode()
        except Exception:
            self.skipTest("Local Ollama daemon not reachable")

        model_name = "huihui_ai/qwen3.5-abliterated:4b"
        if model_name not in tags:
            self.skipTest(f"Ollama model {model_name} not pulled")

        # 1. Synthesize genuine spoken English input WAV via local Piper ONNX TTS
        caller_tts = TtsAdapter("piper", voice_id="en_US-amy-low")
        caller_audio = asyncio.run(caller_tts.synthesize("Hello Calvik, please check my account balance."))
        self.assertTrue(caller_audio.audio_bytes.startswith(b"RIFF"))
        self.assertEqual(caller_audio.provider_mode, "local_model")

        # 2. Run full VoiceAgentSession with faster_whisper STT + Ollama LLM + Piper TTS + barge-in VAD
        cfg = AgentSessionConfig(
            call_id="call_local_models_1",
            tenant_id="ten_local",
            system_prompt="You are Calvik voice support. Reply in one short helpful spoken sentence.",
            stt_provider="faster_whisper",
            llm_provider="ollama",
            llm_model=model_name,
            tts_provider="piper",
            vad_threshold=0.01,
            barge_in_enabled=True,
        )
        sess = VoiceAgentSession(cfg)
        sess.speaking = True  # verify VAD detects speech barge-in on real spoken WAV audio
        turn = asyncio.run(sess.handle_turn(caller_text=None, pcm_frame=caller_audio.audio_bytes))

        self.assertTrue(turn.barge_in_interrupted)
        self.assertIn("balance", turn.caller_text.lower())
        self.assertTrue(len(turn.agent_reply.strip()) > 5)
        self.assertGreater(turn.tts_audio_bytes, 1000)
        self.assertGreater(turn.stt_ms, 0)
        self.assertGreater(turn.llm_ttft_ms, 0)
        self.assertGreater(turn.tts_ms, 0)

        # 3. Verify output WAV audio itself is intelligible speech via Whisper STT roundtrip
        from providers import SttAdapter
        agent_out_tts = asyncio.run(TtsAdapter("piper", voice_id="en_US-amy-low").synthesize(turn.agent_reply))
        roundtrip_stt = asyncio.run(SttAdapter("faster_whisper").transcribe_text_or_audio(None, agent_out_tts.audio_bytes))
        self.assertTrue(len(roundtrip_stt.transcript.strip()) > 3)


if __name__ == "__main__":
    unittest.main()
