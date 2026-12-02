import pytest
from evdev import ecodes as e

from holas.hotkey import Capturer, HotkeyState, parse_combo

C = parse_combo("ctrl+shift+space")


def press(s, *codes):
    return [s.feed(c, 1) for c in codes]


def test_start_stop_with_right_ctrl():
    s = HotkeyState(C)
    assert press(s, e.KEY_RIGHTCTRL, e.KEY_LEFTSHIFT, e.KEY_SPACE)[-1] == "start"
    assert s.feed(e.KEY_SPACE, 2) is None
    assert s.feed(e.KEY_LEFTSHIFT, 0) is None
    assert s.feed(e.KEY_SPACE, 0) == "stop"


def test_space_without_mods_ignored():
    s = HotkeyState(C)
    assert press(s, e.KEY_LEFTCTRL, e.KEY_SPACE) == [None, None]


def test_released_mod_not_counted():
    s = HotkeyState(C)
    press(s, e.KEY_LEFTCTRL, e.KEY_LEFTSHIFT)
    s.feed(e.KEY_LEFTSHIFT, 0)
    assert s.feed(e.KEY_SPACE, 1) is None


def test_other_key_cancels():
    s = HotkeyState(C)
    press(s, e.KEY_LEFTCTRL, e.KEY_LEFTSHIFT, e.KEY_SPACE)
    assert s.feed(e.KEY_A, 1) == "cancel"
    assert s.feed(e.KEY_SPACE, 0) is None


def test_busy_ignores_start():
    s = HotkeyState(C)
    s.busy = True
    assert press(s, e.KEY_LEFTCTRL, e.KEY_LEFTSHIFT, e.KEY_SPACE)[-1] is None


def test_bad_combo():
    with pytest.raises(ValueError):
        parse_combo("ctrl+nosuchkey")


def test_disabled_ignores_start():
    s = HotkeyState(C)
    s.enabled = False
    assert press(s, e.KEY_LEFTCTRL, e.KEY_LEFTSHIFT, e.KEY_SPACE)[-1] is None


def test_disable_while_recording_cancels():
    s = HotkeyState(C)
    press(s, e.KEY_LEFTCTRL, e.KEY_LEFTSHIFT, e.KEY_SPACE)
    s.enabled = False
    assert s.feed(e.KEY_SPACE, 2) == "cancel"


def feed_all(c, combo):
    names = {"ctrl": e.KEY_LEFTCTRL, "shift": e.KEY_LEFTSHIFT, "alt": e.KEY_LEFTALT, "super": e.KEY_LEFTMETA}
    *mods, key = combo.split("+")
    out = [c.feed(names[m], 1) for m in mods]
    return out + [c.feed(e.ecodes["KEY_" + key.upper()], 1)]


def test_capture_combo():
    c = Capturer()
    assert feed_all(c, "ctrl+alt+d") == [None, None, "ctrl+alt+d"]


def test_capture_orders_modifiers():
    c = Capturer()
    c.feed(e.KEY_RIGHTSHIFT, 1)
    c.feed(e.KEY_RIGHTCTRL, 1)
    assert c.feed(e.KEY_SPACE, 1) == "ctrl+shift+space"


def test_capture_timeout_and_escape():
    c = Capturer()
    assert c.feed(e.KEY_A, 1) is None  # no modifier: keep waiting
    assert c.feed(e.KEY_ESC, 1) == "cancel"
    assert not c.expired(now=c.deadline - 1)
    assert c.expired(now=c.deadline + 0.1)


def test_capture_result_roundtrips():
    c = Capturer()
    combo = feed_all(c, "ctrl+shift+f5")[-1]
    assert combo == "ctrl+shift+f5" and parse_combo(combo) == parse_combo("ctrl+shift+f5")


def test_state_routes_keys_to_capturer():
    s = HotkeyState(C)
    s.capturer = Capturer()
    assert press(s, e.KEY_LEFTCTRL, e.KEY_LEFTSHIFT, e.KEY_SPACE)[-1] == "captured"
    assert s.result == "ctrl+shift+space" and s.capturer is None and not s.recording
