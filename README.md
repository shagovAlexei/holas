<img src="res/icons/hicolor/scalable/apps/io.github.shagovAlexei.holas.svg" width="96" align="right" alt="holas icon">

# holas

English | [Русский](README_ru.md)

Offline push-to-talk dictation for the COSMIC™ desktop (Linux, Wayland).
Hold **Ctrl+Shift+Space**, speak, let go: the text, with punctuation, is pasted where your cursor is.
Speech is recognized on your own CPU. Nothing leaves the computer.

![holas settings](res/screenshots/settings.png)

## Languages

holas is made mainly for **Russian**: the default model, GigaAM v3, is one of the best for Russian speech.

For **English** (or another European language), open *Settings → General → Model* and pick
**`nemo-parakeet-tdt-0.6b-v3`**. It understands 25 European languages, English and Russian included,
and adds punctuation too. It is a bigger download (about 600 MB) and a bit slower than GigaAM.

## Features

- Hold a key to record, release to paste. Works in any app, terminals too (pastes with Ctrl+Shift+V)
- A panel icon shows what's going on: ready, recording, recognizing
- A dictionary of fixes for words that come out wrong: `клод -> Claude`
- Optional post-processing: pipe every dictation through your own script (remove filler words, ask a local LLM to fix it)
- "Paste last dictation again" in the panel menu
- English and Russian interface

## Install

### Flatpak (COSMIC Store)

Install **holas** from the COSMIC Store, then add it to the panel: *Settings → Desktop → Panel → Add applet*.
The applet starts the background service itself. The speech model (about 220 MB) is downloaded on first start.

holas reads the keyboard to see the hotkey and types the paste keys through a virtual keyboard.
Give your user that access once:

```bash
sudo usermod -aG input $USER     # then log out and back in
echo 'KERNEL=="uinput", GROUP="input", MODE="0660", OPTIONS+="static_node=uinput"' | sudo tee /etc/udev/rules.d/60-holas.rules
sudo udevadm control --reload && sudo udevadm trigger
```

### From source

```bash
just install-daemon        # ~/.local/bin/holas + a user systemd service
just build-applet && sudo just install-applet && killall cosmic-panel
journalctl --user -u holas -f
```

You need: your user in the `input` group, write access to `/dev/uinput` (the udev rule above), `wl-copy`, `arecord`.

Don't run the Flatpak and the source install at the same time: you'd get two services and every text pasted twice.

### Stop Space from being typed

In *COSMIC Settings → Keyboard → Custom Shortcuts* add **Ctrl+Shift+Space → `true`**.
The desktop then swallows the key combo (otherwise the held Space types spaces into the field), and holas still sees it.
When you change the hotkey in holas settings, this shortcut moves with it.

## Settings

Everything is in the settings window (panel icon → *Settings*). It writes `~/.config/holas/config.toml`:

- `hotkey`, `paste_keys` (default `ctrl+shift+v`, works in terminals too)
- `model`, `min_duration` (shorter recordings are ignored), `max_chunk`
- `postprocess_enabled`, `postprocess`: a command that gets the text on stdin and prints the text to paste.
  It runs through `sh -c` with a 30 s timeout. If it fails, times out or prints nothing, the original text is pasted.
  Example: `postprocess = "sed -E 's/(^| )(ну|типа),? /\\1/gI'"` removes the filler words «ну» and «типа».
  The systemd service has a short `PATH`: write full paths to your scripts.
  In Flatpak the command runs inside the sandbox: it sees only `~/.config/holas` (keep the script there)
  and only the programs the Flatpak runtime has (`sh`, `python3`, `curl`).
- `~/.config/holas/dict.txt`: the dictionary, one fix per line (*Settings → Dictionary*, or start from `dict.example.txt`).

## Licenses

holas is GPL-3.0-only. The GigaAM model is licensed for **non-commercial use only**;
Parakeet (`nemo-parakeet-tdt-0.6b-v3`) is CC-BY-4.0.
