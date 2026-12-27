#!/usr/bin/python3
"""Per-user launch services. Programs, mutable workspaces and private data are separate."""
import argparse
import hashlib
import ipaddress
import json
import os
from pathlib import Path
import plistlib
import secrets
import shutil
import socket
import subprocess
import sys
import time

import runtime as rt

HOME = Path.home()
HERE = Path(__file__).resolve().parent
BASE = Path(os.environ.get("KIMINAI_CORE", HOME/"Library/Application Support/KiminaiCore"))
PROFILE = BASE/"profile.json"
AGENTS = HOME/"Library/LaunchAgents"
PY = "/usr/bin/python3"

def read():
    cfg = rt.load(PROFILE)
    if not cfg.get("root"): raise rt.Offline("尚未配置本机服务")
    return cfg

def plist(job):
    return AGENTS/(rt.label(job)+".plist")

def loaded(job):
    return rt.ctl("print", rt.DOMAIN+"/"+rt.label(job), check=False).returncode==0

def program(cfg, job):
    env = dict(KIMINAI_CORE=str(BASE), KIMINAI_JOB=job, KIMINAI_LABEL=rt.label("")[:-1],
               LANG="en_US.UTF-8", PATH=f"{HOME}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")
    args = [PY, "-B", str(Path(cfg["service"])/"corectl.py"), "run", job]
    return dict(Label=rt.label(job), ProgramArguments=args, EnvironmentVariables=env,
                RunAtLoad=True, KeepAlive=True, ThrottleInterval=8,
                StandardOutPath=str(BASE/(job+".log")), StandardErrorPath=str(BASE/(job+".log")),
                ProcessType="Interactive", Umask=0o077, ExitTimeOut=12)

def jobs(cfg):
    return ("agent","api")

def start(cfg):
    for job in jobs(cfg):
        if not loaded(job):
            rt.ctl("bootstrap", rt.DOMAIN, str(plist(job)))
        rt.wake(job)

def stop(cfg, remove=False):
    session=rt.Session(cfg["data"])
    current=session.terminal()
    for job in ("api","agent"):
        if loaded(job):rt.ctl("bootout",rt.DOMAIN+"/"+rt.label(job))
    # Screen creates a session of its own. Never enumerate or signal other terminals.
    if session.socket():
        try:session.command(rt.load(session.stamp)["token"],"quit")
        except rt.Offline:pass
    for _ in range(100):
        if not session.socket() and not any(loaded(j) for j in ("agent","api")):break
        time.sleep(.1)
    else:raise rt.Offline("后台尚未停止，未覆盖安装")
    if current:rt.wait_for_exit(current["foreground"]["pid"])
    if remove:
        for j in jobs(cfg):
            plist(j).unlink(missing_ok=True)

def install(cfg):
    if not Path(rt.SCREEN).is_file():raise rt.Offline("需要 macOS 的 /usr/bin/screen")
    if not Path(cfg["root"], "start.sh").is_file():raise rt.Offline("工作目录不完整")
    BASE.mkdir(mode=0o700,parents=True,exist_ok=True)
    AGENTS.mkdir(parents=True,exist_ok=True)
    for j in jobs(cfg):
        if loaded(j): raise rt.Offline("服务仍在运行，请先停止")
    rt.write(PROFILE, json.dumps(cfg,ensure_ascii=False,indent=2).encode())
    for j in jobs(cfg):
        rt.write(plist(j),plistlib.dumps(program(cfg,j)))
    start(cfg)

def run(cfg, job):
    os.environ.update(cfg.get("env",{}))
    os.chdir(cfg["service"])
    if job=="agent": rt.Session(cfg["data"]).start(cfg["root"])
    if job=="api":
        os.execv(PY,[PY,"-B","server.py","--port",str(cfg["port"])]+(["--local"] if cfg.get("local") else []))
    raise rt.Offline("未知服务")

def endpoint(cfg,local):
    host="127.0.0.1"
    if not local:
        if cfg.get("local"): raise rt.Offline("请先在设置里启用 Tailscale")
        for path in ("/opt/homebrew/bin/tailscale","/usr/local/bin/tailscale","/Applications/Tailscale.app/Contents/MacOS/Tailscale"):
            if not os.access(path,os.X_OK):continue
            r=subprocess.run([path,"ip","-4"],capture_output=True,text=True,timeout=8)
            if r.returncode==0 and r.stdout.strip():
                ip=ipaddress.ip_address(r.stdout.split()[0])
                if ip in ipaddress.ip_network("100.64.0.0/10"):
                    host=str(ip)
                    break
        if host=="127.0.0.1":raise rt.Offline("请先在两台设备上连接同一个 Tailscale 网络")
    with socket.create_connection((host,cfg["port"]),timeout=3):pass
    return "http://%s:%s"%(host,cfg["port"])

def pair(cfg,local):
    url=endpoint(cfg,local)
    code="".join(secrets.choice("ABCDEFGHJKLMNPQRSTUVWXYZ23456789") for _ in range(8))
    salt=secrets.token_bytes(16)
    data=dict(salt=salt.hex(),hash=hashlib.pbkdf2_hmac("sha256",code.encode(),salt,200000).hex(),until=time.time()+600)
    rt.write(Path(cfg["data"])/("pair-local.json" if local else "pair.json"),json.dumps(data).encode())
    return dict(url=url,code=code)

def main():
    os.umask(0o077)
    parser=argparse.ArgumentParser()
    parser.add_argument("action",choices="run start stop attach send status ready pair uninstall".split())
    parser.add_argument("arg",nargs="?")
    parser.add_argument("--local",action="store_true")
    args=parser.parse_args()
    cfg=read()
    session=rt.Session(cfg["data"])
    if args.action=="run":return run(cfg,args.arg)
    if args.action=="start":return start(cfg)
    if args.action=="attach":return session.attach()
    if args.action=="send":return session.send(args.arg)
    if args.action=="pair":print(json.dumps(pair(cfg,args.local)));return
    if args.action=="ready":return int(not session.terminal())
    if args.action in ("stop","uninstall"):
        return stop(cfg,args.action=="uninstall")
    print(json.dumps({"agent":(session.terminal() or {}).get("status",{}).get("state","off"),
                      "api":loaded("api"),"port":cfg["port"]}))

if __name__=="__main__":
    try:sys.exit(main())
    except (rt.Offline, OSError, subprocess.SubprocessError, ValueError) as e:sys.exit(str(e))
