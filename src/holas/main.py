import logging
import os
import signal
import sys
import subprocess
import threading

import numpy as np

from holas import runtime
from holas.asr import SAMPLE_RATE, Recognizer
from holas.config import CONFIG_DIR, Config, ConfigWatcher
from holas.dictionary import Rules, apply_dict, load_dict
from holas.hotkey import Capturer, HotkeyState, events, parse_combo
from holas.paste import paste

log = logging.getLogger("holas")

TAIL = 0.3  # s of audio still in arecord's buffers when the key is released


ARECORD = ["arecord", "-q", "-t", "raw", "-f", "S16_LE", "-r", str(SAMPLE_RATE), "-c", "1"]


class Capture:
    """Mic is opened on start() and closed on stop()/cancel(): no always-on mic indicator,
    no long-lived stream to break. arecord needs ~150 ms to deliver the first audio."""

    def __init__(self, cmd: list[str] = ARECORD):
        self.cmd = cmd
        self.proc: subprocess.Popen | None = None
        self._reader: threading.Thread | None = None
        self._chunks: list[np.ndarray] = []
        self._lock = threading.Lock()  # SIGTERM's cancel() can race the stop timer

    def _read(self, proc: subprocess.Popen) -> None:
        while block := proc.stdout.read(3200):  # 0.1 s of s16le
            self._chunks.append(np.frombuffer(block, np.int16).astype(np.float32) / 32768)

    def start(self) -> None:
        self._close()
        self._chunks = []
        self.proc = subprocess.Popen(self.cmd, stdout=subprocess.PIPE)
        self._reader = threading.Thread(target=self._read, args=(self.proc,), daemon=True)
        self._reader.start()

    def _close(self) -> None:
        with self._lock:
            self._close_locked()

    def _close_locked(self) -> None:
        if self.proc is None:
            return
        if self.proc.poll():  # died on its own mid-recording (non-zero exit)
            log.warning("arecord exited early with code %s", self.proc.returncode)
        self.proc.terminate()
        self.proc.wait()
        self._reader.join(timeout=1)
        self.proc = self._reader = None

    def cancel(self) -> None:
        self._close()
        self._chunks = []

    def stop(self) -> np.ndarray:
        self._close()
        chunks, self._chunks = self._chunks, []
        return np.concatenate(chunks) if chunks else np.zeros(0, np.float32)


def stop_later(cap: Capture, delay: float, sink) -> None:
    def run() -> None:
        try:
            audio = cap.stop()
        except Exception:
            log.exception("stopping the recording failed")
            audio = np.zeros(0, np.float32)
        sink(audio)  # the worker clears `busy`

    threading.Timer(delay, run).start()


def aborts_recording(old: Config, new: Config) -> bool:
    """Turning dictation off or moving the hotkey mid-recording: the old key's release never comes."""
    return not new.enabled or new.hotkey != old.hotkey


POSTPROCESS_TIMEOUT = 30  # s; room for an LLM rewrite


def postprocess(text: str, cmd: str) -> str:
    """Pipes text through the user's command; on any failure the text goes on unchanged."""
    if not cmd or not text:
        return text
    try:
        res = subprocess.run(["sh", "-c", cmd], input=text, capture_output=True, text=True,
                             timeout=POSTPROCESS_TIMEOUT)
    except (OSError, TypeError, subprocess.TimeoutExpired) as err:  # TypeError: non-string in toml
        log.error("postprocess failed: %s", type(err).__name__)
        return text
    out = res.stdout.rstrip("\n")
    if res.returncode or not out:  # stderr not logged: it may echo the dictated text
        log.error("postprocess exited %d with %d chars, text left as is", res.returncode, len(out))
        return text
    return out


def handle(audio: np.ndarray, cfg: Config, rec, rules: Rules, do_paste) -> str | None:
    if len(audio) / SAMPLE_RATE < cfg.min_duration:
        return None
    text = postprocess(apply_dict(rec.transcribe(audio), rules), cfg.postprocess if cfg.postprocess_enabled else "")
    log.info("%.1fs -> %d chars", len(audio) / SAMPLE_RATE, len(text))
    log.debug("text: %r", text)  # dictated text is private: never at INFO (journald keeps it)
    if not text:
        return None
    do_paste(text)
    return text


def deliver(text: str, do_paste) -> None:
    """Keeps the text for "paste again" first: a failed paste must not lose it."""
    runtime.write("last.txt", text, private=True)
    do_paste(text)


SOUNDS = ("/app" if runtime.FLATPAK_ID else "/usr") + "/share/sounds/freedesktop/stereo/{}.oga"


def play(name: str) -> None:
    try:
        subprocess.Popen(["pw-play", SOUNDS.format(name)], stderr=subprocess.DEVNULL)
    except OSError:
        pass


def paste_last() -> None:
    cfg = ConfigWatcher(CONFIG_DIR / "config.toml").get()
    paste(runtime.read("last.txt") or "", parse_combo(cfg.paste_keys))


def set_state(name: str) -> None:
    runtime.write("state", f"{name} {os.getpid()}")


def main() -> None:
    if "--paste-last" in sys.argv:
        return paste_last()
    logging.basicConfig(level=logging.INFO, format="%(levelname)s %(name)s: %(message)s")
    if runtime.lock() is None:
        log.info("already running")
        return
    set_state("busy")  # the model loads (first start: downloads) for a while
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))  # run the finally below on systemctl stop
    watcher = ConfigWatcher(CONFIG_DIR / "config.toml")
    cfg = watcher.get()
    log.info("loading model %s", cfg.model)
    models = {"rec": Recognizer(cfg.model, cfg.max_chunk), "name": cfg.model, "loading": None}
    cap = Capture()
    state = HotkeyState(parse_combo(cfg.hotkey))
    state.enabled = cfg.enabled

    def idle_state() -> str:
        return "idle" if state.enabled else "off"

    def load_model(name: str) -> None:
        try:
            rec = Recognizer(name, cfg.max_chunk)
        except Exception:
            log.exception("model %s failed to load, keeping %s", name, models["name"])
            return  # name unchanged: choosing the model again retries
        finally:
            models["loading"] = None
        models["rec"], models["name"] = rec, name  # swap only when ready: dictation keeps working
        log.info("model %s loaded", name)

    def tick() -> None:
        nonlocal cfg
        if not state.recording and runtime.read("request") == "capture":  # mid-recording: wait
            runtime.remove("request")
            state.capturer = Capturer()
        if state.capturer and state.capturer.expired():
            state.capturer = None
            runtime.write("captured", "")
        new = watcher.get()
        if new is cfg:
            return
        if state.recording and aborts_recording(cfg, new):
            cap.cancel()
            state.recording = False
            log.info("recording cancelled by a settings change")
        if new.hotkey != cfg.hotkey:
            try:
                state.combo = parse_combo(new.hotkey)
            except ValueError as err:
                log.error("%s", err)
        if new.model not in (models["name"], models["loading"]):
            models["loading"] = new.model
            threading.Thread(target=load_model, args=(new.model,), daemon=True).start()
        state.enabled = new.enabled
        cfg = new
        if not state.recording and not state.busy:
            set_state(idle_state())

    def do_paste(text: str) -> None:
        deliver(text, lambda t: paste(t, parse_combo(cfg.paste_keys)))

    def worker(audio: np.ndarray) -> None:
        try:
            # re-read every time: editing dict.txt needs no restart
            handle(audio, cfg, models["rec"], load_dict(CONFIG_DIR / "dict.txt"), do_paste)
        except Exception:
            log.exception("dictation failed")
        finally:
            set_state(idle_state())
            state.busy = False

    runtime.remove("request")  # left from before a restart: would grab the next keys
    set_state(idle_state())
    try:
        log.info("ready: hold %s", cfg.hotkey)
        for ev in events(state, tick):
            if ev == "captured":
                runtime.write("captured", state.result)
                log.info("hotkey captured")
            elif ev == "start":
                cap.start()
                set_state("recording")
                if cfg.sounds:
                    play("audio-volume-change")
            elif ev == "cancel":
                cap.cancel()
                set_state(idle_state())
                log.info("cancelled")
            elif ev == "stop":
                state.busy = True
                set_state("busy")
                if cfg.sounds:
                    play("message")
                stop_later(cap, TAIL, worker)
    finally:
        cap.cancel()
        set_state("off")
