#!/usr/bin/env python3
"""基米奈的提醒和定时任务。server.py 用它到点执行；“tasks.py mcp” 是给 AGY 用的工具。
- 提醒（remind）：到点只发一条通知，不用额度。
- 定时任务（do）：到点交给独立 Helium 队列；添加时要用户点允许（agy-settings.json 里是 ask）。
数据在手机服务的数据文件夹里，AGY 的沙箱写不到，只能通过这里的工具改。"""
import calendar, hashlib, fcntl, json, os, re, secrets, sys, time, unicodedata
from datetime import date, datetime, timedelta
DATA = os.environ.get("KIMINAI_DATA", os.path.expanduser("~/Library/Application Support/KiminaiCore/data"))
FILE = DATA + "/tasks.json"; MAX, KEEP = 50, 20
TAG = "[定时任务]"; WEEK = "一二三四五六日"; REPEAT = ("once", "daily", "weekly", "monthly")

def load():
    try:
        with open(FILE,encoding="utf-8") as f: d = json.load(f)
    except (OSError, ValueError): d = {}
    try:
        with open(DATA + "/background.json",encoding="utf-8") as f: jobs = json.load(f)
    except FileNotFoundError: jobs = []
    return {"items": d.get("items", []), "done": d.get("done", []), "runs": d.get("runs", {}), "agenda": d.get("agenda", {}), "jobs": jobs}
def persist(path, value):
    temp = path + "." + secrets.token_hex(4)
    with os.fdopen(os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, indent=1)
    os.replace(temp, path)
def edit(fn):
    """读、改、写都在同一把锁里：手机服务和 AGY 的工具是两个程序"""
    os.makedirs(DATA, mode=0o700, exist_ok=True)
    with open(DATA + "/tasks.lock", "w") as lk:
        fcntl.flock(lk, fcntl.LOCK_EX)
        d = load()
        before = json.dumps(d["jobs"])
        r = fn(d)
        # 队列不随 tasks.json 备份。先落盘再推进计划，旧版 MCP 也不会误删任务。
        jobs = d.pop("jobs")
        if before != json.dumps(jobs): persist(DATA + "/background.json",jobs)
        persist(FILE,d)
        return r

def clean(s, n, lines=False):
    s = "".join(c for c in str(s or "") if (lines and c == "\n") or unicodedata.category(c)[0] != "C").strip()
    return (s if lines else " ".join(s.split()))[:n]
def make(kind, a):
    """检查参数，返回一条任务；有问题就用中文说清楚"""
    text = clean(a.get("text"), 2000 if kind == "do" else 300, kind == "do"); name = clean(a.get("name"), 30) or clean(re.split(r"[，。；！？\n]", text)[0], 24) or clean(text, 24)
    if not text: raise ValueError("没写内容")
    if TAG in text or TAG in name or text[:1] in "/!": raise ValueError("内容不能以 / 或 ! 开头，也不能带“%s”" % TAG)
    rep = str(a.get("repeat") or "once").strip()
    if rep not in REPEAT: raise ValueError("repeat 只能是 " + "、".join(REPEAT))
    m = re.fullmatch(r"(\d{1,2}):(\d{2})", str(a.get("time", "")).strip())
    if not m or int(m[1]) > 23 or int(m[2]) > 59: raise ValueError("time 要写成 24 小时制的 HH:MM")
    t = {"id": secrets.token_hex(4), "kind": kind, "name": name, "text": text, "repeat": rep, "time": "%02d:%s" % (int(m[1]), m[2]), "date": "", "days": [], "paused": False, "created": int(time.time()), "last": None}
    if rep == "once":
        try: t["date"] = date.fromisoformat(str(a.get("date", "")).strip()).isoformat()
        except ValueError: raise ValueError("只做一次的要写 date，格式 YYYY-MM-DD")
    elif rep != "daily":
        d = a.get("days"); d = d if isinstance(d, list) else re.findall(r"\d+", str(d or "")); d = sorted({int(x) for x in d}); top = 7 if rep == "weekly" else 31
        if not d or d[0] < 1 or d[-1] > top: raise ValueError("days 要写 1 到 %d，例如 1,5" % top)
        t["days"] = d
    t["next"] = after(t, time.time())
    if t["next"] is None: raise ValueError("这个时间已经过了")
    return t
def after(t, now):
    """now 之后最近一次的时间；没有就返回 None。没有 31 日的月份，在当月最后一天做"""
    h, m = map(int, t["time"].split(":")); at = lambda d: int(datetime(d.year, d.month, d.day, h, m).timestamp())
    if t["repeat"] == "once": x = at(date.fromisoformat(t["date"])); return x if x > now else None
    d = date.fromtimestamp(now)
    for i in range(70):
        e = d + timedelta(days=i); last = calendar.monthrange(e.year, e.month)[1]
        ok = t["repeat"] == "daily" or (t["repeat"] == "weekly" and e.isoweekday() in t["days"]) or (t["repeat"] == "monthly" and e.day in {min(x, last) for x in t["days"]})
        if ok and at(e) > now: return at(e)
    return None
def rule(t):
    if t["repeat"] == "once": d = date.fromisoformat(t["date"]); return "%d月%d日 %s" % (d.month, d.day, t["time"])
    if t["repeat"] == "daily": return "每天 " + t["time"]
    if t["repeat"] == "monthly": return "每月 %s 日 %s" % ("、".join(map(str, t["days"])), t["time"])
    return ("工作日 " if t["days"] == [1, 2, 3, 4, 5] else "每天 " if len(t["days"]) == 7 else "每周%s " % "、".join(WEEK[x - 1] for x in t["days"])) + t["time"]

def add(kind, a):
    t = make(kind, a)
    def f(d):
        if len(d["items"]) >= MAX: raise ValueError("已经有 %d 条了，先删几条" % MAX)
        if any(all(x[k] == t[k] for k in ("kind", "text", "repeat", "time", "date", "days")) for x in d["items"]): raise ValueError("已经有一条一样的了")
        d["items"].append(t); return t
    return edit(f)
def change(ident, op, now=None):
    now = now or time.time()
    def f(d):
        t = next((x for x in d["items"] if x["id"] == ident), None)
        if op == "restore":
            i = next((i for i, x in enumerate(d["done"]) if x["id"] == ident), None)
            if i is None: raise ValueError("找不到这一条")
            t = d["done"].pop(i); t.pop("gone", None); t["next"] = after(t, now)
            if t["next"] is None: d["done"].insert(i, t); raise ValueError("时间已经过了，不能恢复")
            d["items"].append(t); return t
        if t is None: raise ValueError("没有编号是 %s 的任务" % ident)
        for field in ("agenda_ticket","agenda_size","agenda_source"): t.pop(field,None)
        if op == "delete": d["items"].remove(t); t["gone"] = "删除"; d["done"].insert(0, t); del d["done"][KEEP:]
        elif op == "pause": t["paused"] = True
        elif op == "resume":
            n = after(t, now)
            if n is None: raise ValueError("时间已经过了，重新加一条吧")
            t["paused"] = False; t["next"] = n
        elif op == "run": t["now"] = True; t["request"] = secrets.token_hex(8)
        else: raise ValueError("没有这个操作")
        return t
    return edit(f)
def take(ident, now, enqueue=None):
    """到点了：先排好下一次再去做，这样中途出错也不会重复做"""
    def f(d):
        t = next((x for x in d["items"] if x["id"] == ident), None)
        if not t or (not t.get("now") and (t["paused"] or t["next"] > now)): return None
        if enqueue and not enqueue(d, t): return None
        r = dict(t); early = t.pop("now", False) and t["next"] > now
        t.pop("request", None)
        if not early:
            t["next"] = after(t, now)
            if t["next"] is None: d["items"].remove(t); t["gone"] = "做过"; d["done"].insert(0, t); del d["done"][KEEP:]
        if t["kind"] == "do": k = date.fromtimestamp(now).isoformat(); d["runs"] = {k: d["runs"].get(k, 0) + 1}
        return r
    return edit(f)
def bind(ident, conv):
    """只由服务写入，不能从工具参数指定会话。"""
    def f(d):
        for t in d["items"] + d["done"]:
            if t["id"] == ident: t["conv"] = conv
    edit(f)
def result(ident, text, ok, now):
    def f(d):
        for t in d["items"] + d["done"]:
            if t["id"] == ident: t["last"] = {"at": int(now), "text": clean(text, 600, True), "ok": ok}
    edit(f)
def view(t): return {**{k: t.get(k) for k in ("id", "kind", "name", "text", "paused", "last", "next", "gone", "repeat")}, "rule": rule(t)}

def upcoming(d=None):
    items = (d or load())["items"]
    return [view(x) for x in sorted(items, key=lambda t:t["next"]) if not x["paused"]][:3]

def agenda(a, topics=None):
    """配对客户端的日程卡。提议存在回答中，确认后才把整组一次性提醒和回执一起写入。"""
    key, op = a.get("source"), a.get("op")
    if not isinstance(key,str) or not re.fullmatch(r"(?:kimi|claude):[0-9a-fA-F-]{36}:\d{1,12}(?:#\d{1,3})?",key):
        raise ValueError("请打开原对话里的日程卡")
    if op not in ("state","accept","dismiss","reopen","undo"): raise ValueError("操作不对")
    def apply(d):
        receipts = d["agenda"]
        def result():
            ids = receipts.get(key)
            if ids is None: return {"state":"pending"}
            if not ids: return {"state":"dismissed"}
            known = {t["id"]:t for t in d["items"]+d["done"]}
            return {"state":"accepted", "count":len(ids), "plans":upcoming(d),
                    "items":[view(known[i]) for i in ids if i in known]}
        # A brief, single-use receipt can undo only the newly created reminders.
        # Duplicates that were already on the calendar never belong to this batch.
        if op=="undo":
            ids=receipts.get(key)
            token=a.get("ticket")
            expired="日程已变化或撤销已过期，请到日程里查看"
            if not ids or not isinstance(token,str) or not re.fullmatch("[0-9a-f]{32}",token):
                raise ValueError(expired)
            created=[t for t in d["items"] if t.get("agenda_ticket")==token]
            if not created or len(created)!=created[0]["agenda_size"]: raise ValueError(expired)
            now=time.time()
            for t in created:
                if (t["id"] not in ids or t.get("agenda_source")!=key or not 0<=now-t["created"]<=30
                    or t["kind"]!="remind" or t["repeat"]!="once" or t["paused"] or t["last"] or t["next"]<=now
                    or t.get("now") or t.get("request") or t.get("gone")
                    or any(t["id"] in other for k,other in receipts.items() if k!=key)):
                    raise ValueError(expired)
            d["items"]=[t for t in d["items"] if t not in created]
            del receipts[key]
            return {"state":"pending","plans":upcoming(d),"removed":len(created)}
        if op=="state" or receipts.get(key): return result()
        if op=="reopen":
            receipts.pop(key,None)
            return result()
        if op=="dismiss":
            receipts[key]=[]
            return result()
        if key in receipts: return result()
        rows = a.get("items")
        if not isinstance(rows,list) or not 1 <= len(rows) <= 6: raise ValueError("请选择 1 到 6 项")
        selected, created, conflicts = [], [], []
        for i,row in enumerate(rows,1):
            try:
                if not isinstance(row,dict) or set(row)!={"when","text"}:
                    raise ValueError("只支持日期、时间和提醒内容")
                stamp, raw = row["when"], row["text"]
                if not isinstance(stamp,str) or not re.fullmatch(r"\d{4}-\d\d-\d\d \d\d:\d\d",stamp):
                    raise ValueError("请按 YYYY-MM-DD HH:MM 填写日期和时间")
                if not isinstance(raw,str) or len(raw.strip())>300: raise ValueError("提醒内容最多 300 字")
                t = make("remind",dict(date=stamp[:10],time=stamp[11:],text=raw))
                if datetime.fromtimestamp(t["next"]).strftime("%Y-%m-%d %H:%M") != stamp:
                    raise ValueError("这个本地时间不存在，请换一个时间")
                if any(x["next"]==t["next"] and x["text"]==t["text"] for x in selected):
                    raise ValueError("与另一项重复，请取消勾选或修改")
                match=None
                for x in d["items"]+created:
                    if x["next"]!=t["next"]:
                        if x["repeat"]=="once" or x["next"]>t["next"] or after(x,t["next"]-1)!=t["next"]: continue
                    if x["kind"]=="remind" and x["repeat"]=="once" and x["text"]==t["text"]:
                        if x["paused"]: raise ValueError("已有同样的停用提醒，请在「提醒和定时」里恢复")
                        match=x
                    elif not x["paused"]:
                        conflicts.append([stamp,x["name"]])
                if not match:
                    if topics:
                        lessons = topics(t["text"])
                        if lessons: t["practice"] = lessons[0]
                    created.append(t)
                selected.append(match or t)
            except ValueError as e: raise ValueError("第 %d 项，%s" % (i,e))
        if len(d["items"])+len(created)>MAX: raise ValueError("最多保存 %d 条，请减少所选项或清理旧提醒" % MAX)
        if conflicts:
            check = hashlib.sha256(json.dumps([key,rows,conflicts],ensure_ascii=False).encode()).hexdigest()
            if a.get("check")!=check:
                return {"state":"conflict","check":check,"message":"同一时刻已有安排，确认仍要加入吗？\n"+
                        "\n".join(dict.fromkeys(" · ".join(c) for c in conflicts[:5]))}
        ticket=secrets.token_hex(16) if created and a.get("undoable") is True else None
        if ticket:
            for t in created:
                t.update(agenda_ticket=ticket,agenda_size=len(created),agenda_source=key)
        d["items"].extend(created)
        receipts[key]=[t["id"] for t in selected]
        response=result()
        if ticket: response.update(ticket=ticket,created=len(created))
        return response
    return apply(load()) if op=="state" else edit(apply)


# ---------- 固定会自动做的事 ----------
BIG = int(os.environ.get("KIMINAI_BIG", 80000))
MEMORY = os.path.join(os.environ["KIMINAI_ROOT"],".agents/memory-state.json")
def auto(now=None):
    """只读展示本机服务实际运行的记忆整理和对话压缩任务。"""
    now = now or time.time(); today = date.fromtimestamp(now)
    def js(p):
        try: d = json.load(open(p, encoding="utf-8")); return d if isinstance(d, dict) else {}
        except (OSError, ValueError): return {}
    def day(s):
        try: d = date.fromisoformat(str(s))
        except ValueError: return "还没有过"
        return {0: "今天", 1: "昨天"}.get((today - d).days, "%d月%d日" % (d.month, d.day))
    def row(name, rule, state, ok=True): return {"name": name, "rule": rule, "state": state, "ok": ok}
    m, c = js(MEMORY), js(DATA + "/context.json")
    bad = m.get("try_day") == today.isoformat() and m.get("tries", 0) >= 3 and day(m.get("done")) != "今天"
    b = row("整理长期记忆", "Helium 空闲 2 小时后整理，每天最多一次", "今天没成功，明天再试" if bad else "今天整理过了" if day(m.get("done")) == "今天" else "上次：" + day(m.get("done")), not bad)
    x = js(DATA + "/events.json").get("memo", {}).get("compact", {}).get("at"); k = min(100, round((c.get("tokens") or 0) * 100 / BIG))
    return [b, row("压缩对话", "聊得够长，又有 20 分钟没说话时", ("够长了，等空闲" if k >= 100 else "还不用，长度到了 %d%%" % k) + ("；上次：" + day(date.fromtimestamp(x)) if x else ""))]

# ---------- 给 AGY 用的工具 ----------
S = {"type": "string"}; WHEN = {"repeat": {**S, "description": "once、daily、weekly 或 monthly"}, "time": {**S, "description": "24 小时制 HH:MM"}, "date": {**S, "description": "只做一次时写，YYYY-MM-DD"}, "days": {**S, "description": "weekly 写 1 到 7（1 是周一），monthly 写几号，用逗号隔开"}}
def tool(name, text, props, need): return {"name": name, "description": text, "inputSchema": {"type": "object", "properties": props, "required": need}}
TOOLS = [tool("remind", "到点在用户手机上发一条提醒，不用额度。text 写提醒的话。", {"text": S, **WHEN}, ["text", "repeat", "time"]),
         tool("schedule", "到点由后台 Helium 查询或整理，比如查网页、看 Teams。text 把要做的事写完整，到时只看得到这段话。发送、登录等操作请用户在前台处理。用户会先看到内容再点允许。", {"name": {**S, "description": "几个字的名字"}, "text": S, **WHEN}, ["name", "text", "repeat", "time"]),
         tool("list", "列出所有提醒和定时任务", {}, []), tool("remove", "删除一条，手机上可以恢复", {"id": S}, ["id"]), tool("pause", "先停用一条", {"id": S}, ["id"]), tool("resume", "重新启用一条", {"id": S}, ["id"])]
def line(t): return "%s｜%s｜%s｜%s｜%s%s" % (t["id"], "提醒" if t["kind"] == "remind" else "定时任务", t["name"], rule(t), datetime.fromtimestamp(t["next"]).strftime("下次 %Y-%m-%d %H:%M"), "｜已停用" if t["paused"] else "")
def call(name, a):
    if name == "remind": return "加好了：" + line(add("remind", a))
    if name == "schedule": return "加好了：" + line(add("do", a))
    if name == "list":
        now = datetime.now().astimezone()
        stamp = now.strftime("%Y-%m-%d %H:%M %Z") + " 周" + WEEK[now.weekday()]
        return "当前时间 "+stamp+"\n"+("\n".join(line(t) for t in sorted(load()["items"], key=lambda t:t["next"])) or "还没有安排")
    if name in ("remove", "pause", "resume"): t = change(str(a.get("id", "")), "delete" if name == "remove" else name); return {"remove": "删掉了：", "pause": "停用了：", "resume": "启用了："}[name] + t["name"]
    raise ValueError("没有这个工具")
def mcp():
    for l in sys.stdin:
        try: q = json.loads(l)
        except ValueError: continue
        if not isinstance(q, dict) or "id" not in q: continue
        m, p, r = q.get("method"), q.get("params") or {}, {}
        if m == "initialize": r = {"protocolVersion": p.get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "tasks", "version": "1"}}
        elif m == "tools/list": r = {"tools": TOOLS}
        elif m == "tools/call":
            try: r = {"content": [{"type": "text", "text": call(p.get("name"), p.get("arguments") or {})}]}
            except ValueError as e: r = {"content": [{"type": "text", "text": "没成功：%s" % e}], "isError": True}
        elif m != "ping": print(json.dumps({"jsonrpc": "2.0", "id": q["id"], "error": {"code": -32601, "message": "没有这个方法"}}, ensure_ascii=False), flush=True); continue
        print(json.dumps({"jsonrpc": "2.0", "id": q["id"], "result": r}, ensure_ascii=False), flush=True)
if __name__ == "__main__":
    if sys.argv[1:] == ["mcp"]: mcp()
    else: print(call("list", {}))
