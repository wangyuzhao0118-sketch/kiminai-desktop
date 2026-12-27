"""Local pairing and home page smoke test. No launchd, model login or real workspace."""
import json
import socket
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path

CORE = Path(__file__).resolve().parents[1] / "Core"
sys.path.insert(0, str(CORE))
import corectl


class ServiceTest(unittest.TestCase):
    def test_pair_and_read(self):
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder).resolve()
            data = home / "data"
            workspace = home / "workspace"
            for path in (data, workspace / ".agents", workspace / "成品", workspace / "记忆/流水"):
                path.mkdir(parents=True)
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = sock.getsockname()[1]
            env = dict(
                PATH="/usr/bin:/bin", HOME=str(home), LANG="en_US.UTF-8",
                KIMINAI_ROOT=str(workspace), KIMINAI_DATA=str(data), KIMINAI_SERVICE=str(CORE),
                KIMINAI_MEM=str(workspace), KIMINAI_TODO=str(data / "todo.md"),
                KIMINAI_BIN="/usr/bin/false", CLAUDE_BIN=str(home / "missing"),
                CLAUDE_ROOT=str(home / "claude"),
            )
            server = subprocess.Popen(
                [sys.executable, "-B", "server.py", "--local", "--port", str(port)],
                cwd=CORE, env=env, stdout=subprocess.DEVNULL,
            )
            try:
                for _ in range(100):
                    if server.poll() is not None:
                        self.fail("Local service exited before listening")
                    try:
                        pairing = corectl.pair(dict(data=str(data), port=port), True)
                        break
                    except OSError:
                        time.sleep(0.05)
                else:
                    self.fail("Local service did not start")
                op = urllib.request.build_opener(urllib.request.ProxyHandler({}))

                def api(path, payload=None, key=None):
                    headers = {"Content-Type": "application/json"}
                    if key:
                        headers["Authorization"] = "Bearer " + key
                    body = json.dumps(payload).encode() if payload is not None else None
                    req = urllib.request.Request(pairing["url"] + "/v1/" + path, body, headers)
                    with op.open(req, timeout=3) as reply:
                        return json.load(reply)

                with self.assertRaises(urllib.error.HTTPError) as denied:
                    api("home")
                self.assertEqual(denied.exception.code, 401)
                device = dict(code=pairing["code"], name="test", local=True)
                key = api("pair", device)["key"]
                with self.assertRaises(urllib.error.HTTPError) as reused:
                    api("pair", device)
                self.assertEqual(reused.exception.code, 403)
                self.assertFalse(api("home", key=key)["claude"])
                self.assertEqual(api("tasks", key=key)["items"], [])
                self.assertNotIn(key, (data / "devices.json").read_text())
            finally:
                server.terminate()
                server.wait(timeout=5)


if __name__ == "__main__":
    unittest.main()
