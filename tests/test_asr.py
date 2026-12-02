import wave
from pathlib import Path

import numpy as np
import pytest

from holas.config import Config

pytestmark = pytest.mark.slow

# The author's voice: kept out of git, so these tests run only where the file is.
PHRASE = Path("tests/data/phrase.wav")
needs_phrase = pytest.mark.skipif(not PHRASE.exists(), reason="tests/data/phrase.wav is not in git")


def load_wav(path):
    with wave.open(str(path)) as w:
        return np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768


@pytest.fixture(scope="module")
def rec():
    from holas.asr import Recognizer

    return Recognizer(Config().model, 25.0)


def test_silence_is_empty(rec):
    assert rec.transcribe(np.zeros(16000, dtype=np.float32)) == ""


@needs_phrase
def test_real_phrase(rec):
    text = rec.transcribe(load_wav(PHRASE))
    assert "проверка диктовки" in text.lower()
    assert text[0].isupper() and text[-1] in ".?!"


@needs_phrase
def test_long_audio_goes_through_vad():
    from holas.asr import Recognizer

    r = Recognizer(Config().model, max_chunk=10.0)  # 20 s phrase > 10 s → VAD path
    text = r.transcribe(load_wav(PHRASE))
    assert "проверка диктовки" in text.lower()
