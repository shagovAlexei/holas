app-name = holas
status-idle = holas is ready
status-recording = Recording…
status-busy = Recognizing…
status-off = holas is off
daemon-missing = Service is not running: systemctl --user start holas
hold-hint = Hold { $keys } and speak
paste-last = Paste the last dictation again
open-dictionary = Open dictionary
settings = Settings
help = Help
about = About
donate-title = Support the project
settings-title = holas Settings
tab-general = General
tab-dictionary = Dictionary
tab-help = Help
section-keys = Keys
hotkey-dictation = Dictation (hold)
hotkey-paste = Paste keys
change = Change…
press-keys = Press a key combination…
press-keys-hint = Press the new combination with Ctrl, Shift, Alt or Super. Esc cancels.
hotkey-taken = This combination is already used by a COSMIC shortcut: { $who }
hotkey-unsupported = Use a letter, digit, Space or F1–F12 with modifiers
config-error = Could not save: { $error }
section-recognition = Recognition
model = Model
model-download = The first use of a model downloads it (200–600 MB)
min-duration = Ignore recordings shorter than
section-general = General
language = Interface language
language-system = System
sounds = Sound at the start and end of a recording
save = Save
open-in-editor = Open in text editor
dictionary-intro = One fix per line: "as recognized -> as it should be". Whole words, any case. Applied from the next dictation.
help-dictate-title = Dictating
help-dictate = Hold { $keys }, speak, release. In about a second the text with punctuation is pasted where the cursor is (Telegram, browser, terminal). Pressing any other key while holding cancels the recording.
help-dict-title = Dictionary
help-dict = If a word is often recognized wrong (names, terms), add a line to the Dictionary tab: клод -> Claude.
help-postprocess-title = Post-processing with a command
help-postprocess =
    Runs every dictation through your program: the recognized text (after the dictionary) comes in on stdin, and what it prints is pasted. Turn it on in General → Recognition.

    Writing a script:
    1. Create a file, e.g. ~/bin/holas-fix:
        #!/bin/sh
        sed -E 's/(^| )(um|like),? /\1/gI'
    2. Make it executable: chmod +x ~/bin/holas-fix
    3. Try it in a terminal: echo "Um, I like came." | ~/bin/holas-fix
    4. Put the full path in the field: /home/<you>/bin/holas-fix — and turn the toggle on.

    Any language works (sh, Python, …): read all of stdin, print the result to stdout, exit with code 0. A whole command works too, it runs through sh -c.

    More ideas: drop the trailing period, send the text to a local LLM (e.g. ollama run) to fix recognition errors.

    Good to know:
    • If the command fails, prints nothing or runs longer than 30 seconds, the original text is pasted — the dictation is never lost.
    • The service has a minimal PATH: use full paths to the script and the programs it calls.
    • While the command runs the icon shows "recognizing" — a slow script delays the paste.
    • Don't save dictated text to disk in your script unless you mean to.
    • Script errors show in the log: journalctl --user -u holas -f.
help-swallow-title = Why the hotkey does nothing in apps
help-swallow = holas registers its combination in COSMIC's custom shortcuts with an empty command, so a held Space is not typed into the window. holas itself still sees the keys.
help-logs-title = If something goes wrong
help-logs = Service log: journalctl --user -u holas -f. Restart: systemctl --user restart holas. Applet check: holas-applet --check.
about-comments = Offline push-to-talk dictation for COSMIC
about-gigaam = GigaAM model (non-commercial license)
donate-text = holas is free. If it helps you, you can support its development.
postprocess = Post-process with a command
postprocess-placeholder = /full/path/to/script
postprocess-hint = The text comes in on stdin; what the command prints is pasted. If it fails, the original text is pasted.
