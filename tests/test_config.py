import os
import time

from holas.config import Config, ConfigWatcher, load_config


def test_missing_file_gives_defaults(tmp_path):
    c = load_config(tmp_path / "nope.toml")
    assert c.hotkey == "ctrl+shift+space" and c.paste_keys == "ctrl+shift+v" and c.min_duration == 0.3
    assert c.model == "gigaam-v3-e2e-rnnt" and c.max_chunk == 25.0


def test_override_and_unknown_keys(tmp_path):
    p = tmp_path / "c.toml"
    p.write_text('hotkey = "ctrl+space"\nfoo = 1\n')
    assert load_config(p).hotkey == "ctrl+space"


def test_new_fields_default():
    c = Config()
    assert c.enabled is True and c.sounds is False


def test_watcher_reloads_on_change_and_survives_broken(tmp_path):
    p = tmp_path / "c.toml"
    p.write_text('hotkey = "ctrl+space"\n')
    w = ConfigWatcher(p)
    assert w.get().hotkey == "ctrl+space"
    p.write_text("enabled = false\n")
    os.utime(p, (time.time() + 1,) * 2)
    assert w.get().enabled is False
    p.write_text("enabled = [")
    os.utime(p, (time.time() + 2,) * 2)
    assert w.get().enabled is False  # broken TOML keeps the previous config


def test_wrong_types_fall_back_to_defaults(tmp_path):
    p = tmp_path / "c.toml"
    p.write_text('hotkey = 1\nenabled = "no"\nmin_duration = 1\nsounds = true\n')
    c = load_config(p)
    assert c.hotkey == "ctrl+shift+space" and c.enabled is True  # wrong types dropped
    assert c.min_duration == 1.0 and c.sounds is True  # int is fine for a float
