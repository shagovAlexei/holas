import logging
import re
import time

import numpy as np

from holas.config import Config
from holas.main import Capture, deliver, handle, stop_later


class FakeRec:
    def __init__(self, text):
        self.text = text

    def transcribe(self, audio):
        return self.text


def run(audio_sec, text, rules=(), cfg=None):
    pasted = []
    audio = np.zeros(int(16000 * audio_sec), np.float32)
    out = handle(audio, cfg or Config(), FakeRec(text), list(rules), pasted.append)
    return out, pasted


def test_postprocess_hook_after_dict():
    r = [(re.compile(r"(?<!\w)клод(?!\w)", re.I), "Claude")]
    cfg = Config(postprocess_enabled=True, postprocess="tr a-z A-Z")
    assert run(1.0, "клод тут.", r, cfg) == ("CLAUDE тут.", ["CLAUDE тут."])


def test_postprocess_off_by_default():
    assert run(1.0, "Привет.", cfg=Config(postprocess="tr а-я А-Я"))[1] == ["Привет."]


def test_postprocess_failure_keeps_text():
    for cmd in ("exit 1", "true", "no-such-command-xyz"):  # fails, prints nothing, missing
        assert run(1.0, "Привет.", cfg=Config(postprocess_enabled=True, postprocess=cmd))[1] == ["Привет."], cmd


def test_postprocess_timeout_keeps_text(monkeypatch):
    monkeypatch.setattr("holas.main.POSTPROCESS_TIMEOUT", 0.2)
    assert run(1.0, "Привет.", cfg=Config(postprocess_enabled=True, postprocess="sleep 5"))[1] == ["Привет."]


def test_too_short_skipped():
    assert run(0.2, "Привет.") == (None, [])


def test_empty_not_pasted():
    assert run(1.0, "") == (None, [])


def test_dict_applied():
    r = [(re.compile(r"(?<!\w)клод(?!\w)", re.I), "Claude")]
    assert run(1.0, "Клод тут.", r) == ("Claude тут.", ["Claude тут."])


def test_dictated_text_not_logged_at_info(caplog):
    caplog.set_level(logging.INFO)
    run(1.0, "секретный пароль")
    assert "секретный" not in caplog.text


# fake mic: 0.1 s blocks of int16 ones forever (stands in for arecord)
FAKE_MIC = ["python3", "-c",
            "import sys,time\nwhile True:\n sys.stdout.buffer.write(b'\\x01\\x00'*1600); sys.stdout.flush(); time.sleep(0.1)"]


def test_mic_open_only_while_recording():
    cap = Capture(FAKE_MIC)
    assert cap.proc is None
    cap.start()
    time.sleep(0.5)
    assert cap.proc is not None and cap.proc.poll() is None
    audio = cap.stop()
    assert cap.proc is None
    assert 0.2 < len(audio) / 16000 < 0.8


def test_cancel_closes_mic():
    cap = Capture(FAKE_MIC)
    cap.start()
    time.sleep(0.2)
    cap.cancel()
    assert cap.proc is None
    assert len(cap.stop()) == 0


def test_stop_later_includes_tail():
    cap = Capture(FAKE_MIC)
    cap.start()
    time.sleep(0.3)
    got = []
    stop_later(cap, 0.3, got.append)
    time.sleep(0.6)
    assert len(got) == 1 and len(got[0]) / 16000 >= 0.5


def test_last_text_kept_when_paste_fails(tmp_path, monkeypatch):
    from holas import runtime

    monkeypatch.setattr(runtime, "RUN_DIR", tmp_path / "holas")

    def broken_paste(text):
        raise OSError("wl-copy missing")

    try:
        deliver("Важный текст.", broken_paste)
    except OSError:
        pass
    assert runtime.read("last.txt") == "Важный текст."


def test_stop_later_sinks_even_if_stop_fails():
    class Broken:
        def stop(self):
            raise OSError("arecord gone")

    got = []
    stop_later(Broken(), 0.01, got.append)
    time.sleep(0.2)
    assert len(got) == 1 and len(got[0]) == 0  # worker still runs and clears `busy`


def test_close_is_safe_from_two_threads():
    import threading

    cap = Capture(FAKE_MIC)
    cap.start()
    time.sleep(0.2)
    errors = []

    def close():
        try:
            cap.cancel()
        except Exception as err:
            errors.append(err)

    ts = [threading.Thread(target=close) for _ in range(4)]
    for t in ts:
        t.start()
    for t in ts:
        t.join()
    assert errors == [] and cap.proc is None


def test_config_change_aborts_recording():
    from holas.main import aborts_recording

    old = Config()
    assert aborts_recording(old, Config(enabled=False))
    assert aborts_recording(old, Config(hotkey="ctrl+space"))
    assert not aborts_recording(old, Config(sounds=True))
