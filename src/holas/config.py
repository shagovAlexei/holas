import logging
import tomllib
from dataclasses import dataclass, fields
from pathlib import Path

log = logging.getLogger(__name__)

CONFIG_DIR = Path.home() / ".config" / "holas"


@dataclass
class Config:
    hotkey: str = "ctrl+shift+space"
    paste_keys: str = "ctrl+shift+v"
    model: str = "gigaam-v3-e2e-rnnt"
    min_duration: float = 0.3
    max_chunk: float = 25.0
    enabled: bool = True
    sounds: bool = False
    postprocess_enabled: bool = False
    postprocess: str = ""  # shell command: text on stdin -> text to paste on stdout


def load_config(path: Path) -> Config:
    if not path.exists():
        return Config()
    data = tomllib.loads(path.read_text())
    kwargs = {}
    for f in fields(Config):
        if f.name not in data:
            continue
        v, want = data[f.name], type(f.default)
        if want is float and type(v) is int:
            v = float(v)
        if type(v) is not want:  # `hotkey = 1` must not crash-loop the daemon
            log.error("config.toml: %s must be %s, using default", f.name, want.__name__)
            continue
        kwargs[f.name] = v
    return Config(**kwargs)


class ConfigWatcher:
    """Re-reads the config when its mtime changes (the applet edits it)."""

    def __init__(self, path: Path):
        self.path = path
        self.mtime: float | None = None
        self.config = Config()
        self.get()

    def get(self) -> Config:
        try:
            mtime = self.path.stat().st_mtime
        except FileNotFoundError:
            mtime = None
        if mtime != self.mtime:
            self.mtime = mtime
            try:
                self.config = load_config(self.path)
            except (tomllib.TOMLDecodeError, TypeError) as err:
                log.error("config.toml ignored: %s", err)
        return self.config
