"""Independent host regression tests. No model calls and no live service mutations."""
import shutil,json,os,plistlib,subprocess,sys,tempfile,time,unittest
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/"Core"))
import runtime as rt,corectl as ctl

class RuntimeTests(unittest.TestCase):
    def setUp(self):
        d=tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root=Path(d.name).resolve()
    def test_stale_receipt(self):
        with patch.object(Path,"home",return_value=self.root):
            s=rt.Session(self.root/"data")
            s.prepare()
            pid=os.getpid()
            os.mkfifo(s.dir/(str(pid)+".kimi"))
            rt.write(s.stamp,json.dumps(dict(pid=pid,token="second")).encode())
            row=dict(run="first",pid=pid,at=time.time(),state="idle")
            rt.write(s.receipt,json.dumps(row).encode())
            self.assertIsNone(s.terminal())
            for pending,agent,state in [(True,"idle","blocked"),(False,"idle","idle"),(False,"tool_use","working")]:
                row.update(run="second",pending=pending,state=agent)
                rt.write(s.receipt,json.dumps(row).encode())
                self.assertEqual(s.terminal()["status"]["state"],state)
            with self.assertRaises(rt.Offline):s.send("stale",expected="other")
            with self.assertRaises(rt.Offline):s.send("bad\033[201~")
    def test_prompt(self):
        menu="> 1. Yes, run command\n  2. Yes, always allow\n  3. No, cancel\n↑/↓ Navigate"
        read=lambda t:("1","3")
        self.assertEqual(rt.menu(menu,read),("1","3"))
        for value in [menu.split("↑")[0],menu.replace("1. Yes","1. Yes, always"),menu.replace("  3.","  5.")]:
            self.assertEqual(rt.menu(value,read),(None,None))
    def test_user_launchd(self):
        cfg=dict(root="/folder with space",service="/host path",data=str(self.root),port=8790)
        self.assertEqual(ctl.jobs(cfg),("agent","api"))
        for job in ctl.jobs(cfg):
            p=plistlib.loads(plistlib.dumps(ctl.program(cfg,job)))
            self.assertEqual(p["ProgramArguments"],["/usr/bin/python3","-B","/host path/corectl.py","run",job])
            self.assertTrue(p["KeepAlive"] and p["RunAtLoad"])
    def test_builtin_tasks(self):
        env = dict(KIMINAI_ROOT=str(self.root), KIMINAI_DATA=str(self.root))
        with patch.dict(os.environ, env):
            import tasks
            self.assertEqual([t["name"] for t in tasks.auto()], ["整理长期记忆", "压缩对话"])
    def test_local_pair_does_not_revoke_phone(self):
        cfg=dict(data=str(self.root),port=8790)
        old=self.root/"pair.json"
        old.write_bytes(b"unchanged")
        with patch.object(ctl,"endpoint",return_value="http://127.0.0.1:8790"):
            d=ctl.pair(cfg,True)
        self.assertEqual(old.read_bytes(),b"unchanged")
        p=self.root/"pair-local.json"
        self.assertNotIn(d["code"],p.read_text())
        self.assertEqual(p.stat().st_mode&0o777,0o600)
    def test_external_status_cannot_override_private(self):
        script=ROOT/"Core/status-line.py"
        data=self.root/"Library/Application Support/KiminaiCore/data"
        data.mkdir(parents=True)
        cmd=[sys.executable,"-B",str(script)]
        msg=b'{"model":{"id":"Gemini Neon (Medium)"},"conversation_id":"x","agent_state":"idle"}'
        env={"HOME":str(self.root)}
        subprocess.run(cmd,input=msg,env=env,check=True,capture_output=True)
        self.assertEqual(list(data.iterdir()),[])
        subprocess.run(cmd,input=msg,env=dict(env,KIMINAI_RUN="expected"),check=True,capture_output=True)
        self.assertEqual(rt.load(data/"model-state.json")["run"],"expected")
    def test_release(self):
        out=self.root/"Core"
        shutil.copytree(ROOT/"Core", out, ignore=shutil.ignore_patterns("__pycache__", ".DS_Store"))
        files=rt.load(out/"manifest.json")
        self.assertFalse(set(files).intersection({"devices.json","AGENTS.md","context.json","profile.json","pair.json"}))
        self.assertEqual(set(files)|{"manifest.json"},{p.name for p in out.iterdir()})
        subprocess.run([sys.executable,"-B","-c","import setup;setup.check(setup.HERE)"],cwd=out,check=True)
        with (out/"start.sh").open("a") as f:f.write("bad\n")
        bad=subprocess.run([sys.executable,"-B","-c","import setup;setup.check(setup.HERE)"],cwd=out,capture_output=True)
        self.assertNotEqual(bad.returncode,0)
if __name__=="__main__":unittest.main()
