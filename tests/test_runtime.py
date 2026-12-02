from holas import runtime


def test_write_read_atomic_private(tmp_path, monkeypatch):
    monkeypatch.setattr(runtime, "RUN_DIR", tmp_path / "holas")
    runtime.write("last.txt", "секрет", private=True)
    assert runtime.read("last.txt") == "секрет"
    assert (tmp_path / "holas/last.txt").stat().st_mode & 0o777 == 0o600
    assert runtime.read("nope") is None


def test_lock_single_daemon(tmp_path, monkeypatch):
    import os

    monkeypatch.setattr(runtime, "RUN_DIR", tmp_path / "holas")
    fd = runtime.lock()
    assert fd is not None
    assert runtime.lock() is None  # second daemon
    os.close(fd)
    assert runtime.lock() is not None  # freed when the first one exits
