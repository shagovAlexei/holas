import logging
import selectors
import time
from typing import Callable, Iterator, NamedTuple

import evdev
from evdev import ecodes as e

log = logging.getLogger(__name__)

MODS = {
    "ctrl": frozenset({e.KEY_LEFTCTRL, e.KEY_RIGHTCTRL}),
    "shift": frozenset({e.KEY_LEFTSHIFT, e.KEY_RIGHTSHIFT}),
    "alt": frozenset({e.KEY_LEFTALT, e.KEY_RIGHTALT}),
    "super": frozenset({e.KEY_LEFTMETA, e.KEY_RIGHTMETA}),
}
ALL_MODS = frozenset().union(*MODS.values())


class Combo(NamedTuple):
    mods: tuple[frozenset[int], ...]
    key: int


def parse_combo(s: str) -> Combo:
    *mods, key = [t.strip().lower() for t in s.split("+")]
    try:
        return Combo(tuple(MODS[m] for m in mods), e.ecodes["KEY_" + key.upper()])
    except KeyError as err:
        raise ValueError(f"unknown key in combo {s!r}: {err}") from None


class HotkeyState:
    """Feed raw key events; returns "start" / "stop" / "cancel" / None."""

    def __init__(self, combo: Combo):
        self.combo = combo
        self.down: set[int] = set()
        self.recording = False
        self.busy = False
        self.enabled = True
        self.capturer: "Capturer | None" = None
        self.result = ""  # last captured combo ("" = cancelled)

    def feed(self, code: int, value: int) -> str | None:
        if self.capturer:
            r = self.capturer.feed(code, value)
            if r is None:
                return None
            self.capturer = None
            self.result = "" if r == "cancel" else r
            return "captured"
        if self.recording and not self.enabled:
            self.recording = False
            return "cancel"
        if value == 2:  # autorepeat
            return None
        if value == 0:
            self.down.discard(code)
            if self.recording and code == self.combo.key:
                self.recording = False
                return "stop"
            return None
        self.down.add(code)
        if self.recording:
            if code != self.combo.key and not any(code in g for g in self.combo.mods):
                self.recording = False
                return "cancel"
            return None
        if code == self.combo.key and all(g & self.down for g in self.combo.mods):
            if not self.enabled:
                return None
            if self.busy:
                log.info("still transcribing, hotkey ignored")
                return None
            self.recording = True
            return "start"
        return None


class Capturer:
    """Records the next modifiers+key combo, for the applet's "change hotkey" button."""

    TIMEOUT = 10.0

    def __init__(self):
        self.down: set[int] = set()
        self.deadline = time.monotonic() + self.TIMEOUT

    def expired(self, now: float | None = None) -> bool:
        return (time.monotonic() if now is None else now) > self.deadline

    def feed(self, code: int, value: int) -> str | None:
        if value == 0:
            self.down.discard(code)
            return None
        if value == 2:
            return None
        if code == e.KEY_ESC:
            return "cancel"
        if code in ALL_MODS:
            self.down.add(code)
            return None
        mods = [name for name, group in MODS.items() if group & self.down]
        if not mods:
            return None  # a bare key would fire while typing
        name = e.KEY[code]
        name = name[0] if isinstance(name, list) else name  # aliased codes map to several names
        return "+".join([*mods, name.removeprefix("KEY_").lower()])


def keyboards() -> list[evdev.InputDevice]:
    found = []
    for path in evdev.list_devices():
        try:
            d = evdev.InputDevice(path)
        except OSError:
            continue
        if e.KEY_SPACE in d.capabilities().get(e.EV_KEY, []):
            found.append(d)
        else:
            d.close()
    return found


def events(state: HotkeyState, tick: Callable[[], None] | None = None) -> Iterator[str]:
    sel = selectors.DefaultSelector()
    devices: dict[str, evdev.InputDevice] = {}
    next_scan = 0.0
    while True:
        if time.monotonic() >= next_scan:  # pick up hot-plugged keyboards
            for d in keyboards():
                if d.path in devices:
                    d.close()
                else:
                    devices[d.path] = d
                    sel.register(d, selectors.EVENT_READ)
                    log.info("keyboard: %s (%s)", d.name, d.path)
            next_scan = time.monotonic() + 5
        if tick:
            tick()
        for key, _ in sel.select(timeout=0.5):
            dev = key.fileobj
            try:
                evs = list(dev.read())
            except OSError:  # unplugged
                sel.unregister(dev)
                devices.pop(dev.path, None)
                continue
            for ev in evs:
                if ev.type == e.EV_KEY and (r := state.feed(ev.code, ev.value)):
                    yield r


def wait_modifiers_released(timeout: float = 1.0) -> None:
    devs = keyboards()
    try:
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            if not any(ALL_MODS & set(d.active_keys()) for d in devs):
                return
            time.sleep(0.02)
    finally:
        for d in devs:
            d.close()
