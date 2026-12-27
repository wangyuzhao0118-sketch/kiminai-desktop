"""按天看聊天、收藏，和搜索说过的话。只读聊天记录，不切换助理正开着的那一段；收藏存在 stars.json，手机和电脑共用。
收藏时抄一份原文，以后那段对话删了，收藏还在。"""
import re, threading, time
MOST, SAY, FIND = 500, ("me", "her", "files"), 60  # 最多收藏几条；哪几种能收藏；搜索最多给几条
LOCK = threading.RLock()  # 两位助理共用一份 stars.json

MARK = ((r"(?m)^\s*```.*$", ""), (r"(?m)^\s*#{1,6} ", ""), (r"\*\*|`", ""), (r"\$\$?([^$\n]+)\$\$?", r"\1"))
def plain(t):
    """去掉加粗、公式这些排版符号，连成一行，搜索结果里才好读"""
    for a, b in MARK: t = re.sub(a, b, t)
    return " ".join(t.split())

def split(items):
    """每一条算哪天：跟着这一轮的开头走，跨过半夜也不拆开"""
    day = None; out = []
    for x in items:
        if x.get("at") and (day is None or x["role"] in ("me", "task")): day = time.strftime("%Y-%m-%d", time.localtime(x["at"]))
        out.append((day, x))
    return [(d, x) for d, x in out if d]

class Days:
    def __init__(s, who, talks, items, mark, load, save, oops):
        """who：哪位助理；talks()：有哪些对话 [{id, title}]；items(对话)：一条条内容；mark(对话)：记录变了没有；load、save：读写数据"""
        s.who, s.talks, s.items, s.mark, s.load, s.save, s.oops = who, talks, items, mark, load, save, oops; s.seen = {}
    def look(s, conv):
        """（在哪几天各说了几句，每一句说了什么）；记录没变就用上次读好的"""
        m = s.mark(conv); old = s.seen.get(conv)
        if old and m is not None and old[0] == m: return old[1:]
        n, words = {}, []
        for d, x in split(s.items(conv)):
            if x["role"] in ("me", "her", "task"): n[d] = n.get(d, 0) + 1; words.append((d, x["id"], x["role"], x.get("at", 0), plain(x.get("text", ""))))
        s.seen[conv] = (m, n, words); return n, words
    def count(s, conv): return s.look(conv)[0]
    def find(s, q):
        """两个人说过的话里找，空格隔开的几个词都要有；新的在前。cut 是找到的那一小段"""
        ks = str(q or "").lower().split()[:8]; out = []
        if not ks: return {"items": []}
        for c in s.talks():
            for d, i, role, at, t in s.look(c["id"])[1]:
                low = t.lower()
                if len(low) != len(t): low = t  # 少数字母变小写后长度会变，位置就对不上了
                if not all(k in low for k in ks): continue
                k = min(low.find(k) for k in ks); a = max(0, k - 16)
                out.append({"conv": c["id"], "title": c["title"], "id": i, "role": role, "day": d, "at": at, "cut": ("…" if a else "") + t[a:a + 90] + ("…" if a + 90 < len(t) else "")})
        return {"items": sorted(out, key=lambda x: -x["at"])[:FIND]}
    def stars(s): return [x for x in s.load("stars.json", []) if x.get("who") == s.who]
    def days(s):
        n = {}
        for c in s.talks():
            for d, k in s.count(c["id"]).items(): n[d] = n.get(d, 0) + k
        for x in s.stars(): n.setdefault(x["day"], 1)
        return {"days": [{"day": d, "count": n[d]} for d in sorted(n)]}
    def day(s, day):
        try: time.strptime(day or "", "%Y-%m-%d")
        except ValueError: raise s.oops("日期不对")
        mine = s.stars(); on = {(x["conv"], x["id"]) for x in mine}; parts = []; have = set()
        for c in s.talks():
            have.add(c["id"])
            if day not in s.count(c["id"]): continue
            l = [{**x, "star": (c["id"], x["id"]) in on} for d, x in split(s.items(c["id"])) if d == day]
            if l: parts.append({"conv": c["id"], "title": c["title"], "items": l})
        for x in mine:  # 对话已经删了的，还能看收藏时抄下的那条
            if x["conv"] in have or x["day"] != day: continue
            p = next((p for p in parts if p["conv"] == x["conv"]), None)
            if not p: p = {"conv": x["conv"], "title": x["title"], "items": [], "gone": True}; parts.append(p)
            p["items"].append({**{k: x[k] for k in ("id", "role", "text", "files", "at")}, "star": True}); p["items"].sort(key=lambda i: i["id"])
        parts.sort(key=lambda p: p["items"][0]["at"]); all_ = [d["day"] for d in s.days()["days"]]
        return {"day": day, "parts": parts, "prev": max((d for d in all_ if d < day), default=None), "next": min((d for d in all_ if d > day), default=None)}
    def list(s):
        have = {c["id"]: c["title"] for c in s.talks()}
        return {"items": sorted(({**{k: v for k, v in x.items() if k != "who"}, "title": have.get(x["conv"], x["title"]), "gone": x["conv"] not in have} for x in s.stars()), key=lambda x: -x["saved"])}
    def star(s, conv, ident, on):
        with LOCK:
            l = s.load("stars.json", []); same = lambda x: x.get("who") == s.who and x["conv"] == conv and x["id"] == ident; old = any(same(x) for x in l)
            if on and not old:
                c = next((c for c in s.talks() if c["id"] == conv), None); got = next(((d, x) for d, x in split(s.items(conv)) if x["id"] == ident and x["role"] in SAY), None) if c else None
                if not got: raise s.oops("没有这一条，可能刚被整理过", 404)
                if len(l) >= MOST: raise s.oops("收藏满 %d 条了，先去掉几条" % MOST)
                d, x = got; l.append({"who": s.who, "conv": conv, "id": ident, "day": d, "role": x["role"], "text": x.get("text", ""), "files": x.get("files", []), "at": x["at"], "title": c["title"], "saved": time.time()}); s.save("stars.json", l)
            elif old and not on: s.save("stars.json", [x for x in l if not same(x)])
        return {"ok": True, "star": bool(on)}
    # ---------- 接口：不归这里管的返回 None ----------
    def get(s, p, q):
        if p == "/days": return s.days()
        if p == "/day": return s.day(q.get("day"))
        if p == "/stars": return s.list()
        if p == "/find": return s.find(q.get("q"))
    def post(s, p, d):
        if p == "/star":
            if not isinstance(d.get("id"), int) or not isinstance(d.get("conv"), str): raise s.oops("没说收藏哪一条")
            return s.star(d["conv"], d["id"], d.get("on") is True)
