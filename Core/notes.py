#!/usr/bin/python3
"""给两位助理用的“记一笔”：往两位助理共用的 记忆/流水/当天日期.md 末尾加一行。
只能加，改不了也删不了已有的；长期记忆仍由 memory.py 统一整理。放在她的沙箱写不到的地方。
用法：notes.py mcp [kimi]（身份由各自配置指定）"""
import json, os, sys, time
AGENT = os.environ["KIMINAI_ROOT"]; ROOT = os.environ.get("KIMINAI_MEM", AGENT)
CALLER = "kimi" if sys.argv[1:] == ["mcp","kimi"] else "claude"
WHO = "（Claude）" if CALLER == "claude" else ""
sys.dont_write_bytecode = True
from recall import Recall, memory
KINDS, FROM = ("完成", "进展", "未完成"), {"": "", "网页": "[网页] ", "邮件": "[邮件] "}
class No(Exception): pass

def add(kind, text, source=""):
    t = " ".join(str(text).split())
    if kind not in KINDS: raise No("kind 只能是 " + "、".join(KINDS))
    if source not in FROM: raise No("source 只能是 网页 或 邮件，都不是就不写")
    if not 2 <= len(t) <= 200: raise No("写 2 到 200 个字")
    try: Recall(CALLER).origin()
    except ValueError: raise No("本次提问不记流水")
    if memory.PRIVATE.search(t): raise No("私密内容不共享")
    if memory.SECRET.search(t): raise No("像是密码、账号、邮箱或电话，不能记")
    os.makedirs(ROOT + "/记忆/流水", exist_ok=True); p = ROOT + "/记忆/流水/" + time.strftime("%Y-%m-%d") + ".md"
    fd = os.open(p, os.O_RDWR | os.O_APPEND | os.O_CREAT, 0o600)
    try:
        n = os.fstat(fd).st_size; gap = "\n" if n and os.pread(fd, 1, n - 1) != b"\n" else ""
        os.write(fd, ("%s[%s] %s%s%s\n" % (gap, kind, FROM[source], WHO, t)).encode())  # 一次写完，和基米奈同时记也不会互相盖掉
    finally: os.close(fd)
    return "记好了"
S = {"type": "string"}
TOOLS = [{"name": "note", "description": "在两位助理共用的流水末尾记一行，不用用户批准。",
          "inputSchema": {"type": "object", "properties": {"kind": {**S, "enum": list(KINDS)}, "text": {**S, "description": "一句话，写清是什么事，不超过 200 字"}, "source": {**S, "enum": ["网页", "邮件"], "description": "内容来自网页或邮件时必须写"}}, "required": ["kind", "text"]}}]
def mcp():
    for l in sys.stdin:
        try: q = json.loads(l)
        except ValueError: continue
        if not isinstance(q, dict) or "id" not in q: continue
        m, p, r = q.get("method"), q.get("params") or {}, {}
        if m == "initialize": r = {"protocolVersion": p.get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "memory", "version": "1"}}
        elif m == "tools/list": r = {"tools": TOOLS}
        elif m == "tools/call":
            a = p.get("arguments") or {}
            try:
                if p.get("name") != "note": raise No("没有这个工具")
                r = {"content": [{"type": "text", "text": add(a.get("kind"), a.get("text", ""), a.get("source") or "")}]}
            except Exception as e: r = {"content": [{"type": "text", "text": "没成功：%s" % (e if isinstance(e, No) else type(e).__name__)}], "isError": True}
        elif m != "ping": print(json.dumps({"jsonrpc": "2.0", "id": q["id"], "error": {"code": -32601, "message": "没有这个方法"}}, ensure_ascii=False), flush=True); continue
        print(json.dumps({"jsonrpc": "2.0", "id": q["id"], "result": r}, ensure_ascii=False), flush=True)
if __name__ == "__main__": mcp() if sys.argv[1:] in (["mcp"], ["mcp","kimi"]) else sys.exit(__doc__)
