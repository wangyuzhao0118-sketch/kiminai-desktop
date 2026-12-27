"""Private AGY terminal. No remote terminal, shell command endpoint or transcript log."""
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import signal
import subprocess
import sys
import tempfile
import time

SCREEN = "/usr/bin/screen"
CTL = "/bin/launchctl"
DOMAIN = "gui/" + str(os.getuid())
DEFAULT_LABEL = "app.kiminai.core"
def label(which):
    return os.environ.get("KIMINAI_LABEL", DEFAULT_LABEL) + "." + which

def write(path,data,mode=0o600):
    path=Path(path)
    fd,tmp=tempfile.mkstemp(dir=path.parent)
    try:
        with os.fdopen(fd,"wb") as f:
            f.write(data)
            os.fchmod(fd,mode)
        os.replace(tmp,path)
    finally:
        with contextlib.suppress(FileNotFoundError):os.unlink(tmp)

def load(path):
    try:
        value=json.loads(Path(path).read_bytes())
        if isinstance(value,dict):return value
    except (OSError,ValueError):pass
    return {}

class Offline(RuntimeError): pass

def ctl(*args,check=True):
    r=subprocess.run([CTL,*args],capture_output=True,text=True,timeout=25)
    if check and r.returncode:raise Offline("后台服务无法启动，请检查 Kiminai Core 安装。"+r.stderr[:140])
    return r

def wake(which="agent"):
    ctl("kickstart",DOMAIN+"/"+label(which))

class Session:
    def __init__(self,data):
        self.data=Path(data).resolve()
        key=hashlib.sha256(os.fsencode(self.data)).hexdigest()[:12]
        self.dir=Path.home()/"Library"/"Kiminai"/key
        self.env=dict(os.environ,SCREENDIR=str(self.dir),LANG="en_US.UTF-8",LC_ALL="en_US.UTF-8")
        for name in ("STY","WINDOW","TERMINFO","TERMCAP","TERM_PROGRAM"):self.env.pop(name,None)
        self.stamp=self.dir/"instance.json"
        self.receipt=self.data/"model-state.json"
    def prepare(self):
        self.dir.mkdir(parents=True,mode=0o700,exist_ok=True)
        if self.dir.is_symlink() or self.dir.stat().st_uid!=os.getuid():raise Offline("会话目录权限不正确")
        self.dir.chmod(0o700)
        self.data.mkdir(parents=True,mode=0o700,exist_ok=True)
    def start(self,workspace):
        """Run in the foreground of a per-user LaunchAgent. exec preserves the Screen PID."""
        self.prepare()
        os.chdir(workspace)
        if self.socket() is not None:raise Offline("主会话已在运行")
        # A restarted job must not compete for the conversation lock with a retiring child.
        previous=load(self.stamp)
        child=load(self.receipt)
        if previous.get("token") and child.get("run")==previous.get("token"):
            # PIDs can be recycled after a reboot. Only wait for AGY in this workspace.
            prior=child.get("pid")
            if type(prior)==int and prior>1:
                cwd=subprocess.run(["/usr/sbin/lsof","-a","-p",str(prior),"-d","cwd","-Fn"],
                                   capture_output=True,timeout=5).stdout.splitlines()
                if b"n"+os.getcwdb() in cwd:wait_for_exit(prior)
        for f in self.dir.glob("*.kimi"):
            if (f.is_fifo() or f.is_socket()) and f.stem.isdigit():
                try:os.kill(int(f.stem),0)
                except ProcessLookupError:f.unlink()
        for f in self.dir.glob("op-*"):f.unlink(missing_ok=True)
        token=secrets.token_hex(16)
        pid=os.getpid()
        self.env.update(KIMINAI_RUN=token)
        write(self.stamp,json.dumps({"pid":pid,"token":token}).encode())
        rc=self.dir/"screenrc"
        write(rc,b"startup_message off\ndefscrollback 2000\nterm xterm-256color\ndefutf8 on\ndeflogin off\nvbell off\n")
        if os.fork()==0:
            # A detached Screen otherwise starts at 80x24, hiding long permission menus.
            try:
                for _ in range(60):
                    time.sleep(.1)
                    if self.socket()==str(pid)+".kimi":
                        self.command(token,"width","180","90")
                        break
            finally:os._exit(0)
        os.execve(SCREEN,[SCREEN,"-U","-c",str(rc),"-D","-m","-S","kimi","/usr/bin/python3","-B",os.path.abspath(__file__),"supervise",str(self.data)],self.env)
    def socket(self):
        inst=load(self.stamp)
        pid=inst.get("pid")
        if type(pid)!=int or pid<=1:return None
        sock=self.dir/(str(pid)+".kimi")
        if not (sock.is_fifo() or sock.is_socket()):return None
        try:os.kill(pid,0)
        except OSError:return None
        return sock.name
    def terminal(self):
        if not self.socket():return None
        inst=load(self.stamp)
        a=load(self.receipt)
        pid=a.get("pid")
        if not a.get("run") or a["run"]!=inst.get("token") or type(pid)!=int or pid<=1:return None
        try:os.kill(pid,0)
        except OSError:return None
        state="blocked" if a.get("pending") else ("idle" if a.get("state") in ("idle","done") else "working")
        return {"foreground":{"name":"agy","pid":pid},"status":{"state":state},
                "run":a["run"],"conv":a.get("conv"),"at":a["at"]}
    @contextlib.contextmanager
    def transaction(self):
        self.prepare()
        with (self.dir/"control.lock").open("a") as guard:
            fcntl.flock(guard,fcntl.LOCK_EX)
            snap=self.terminal()
            if not snap:raise Offline("主会话还没准备好")
            yield snap
    def command(self,run,*args):
        sock=self.socket()
        if not sock or load(self.stamp).get("token")!=run: raise Offline("会话已重启，请重新操作")
        r=subprocess.run([SCREEN,"-S",sock,"-p","0","-X",*args],env=self.env,
                         stdin=subprocess.DEVNULL,capture_output=True,timeout=4)
        if r.returncode:raise Offline("无法操作主会话")
    def match(self,snap):
        cur=self.terminal()
        return cur and all(cur[k]==snap[k] for k in ("run","foreground","conv"))
    def send(self,text,timeout=20,expected=None):
        if not text or any(ord(c)<32 and c not in "\n\t" for c in text):raise Offline("消息含不支持的控制字符")
        with self.transaction() as s:
            if s["status"]["state"]=="blocked":raise Offline("请先处理确认请求")
            if expected is not None and s["conv"]!=expected:raise Offline("对话已切换，消息未发送")
            slash=text.startswith("/")
            if slash and s["status"]["state"]!="idle":raise Offline("请等本轮完成")
            def cmd(*a):self.command(s["run"],*a)
            p=self.dir/("op-"+secrets.token_hex(6))
            # Screen's private paste buffer preserves UTF-8, tabs, multiline text and long messages.
            payload=text if slash else "\033[200~"+text+"\033[201~"
            write(p,payload.encode())
            start=time.time()
            try:
                cmd("readbuf",str(p))
                cmd("paste",".")
                time.sleep(0.23 if len(text)<1200 else 0.48)
            finally:
                p.unlink(missing_ok=True)
                with contextlib.suppress(Offline,subprocess.SubprocessError):cmd("readbuf","/dev/null")
            if not self.match(s) or (self.terminal() or {}).get("status",{}).get("state") not in ("idle","working"):
                raise Offline("会话已变化，请检查输入框")
            cmd("stuff","\r")
            # Model and conversation switches are also checked by the caller.
            end=time.monotonic()+min(8,timeout)
            while time.monotonic()<end:
                a=self.terminal()
                if not a or a["run"]!=s["run"]:break
                if a["at"]>=start and (slash and not text.startswith("/model ") or
                        a["status"]["state"]!="idle" or
                        text.startswith("/model ") and a["conv"] and load(self.receipt).get("model")==text[7:]):
                    return
                time.sleep(.09)
            raise Offline("未收到投递回执，请先核对聊天，避免重复发送")
    def read_menu(self,snap):
        p=self.dir/("op-"+secrets.token_hex(6))
        try:
            self.command(snap["run"],"hardcopy",str(p))
            for _ in range(24):
                time.sleep(.025)
                if p.exists() and p.stat().st_size:break
            # macOS Screen hardcopy writes low bytes of wide glyphs. Only ASCII controls
            # from the last native prompt are considered. Chat content comes from AGY.
            content=p.read_bytes().replace(b"\0",b"").decode("ascii","replace").rstrip()
            return content
        finally:p.unlink(missing_ok=True)
    def decide(self,allow,dialog,verify):
        with self.transaction() as s:
            if s["status"]["state"]!="blocked":raise Offline("确认请求已经结束")
            screen=self.read_menu(s)
            options=menu(screen,dialog)
            key=options[0 if allow else 1]
            if not key or not verify() or not self.match(s) or (self.terminal() or {}).get("status",{}).get("state")!="blocked":
                raise Offline("确认请求已变化或无法识别，请在电脑上核对")
            if menu(self.read_menu(s),dialog)!=options:raise Offline("确认选项已变化")
            self.command(s["run"],"stuff",key)
    def interrupt(self):
        with self.transaction() as s:
            if s["status"]["state"]!="idle":self.command(s["run"],"stuff","\033")
    def attach(self):
        sock=self.socket()
        if not sock:raise Offline("没有运行中的会话")
        os.execve(SCREEN,[SCREEN,"-U","-x",sock],self.env)

def menu(screen,dialog):
    # Anchor at the last list. A quoted list in chat must not be interpreted as a prompt.
    first=list(re.finditer(r"(?m)^[ \t>]*1\. [Yy]es\b",screen))
    if not first:return None,None
    tail=screen[first[-1].start():]
    if len(tail)>3000 or not re.search(r"(?i)\bnavigate\b|\besc (?:to )?cancel\b",tail):return None,None
    opts=re.findall(r"(?m)^[ \t>]*(\d)\. (.*)$",tail)
    if [int(n) for n,_ in opts]!=list(range(1,len(opts)+1)):return None,None
    yes,no=dialog(tail)
    if yes!="1" or not no or (no not in {n for n,_ in opts}) or re.search(r"(?i)allow all|always|remember|session|persist|conversation|don't ask",opts[0][1]):return None,None
    return yes,no


def wait_for_exit(pid):
    if type(pid)!=int or pid<=1:return
    for _ in range(140):
        try:os.kill(pid,0)
        except ProcessLookupError:return
        time.sleep(.1)
    raise Offline("旧会话仍在释放记录，请稍后再试")

def supervise(data):
    # On macOS Screen can leave login(1) and AGY alive after the terminal closes.
    # Only supervise our own child. Never signal a PID read from disk.
    session=Session(data)
    token=os.environ["KIMINAI_RUN"]
    closing=False
    def finish(*args):
        nonlocal closing
        closing=True
    for sig in (signal.SIGTERM,signal.SIGHUP):signal.signal(sig,finish)
    signal.signal(signal.SIGINT,lambda *args:None)
    p=subprocess.Popen(["/bin/zsh","./start.sh"])
    try:
        while not closing and session.socket() and load(session.stamp).get("token")==token:
            try:return p.wait(timeout=.4)
            except subprocess.TimeoutExpired:pass
    finally:
        if p.poll() is None:
            p.terminate()
            try:p.wait(timeout=9)
            except subprocess.TimeoutExpired:p.kill();p.wait()

if __name__=="__main__" and sys.argv[1:2]==["supervise"]:
    sys.exit(supervise(sys.argv[2]))
