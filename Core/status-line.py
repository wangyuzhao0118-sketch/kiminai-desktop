#!/usr/bin/env python3
"""基米奈 底部的状态行：从标准输入读 AGY 给的 JSON，打印一行。
顺便把对话长度和剩余额度记给手机服务：太长时它会在空闲时压缩，额度快用完时先不做定时任务，重新启动时接着这段对话。"""
import json, os, sys, time
D, A, W, R = "\033[2m", "\033[38;5;110m", "\033[38;5;179m", "\033[0m"
try: j = json.load(sys.stdin)
except ValueError: j = {}
m = j.get("model") or {}
model = m.get("id") if isinstance(m, dict) else None
names = {"gemini-4-neon-medium": "Gemini Neon (Medium)", "gemini-helium-medium": "Gemini Helium (Medium)"}
# AGY 在首轮前可能把显示名放在 id 里。只记录实际报告的模型，不推测默认值。
model = next((k for k, v in names.items() if model in (k, v)), None)
try:
    d = os.environ.get("KIMINAI_DATA") or os.path.expanduser("~/Library/Application Support/KiminaiCore/data"); c = j.get("context_window") or {}
    # 手动打开的终端、一次性命令和测试进程不能覆盖常驻会话的状态。
    if not os.environ.get("KIMINAI_RUN") and not os.environ.get("KIMINAI_DATA"): raise OSError
    if j and "model" in j:
        p = d + "/model-state.json"
        tmp = p + "." + str(os.getpid())
        with open(tmp, "w") as f: json.dump({"pid": os.getppid(), "run": os.environ.get("KIMINAI_RUN"), "state": j.get("agent_state"), "pending": j.get("tool_confirmation_pending") is True, "conv": j.get("conversation_id") or None, "model": model, "at": time.time()}, f)
        os.replace(tmp, p)
    if j.get("conversation_id"):
        with open(d + "/context.json.new", "w") as f: json.dump({"conv": j["conversation_id"], "tokens": c.get("total_input_tokens") or 0, "quota": j.get("quota") or {}, "at": int(time.time())}, f)
        os.replace(d + "/context.json.new", d + "/context.json")
except (OSError, TypeError): pass
parts = [f"{W}等你确认{R}" if j.get("tool_confirmation_pending") else f"{A}●{R} 基米奈"]
if model: parts.append(f"{D}{names[model][7:]}{R}")
print(f"{D} · {R}".join(parts))
