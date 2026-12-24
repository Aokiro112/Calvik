import asyncio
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

    def test_session_turn_tool_calling_and_summary(self) -> None:
        cfg = AgentSessionConfig(call_id="call_test_1", tenant_id="ten_1")
        sess = VoiceAgentSession(cfg)
        sess.speaking = True
        loud_pcm = struct.pack("<160h", *([6000] * 160))
        turn = asyncio.run(sess.handle_turn("Please schedule an appointment for Friday", pcm_frame=loud_pcm))
        self.assertTrue(turn.barge_in_interrupted)
        self.assertEqual(turn.tool_called, "check_availability")
        self.assertIn("10:00 AM", turn.agent_reply)
        self.assertIn("Completed 1 turns", sess.summarize_call())


if __name__ == "__main__":
    unittest.main()
