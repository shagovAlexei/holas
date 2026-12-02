import subprocess
import time

from evdev import UInput
from evdev import ecodes as e

from holas.hotkey import Combo, wait_modifiers_released

_ui: UInput | None = None


def _keyboard(codes: list[int]) -> UInput:
    global _ui
    if _ui is None:  # paste combo comes from config and never changes at runtime
        _ui = UInput({e.EV_KEY: codes}, name="holas-paste")
        time.sleep(0.2)  # compositor needs a moment to see a new device
    return _ui


def paste(text: str, keys: Combo) -> None:
    if not text:
        return
    subprocess.run(["wl-copy", "--", text], check=True)
    wait_modifiers_released()
    time.sleep(0.05)
    seq = [min(group) for group in keys.mods] + [keys.key]  # min() = the LEFT variant
    ui = _keyboard(seq)
    for code in seq:
        ui.write(e.EV_KEY, code, 1)
        ui.syn()
    for code in reversed(seq):
        ui.write(e.EV_KEY, code, 0)
        ui.syn()
