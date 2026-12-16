"""Launch packaged stable with local fixtures, without downloading a developer release."""
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import time

app = Path("dist/MicMixer-x86_64.AppImage").resolve()
for mode in ("normal", "startup", "crash", "corrupt"):
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp) / "micmixer"
        dev = base / "developer"
        dev.mkdir(parents=True)
        version = "99.0.0-dev.1"
        exe = dev / f"MicMixer-{version}.AppImage"
        script = "#!/bin/sh\n"
        if mode != "startup":
            script += f'echo {version} | tr -d "\\n" > "{dev}/ready"\nsleep 0.4\n'
        script += "exit 0\n" if mode == "normal" else "exit 17\n"
        exe.write_text(script)
        exe.chmod(0o700)
        digest = hashlib.sha256(exe.read_bytes()).hexdigest()
        if mode == "corrupt":
            exe.write_text("exit 1")
        (dev / "active").write_text(f"{version} sha256:{digest}")
        (dev / "enabled").touch()
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=tmp, APPIMAGE_EXTRACT_AND_RUN="1")
        with subprocess.Popen([app], env=env, start_new_session=True) as process:
            try:
                if mode == "normal":
                    assert process.wait(timeout=30) == 0 and (dev / "enabled").exists()
                    assert not (dev / "exits").exists()
                else:
                    for _ in range(300):
                        if (base / "running.json").exists() and not (dev / "enabled").exists():
                            break
                        assert process.poll() is None
                        time.sleep(.1)
                    else:
                        raise TimeoutError(mode)
                    log = (dev / "supervisor.log").read_text()
                    assert "Recovered to stable" in log
                    assert log.count("unexpected exit") == (3 if mode == "crash" else 0)
                    assert not (dev / "active").exists()
                    # Wait for the actual UI to consume the notification.
                    for _ in range(100):
                        if not (dev / "recovered").exists():
                            break
                        time.sleep(.1)
                    assert not (dev / "recovered").exists() and process.poll() is None
                print(mode, "passed")
            finally:
                if process.poll() is None:
                    os.killpg(process.pid, 15)
