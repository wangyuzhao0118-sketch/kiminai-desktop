#!/usr/bin/env python3
"""基米奈桌面版与手机版的本机服务。连接独立的 AGY 会话：读它的对话记录，替你打字、按“允许/拒绝”。
- 仅在本机和可选的 Tailscale 地址开放。配对成功后使用设备密钥。
- 放在 AGY 的项目文件夹外面：AGY 的沙盒改不了这里，也连不上这里，所以它不能替你按允许。
用法：server.py [--port 端口] [--local 只在本机开放]   配对码由 setup.py pair 生成。"""
import argparse, atexit, fcntl, gzip, hashlib, hmac, ipaddress, json, mimetypes, os, re, secrets, shutil, socket, subprocess, sys, threading, time, unicodedata
from datetime import datetime, timezone
from types import SimpleNamespace
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, quote, urlsplit
sys.dont_write_bytecode = True
HOME = os.path.expanduser("~"); HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.environ["KIMINAI_ROOT"]; AGY = HOME + "/.gemini/antigravity-cli"
DATA = os.environ.get("KIMINAI_DATA", HOME + "/Library/Application Support/KiminaiCore/data")
OUT, INBOX = ROOT + "/成品", ROOT + "/收件箱/手机"
MAX_FILE, MAX_TEXT, MARK = 100 * 1024 * 1024, 8000, "[手机附件]"
sys.path.insert(0, HERE)
import tasks, routing, background, runtime
SESSION = runtime.Session(DATA)
import days, todo, recall, peer, coach
from recall import memory
import claude
COMPACT = "/compact 保留用户最新要求、任务档案编号、尚未解决的问题和文件。重新读记忆/长期记忆.md，调用 recall 的 lookup 恢复当前进度，然后只回“好”。"  # 空闲时自己压缩用的话，手机上不显示
ap = argparse.ArgumentParser(); ap.add_argument("--port", type=int, default=8790); ap.add_argument("--local", action="store_true")
ARG = ap.parse_args()
class Oops(Exception):
    def __init__(s, text, code=400): super().__init__(text); s.code = code

# ---------- 小工具 ----------
def run(*a, t=20):
    r = subprocess.run(a, capture_output=True, text=True, timeout=t, stdin=subprocess.DEVNULL); return r.returncode, r.stdout, r.stderr
def load(name, default):
    try:
        with open(f"{DATA}/{name}", encoding="utf-8") as f: return json.load(f)
    except (OSError, ValueError): return default
def save(name, value):
    p = f"{DATA}/{name}"; t = f"{p}.{secrets.token_hex(4)}"
    with open(t, "w", encoding="utf-8") as f: json.dump(value, f, ensure_ascii=False, indent=1)
    os.replace(t, p)
LOCK = threading.RLock()
def log(*a):
    with open(DATA + "/log.txt", "a", encoding="utf-8") as f: print(time.strftime("%Y-%m-%d %H:%M:%S"), *a, file=f)
def inside(path, base):
    r = os.path.realpath(path); b = os.path.realpath(base); return r if r.startswith(b + "/") else None

# ---------- 对话记录 ----------
def unquote(v):  # 工具参数里的文字又包了一层 JSON
    if isinstance(v, str):
        try: return json.loads(v)
        except ValueError: return v
    return v
def host(u): return (urlsplit(str(u)).hostname or str(u))[:60]
def step(name, args):
    """一次工具调用用一句话说；返回 None 表示不用给用户看（读写自己的记忆）"""
    a = {k: unquote(v) for k, v in (args or {}).items()}
    if name == "call_mcp_tool":
        srv, tool = a.get("ServerName"), a.get("ToolName"); g = a.get("Arguments"); g = g if isinstance(g, dict) else {}
        if srv == "ego": return {"open": "打开 " + host(g.get("url", "网页")), "read": "看网页", "click": "点开一处内容", "fill": "填写内容", "select": "选了一项", "search": "搜索“%s”" % str(g.get("text", ""))[:40],
            "click_confirm": "点“%s”" % str(g.get("text", ""))[:40], "hand_off": "把浏览器交给你处理", "resume": "接着操作浏览器", "finish": "关掉用完的网页"}.get(tool, "用浏览器")
        if srv in ("recall","memory"): return None
        if srv == "teams-app": return "看 Teams"
        if srv == "tasks": return {"remind": "记下提醒", "schedule": "安排定时任务", "list": "看有哪些安排"}.get(tool, "改安排")
        if srv == "voice": return "念给你听" if tool == "speak" else "停止说话"
        return "用工具 %s" % tool
    p = str(a.get("Path") or a.get("AbsolutePath") or a.get("TargetFile") or a.get("FilePath") or "")
    if "/记忆/" in p: return None
    f = os.path.basename(p.rstrip("/"))
    return {"read_file": "看 " + (f or "文件"), "write_file": "写 " + (f or "文件"), "edit_file": "改 " + (f or "文件"), "run_command": "运行一个命令", "search_web": "搜索“%s”" % str(a.get("query") or a.get("Query") or "网页")[:40], "update_steps": None, "finish": None}.get(name, "用工具 " + name)
def when(s):
    try: return datetime.strptime(s, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc).timestamp()
    except (TypeError, ValueError): return 0
def fileinfo(path):
    n = os.path.basename(path); k = mimetypes.guess_type(n)[0] or "application/octet-stream"
    try: q = os.stat(path); size, mt = q.st_size, int(q.st_mtime)
    except OSError: size, mt = None, 0
    return {"name": n, "path": os.path.relpath(path, ROOT), "size": size, "mtime": mt, "type": k, "image": k in ("image/png", "image/jpeg", "image/webp", "image/gif")}
def outputs():
    r = []
    for d, _, fs in os.walk(OUT):
        for f in fs:
            p = d + "/" + f
            if not f.startswith(".") and not os.path.islink(p) and os.path.isfile(p): r.append((os.path.getmtime(p), p))
    return sorted(r)
def made(): return {"items": [{**fileinfo(f), "at": t} for t, f in outputs()[::-1][:200]]}  # 两位共用
def raw(conv):
    p = f"{AGY}/brain/{conv}/.system_generated/logs/transcript_full.jsonl"
    if not os.path.exists(p): p = p.replace("_full", "")
    try:
        with open(p, encoding="utf-8") as f: lines = f.read().splitlines()
    except OSError: return []
    r = []
    for l in lines:
        try: r.append(json.loads(l))
        except ValueError: pass  # 最后一行可能还没写完
    return r
def items(rows, conv=None):
    """整理成手机上的一条条内容：me / her / steps / files"""
    out, turns, calls, quiet = [], [], [], False  # calls：还没看到结果的步骤；quiet：自动压缩的那一轮，不显示
    for d in rows:
        n, t, c = d.get("step_index", 0) * 10, when(d.get("created_at")), d.get("content") or ""
        if turns: turns[-1][2] = max(turns[-1][2], t)  # 这一轮最后一次有动静的时间
        if d.get("type") == "USER_INPUT":
            m = re.search(r"<USER_REQUEST>\n?(.*?)\n?</USER_REQUEST>", c, re.S); c = (m[1] if m else c).strip(); files = []; quiet = c == COMPACT or c.startswith("/compact 重新读一遍 记忆/长期记忆.md")
            if c.startswith("/compact"): continue
            if c.startswith(tasks.TAG): out.append({"id": n, "role": "task", "text": c[len(tasks.TAG):].strip().split("\n")[0], "at": t}); turns.append([t, len(out), t]); continue
            if MARK in c:
                c, tail = c.rsplit(MARK, 1); c = c.strip()
                files = [fileinfo(ROOT + "/" + x.strip()) for x in tail.split("：", 1)[-1].split(" | ") if x.strip().startswith("收件箱/手机/")]
            out.append({"id": n, "role": "me", "text": c, "files": files, "at": t}); turns.append([t, len(out), t])
        elif d.get("type") == "CHECKPOINT": out.append({"id": n, "role": "note", "text": "前面的聊天已整理成摘要，记录还在", "at": t})
        elif quiet: continue
        elif d.get("type") == "PLANNER_RESPONSE":
            if d.get("status") == "ERROR" and not d.get("tool_calls"): continue  # 写坏了、AGY 自己作废重来的回答，可能有几十万字
            if c.strip(): out.append({"id": n, "role": "her", "text": c.strip(), "at": t, "model": d.get("model")})
            calls = []
            for x in [step(k.get("name"), k.get("args")) for k in d.get("tool_calls") or []]:
                if x is None: calls.append(None); continue
                if not out or out[-1]["role"] != "steps": out.append({"id": n + 1, "role": "steps", "steps": [], "at": t})
                l = out[-1]["steps"]; l.append(x); calls.append((l, len(l) - 1))
        elif calls:  # 工具的结果，和上面的调用一一对应
            x = calls.pop(0)
            if x and d.get("status") == "ERROR": x[0][x[1]] += "（你拒绝了）" if "user denied" in c else "（没成功）"
    made = outputs()
    for i in range(len(turns) - 1, -1, -1):  # 这一轮里新做好的“成品”，附在这一轮最后
        t0, _, t1 = turns[i]; end = turns[i + 1][1] if i + 1 < len(turns) else len(out) + 1
        fs = [fileinfo(p) for mt, p in made if t0 - 1 <= mt < t1 + 2 and not (CLA and CLA.owns(p, mt))]  # 不把别的会话后来做的、Claude 做的文件算进来
        if fs: out.insert(end - 1, {"id": out[end - 2]["id"] + 5, "role": "files", "files": fs, "at": t0})
    for x in out:
        if x["role"] == "steps": x["steps"] = [s for j, s in enumerate(x["steps"]) if j == 0 or s != x["steps"][j - 1]]
    return peer.attach(DATA, "kimi", conv, out)

# ---------- 等你确认 ----------
def label(ref, texts):
    for t in reversed(texts):
        m = re.search(r"\[([^\[\]\n]*?)%s(?!\d)" % re.escape(ref), t)
        if m: q = re.findall(r'"([^"]+)"', m[1]); return (q[0] if q else m[1]).strip()[:40]
    return ""
def dialog(screen):
    """从屏幕上找出“只这一次”的允许和拒绝；别的选项（以后都允许之类）不给手机"""
    yes = no = None
    for n, t in re.findall(r"^[\s>❯│]*(\d)\. (.+?)\s*│?$", screen, re.M):
        if re.search(r"always|persist|remember|don't ask|session|all ", t, re.I): continue
        if yes is None and re.match(r"yes\b", t, re.I): yes = n
        if no is None and re.match(r"no\b", t, re.I): no = n
    return yes, no
def present(full, a, g, msg, texts, fills, who):
    """把一次要你点头的操作说清楚：标题、说明、一项项内容"""
    r = {"title": "要允许她这样做吗？", "note": msg or "", "fields": [], "body": ""}
    if full == "ego/click_confirm":
        r.update(title="要点“%s”吗？" % str(g.get("text", ""))[:40], note="点了可能收不回来")
        page = next((t for t in reversed(texts) if "网址：" in t), "")
        for k, n in (("标题", "网页"), ("网址", "网址")):
            m = re.search(k + "：(.+)", page)
            if m: r["fields"].append([n, m[1].strip()[:200]])
        filled = dict(fills)  # 她这一轮填进网页的内容，比如收件人、主题、正文
        for ref, v in filled.items(): r["fields"].append([label(ref, texts) or "她填的内容", v[:4000]])
    elif full == "tasks/schedule":
        r.update(title="要加这个定时任务吗？", note="以后到点她会自己做；发送、删除这类操作仍然会先问你")
        try: x = tasks.make("do", g); r["fields"] = [["名字", x["name"]], ["时间", tasks.rule(x)], ["到点做什么", x["text"]]]
        except ValueError as e: r.update(note="内容有问题：%s" % e, body=json.dumps(g, ensure_ascii=False, indent=1)[:4000])
    elif full == "ego/resume": r.update(title="你处理好了吗？", note="点允许后，%s接着操作浏览器" % who)
    elif full == "run_command": r.update(title="要运行这个命令吗？", note="", body=str(a.get("CommandLine", ""))[:4000])
    elif full in ("write_file", "edit_file"): r.update(title="要改这个文件吗？", note=str(a.get("Path", "")), body=str(a.get("Content") or a.get("ReplacementContent") or json.dumps(a, ensure_ascii=False))[:4000])
    else: r["body"] = json.dumps(g or a, ensure_ascii=False, indent=1)[:4000]
    return r
def approval(conv, rows, msg):
    i = max([k for k, d in enumerate(rows) if d.get("type") == "USER_INPUT"], default=0); turn = rows[i:]
    last = next((d for d in reversed(turn) if d.get("tool_calls")), None); texts = [d.get("content") or "" for d in turn if d.get("type") != "PLANNER_RESPONSE"]
    want = (msg or "").split(": ", 1)[-1]; call = None
    for k in reversed((last or {}).get("tool_calls") or []):
        a = {x: unquote(v) for x, v in (k.get("args") or {}).items()}; full = f'{a.get("ServerName")}/{a.get("ToolName")}' if k["name"] == "call_mcp_tool" else k["name"]
        if call is None or full == want: call = (full, a)
        if full == want: break
    full, a = call or ("", {}); g = a.get("Arguments") if isinstance(a.get("Arguments"), dict) else {}
    fills = []
    for d in turn:
        for k in d.get("tool_calls") or []:
            b = {x: unquote(v) for x, v in (k.get("args") or {}).items()}; h = b.get("Arguments")
            if b.get("ServerName") == "ego" and b.get("ToolName") in ("fill", "select") and isinstance(h, dict): fills.append((str(h.get("target")), str(h.get("text", h.get("option", "")))))
    r = present(full, a, g, msg, texts, fills, "基米奈")
    r["id"] = hashlib.sha1(json.dumps([conv, (last or {}).get("step_index"), full, a], sort_keys=True).encode()).hexdigest()[:16]
    return r

def message(text):
    """你发来的话，两位助理都先过这里"""
    text = text.replace("\r\n", "\n").strip()
    text = "".join(ch for ch in text if ch in "\n\t" or unicodedata.category(ch) != "Cc")
    if len(text) > MAX_TEXT: raise Oops(f"太长了，最多 {MAX_TEXT} 字")
    if text[:1] in ("/", "!"): raise Oops("以 / 或 ! 开头的命令只能在电脑上用")
    if MARK in text: raise Oops("消息里不能有“%s”" % MARK)
    return text

# ---------- 基米奈现在的样子 ----------
class Bot:
    def __init__(s): s.cond = threading.Condition(); s.snap = {"rev": "", "status": "off", "conv": None, "approval": None}; s.items = []; s.key = None; s.ids = (0, 0, None); s.waiting = 0
    def terminal(s):
        return SESSION.terminal()
    def conversation(s, pid):
        """AGY 打开着哪段对话，就锁着哪个 presence 文件"""
        old, t, conv = s.ids
        if old == pid and time.time() - t < 1.5: return conv
        _, o, _ = run("/usr/sbin/lsof", "-a", "-p", str(pid), "-Fn"); m = re.findall(r"/presence/([0-9a-f-]{36})\.lock", o)
        s.ids = (pid, time.time(), m[-1] if m else None); return s.ids[2]
    def look(s, fresh=False):
        with LOCK:
            if fresh: s.ids = (0, 0, None)
            t = s.terminal(); fg = (t or {}).get("foreground") or {}; st = (t or {}).get("status") or {}
            if not t or fg.get("name") != "agy": key = ("off",); conv = None; status = "off"
            else:
                conv = s.conversation(fg["pid"]); status = st.get("state") or "idle"; status = "idle" if status == "done" else status
                p = f"{AGY}/brain/{conv}/.system_generated/logs/transcript.jsonl"
                try: q = os.stat(p); mark = (q.st_size, q.st_mtime_ns)
                except OSError: mark = None
                key = (status, conv, mark, st.get("msg") if status == "blocked" else None, tuple(m for m, _ in outputs()[-1:]))
            jobs = background.view(conv)
            chat_key = key
            key = (key, tuple((j["id"], j["status"]) for j in jobs))
            if key == s.key: return s.snap
            rows = raw(conv) if conv else []; its = items(rows, conv); ok = approval(conv, rows, st.get("msg")) if status == "blocked" else None
            with s.cond:
                s.key, s.items = key, its; s.snap = {"background": jobs, "chatRev": hashlib.sha1(repr(chat_key).encode()).hexdigest()[:12], "rev": hashlib.sha1((repr(key) + repr(its[-1:])).encode()).hexdigest()[:12], "status": status, "conv": conv, "approval": ok, "title": title(conv, its)}; s.cond.notify_all()
            return s.snap
    def loop(s):
        while True:
            try: s.look()
            except Exception as e: log("查看状态出错", type(e).__name__, str(e)[:200])
            time.sleep(0.6 if s.waiting else 3)
    def sync(s, conv, since, rev, wait):
        s.look(); end = time.time() + min(wait, 28)
        with s.cond:
            s.waiting += 1
            try:
                while s.snap["rev"] == rev and time.time() < end: s.cond.wait(max(0.05, end - time.time()))
            finally: s.waiting -= 1
            d = dict(s.snap); its = s.items
        if d["rev"] == rev: return {"rev": rev, "same": True}
        d["since"] = since if conv == d["conv"] else 0; d["ev"] = EVENTS.last(); d["items"] = [x for x in its if x["id"] >= d["since"]]
        if not d["since"]: d["older"] = len(its) > PAGE_N; d["items"] = its[-PAGE_N:]
        return d
    def older(s, conv, before):
        with s.cond: its = s.items if conv == s.snap["conv"] else []
        l = [x for x in its if x["id"] < before]; return {"items": l[-PAGE_N:], "older": len(l) > PAGE_N}
    def until(s, ok, t=10):
        end = time.time() + t
        while time.time() < end:
            d = s.look(True)
            if ok(d): return d
            time.sleep(0.3)
        return None
    def need(s, *states):
        d = s.look(True)
        if d["status"] == "off": raise Oops("基米奈没在运行，先叫醒她", 409)
        if d["status"] == "blocked" and "blocked" not in states: raise Oops("她在等你确认，先允许或拒绝", 409)
        if d["status"] == "working" and "working" not in states: raise Oops("她正在忙，做完或停下后再切换", 409)
        return d
    def type(s, text, t=70):
        try: SESSION.send(text, t, s.ids[2])
        except runtime.Offline as e: raise Oops(str(e), 409) from e
    def select_model(s, mode, text, files, expected):
        d = s.need("working")
        pid, conv = s.ids[0], d["conv"]
        if expected and conv != expected: raise Oops("对话已切换，这条还没发", 409)
        active = routing.current(load("model-state.json", {}), pid, conv)
        previous = next((i.get("model") for i in reversed(s.items) if i["role"] == "her"), None)
        try: target = routing.choose(mode, text, files, previous)
        except ValueError as e: raise Oops(str(e))
        if d["status"] == "working":
            if mode == "auto" or active == target: return  # 补充内容跟随当前轮
            raise Oops("她还在回答，等结束后再重试切换模型", 409)
        if d["status"] != "idle": raise Oops("基米奈还没准备好，稍后再发", 409)
        if active == target: return
        # 调用方持有 SENDING。只向空闲的 AGY 发送固定命令，用户输入不拼到命令里。
        start = time.time()
        errors = []
        # /model 不产生新一轮，收到状态行就可继续。
        def switch():
            try: s.type("/model " + target, 20)
            except (Oops, OSError, subprocess.TimeoutExpired) as e: errors.append(e)
        sender = threading.Thread(target=switch, daemon=True)
        sender.start()
        while sender.is_alive():
            state = load("model-state.json", {})
            created = state.get("conv") if conv is None and isinstance(state, dict) else conv
            if created is not None and routing.current(state, pid, created, start) == target: break
            sender.join(0.05)
        # AGY 刚启动时还没有会话编号，第一条 /model 也可能创建空会话。
        now = s.need()
        initial = conv is None and now["conv"] is not None and not s.items
        if s.ids[0] != pid or now["status"] != "idle" or (not initial and (now["conv"] != conv or now.get("chatRev",now["rev"]) != d.get("chatRev",d["rev"]))):
            raise Oops("对话已变化，这条还没发，请确认后重试", 409)
        if routing.current(load("model-state.json", {}), pid, now["conv"], start) == target: return
        if errors and isinstance(errors[0], Oops): raise errors[0]
        raise Oops("没能确认模型切换，这条还没发，请重试", 409)
    def send(s, text, files, mode="neon", expected=None):
        text = message(text)
        paths = []
        for f in files[:10]:
            p = inside(ROOT + "/" + str(f), INBOX)
            if not p or not os.path.isfile(p): raise Oops("附件没传完整，请重新选")
            paths.append(os.path.relpath(p, os.path.realpath(ROOT)))
        if not text and not paths: raise Oops("没有内容")
        if paths: text = (text or "看看这些文件") + f"\n\n{MARK} 先打开再回答：" + " | ".join(paths)
        if RUN.return_to: raise Oops("定时任务正在独立会话里处理，回到原会话后再发", 409)
        s.select_model(mode, text, bool(paths), expected)
        s.type(text); RUN.begin("phone"); s.look()
    def decide(s, ident, allow, who):
        d = s.need("blocked", "working")
        if not d["approval"] or d["approval"]["id"] != ident: raise Oops("这个请求已经变了，请重新看一下", 409)
        try: SESSION.decide(allow, dialog, lambda: (s.look(True).get("approval") or {}).get("id") == ident)
        except runtime.Offline as e: raise Oops(str(e),409) from e
        log(who, "允许" if allow else "拒绝", d["approval"]["title"])
        if not s.until(lambda x: not x["approval"] or x["approval"]["id"] != ident, 6): raise Oops("按了但没有反应，请在电脑上看一下", 409)
    def resumable(s, conv):
        return bool(conv and conv in {c["id"] for c in talks()})
    def open(s, conv):
        d = s.need()
        if conv == d["conv"]: return
        if conv and not s.resumable(conv): raise Oops("没有这段对话", 404)
        s.type(f"/resume {conv}" if conv else "/clear", 20)
        if not s.until((lambda x: x["conv"] == conv) if conv else (lambda x: x["conv"] and x["conv"] != d["conv"])): raise Oops("没有切换成功，请在电脑上看一下", 409)
    def wake(s):
        if s.look(True)["status"] != "off": return
        runtime.wake()
        if not s.until(lambda x: x["status"] != "off", 15): raise Oops("没有叫醒，请在电脑上看一下", 409)

# ---------- 会话列表 ----------
def talks(q=""):
    r = {}
    try: lines = open(AGY + "/history.jsonl", encoding="utf-8").read().splitlines()
    except OSError: lines = []
    for l in lines:
        try: d = json.loads(l)
        except ValueError: continue
        c = d.get("conversationId")
        if d.get("workspace") != ROOT or not c or d.get("type") == "slash_command": continue
        x = r.setdefault(c, {"id": c, "first": "", "at": 0, "said": []}); t = str(d.get("display", "")).split(MARK)[0].strip()
        if t.startswith(tasks.TAG): t = "定时：" + t[len(tasks.TAG):].strip().split("\n")[0]
        x["first"] = x["first"] or t; x["at"] = d.get("timestamp", 0) / 1000; x["said"].append(t)
    names = load("titles.json", {}); out = []
    for c in r.values():
        if not os.path.exists(f"{AGY}/conversations/{c['id']}.db"): continue
        hit = next((t for t in c["said"] if q.lower() in t.lower()), None) if q else ""
        name = names.get(c["id"]) or " ".join(c["first"].split())[:40] or "新会话"
        if q and hit is None and q.lower() not in name.lower(): continue
        out.append({"id": c["id"], "title": name, "last": " ".join((hit or c["said"][-1]).split())[:80], "count": len(c["said"]), "at": c["at"]})
    return sorted(out, key=lambda c: -c["at"])
def title(conv, its): return load("titles.json", {}).get(conv) or next((("定时：" if x["role"] == "task" else "") + " ".join(x["text"].split())[:40] for x in its if x["role"] in ("me", "task") and x["text"]), "新会话")
def rename(conv, name):
    name = " ".join(str(name).split())[:40]
    if conv not in {c["id"] for c in talks()}: raise Oops("没有这段对话", 404)
    with LOCK:
        t = load("titles.json", {}); t.pop(conv, None)
        if name: t[conv] = name
        save("titles.json", t); BOT_.key = None

def stamp(conv):
    """记录变了没有"""
    for f in ("_full", ""):
        try: q = os.stat(f"{AGY}/brain/{conv}/.system_generated/logs/transcript{f}.jsonl"); return q.st_size, q.st_mtime_ns
        except OSError: pass
PAST = days.Days("kimi", talks, lambda c: items(raw(c), c), stamp, load, save, Oops)

# ---------- 记忆 ----------
MEMROOT = os.environ.get("KIMINAI_MEM", ROOT); MEM = memory.Memory(MEMROOT, AGY); PIN = "（固定）"
def entry(line):
    m = memory.ENTRY.match(line)
    if not m: return None
    t = m[2].strip(); pin = t.endswith(PIN); t = t[:-len(PIN)].strip() if pin else t; d = re.search(r"（(\d{4}-\d\d-\d\d)）$", t)
    return {"id": hashlib.sha1(line.encode()).hexdigest()[:12], "cat": m[1], "text": t[:d.start()] if d else t, "date": d[1] if d else "", "pinned": pin}
RECORDS = recall.Records(DATA)
def records(q, edit=False):
    try:
        if edit: return RECORDS.save(q, "user")
        if q.get("id"):
            entry = RECORDS.get(q["id"], log=True)
            for who in ("kimi", "claude"):
                recall.Recall(who, DATA, MEMROOT, AGY).quotes(entry["changes"])
            return entry
        return {"items": RECORDS.find(q)}
    except recall.Conflict as e: raise Oops(str(e), 409)
    except ValueError as e: raise Oops(str(e), 400)

def memories():
    diary = [{"title": b.split("\n", 1)[0].strip(), "items": [re.sub(r"长期记忆-\d{4}(\d\d)(\d\d)-(\d\d)(\d\d)\S*", r"\1-\2 \3:\4 的内容", x) for x in re.findall(r"^- (.+)$", b, re.M)]} for b in re.split(r"^## ", MEM.read(MEM.diary), flags=re.M)[1:]]
    note = f"{MEM.notes}/{time.strftime('%Y-%m-%d')}.md"
    blocked = MEM.load().get("blocked") == memory.fingerprint(MEM.read(MEM.main, memory.SKELETON))
    state = MEM.load()
    def explained(line):
        e = entry(line)
        if e:
            found = state.get("origins",{}).get(memory.fingerprint(line))
            if not found:
                found = next((v for item in reversed(diary) for v in item["items"] if e["text"] in v and ("新增" in v or "更新" in v)),None)
            e["origin"] = found or "旧记忆，未记录确切来源"
        return e
    return {"pending":len(state.get("pending",{})), "records": True, "full": blocked, "cats": list(memory.CATS), "items": [e for e in map(explained, MEM.read(MEM.main, memory.SKELETON).splitlines()) if e], "diary": diary[::-1][:30],
            "today": [l.strip() for l in MEM.read(note).splitlines() if l.strip() and not l.startswith("#")][-30:], "undo": any(re.fullmatch(r"长期记忆-.*\.md", f) for f in (os.listdir(MEM.bak) if os.path.isdir(MEM.bak) else []))}
def remember(q, dev=""):
    op = q.get("op")
    with open(MEMROOT + "/.agents/memory.lock", "w") as lk:
        try: fcntl.flock(lk, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError: raise Oops("她正在整理记忆，等一会儿再改", 409)
        if op == "undo": MEM.undo(); return memories()
        lines = MEM.read(MEM.main, memory.SKELETON).rstrip("\n").split("\n"); i = next((k for k, l in enumerate(lines) if (e := entry(l)) and e["id"] == q.get("id")), None)
        if op != "add" and i is None: raise Oops("这条已经变了，请刷新", 409)
        e = entry(lines[i]) if i is not None else {"cat": "", "text": "", "date": "", "pinned": False}; was = f"[{e['cat']}] {e['text']}"
        if op in ("add", "edit"):
            t = re.sub(r"（固定）|[<>`]", "", " ".join(str(q.get("text", "")).split())).rstrip("。"); c = q.get("cat") or e["cat"]
            if c not in memory.CATS: raise Oops("类别不对")
            if not 2 <= len(t) <= memory.MAX_TEXT: raise Oops(f"写 2 到 {memory.MAX_TEXT} 个字")
            if memory.SECRET.search(t): raise Oops("像是密码、账号或电话，不记进长期记忆")
            e.update(cat=c, text=t, date=time.strftime("%Y-%m-%d"))
        elif op in ("pin", "unpin"): e["pinned"] = op == "pin"
        elif op != "delete": raise Oops("没有这个操作")
        new = f"- [{e['cat']}] {e['text']}" + (f"（{e['date']}）" if e["date"] else "") + (PIN if e["pinned"] else "")
        if op == "delete": del lines[i]
        elif op == "add": lines += ([""] if not entry(lines[-1]) and lines[-1] else []) + [new]
        else: lines[i] = new
        body = "\n".join(lines) + "\n"
        if len(body) > memory.MAX_CHARS and op in ("add", "edit"): raise Oops("长期记忆已满，先删几条")
        if op != "delete":
            st = MEM.load()
            origins = st.setdefault("origins",{})
            prev = next((line for line in MEM.read(MEM.main).splitlines() if (row:=entry(line)) and row["id"] == q.get("id")),"")
            origins[memory.fingerprint(new)] = origins.get(memory.fingerprint(prev),"此前已保存") if op in ("pin","unpin") else "你在客户端手动修改" if op=="edit" else "你在客户端手动添加"
            MEM.write(MEM.statef,json.dumps(st,ensure_ascii=False))
        MEM.backup(); MEM.write(MEM.main, body); now = f"[{e['cat']}] {e['text']}"
        MEM.note("你在%s上改的" % ("电脑" if "桌面" in dev else "手机"), [{"add": "新增 " + now, "edit": f"更新 {was} → {now}", "delete": "删除 " + was, "pin": "固定 " + now, "unpin": "取消固定 " + now}[op]])
    return memories()

# ---------- 念给手机听 ----------

import voice
SAY_MAX = 2000
MATH = re.compile(r"(?<!`)`+[^`\r\n]+`+|https?://[^\s，。；、）)>\"'|]+|\\[\\$]|(?<!\\)\\\(((?:\\(?![()])[^\r\n`]|[^\\\r\n`]){1,2000})\\\)|(?<![\\$])\$\$(?!\$)((?:\\[^\r\n`]|[^$\\\r\n`]){1,2000})\$\$(?!\$)|(?<![\\$])\$(?![\s$])((?:\\[^\r\n`]|[^$\\\r\n`]){1,2000})(?<!\s)\$(?![A-Za-z0-9$])")
CARD = re.compile(r"(选项|清单|图表|资料卡|函数|草稿|时间|日程|多选|流程|分支|学习)(?:[\s:：]+(.*))?")
SIGNS = {"times": "乘", "cdot": "乘", "div": "除以", "pm": "正负", "le": "小于等于", "leq": "小于等于", "ge": "大于等于", "geq": "大于等于", "ne": "不等于", "neq": "不等于", "approx": "约等于", "to": "趋向", "infty": "无穷", "partial": "偏", "alpha": "α", "beta": "β", "gamma": "γ", "delta": "δ", "Delta": "Δ", "epsilon": "ε", "theta": "θ", "lambda": "λ", "mu": "μ", "pi": "π", "rho": "ρ", "sigma": "σ", "tau": "τ", "phi": "φ", "omega": "ω", "left": "", "right": "", "quad": " ", "in": "属于"}
def math_words(s, display=False):
    s = s.strip()
    if len(s) > 2000: return "公式看屏幕。" if display else "屏幕上这条公式"
    def power(m):
        a = m[1] or m[2]
        return " 上标 T" if a == "T" else " 的 %s 次方" % a if a else ""
    for _ in range(4):
        s = re.sub(r"\\(?:text|mathrm|mathbf|operatorname|hat|bar|vec|mathbb)\{([^{}]*)\}", r"\1", s); s = re.sub(r"\\sqrt\{([^{}]*)\}", r"根号 \1 ", s)
        s = re.sub(r"\\[dt]?frac\{([^{}]*)\}\{([^{}]*)\}", r" \2 分之 \1 ", s); s = re.sub(r"_\{([^{}]*)\}|_(\w)", lambda k: " " + (k[1] or k[2] or ""), s)
        s = re.sub(r"\^(?:\{2\}|2(?!\d))", " 平方", s); s = re.sub(r"\^\{([^{}]*)\}|\^(\w)", power, s)
    s = re.sub(r"\\([A-Za-z]+)", lambda k: " %s " % SIGNS[k[1]] if k[1] in SIGNS else k[0], s).replace("=", " 等于 ").replace("+", " 加 "); s = re.sub(r"(^|等于|正负|[(,])\s*-\s*", r"\1 负 ", s); s = re.sub(r"\s*-\s*", " 减 ", s).replace("<", " 小于 ").replace(">", " 大于 ").replace("/", " 除以 "); s = re.sub(r"\\[,;: !]", " ", s); s = re.sub(r"\s+", " ", s).strip()
    return s if len(s) <= 40 and not re.search(r"[\\{}&]", s) else "公式看屏幕。" if display else "屏幕上这条公式"
def inline_math(t):
    def one(m):
        s = next((g for g in m.groups() if g), None)
        return math_words(s, m[2] is not None) if s is not None else "$" if m[0] == r"\$" else m[0]
    return MATH.sub(one, t)
def fences(t):
    lines = t.splitlines(keepends=True); i = start = 0
    while i < len(lines):
        h = lines[i].strip()
        if not h.startswith(("```", "~~~")): i += 1; continue
        if start < i: yield None, "", "".join(lines[start:i])
        marker = h[:len(h) - len(h.lstrip(h[0]))]; j = i + 1
        while j < len(lines) and not lines[j].strip().startswith(marker): j += 1
        yield h.strip("`~ "), "".join(lines[i + 1:j]), "".join(lines[i:j + 1]); i = start = j + 1
    if start < len(lines): yield None, "", "".join(lines[start:])
def fields(t, separators, first=False):
    out = []; at = 0; spans = iter(MATH.finditer(t)); span = next(spans, None)
    for m in separators.finditer(t):
        while span and span.end() <= m.start(): span = next(spans, None)
        if span and span.start() <= m.start(): continue
        if m.start() and t[m.start()-1] == "\\": continue
        out.append(t[at:m.start()]); at = m.end()
        if first: break
    return out + [t[at:]]
PIPES = re.compile(r"[|｜]")
TABLE_PIPE = re.compile(r"\|")
ARROWS = re.compile(r"->|→")
def prose_math(t, tables=False):
    def close(s, end):
        i = 0
        while i < len(s):
            if s.startswith(end, i): return i
            i += 2 if s[i] == "\\" else 1
        return -1
    lines = t.splitlines(keepends=True); out = []; i = 0
    while i < len(lines):
        line = lines[i]; q = line.strip(); i += 1; body = None
        if q.startswith(("$$", r"\[")):
            end = "$$" if q.startswith("$$") else r"\]"
            z = close(q[2:], end)
            if z == len(q) - 4 and z >= 0: body = q[2:-2]
            elif z < 0:
                for j in range(i, min(i + 60, len(lines))):
                    tail = lines[j].strip()
                    if tail.startswith(r"\[") or tail.startswith("$$") and (end != "$$" or tail != "$$"): break
                    z = close(tail, end)
                    if z >= 0:
                        if z + 2 == len(tail): body = "\n".join([q[2:], *lines[i:j], tail[:z]]); line = lines[j]; i = j + 1
                        break
        if body is not None: out.append(math_words(body, True) + ("\n" if line.endswith("\n") else ""))
        elif tables and q.startswith("|"): out.append("，".join(inline_math(c.strip()).replace(r"\|", "|") for c in fields(q.strip("|"), TABLE_PIPE) if c.strip()) + ("\n" if line.endswith("\n") else ""))
        else: out.append(inline_math(line))
    return "".join(out)
def mathless(t):
    """念和通知用：短公式换成能念的话，长的不念"""
    return "".join(prose_math(raw) if info is None else raw for info, _, raw in fences(t))
LEAD = re.compile(r"^(?:[-*+•]|\d+[.、)])\s+")
def branch_words(rows):
    def plain(t):
        def strip(s): return s.replace("**", "").replace("`", "")
        parts = []; at = 0
        for m in MATH.finditer(t):
            if any(m.groups()): parts.extend((strip(t[at:m.start()]), m[0])); at = m.end()
        return ("".join(parts) + strip(t[at:])).strip()
    def name(t):
        return "".join(t.split()).rstrip("？?。")
    nodes = {}; q = ""
    for row in rows:
        if len(row) > 1 and row[0] in "-*•" and not row.startswith("**"):
            t = row[1:].strip(); p = fields(t.strip("|｜").strip(), PIPES, True)
            if len(p) < 2 or not p[1].strip(): p = fields(t, ARROWS, True)
            if not q or len(p) < 2: return ""
            a, b = map(plain, p)
            if not a or not b or len(a) > 40 or len(b) > 400 or a in nodes[q][1] or len(nodes[q][1]) == 4: return ""
            nodes[q][1][a] = b
        else:
            title = plain(LEAD.sub("", row).strip("|｜ ")); q = name(title)
            if not q or q in nodes or len(nodes) == 9: return ""
            nodes[q] = title, {}
    if not nodes or any(len(choices) < 2 for _, choices in nodes.values()): return ""
    seen = set()
    def go(q, active):
        if q in active: return False
        if q in seen: return True
        seen.add(q)
        return all(go(name(to), active | {q}) if name(to) in nodes else to[-1] not in "?？" for to in nodes[q][1].values())
    root = next(iter(nodes)); title, choices = nodes[root]
    if not go(root, set()) or len(seen) != len(nodes): return ""
    return "先看：%s%s。" % (inline_math(title), "，还是".join(map(inline_math, choices)))
def cardless(t, *, speech=False):
    """念和通知用：把卡片换成一句话。图表、资料卡、函数、流程、学习和时间前面都有结论，直接去掉；草稿不念内容"""
    def one(kind, body):
        rows = [x.strip() for x in body.splitlines() if x.strip()]
        if not rows: return ""
        if kind == "选项": l = list(map(inline_math, labels(rows))); return "可以选：%s。" % "，或者".join(l)
        if kind == "多选": l = [inline_math(re.sub(r"^\[[ xX]\]\s*", "", x)) for x in labels(rows)]; return "可以挑几个：%s。" % "；".join(l)
        if kind == "分支": return branch_words(rows)
        if kind == "日程": return "有一份日程建议，确认后才会加入提醒。"
        if kind == "草稿": return "草稿写好了，可以直接改。"
        if kind == "清单": l = [inline_math(re.sub(r"^\[ \]\s*", "", x)) for x in labels(rows) if not re.match(r"\[[xX]\]", x)]; return "还没做的有：%s。" % "；".join(l) if l else "都做完了。"
        return ""
    def labels(rows):
        return [fields(LEAD.sub("", x).strip("|｜ "), PIPES, True)[0].strip() for x in rows]
    out = []
    for info, body, raw in fences(t):
        if info is None: out.append(prose_math(raw, speech)); continue
        m = CARD.fullmatch(info)
        if m: out.append(one(m[1], body) + ("\n" if raw.endswith("\n") else ""))
        elif info.lower() in ("latex", "math", "tex") and body.strip(): out.append(math_words(body, True) + ("\n" if raw.endswith("\n") else ""))
        else: out.append("\n" if speech else raw)
    return "".join(out).strip()
def spoken(t):
    """把一条回复变成适合念的话：去掉代码、网址、表格线和标记"""
    t = cardless(t, speech=True); t = re.sub(r"!\[[^\[\]\r\n]*\]\([^)\r\n]*\)", "", t); t = re.sub(r"\[([^\[\]\r\n]*)\]\([^)\r\n]*\)", r"\1", t); t = re.sub(r"https?://[^\s，。；、）)」”]+", "", t); out = []
    for l in t.split("\n"):
        l = l.strip()
        if re.fullmatch(r"[|，\s:\-—_*=]*", l): continue
        l = re.sub(r"^(#{1,6}|>|[-*+•])\s+", "", l); l = re.sub(r"^(\d+)[.)]\s+", r"\1，", l); l = re.sub(r"[*`#~～]|(?<!\w)_|_(?!\w)", "", l).replace("→", "，").replace("_", " ")
        l = "".join(c for c in l if c in "°℃" or unicodedata.category(c) not in ("So", "Sk", "Cn", "Co", "Cf", "Mn")).strip()
        if re.search(r"\w", l): out.append(l)
    t = "\n".join(out)
    if len(t) > SAY_MAX: t = re.sub(r"[^。！？!?\n]*$", "", t[:SAY_MAX]) or t[:SAY_MAX]; t += "\n后面还有，请看文字。"
    return t
def say(h, conv, ident, bot):
    it = next((x for x in (bot.items if conv == bot.snap["conv"] else []) if x["id"] == ident and x["role"] == "her"), None)
    if not it: raise Oops("找不到这条消息，等一下再试", 404)
    t = spoken(it["text"])
    if not t: raise Oops("这条没有可以念的文字", 409)
    g = voice.stream(t, "claude" if bot is CLA else "")
    try:
        try: rate = next(g)
        except (OSError, StopIteration) as e: log("念不了", str(e)[:120]); raise Oops("现在念不了，等一下再试", 503)
        h.send_response(200); h.send_header("Content-Type", "application/octet-stream"); h.send_header("X-Rate", str(rate)); h.send_header("Transfer-Encoding", "chunked"); h.end_headers()
        try:
            for d in g:
                if d: h.wfile.write(b"%x\r\n" % len(d) + d + b"\r\n")
            h.wfile.write(b"0\r\n\r\n")
        except OSError: h.close_connection = True  # 手机停了，或没合成完：不写结尾，手机知道不完整
    finally: g.close()

# ---------- 主动通知 ----------
PAGE_N = 120
class Events:
    """给手机的通知，按编号排好；手机断线后回来会接着取"""
    def __init__(s): s.cond = threading.Condition(); d = load("events.json", {}); s.n = d.get("n", 0); s.items = d.get("items", []); s.memo = d.get("memo", {})
    def last(s): return s.n
    def put(s): save("events.json", {"n": s.n, "items": s.items, "memo": s.memo})
    def add(s, kind, title, text="", key="", who="", practice=""):
        with s.cond:
            s.n += 1; s.items = (s.items + [{"id": s.n, "kind": kind, "title": title, "text": text[:400], "key": key or "e:%d" % s.n, "who": who, "at": int(time.time()), **({"practice":practice} if practice else {})}])[-100:]; s.put(); s.cond.notify_all()
    def alarms(s):
        """接下来 8 天的提醒，手机自己也定好闹钟，断网也会响"""
        now = time.time(); out = []
        for t in tasks.load()["items"]:
            n = t["next"]
            for _ in range(8):
                if t["kind"] != "remind" or t["paused"] or n is None or n > now + 8 * 86400: break
                if n > now: out.append({"key": "r:%s:%d" % (t["id"], n), "at": n, "text": t["text"], **({"practice":t["practice"]} if t.get("practice") else {})})
                n = tasks.after(t, n)
        return sorted(out, key=lambda a: a["at"])[:40]
    def wait(s, after, rev, wait):
        end = time.time() + min(wait, 600)
        while True:
            a = s.alarms(); h = hashlib.sha1(json.dumps(a).encode()).hexdigest()[:12]
            with s.cond:
                l = [e for e in s.items if e["id"] > after] if after >= 0 else []; left = end - time.time()
                if l or h != rev or left <= 0 or after > s.n: return {"last": s.n, "items": l, "rev": h, "alarms": a}
                s.cond.wait(min(left, 20))
IDLE_COMPACT, BIG, GAP, DAILY = int(os.environ.get("KIMINAI_IDLE", 1200)), tasks.BIG, 3 * 3600, 12
POOL = None

class Runner:
    """到点提醒、到点让她做事、做完或要确认时通知，空闲时压缩对话"""
    def __init__(s):
        s.turn = None; s.since = (None, time.time()); s.held = 0
        s.return_to = load("task-return.json", {})
    # 只处理从旧版升级时尚未完成的恢复记录。新任务从不切换主会话。
    def restore(s):
        # 退出、叫停和进程重启都走同一条路。用户已经手动切走或发了消息就不抢回。
        if not s.return_to or s.turn or BOT_.snap["status"] != "idle": return
        with SENDING:
            d = BOT_.look(True)
            if d["status"] != "idle" or not d["conv"]: return
            if d["conv"] == s.return_to["job"]:
                last = next((x for x in reversed(BOT_.items) if x["role"] in ("task","me")), None)
                if not last or last["role"] == "task":
                    try: BOT_.open(s.return_to["back"])
                    except (Oops, OSError, subprocess.SubprocessError): EVENTS.add("fail", "没有回到原会话", "在会话列表里可以手动切回")
            save("task-return.json", {})
            s.return_to = {}
            s.since = ("idle", time.time())
    def begin(s, by, task=None):
        if s.turn is None or by == "task": s.turn = {"by": by, "task": task, "at": time.time(), "from": BOT_.items[-1]["id"] if BOT_.items else -1, "conv": BOT_.snap["conv"], "seen": False, "asked": None, "idle": None}
    def stop(s):
        t, s.turn = s.turn, None
        if t and t["task"]: tasks.result(t["task"]["id"], "你叫停了", False, time.time())
    def tick(s, now):
        d = BOT_.snap; st = d["status"]
        if st != s.since[0]: s.since = (st, now)
        if s.turn: s.follow(d, st, now)
        switched = bool(s.return_to)
        if switched:
            s.restore()
            d = BOT_.snap; st = d["status"]
        for t in tasks.load()["items"]:
            if t.get("now") or (not t["paused"] and t["next"] <= now): s.due(t, st, now)
        if POOL: POOL.tick()
        if not switched and not s.return_to: s.compact(d, st, now)
    def follow(s, d, st, now):
        t = s.turn
        if st in ("working", "blocked"): t["seen"] = True; t["idle"] = None
        a = d.get("approval")
        if st == "blocked" and a and a["id"] != t["asked"]: t["asked"] = a["id"]; EVENTS.add("ask", "基米奈在等你确认", a["title"], "a:" + a["id"])
        if st == "off" and now - t["at"] > 20: return s.end("基米奈没在运行了", False, now)
        if st != "idle": return
        if t["task"] and d["conv"] != t["conv"]: return s.end("定时会话被切换，未确认结果", False, now)
        said = [x["text"] for x in BOT_.items if x["role"] == "her" and x["id"] > (t["from"] if d["conv"] == t["conv"] else -1)]
        if not (t["seen"] or said): return s.end("没有开始做", False, now) if now - t["at"] > 60 else None
        t["idle"] = t["idle"] or now
        if now - t["idle"] >= 2: s.end(said[-1] if said else "", True, now)
    def end(s, text, ok, now):
        t, s.turn = s.turn, None; k = t["task"]; text = cardless(text) or text
        if k: tasks.result(k["id"], text, ok, now)
        EVENTS.add("done" if ok else "fail", (k["name"] + ("：做完了" if ok else "：没做成")) if k else ("基米奈做完了" if text else "基米奈停下了") if ok else "基米奈没做成", text)
    def due(s, t, st, now):
        late = now - t["next"] if not t.get("now") else 0
        if t["kind"] == "remind":
            t = tasks.take(t["id"], now)
            if t and late < 86400: EVENTS.add("remind", "提醒", t["text"] + ("（原定 %s）" % time.strftime("%H:%M", time.localtime(t["next"])) if late > 600 else ""), "" if t.get("now") else "r:%s:%d" % (t["id"], t["next"]), **({"practice":t["practice"]} if t.get("practice") else {})); tasks.result(t["id"], "提醒过了", True, now)
            return
        if late > 3 * 3600: t = tasks.take(t["id"], now); tasks.result(t["id"], "当时没空或没在运行，这次跳过了", False, now); EVENTS.add("fail", t["name"] + "：没来得及做", "这次跳过了，点开可以马上做一次"); return
        if not t.get("next"):
            tasks.result(t["id"], "缺少计划时间，未执行", False, now)
            return
        q = load("context.json", {}); low = next((v for k, v in (q.get("quota") or {}).items() if k.startswith("gemini") and v.get("remaining_fraction", 1) < 0.08 and tasks_time(v.get("reset_time")) > now), None)
        if (low or tasks.load()["runs"].get(time.strftime("%Y-%m-%d"), 0) >= DAILY) and not t.get("now"):
            if now - s.held > 6 * 3600: s.held = now; EVENTS.add("fail", t["name"] + "：先没做", "额度快用完了，恢复后再做" if low else "今天已经自动做了 %d 次，先停一停" % DAILY)
            return
        # 在同一把锁内安排下一次并写入后台队列。主会话忙、待确认或关闭均不影响后台。
        tasks.take(t["id"], now, background.schedule(now))
    def compact(s, d, st, now):
        """对话长了，又有一阵没说话：压缩成摘要，再读一遍长期记忆"""
        if st != "idle" or s.turn or now - s.since[1] < IDLE_COMPACT: return
        c = load("context.json", {}); m = EVENTS.memo.get("compact", {})
        if c.get("conv") != d["conv"] or c.get("tokens", 0) < BIG or now - m.get("at", 0) < GAP: return
        with SENDING:
            try:
                if s.turn or s.return_to or BOT_.need()["conv"] != d["conv"]: return
                BOT_.type(COMPACT); bad = ""
            except Oops as e: bad = str(e)
        with EVENTS.cond: EVENTS.memo["compact"] = {"at": int(now) - (GAP - 600 if bad else 0), "tokens": c["tokens"]}; EVENTS.put()  # 没成功就 10 分钟后再试
        log("压缩对话", c["tokens"], "没成功：" + bad if bad else "")
    def loop(s):
        while True:
            try:
                s.tick(time.time())
            except Exception as e: log("定时出错", type(e).__name__, str(e)[:200])
            time.sleep(1 if s.turn else 3)
def tasks_time(x): return when(x) if isinstance(x, str) else 0
def plans():
    d = tasks.load(); c = load("context.json", {}); q = c.get("quota") or {}
    return {"items": [tasks.view(t) for t in sorted(d["items"], key=lambda t: (t["paused"], t["next"]))], "done": [tasks.view(t) for t in d["done"]], "auto": tasks.auto(),
            "quota": [{"name": n, "left": min(100, round(q[k]["remaining_fraction"] * 100))} for k, n in (("gemini-5h", "这 5 小时"), ("gemini-weekly", "这一周")) if "remaining_fraction" in q.get(k, {})]}
def plan(d):
    op = d.get("op")
    try:
        if op == "add": tasks.add("do" if d.get("kind") == "do" else "remind", d)
        else: tasks.change(str(d.get("id")), op)
    except ValueError as e: raise Oops(str(e), 409)
    with EVENTS.cond: EVENTS.cond.notify_all()
    return plans()

# ---------- 首页 ----------
HOMEC = [0, None]
def latest():
    """放在这里的安装包是哪一版；说明和安装包对不上（正在换）就当没有"""
    try: d = json.load(open(HERE + "/kiminai.json", encoding="utf-8")); return d if d["size"] == os.path.getsize(HERE + "/kiminai.apk") else None
    except (OSError, ValueError, KeyError, TypeError): return None
TODOS = todo.Todos(os.environ.get("KIMINAI_TODO", os.path.expanduser("~/Library/Application Support/KiminaiCore/data/inbox/Teams每日待办.md")), load, save, Oops)
def activity(now=None):
    """Paired devices only. Don't copy conversation content into the other assistant's UI."""
    now = time.time() if now is None else now
    day = datetime.fromtimestamp(now).date()
    data = tasks.load()
    today = sum(not x["paused"] and x["next"] >= now and datetime.fromtimestamp(x["next"]).date()==day
                for x in data["items"])
    main = BOT_.snap
    topic, rows = coach.activity(DATA)
    for who,snap in (("kimi", main), ("claude", CLA.snap if CLA else {})):
        state = snap.get("status")
        if state not in ("working","blocked"): continue
        name = "Claude"
        if who=="kimi":
            model = routing.current(load("model-state.json",{}),BOT_.ids[0],main.get("conv"))
            name = {routing.HELIUM:"Helium",routing.NEON:"Neon"}.get(model,"基米奈")
        rows.insert(0,dict(kind=state,who=who,title=name+(" 等你确认" if state=="blocked" else " 正在回答")))
    labels = dict(teams="查阅 Teams", browser="操作浏览器", search="搜索网页", summary="整理资料")
    for job in data["jobs"]:
        if job["status"] not in background.ACTIVE: continue
        label = labels.get(job["kind"],"处理任务")
        rows.append(dict(kind="job",key=job["id"],title="Helium "+("正在" if job["status"]=="running" else "等待")+label))
    try:
        with open(MEMROOT+"/.agents/memory.lock","r") as lock:
            try: fcntl.flock(lock,fcntl.LOCK_SH|fcntl.LOCK_NB)
            except BlockingIOError: rows.append(dict(kind="memory",title="正在更新记忆"))
    except OSError: pass
    rows.sort(key=lambda r:r["kind"]!="blocked")
    return dict(today=today,topic=topic,tasks=rows)

def home():
    h = status(); t = h.get("todo") or {}
    return {**h, "todo": {**t, "items": TODOS.left(t.get("items") or [])}}
def status():
    return {"todo":{"items":[]},"mc":None,"voice":{"enabled":True}}

def host_monitor(idle):
    while True:
        runtime.write(os.path.join(DATA,"activity-core.json"),json.dumps(dict(busy=not idle(),at=time.time())).encode())
        time.sleep(1)

# ---------- 设备 ----------
def pbk(code, salt): return hashlib.pbkdf2_hmac("sha256", code.encode(), bytes.fromhex(salt), 200000).hex()
def pair(code, name, local=False):
    fn = "pair-local.json" if local else "pair.json"
    with LOCK:
        p = load(fn, None)
        if not p or time.time() > p["until"] or p.get("tries", 0) >= 5: raise Oops("配对码过期了，在电脑上重新生成一个", 403)
        if not hmac.compare_digest(pbk(re.sub(r"[^A-Z0-9]", "", str(code).upper()), p["salt"]), p["hash"]):
            p["tries"] = p.get("tries", 0) + 1; save(fn, p); raise Oops("配对码不对", 403)
        os.remove(DATA + "/" + fn); key = secrets.token_urlsafe(32); d = load("devices.json", {})
        name = " ".join(str(name).split())[:40] or "手机"; d[hashlib.sha256(key.encode()).hexdigest()] = {"name": name, "since": time.strftime("%Y-%m-%d %H:%M")}; save("devices.json", d); log("配对", name); return {"key": key}

# ---------- 文件 ----------
def clean(name):
    n = "".join(c for c in unicodedata.normalize("NFC", str(name)) if unicodedata.category(c)[0] != "C" and c not in '/\\:|"<>?*`$').strip(" .") or "文件"
    a, b = os.path.splitext(n); return a[:60].strip() + b[:12]
def upload(ident, q, h):
    if not re.fullmatch(r"[0-9a-f-]{36}", ident): raise Oops("编号不对")
    part = f"{DATA}/uploads/{ident}.part"; have = os.path.getsize(part) if os.path.exists(part) else 0
    if h.command == "GET": return {"received": have}
    size, off, n = int(q["size"]), int(q.get("offset", 0)), int(h.headers.get("Content-Length") or 0)
    if not 0 < size <= MAX_FILE: raise Oops("文件要在 100 MB 以内")
    if off != have: raise Oops(f"位置不对，已收到 {have}", 409)
    if off + n > size: raise Oops("大小不对")
    if shutil.disk_usage(ROOT).free < size + 2 * 10**9 or shutil.disk_usage(DATA).free < size + 2 * 10**9: raise Oops("运行服务的 Mac 磁盘快满了", 507)
    with open(part, "ab") as f:
        while n > 0:
            b = h.rfile.read(min(n, 65536))
            if not b: break
            f.write(b); n -= len(b)
    have = os.path.getsize(part)
    if have < size: return {"received": have}
    os.makedirs(INBOX, exist_ok=True); a, b = os.path.splitext(clean(q.get("name", "文件"))); k = 1
    with LOCK:
        while os.path.lexists(p := f"{INBOX}/{a}{'' if k == 1 else f' ({k})'}{b}"): k += 1
        shutil.move(part, p)
    os.chmod(p, 0o600); return {"received": size, "file": fileinfo(p)}
def tidy():
    for f in os.listdir(DATA + "/uploads"):
        if time.time() - os.path.getmtime(p := f"{DATA}/uploads/{f}") > 86400: os.remove(p)

PAGE = """<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>基米奈</title>
<style>body{font:17px/1.6 sans-serif;margin:0;padding:15vh 24px;background:#f6f5fb;color:#232033;text-align:center}a{display:block;margin:16px auto;max-width:320px;padding:15px;border-radius:16px;background:#6450d2;color:#fff;text-decoration:none;font-weight:600}a+a{background:#fff;color:#232033;border:1px solid #c6c1de}
@media(prefers-color-scheme:dark){body{background:#11121b;color:#eceaf5}a+a{background:#1b1d2a;color:#eceaf5;border-color:#474a63}}</style>
<h1>基米奈</h1><p>先安装，再打开 App 输入电脑上显示的配对码。</p><a href="/kiminai.apk">1. 下载安装包</a><a href="kiminai://pair?host=%s">2. 打开 App 配对</a>"""

class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"; timeout = 60; server_version = "kiminai"; sys_version = ""
    def log_message(s, *a): pass
    def reply(s, d, code=200):
        b = json.dumps(d, ensure_ascii=False).encode(); s.send_response(code); s.send_header("Content-Type", "application/json; charset=utf-8")
        if len(b) > 1500 and "gzip" in (s.headers.get("Accept-Encoding") or ""): b = gzip.compress(b, 5); s.send_header("Content-Encoding", "gzip")
        s.send_header("Content-Length", str(len(b))); s.end_headers(); s.wfile.write(b)
    def file(s, p, kind, name=None):
        size = os.path.getsize(p); a = 0; m = re.fullmatch(r"bytes=(\d+)-", s.headers.get("Range") or "")
        if m and int(m[1]) < size: a = int(m[1])
        s.send_response(206 if a else 200)
        if a: s.send_header("Content-Range", f"bytes {a}-{size - 1}/{size}")
        s.send_header("Content-Type", kind); s.send_header("Content-Length", str(size - a)); s.send_header("Accept-Ranges", "bytes"); s.send_header("X-Content-Type-Options", "nosniff")
        s.send_header("Content-Disposition", "attachment; filename*=UTF-8''" + quote(name or os.path.basename(p))); s.end_headers()
        with open(p, "rb") as f: f.seek(a); shutil.copyfileobj(f, s.wfile, 262144)
    def body(s):
        n = int(s.headers.get("Content-Length") or 0)
        if n > 200000: raise Oops("太大了", 413)
        try: d = json.loads(s.rfile.read(n) or b"{}")
        except ValueError: raise Oops("格式不对")
        if not isinstance(d, dict): raise Oops("格式不对")
        return d
    def do_GET(s): s.handle_()
    do_POST = do_PUT = do_GET
    def handle_(s):
        try:
            ip = ipaddress.ip_address(s.client_address[0])
            if not (ip.is_loopback or ip in ipaddress.ip_network("100.64.0.0/10")): raise Oops("不允许", 403)
            u = urlsplit(s.path); q = {k: v[0] for k, v in parse_qs(u.query).items()}; r = s.route(s.command, u.path, q)
            if r is not None: s.reply(r)
        except (Oops, runtime.Offline) as e: s.close_connection = True; s.reply({"error": str(e)}, getattr(e, "code", 409))
        except (BrokenPipeError, ConnectionResetError, socket.timeout): s.close_connection = True
        except Exception as e:
            log("出错", s.command, urlsplit(s.path).path, type(e).__name__, str(e)[:200]); s.close_connection = True
            try: s.reply({"error": "服务端出错了"}, 500)
            except OSError: pass
    def route(s, m, p, q):
        if (m, p) == ("GET", "/"):
            page=PAGE if os.path.isfile(HERE+"/kiminai.apk") else PAGE.replace('<a href="/kiminai.apk">1. 下载安装包</a>', '').replace("2. 打开","打开")
            b = (page % quote(re.sub(r"[^0-9A-Za-z.:-]", "", s.headers.get("Host") or ""))).encode(); s.send_response(200); s.send_header("Content-Type", "text/html; charset=utf-8"); s.send_header("Content-Length", str(len(b))); s.end_headers(); s.wfile.write(b); return
        if (m, p) == ("GET", "/kiminai.apk"):
            if not os.path.isfile(HERE + "/kiminai.apk"): raise Oops("请先安装 Android 客户端", 404)
            return s.file(HERE + "/kiminai.apk", "application/vnd.android.package-archive")
        if (m, p) == ("POST", "/v1/pair"): d = s.body(); return pair(d.get("code"), d.get("name"), s.client_address[0] == "127.0.0.1" and d.get("local") is True)
        key = (s.headers.get("Authorization") or "").removeprefix("Bearer "); dev = load("devices.json", {}).get(hashlib.sha256(key.encode()).hexdigest())
        if not dev: raise Oops("这台手机没有配对，或已经被移除", 401)
        if p.startswith("/v1/claude/"): return s.claude(m, "/" + p[11:], q, dev)
        if m == "GET":
            if p == "/v1/sync": return {**BOT_.sync(q.get("conv"), int(q.get("since", 0)), q.get("rev"), float(q.get("wait", 0))), "plans": tasks.upcoming()}
            if p == "/v1/activity": return activity()
            if p == "/v1/home": return {**home(), "app": latest(), "plans": tasks.upcoming(), "claude": CLA is not None}
            if p == "/v1/app": return {"app": latest()}
            r = PAST.get(p[3:], q)
            if r is not None: return r
            if p == "/v1/older": return BOT_.older(q.get("conv"), int(q.get("before", 0)))
            if p == "/v1/events": return EVENTS.wait(int(q.get("after", -1)), q.get("rev"), float(q.get("wait", 0)))
            if p == "/v1/tasks": return plans()
            if p == "/v1/todo": return TODOS.list()
            if p == "/v1/say": return say(s, q.get("conv"), int(q.get("id", -1)), BOT_)
            if p == "/v1/conversations": return {"items": talks(q.get("q", ""))}
            if p == "/v1/peer":
                try: return peer.original(DATA, MEMROOT, AGY, q.get("ref"))
                except ValueError as e: raise Oops(str(e), 404)
            if p == "/v1/records": return records(q)
            if p == "/v1/memory": return memories()
            if p == "/v1/files": return made()
            if p == "/v1/file":
                f = q.get("path", ""); f = inside(ROOT + "/" + f, OUT) or inside(ROOT + "/" + f, INBOX)
                if not f or not os.path.isfile(f): raise Oops("没有这个文件", 404)
                return s.file(f, mimetypes.guess_type(f)[0] or "application/octet-stream")
        if p.startswith("/v1/upload/") and m in ("GET", "PUT"): return upload(p[11:], q, s)
        if m == "POST":
            d = s.body()
            if p == "/v1/coach":
                try: return coach.handle(recall.Recall(d.get("who"),DATA,MEMROOT,AGY),d,memories)
                except ValueError as e: raise Oops(str(e),400)
                except (BlockingIOError,coach.sqlite3.Error): raise Oops("资料正在更新，请稍后再试",409)
            if p == "/v1/send":
                ident = str(d.get("id", ""))[:40]
                with SENDING:
                    if ident and ident in SENT: return {"ok": True}  # 网络断了重发，不会发两遍
                    BOT_.send(str(d.get("text", "")), d.get("files") or [], d.get("mode", "neon"), d.get("conv")); SENT.append(ident); del SENT[:-200]
                return {"ok": True}
            r = PAST.post(p[3:], d)
            if r is not None: return r
            if p == "/v1/decide": BOT_.decide(d.get("id"), d.get("allow") is True, dev["name"]); return {"ok": True}
            if p == "/v1/stop":
                with SENDING: RUN.stop(); SESSION.interrupt()
                return {"ok": True}
            if p == "/v1/wake": BOT_.wake(); return {"ok": True}
            if p == "/v1/open":
                with SENDING:
                    if RUN.return_to: raise Oops("定时任务还没结束，请先停下或稍候", 409)
                    BOT_.open(d.get("conv"))
                return {"ok": True}
            if p == "/v1/rename": rename(d.get("conv"), d.get("title", "")); return {"ok": True}
            if p == "/v1/records": return records(d, True)
            if p == "/v1/memory": return remember(d, dev["name"])
            if p == "/v1/background":
                conv = d.get("conv")
                if not conv or conv != BOT_.snap["conv"]: raise Oops("请在当前对话中提交后台任务",409)
                key = str(d.get("id") or "")
                if not re.fullmatch("[a-zA-Z0-9-]{8,64}", key): raise Oops("缺少请求编号")
                try: j = background.submit(message(str(d.get("text") or "")), conv, "ui:"+key)
                except ValueError as e: raise Oops(str(e),409)
                BOT_.look()
                return {"ok":True, "id":j["id"]}
            if p == "/v1/background/stop":
                try: POOL.cancel(str(d.get("id","")))
                except ValueError as e: raise Oops(str(e),409)
                BOT_.look()
                return {"ok":True}
            if p == "/v1/agenda":
                try: result = tasks.agenda(d, coach.topics)
                except ValueError as e: raise Oops(str(e), 400)
                if (d.get("op")=="accept" and result["state"]=="accepted") or result.get("removed"):
                    with EVENTS.cond: EVENTS.cond.notify_all()
                return result
            if p == "/v1/tasks": return plan(d)
            if p == "/v1/todo": return TODOS.tick(str(d.get("id")), d.get("on") is True)
        raise Oops("没有这个地址", 404)
    def claude(s, m, p, q, dev):
        """Claude 的聊天，和基米奈的接口一样；记忆、提醒、上传和文件下载两位共用"""
        if not CLA: raise Oops("服务端还没有装好 Claude", 404)
        if m == "GET":
            if p == "/approval": return {"approval": CLA.snap.get("approval")}
            if p == "/sync": return {**CLA.sync(q.get("conv"), int(q.get("since", 0)), q.get("rev"), float(q.get("wait", 0)), EVENTS.last()), "plans": tasks.upcoming()}
            if p == "/older": return CLA.older(q.get("conv"), int(q.get("before", 0)))
            if p == "/say": return say(s, q.get("conv"), int(q.get("id", -1)), CLA)
            if p == "/conversations": return CLA.talks(q.get("q", ""))
            r = CLA.past.get(p, q)
            if r is not None: return r
            if p == "/files": return made()
        if m == "POST":
            d = s.body(); r = CLA.past.post(p, d)
            if r is not None: return r
            if p == "/send":
                ident = str(d.get("id", ""))[:40]
                # Claude 的当前会话、去重和入队都受她自己的锁保护。AGY 换模型时不阻塞另一个窗口。
                with CLA.cond:
                    if ident and ident in CLA_SENT: return {"ok": True}
                    if d.get("conv") and d["conv"] != CLA.conv:
                        raise Oops("Claude 对话已切换，这条还没发", 409)
                    CLA.send(str(d.get("text", "")), d.get("files") or [])
                    CLA_SENT.append(ident); del CLA_SENT[:-200]
                return {"ok": True}
            if p == "/decide": CLA.decide(d.get("id"), d.get("allow") is True, dev["name"]); return {"ok": True}
            if p == "/stop": CLA.stop(); return {"ok": True}
            if p == "/open": CLA.open(d.get("conv")); return {"ok": True}
            if p == "/rename": CLA.rename(d.get("conv"), d.get("title", "")); return {"ok": True}
        raise Oops("没有这个地址", 404)
SENT, SENDING, CLA, CLA_SENT = [], threading.Lock(), None, []
def helper():
    """没装 Claude Code，或还没放好规则和权限，就当没有这位助理"""
    if not (os.path.exists(claude.BIN) and all(os.path.isfile(claude.ROOT + "/" + f) for f in ("CLAUDE.md", "settings.json", "mcp.json"))): return None
    c = claude.Claude(SimpleNamespace(Oops=Oops, step=step, present=present, fileinfo=fileinfo, inside=inside, cardless=cardless, message=message, notify=EVENTS.add, log=log, DATA=DATA, PHONE=INBOX, MARK=MARK, MEM=MEMROOT, outputs=outputs, busy=lambda: BOT_.snap["status"] in ("working", "blocked")))
    def mark(conv):
        try: q = os.stat(c.path(conv)); return q.st_size, q.st_mtime_ns
        except (OSError, TypeError): return None
    c.past = days.Days("claude", lambda: c.talks()["items"], lambda conv: c.build(c.rows_of(c.path(conv)), conv) if c.path(conv) else [], mark, load, save, Oops)
    atexit.register(c.quit); threading.Thread(target=c.loop, daemon=True).start(); return c

def serve(addr):
    said = False
    while True:
        try: ThreadingHTTPServer.daemon_threads = True; srv = ThreadingHTTPServer((addr() if callable(addr) else addr, ARG.port), H); print("开放在", srv.server_address, flush=True); srv.serve_forever()
        except OSError as e:
            if not said: print("还不能开放：", e, flush=True); said = True
            time.sleep(10)
def tailscale():
    for t in ("/usr/local/bin/tailscale", "/opt/homebrew/bin/tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale"):
        if os.path.exists(t):
            c, o, _ = run(t, "ip", "-4")
            if c == 0 and o.strip(): return o.split()[0]
    raise OSError("Tailscale 没有连上")
if __name__ == "__main__":
    os.umask(0o077); os.makedirs(DATA + "/uploads", exist_ok=True); tidy(); EVENTS = Events(); POOL = background.Pool(EVENTS.add); RUN = Runner(); BOT_ = Bot(); CLA = helper(); threading.Thread(target=RUN.loop, daemon=True).start(); threading.Thread(target=BOT_.loop, daemon=True).start()
    if os.environ.get('KIMINAI_SERVICE'):
        def idle(): return BOT_.snap["status"] in ("idle","off") and (not CLA or CLA.status=="idle") and not POOL.running
        m = memory.Memory(ROOT, AGY, DATA+"/claude")
        if not os.path.exists(m.main): m.write(m.main,memory.SKELETON)
        threading.Thread(target=memory.watch,args=(m,),daemon=True).start()
        threading.Thread(target=host_monitor,args=(idle,),daemon=True).start()
        threading.Thread(target=peer.watch,args=(idle,log),daemon=True).start()
        threading.Thread(target=coach.watch,args=(recall.Recall("kimi",DATA,MEMROOT,AGY),idle,EVENTS.add,TODOS,log),daemon=True).start()
    if not ARG.local: threading.Thread(target=serve, args=(tailscale,), daemon=True).start()
    serve("127.0.0.1")
