import numpy as np
import onnx_asr

SAMPLE_RATE = 16_000


class Recognizer:
    def __init__(self, model: str, max_chunk: float):
        self.model = onnx_asr.load_model(model, quantization="int8")
        self.max_chunk = max_chunk
        self._vad_model = None

    def _vad(self):
        if self._vad_model is None:  # only long dictations need it
            self._vad_model = self.model.with_vad(onnx_asr.load_vad("silero"))
        return self._vad_model

    def transcribe(self, audio: np.ndarray) -> str:
        """audio: float32 mono 16 kHz."""
        if len(audio) / SAMPLE_RATE > self.max_chunk:
            segments = self._vad().recognize(audio, sample_rate=SAMPLE_RATE)
            return " ".join(s.text.strip() for s in segments if s.text.strip())
        return self.model.recognize(audio, sample_rate=SAMPLE_RATE).strip()
