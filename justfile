# holas: Python dictation daemon + COSMIC panel applet

[private]
default:
    @just --list

# daemon tests
test:
    uv run pytest -q

# install the daemon to ~/.local/bin (editable: code changes apply on restart) and (re)start the service
install-daemon:
    uv tool install --editable --force .
    mkdir -p ~/.config/systemd/user
    ln -sf {{justfile_directory()}}/holas.service ~/.config/systemd/user/holas.service
    systemctl --user daemon-reload
    systemctl --user enable holas
    systemctl --user restart holas

appid := 'io.github.shagovAlexei.holas'
prefix := '/usr'

# applet: fmt + clippy -D warnings + tests
verify:
    cd applet && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
    uv run pytest -q

build-applet:
    cd applet && cargo build --release

# sudo just install-applet, then: killall cosmic-panel (it respawns) and add holas in Settings → Desktop → Panel
install-applet:
    install -Dm0755 applet/target/release/holas-applet {{prefix}}/bin/holas-applet
    install -Dm0644 res/{{appid}}.desktop {{prefix}}/share/applications/{{appid}}.desktop
    install -Dm0644 res/{{appid}}.settings.desktop {{prefix}}/share/applications/{{appid}}.settings.desktop
    install -Dm0644 res/{{appid}}.metainfo.xml {{prefix}}/share/metainfo/{{appid}}.metainfo.xml
    install -Dm0644 res/icons/hicolor/scalable/apps/{{appid}}.svg {{prefix}}/share/icons/hicolor/scalable/apps/{{appid}}.svg
    -gtk-update-icon-cache -q {{prefix}}/share/icons/hicolor

uninstall-applet:
    rm -f {{prefix}}/bin/holas-applet {{prefix}}/share/applications/{{appid}}.desktop {{prefix}}/share/applications/{{appid}}.settings.desktop {{prefix}}/share/metainfo/{{appid}}.metainfo.xml {{prefix}}/share/icons/hicolor/scalable/apps/{{appid}}.svg
