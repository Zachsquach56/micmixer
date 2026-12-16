"""Launch the real DEV AppImage via stable and exercise a graceful shutdown."""
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time


def processes(session):
    # The AppImage runtime may fork a wrapper. DEV has a separate process group
    # from the supervisor, but both stay in our private session.
    table = subprocess.check_output(
        ["ps", "-eo", "pid=,sid=,pgid=,comm="], text=True
    )
    for line in table.splitlines():
        pid, sid, group, command = line.split(None, 3)
        if int(sid) == session:
            yield int(pid), int(group), command


with tempfile.TemporaryDirectory() as home:
    env = dict(os.environ, HOME=home, APPIMAGE_EXTRACT_AND_RUN="1")
    child = subprocess.Popen(["bash", "start.sh"], env=env, start_new_session=True)
    try:
        profile = Path("test-profile/micmixer")
        dev = profile / "developer"
        for _ in range(600):
            if (dev / "ready").exists():
                break
            assert child.poll() is None
            time.sleep(.1)
        assert (dev / "ready").read_text() == Path("VERSION").read_text().strip()
        assert (dev / "settings.json").exists() and not (profile / "settings.json").exists()
        time.sleep(3)
        assert child.poll() is None and not (dev / "exits").exists()
        print("DEV mixer ready under 0.9.5, profiles isolated")
        for pid, group, name in processes(child.pid):
            if group != child.pid and name in ("AppRun", "micmixer"):
                os.kill(pid, signal.SIGTERM)
                break
        assert child.wait(timeout=15) == 0
        assert (dev / "enabled").exists() and not (dev / "exits").exists()
    finally:
        for pid, _, _ in processes(child.pid):
            try:
                os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
