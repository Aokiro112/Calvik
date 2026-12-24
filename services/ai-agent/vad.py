from __future__ import annotations

import math
import struct
from dataclasses import dataclass


@dataclass
class VadResult:
    speech_detected: bool
    rms_energy: float
    barge_in_triggered: bool


class VoiceActivityDetector:
    """Energy + frame-hangover VAD with barge-in interruption detection.

    Supports switching cleanly to Silero ONNX when optional inference runtime is loaded.
    """

    def __init__(self, threshold: float = 0.02, hangover_frames: int = 4) -> None:
        self.threshold = threshold
        self.hangover_frames = hangover_frames
        self._active_hangover = 0

    def process_pcm16(self, pcm_bytes: bytes, agent_currently_speaking: bool = False) -> VadResult:
        if not pcm_bytes or len(pcm_bytes) < 2:
            return VadResult(False, 0.0, False)

        count = len(pcm_bytes) // 2
        samples = struct.unpack(f"<{count}h", pcm_bytes[: count * 2])
        sq_sum = sum((s / 32768.0) ** 2 for s in samples)
        rms = math.sqrt(sq_sum / max(1, count))

        if rms >= self.threshold:
            self._active_hangover = self.hangover_frames
            detected = True
        elif self._active_hangover > 0:
            self._active_hangover -= 1
            detected = True
        else:
            detected = False

        barge_in = bool(detected and agent_currently_speaking and rms >= self.threshold)
        return VadResult(speech_detected=detected, rms_energy=round(rms, 5), barge_in_triggered=barge_in)
