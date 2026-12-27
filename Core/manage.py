#!/usr/bin/python3
"""Desktop bridge. A host is either this Mac or a user-configured OpenSSH alias."""
import argparse, io, ipaddress, json, os, re, shlex, subprocess, sys, tarfile, urllib.request, urllib.error
from pathlib import Path
import setup, corectl as ctl, runtime as rt
HOME, HERE = Path.home(),Path(__file__).resolve().parent
CLIENT = HOME/"Library/Application Support/基米奈"
PREFS = CLIENT/"host-config.json"
SSH=["/usr/bin/ssh","-T","-o","BatchMode=yes","-o","ConnectTimeout=8","-o","ServerAliveInterval=5","-o","ServerAliveCountMax=2"]
REMOTE=r'''
import os,sys,json,subprocess
from pathlib import Path
base=Path.home()/"Library/Application Support/KiminaiCore"
if not (base/"profile.json").is_file():sys.exit("这台 Mac 尚未配置服务")
profile=json.loads((base/"profile.json").read_bytes())
folder=Path(profile["service"])
if profile.get("kind")=="standalone":
    command=folder/"setup.py"
    if not command.is_file():sys.exit("服务已卸载，请先安装")
else:
    if sys.argv[1] not in ("pair","status","start"):sys.exit("自定义部署已受保护")
    command=folder/"corectl.py"
os.execv("/usr/bin/python3",["python3","-B",str(command),*sys.argv[1:]])
'''
STAGE='''set -eu
umask 077
d=$(/usr/bin/mktemp -d /tmp/kiminai.XXXXXXXX)
trap 'rm -rf "$d"' EXIT
/usr/bin/tar -xf - -C "$d"
/usr/bin/python3 -B "$d/setup.py" '''
def call(argv,data=b""):
    run=subprocess.run(argv,input=data,capture_output=True,timeout=115)
    if run.returncode:
        if run.returncode==255:raise rt.Offline("无法连接。请先在终端用 SSH 登录目标 Mac，并配置免交互登录。")
        err=run.stderr.decode(errors="replace").strip().splitlines()
        raise rt.Offline(err[-1][:220] if err else "操作没有完成")
    return json.loads(run.stdout.decode().strip() or '"已启动"')

def execute(host,args):
    if not host:return call([ctl.PY,"-B",str(HERE/"setup.py"),*args])
    if args[0]!="install":return call([*SSH,host,"/usr/bin/python3 -B - "+shlex.join(args)],REMOTE.encode())
    data=io.BytesIO()
    with tarfile.open(fileobj=data,mode="w") as archive:
        for name in [*setup.check(HERE),"manifest.json"]:archive.add(HERE/name,arcname=name,recursive=False)
    return call([*SSH,host,STAGE+shlex.join(args)],data.getvalue())

def link(d,local):
    url=d["url"]
    if not re.fullmatch(r"http://[0-9.]+:\d{1,5}",url):raise ValueError("地址格式不正确")
    host=url[7:]
    ip=ipaddress.ip_address(host.split(":")[0])
    if (str(ip)!="127.0.0.1" if local else ip not in ipaddress.ip_network("100.64.0.0/10")):
        raise rt.Offline("请核对 Tailscale 地址")
    req=urllib.request.Request(url+"/v1/pair",json.dumps(dict(code=d["code"],name="Mac 桌面版",local=local)).encode(),
                               headers={"Content-Type":"application/json"})
    class Direct(urllib.request.HTTPRedirectHandler):
        def redirect_request(self,*a):return None
    with urllib.request.build_opener(urllib.request.ProxyHandler({}),Direct()).open(req,timeout=8) as res:
        key=json.load(res)["key"]
    if not key:raise rt.Offline("未收到配对凭据")
    previous=rt.load(CLIENT/"mini.json")
    if previous.get("key") and previous.get("host")!=host:
        rt.write(CLIENT/"previous-link.json",json.dumps(previous).encode())
    rt.write(CLIENT/"mini.json",json.dumps(dict(host=host,key=key)).encode())

def terminal(host,action):
    command={"agy":"agy","claude":"claude","attach":r'''/usr/bin/python3 -B -c 'import json,os,pathlib; d=json.loads((pathlib.Path.home()/"Library/Application Support/KiminaiCore/profile.json").read_bytes()); os.execv("/usr/bin/python3",["python3","-B",d["service"]+"/corectl.py","attach"])' '''}[action]
    command='export PATH="$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"; '+command
    if host:command=shlex.join(["/usr/bin/ssh","-t",host,command])
    script='on run argv\n tell application "Terminal"\n activate\n do script (item 1 of argv)\n end tell\nend run'
    subprocess.run(["/usr/bin/osascript","-e",script,command],check=True,capture_output=True)

def main():
    os.umask(0o077)
    p=argparse.ArgumentParser()
    p.add_argument("op",choices="status install pair connect claim start stop uninstall agy claude attach".split())
    p.add_argument("--host",default="")
    p.add_argument("--model",choices=("neon","helium"),default="neon")
    p.add_argument("--claude",choices=("sonnet","opus","haiku"),default="sonnet")
    p.add_argument("--network",action="store_true")
    a=p.parse_args()
    CLIENT.mkdir(parents=True,exist_ok=True)
    cfg=rt.load(PREFS)
    host=cfg.get("host","") if a.op=="claim" else a.host.strip()
    if host and not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.@-]{0,125}",host):raise ValueError("请使用 SSH 别名或 用户名@主机")
    if a.op in ("agy","claude","attach"):
        terminal(host,a.op)
        return "已打开终端。完成登录后可关闭登录窗口。" if a.op!="attach" else "先按 Ctrl-A 再按 D 可离开终端，助理继续运行。"
    if a.op=="claim":
        print(json.dumps(execute(host,["pair" if host else "local"])))
        return
    if a.op=="connect":
        link(execute(host,["pair" if host else "local"]),not host)
        result="已连接。返回聊天窗口即可使用。"
    elif a.op=="pair":
        d=execute(host,["pair"])
        c=d["code"]
        return d["url"]+"\n配对码  "+c[:4]+" "+c[4:]+"     ·     10 分钟内有效，仅限一次"
    else:
        args=[a.op]
        if a.op=="install":args+=["--model",a.model,"--claude",a.claude]+(["--network"] if host or a.network else [])
        result=execute(host,args)
        if isinstance(result,dict):return "自定义部署 · "+str(result.get("agent"))+" · "+("接口在线" if result.get("api") else "未启动")
    if a.op in ("connect","install"):
        rt.write(PREFS,json.dumps(dict(host=host,model=a.model,claude=a.claude,network=bool(host or a.network))).encode())
    return result
if __name__=="__main__":
    try:
        result=main()
        if result:print(result)
    except (rt.Offline,OSError,subprocess.SubprocessError,ValueError,KeyError) as e:sys.exit(str(e))
