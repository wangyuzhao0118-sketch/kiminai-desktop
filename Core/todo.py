"""待办小卡片。待办来自每天看 Teams 的记录（只读，不改那个文件），那边每天只列新的，所以这里把最近 60 天还没做完的合在一起。
勾掉的记在 todo.json。"""
import hashlib, re, threading, time
from datetime import date, timedelta
BACK, KEEP, SHOW = 60, 180, 20  # 往回看几天；勾掉的记多久；做完的给看几条
LOCK = threading.Lock()

def flat(s): return " ".join(str(s).replace("**", "").split())
def read(text, today):
    """记录文件 → 一条条待办，新的在前；同一件事只留最近一次"""
    s = re.split(r"^## (\d{4}-\d\d-\d\d)\s*$", text, flags=re.M); out, have = [], set()
    for d, b in sorted(zip(s[1::2], s[2::2]), reverse=True):
        try:
            if date.fromisoformat(d) < today - timedelta(days=BACK): continue
        except ValueError: continue
        for m in re.finditer(r"^\d+\. (.+?)$(.*?)(?=^\d+\. |\Z)", b, re.M | re.S):
            get = lambda k: flat((re.search(r"^\s+- %s：(.+)$" % k, m[2], re.M) or ["", ""])[1])
            t = flat(m[1]); due = get("截止"); i = hashlib.sha1(t.encode()).hexdigest()[:12]
            if not t or i in have: continue
            have.add(i); out.append({"id": i, "text": t, "due": "" if due in ("没写", "无", "未写", "没有") else due, "from": get("来源")[:120], "quote": get("原文")[:600], "day": d})
    return out

class Todos:
    def __init__(s, path, load, save, oops): s.path, s.load, s.save, s.oops = path, load, save, oops
    def all(s):
        try: t = open(s.path, encoding="utf-8").read()
        except OSError: t = ""
        return read(t, date.today())
    def list(s):
        """items 是还没做的；done 是勾掉的，新勾的在前"""
        l = s.all(); d = s.load("todo.json", {}); at = lambda x: d[x["id"]]["at"]
        return {"items": [x for x in l if x["id"] not in d], "done": sorted(({**x, "at": at(x)} for x in l if x["id"] in d), key=lambda x: -x["at"])[:SHOW]}
    def tick(s, ident, on):
        with LOCK:
            t = next((x for x in s.all() if x["id"] == ident), None)
            if not t: raise s.oops("没有这一条待办", 404)
            d = {k: v for k, v in s.load("todo.json", {}).items() if v.get("at", 0) > time.time() - KEEP * 86400}
            if on: d.setdefault(ident, {"at": time.time(), "text": t["text"]})
            else: d.pop(ident, None)
            s.save("todo.json", d)
        return s.list()
    def left(s, l):
        """首页那几条里去掉已经勾掉的"""
        d = s.load("todo.json", {}); return [x for x in l if hashlib.sha1(flat(x.get("text", "")).encode()).hexdigest()[:12] not in d]
