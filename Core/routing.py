"""AGY 每轮开始前本地选模型。只有用户选了自动，才看问题内容。"""
import re

NEON = "gemini-4-neon-medium"
HELIUM = "gemini-helium-medium"
FIXED = {"neon": NEON, "helium": HELIUM}

DEEP = re.compile(r"证明|推导|求解|反例|复核|再想|仔细|深入|严谨|逐步|详细|为什么|算法|复杂度|调试|排查|报错|修复|重构|实现|架构|设计|分析|规划|对比|优化|\x60{3}|Traceback|\b(prove|derive|debug|implement|refactor|analy[sz]e|why|design)\b", re.I)
FOLLOW = re.compile(r"^(那|这[个里步样]|刚才|上[面一]|接着|继续|换个|再[举来讲说]|然后|具体点|举例|展开|没懂|好[的吧啊]?$|可以$|行$|go on\b|continue\b|another example\b)", re.I)
QUICK = re.compile(r"^(你好|早[安上]|晚上好|谢谢|收到|嗨|查一下|查查|翻译|帮我翻译|提醒我|记一下|列出|简单说|一句话|hi\b|hello\b|thanks\b|translate\b|what (is|are)\b)|是什么|什么意思|怎么读|怎么说|几点|天气|待办|日程|翻成|译成", re.I)

def choose(mode, text, files=False, previous=None):
    if mode in ("neon", "helium"): return FIXED[mode]
    if mode != "auto": raise ValueError("请选择 Neon、Helium 或自动")
    question = text.strip().strip("。！？!?")
    if files or len(question) > 100 or DEEP.search(question): return NEON
    if FOLLOW.search(question) and previous in FIXED.values(): return previous
    if QUICK.search(question) or re.fullmatch(r"[\d +*/().×÷\-＝=]+", question): return HELIUM
    return NEON

def current(state, pid, conv, since=0):
    """只认当前 AGY 进程、当前对话的状态行回执。"""
    if not isinstance(state, dict) or state.get("pid") != pid or state.get("conv") != conv: return None
    if not isinstance(state.get("at"), (int, float)) or state["at"] < since: return None
    if state.get("model") in FIXED.values(): return state["model"]
