#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
QSai 桌面自动化 - 基于 UI-TARS 视觉大模型的桌面操作工具

原理：截屏直接发给 UI-TARS，模型输出 Thought + Action（含屏幕像素坐标），
本地解析坐标并执行点击 / 输入 / 滚动 / 快捷键等动作，循环直到 finished()。
不再使用 UI Automation 枚举控件，定位完全由模型完成。
"""

import os
import re
import io
import json
import sys
import time
import shutil
import subprocess
import base64
import platform
import ctypes
from datetime import datetime

import pyautogui
import pyperclip
from PIL import Image
from openai import OpenAI
from dotenv import load_dotenv

# ── Windows DPI 感知：让截图坐标与鼠标坐标处于同一物理像素坐标系 ──
if platform.system() == 'Windows':
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)  # per-monitor DPI aware
    except Exception:
        try:
            ctypes.windll.user32.SetProcessDPIAware()
        except Exception:
            pass

pyautogui.FAILSAFE = True  # 紧急停止：把鼠标甩到屏幕左上角

load_dotenv(os.path.join(os.path.dirname(os.path.abspath(__file__)), '.env'))

API_BASE = os.getenv('API_BASE')
MODEL = os.getenv('MODEL')
API_KEY = os.getenv('API_KEY')

missing = [k for k, v in {'API_BASE': API_BASE, 'MODEL': MODEL, 'API_KEY': API_KEY}.items() if not v]
if missing:
    print(f"错误：请在 .env 文件中设置以下变量：{', '.join(missing)}")
    sys.exit(1)

API_TIMEOUT = int(os.getenv('API_TIMEOUT', '120'))
MAX_STEPS = int(os.getenv('MAX_STEPS', '15'))
WAIT_MAX = int(os.getenv('API_WAIT_MAX', '5'))          # wait() 动作的最大秒数
IMG_SCALE = float(os.getenv('IMG_SCALE', '1.0'))        # 发给模型的截图缩放（<1 省流量）
IMG_QUALITY = float(os.getenv('IMG_QUALITY', '90'))      # JPEG 压缩质量：1~100，或 ≤1 的比例写法（0.75=75）
if 0 < IMG_QUALITY <= 1:
    IMG_QUALITY = int(round(IMG_QUALITY * 100))          # 0.75 → 75（比例自动换算）
else:
    IMG_QUALITY = int(IMG_QUALITY)
COORD_NORM = os.getenv('COORD_NORM', 'pixel')           # pixel=绝对像素 | norm1000=0~999 归一化
HISTORY_IMG_MODE = os.getenv('HISTORY_IMG_MODE', 'full')  # 历史截图：full=全质量 | recent2=最近2张高清其余降质 | text_only=历史不带图
KEEP_THINK = os.getenv('KEEP_THINK', 'off').strip().lower()  # on=历史保留 <think> 思维链随每步重发 | off=剥掉（默认）

ENABLE_THINKING = os.getenv('ENABLE_THINKING', '').strip().lower()  # 思考开关：''=不发字段(端点默认) | on=请求开思考 | off=请求关思考
ENABLE_THINKING_FIELD = os.getenv('ENABLE_THINKING_FIELD', 'enable_thinking').strip()  # 思考字段名：enable_thinking | enableThinking（随端点而定）
MAX_TOKENS = int(os.getenv('MAX_TOKENS', '8192'))  # 单次回复 token 上限（思维链也占用此额度，推理模型要给足）
TEMPERATURE = os.getenv('TEMPERATURE', '').strip()  # 采样温度：留空=不发该参数、跟随模型默认 | 数字=显式指定（0=贪心）
CALL_STYLE = os.getenv('CALL_STYLE', 'tools').strip().lower()  # tools=JSON Schema 工具调用（多模型通用，默认） | text=Thought/Action 文本协议（UI-TARS 系）
HISTORY_IMG_MAX = int(os.getenv('HISTORY_IMG_MAX', '6'))  # 历史截图最多保留张数（更早的退化为纯文本），0=不限

if not (0 < IMG_SCALE <= 1.0):
    print("错误：IMG_SCALE 必须在 (0, 1] 范围内")
    sys.exit(1)
if not (1 <= IMG_QUALITY <= 100):
    print("错误：IMG_QUALITY 必须在 1~100 范围内")
    sys.exit(1)
if COORD_NORM not in ('pixel', 'norm1000'):
    print("错误：COORD_NORM 只能是 pixel 或 norm1000")
    sys.exit(1)
if HISTORY_IMG_MODE not in ('full', 'recent2', 'text_only'):
    print("错误：HISTORY_IMG_MODE 只能是 full / recent2 / text_only")
    sys.exit(1)
if KEEP_THINK not in ('on', 'off'):
    print("错误：KEEP_THINK 只能是 on 或 off")
    sys.exit(1)
if ENABLE_THINKING in ('true', '1', 'yes'):
    ENABLE_THINKING = 'on'
elif ENABLE_THINKING in ('false', '0', 'no'):
    ENABLE_THINKING = 'off'
if ENABLE_THINKING not in ('', 'on', 'off'):
    print("错误：ENABLE_THINKING 只能是 on / off / 留空（留空=不发该字段，跟随端点默认）")
    sys.exit(1)
if ENABLE_THINKING_FIELD not in ('enable_thinking', 'enableThinking'):
    print("错误：ENABLE_THINKING_FIELD 只能是 enable_thinking 或 enableThinking")
    sys.exit(1)
if MAX_TOKENS <= 0:
    print("错误：MAX_TOKENS 必须为正整数")
    sys.exit(1)
if TEMPERATURE:
    try:
        TEMPERATURE = float(TEMPERATURE)
    except ValueError:
        print("错误：TEMPERATURE 必须是数字（如 0.6 或 0）；留空=不发该参数、跟随模型默认")
        sys.exit(1)
    if not (0.0 <= TEMPERATURE <= 2.0):
        print("错误：TEMPERATURE 应在 0~2 之间")
        sys.exit(1)
else:
    TEMPERATURE = None  # 留空：请求里不带 temperature，交给模型/端点自身的默认值
if CALL_STYLE not in ('tools', 'text'):
    print("错误：CALL_STYLE 只能是 tools 或 text")
    sys.exit(1)
if HISTORY_IMG_MAX < 0:
    print("错误：HISTORY_IMG_MAX 不能为负数（0=不限）")
    sys.exit(1)

HIST_AGE_SCALE = 0.5    # 老化历史截图：在 IMG_SCALE 基础上再缩的倍数
HIST_AGE_QUALITY = 40   # 老化历史截图：JPEG 质量上限
UNKNOWN_WAIT = 5        # 模型输出无法解析时的重试等待秒数（画面没变，不用等满 WAIT_MAX）

PHOTOS_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'photos')
LOG_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'logs')
os.makedirs(PHOTOS_DIR, exist_ok=True)
os.makedirs(LOG_DIR, exist_ok=True)

RUN_DIR = None
_RUN_LOG = None  # 运行期日志写入回调（mode_click 设置；供执行层写警告）


def _warn(msg):
    """执行层警告：控制台与本次运行日志双写（日志留在文件里便于事后诊断）。"""
    line = f"[警告] {msg}"
    print(line, flush=True)
    if _RUN_LOG:
        try:
            _RUN_LOG(line)
        except Exception:
            pass


# ── UI-TARS 官方风格提示词 ──────────────────────────────

SYSTEM_PROMPT = """You are a GUI agent. You are given a task and your action history, with screenshots. Perform the next action to complete the task.

## Action Space

click(point='<point>x1 y1</point>')
left_double(point='<point>x1 y1</point>')
right_single(point='<point>x1 y1</point>')
drag(start_point='<point>x1 y1</point>', end_point='<point>x2 y2</point>')
hotkey(key='<key1> <key2> ...')
type(content='xxx')
open_app(name='<app name or path>')
scroll(point='<point>x1 y1</point>', direction='down or up', magnitude='<value>')
wait()
finished()
call_user()

## Note
- Write a small plan and always generate the next step.
- Never repeat a failed action; re-observe and try a different one.
- To launch a program or switch to one already running, use open_app(name=...) instead of hunting for its icon.
- If the UI is loading or unchanged, use wait().
- type(content=...) pastes at the current focus; its content may contain newline characters and they are preserved. Focus the right input field first.
- Call finished() only with visible evidence of success.

## Output Format

Thought: ...
Action: click(point='<point>500 500</point>')
"""

# 坐标约定随 COORD_NORM 注入：UI-TARS 原生像素；Qwen3-VL 系列原生 0~999 归一化。
# 明示坐标系，避免模型按训练习惯猜（猜错 = 点击系统性偏移）。
if COORD_NORM == 'norm1000':
    _COORD_FORMAT = ("\n## Coordinate Format\n"
                     "- Coordinates in actions are normalized to the 0~999 range relative to "
                     "the screenshot you receive (0 = left/top edge, 999 = right/bottom edge).")
    _COORD_SPEC = ("Coordinates are normalized to the 0~999 range relative to the "
                   "screenshot (0 = left/top edge, 999 = right/bottom edge).")
else:
    _COORD_FORMAT = ("\n## Coordinate Format\n"
                     "- Coordinates in actions are absolute pixels on the screenshot you receive.")
    _COORD_SPEC = "Coordinates are absolute pixels on the screenshot."
SYSTEM_PROMPT += _COORD_FORMAT

# tools 调用风格的 system prompt：动作空间由 API 的 tools 参数下发，此处只留守则。
SYSTEM_PROMPT_TOOLS = """You are a GUI agent operating a computer desktop. Each turn you receive the task, your action history, and a full screenshot. Call exactly one tool per turn to complete the task.

## Rules
- Before calling, state briefly what you see and what you will do.
- Aim at the center of the target element.
- Never repeat a failed action; re-observe and try a different one.
- If the UI is loading or unchanged, call wait().
- type() pastes at the current focus; focus the right input field first. Its content may contain newline characters and they are preserved.
- To launch an app or bring an already-running window to the front, call open_app(name='...') instead of hunting for its icon.
- Prefer the shortest path.

## Termination
- finished: only with visible evidence of success.
- call_user: only when truly stuck.
""" + _COORD_FORMAT


def _build_tools():
    """动作空间 → OpenAI tools JSON Schema（CALL_STYLE=tools 时随请求发送）。"""
    def pt():
        return {"type": "object",
                "properties": {"x": {"type": "number"}, "y": {"type": "number"}},
                "required": ["x", "y"],
                "description": _COORD_SPEC}
    def fn(name, desc, props=None, req=None):
        return {"type": "function", "function": {
            "name": name, "description": desc,
            "parameters": {"type": "object", "properties": props or {},
                           "required": req or []}}}
    return [
        fn("click", "Left-click the target point.", {"point": pt()}, ["point"]),
        fn("left_double", "Double-click the target point.", {"point": pt()}, ["point"]),
        fn("right_single", "Right-click the target point.", {"point": pt()}, ["point"]),
        fn("drag", "Drag from start_point to end_point.",
           {"start_point": pt(), "end_point": pt()}, ["start_point", "end_point"]),
        fn("hotkey", "Press a key combination, e.g. 'ctrl a'.",
           {"key": {"type": "string"}}, ["key"]),
        fn("type", "Paste text at the current focus (supports Chinese; newlines in content are preserved).",
           {"content": {"type": "string"}}, ["content"]),
        fn("open_app",
           "Launch an app by name or path, or switch to it if it is already running "
           "(e.g. 'notepad', '微信', 'C:/.../x.exe').",
           {"name": {"type": "string"}}, ["name"]),
        fn("scroll", "Scroll the wheel. 1 notch ≈ 3 lines.",
           {"point": pt(),
            "direction": {"type": "string", "enum": ["down", "up"]},
            "magnitude": {"type": "integer", "minimum": 1, "maximum": 20}},
           []),
        fn("wait", f"Wait for the UI to load. Defaults to {WAIT_MAX}s; pass wait_sec for shorter.",
           {"wait_sec": {"type": "integer", "minimum": 1, "maximum": WAIT_MAX}}, []),
        fn("finished", "Task complete. Summarize briefly in the message content.", {}, []),
        fn("call_user", "Stuck; need human help. Explain in the message content.", {}, []),
    ]


TOOLS = _build_tools()

USER_TEXT = (
    "Perform the next action according to the screenshot "
    "and your action history.\n\nInstruction: {inst}"
)
# 第 2 步起的用户文字：不重复任务指令（指令已永久保留在历史首条消息里），省 token
CONTINUE_TEXT = "Continue. Output the next action."


# ── 截图与编码 ─────────────────────────────────────────

try:
    import mss  # 比 pyautogui（PIL ImageGrab）快 3~5 倍；settle 轮询也要截图，慢镜头会吃掉等待预算
except ImportError:
    mss = None
_sct = None  # mss 实例必须复用：每次新建的 GDI 初始化 ~100ms，会吃掉全部提速


def take_screenshot():
    """全屏截图，返回 PIL Image（优先 mss，未装/失败则退回 pyautogui）。"""
    global _sct
    if mss is not None:
        for _attempt in (0, 1):  # 第二轮 = 屏幕拓扑变化（改分辨率/投屏）后重建实例再试
            try:
                if _sct is None:
                    _sct = mss.MSS()  # mss.mss() 已弃用
                raw = _sct.grab(_sct.monitors[1])  # 主屏，坐标系与 pyautogui 一致
                if raw.size == pyautogui.size():
                    return Image.frombytes('RGB', raw.size, raw.bgra, 'raw', 'BGRX')
            except Exception:
                pass
            try:
                _sct.close()
            except Exception:
                pass
            _sct = None
    return pyautogui.screenshot()


SETTLE_MAX = 1.2    # 动作后等画面稳定的时间上限（秒）
SETTLE_POLL = 0.15  # 稳定检测的轮询间隔（秒）


def _shot_sig(img):
    """截图粗签名（32x18 灰度字节）：两帧签名一致 ≈ 画面已稳定。"""
    return img.convert('L').resize((32, 18)).tobytes()


def wait_settle():
    """动作后的自适应等待：连续两帧一致即继续，上限 SETTLE_MAX 秒。

    取代固定 sleep(1)：反应快的界面 ~0.2s 就进入下一步；动画中的界面
    等到稳定再截屏，避免截到中间态旧画面让模型误判动作没生效。
    """
    prev = _shot_sig(take_screenshot())
    t0 = time.time()
    while time.time() - t0 < SETTLE_MAX:
        time.sleep(SETTLE_POLL)
        cur = _shot_sig(take_screenshot())
        if cur == prev:
            return
        prev = cur


def to_model_image(pil_img, save_path=None, scale=None, quality=None):
    """缩放并编码为 JPEG。scale/quality 缺省用 IMG_SCALE / IMG_QUALITY。
    返回 (b64, 缩放后宽, 缩放后高)。"""
    scale = IMG_SCALE if scale is None else scale
    quality = IMG_QUALITY if quality is None else quality
    img = pil_img
    if scale < 1.0:
        w, h = img.size
        img = img.resize((max(1, int(w * scale)), max(1, int(h * scale))), Image.LANCZOS)
    img = img.convert('RGB')
    if save_path:
        img.save(save_path, quality=quality)
    buf = io.BytesIO()
    img.save(buf, format='JPEG', quality=quality)
    b64 = base64.b64encode(buf.getvalue()).decode('utf-8')
    return b64, img.size[0], img.size[1]


def build_history_messages(history):
    """把 history 记录重建为 messages（不含 system 与当前 user 消息）。

    history 元素：{'role':'user','text':str,'shot':PIL.Image,'b64':str(当前质量编码，可选)}
    或 {'role':'assistant','text':str}
    按 HISTORY_IMG_MODE 控制历史截图的发送质量：
      full      → 全部按当前质量发送
      recent2   → 最近 2 张按当前质量，更早的降质（再缩 HIST_AGE_SCALE 倍、质量上限 HIST_AGE_QUALITY）
      text_only → 历史一律不带图，只保留文字
    HISTORY_IMG_MAX：最多保留最近 N 张历史图，更早的退化为纯文本
    （长任务 prompt 不再随步数无限膨胀，prefill 时间随之封顶）。
    编码结果缓存在条目上：同一张图不再每一步重复编码（实测第 15 步时
    每步要白编 13 张降质图 ≈ 2s）。
    坐标换算永远以最后一张（当前步）截图为基准，历史图缩小不影响定位。
    返回 (messages, 降质图张数)。
    """
    n_user = sum(1 for m in history if m['role'] == 'user')
    msgs, n_aged, u = [], 0, 0
    for m in history:
        if m['role'] == 'user':
            u += 1
            fresh = n_user - u  # 0 = 最新一张历史图
            if HISTORY_IMG_MODE == 'text_only' or (HISTORY_IMG_MAX and fresh >= HISTORY_IMG_MAX):
                msgs.append({"role": "user",
                             "content": [{"type": "text", "text": m['text']}]})
                continue
            if HISTORY_IMG_MODE == 'full' or fresh < 2:  # 最近两张保持高清
                if 'b64' not in m:  # 该步为主图时的编码直接复用
                    m['b64'] = to_model_image(m['shot'])[0]
                b64h = m['b64']
            else:
                if 'b64_aged' not in m:  # 降质编码只算一次，之后每步复用
                    m['b64_aged'] = to_model_image(
                        m['shot'], scale=IMG_SCALE * HIST_AGE_SCALE,
                        quality=min(IMG_QUALITY, HIST_AGE_QUALITY))[0]
                b64h = m['b64_aged']
                n_aged += 1
            msgs.append({"role": "user", "content": [
                {"type": "text", "text": m['text']},
                {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{b64h}"}},
            ]})
        else:
            msgs.append({"role": "assistant", "content": m['text']})
    return msgs, n_aged


def call_model(client, messages, label="", tools=None):
    """调用模型。返回 (assistant message 对象, token用量dict或None, 耗时秒)。

    tools 非空时按 OpenAI Function Calling 标准随请求发送 JSON Schema
    工具定义，响应的 tool_calls 由调用方从 message 对象上读取。
    """
    print(f"[API] {label} 请求 {MODEL} (超时 {API_TIMEOUT}s) ...")
    t0 = time.time()
    kwargs = {
        'model': MODEL,
        'messages': messages,
        'max_tokens': MAX_TOKENS,
        'timeout': API_TIMEOUT,
    }
    if TEMPERATURE is not None:  # 留空时不发该参数：各模型官方推荐值不同（Ling 3.0 思考模式为 0.6）
        kwargs['temperature'] = TEMPERATURE
    if tools:
        kwargs['tools'] = tools
        kwargs['tool_choice'] = 'auto'
    if ENABLE_THINKING:  # ''=不发思考字段、跟随端点默认；on/off 才显式发送
        kwargs['extra_body'] = {ENABLE_THINKING_FIELD: ENABLE_THINKING == 'on'}
    resp = client.chat.completions.create(**kwargs)
    cost = time.time() - t0
    print(f"[API] {label} 响应耗时 {cost:.1f}s")
    usage = getattr(resp, 'usage', None)
    usage_d = None
    if usage is not None:
        usage_d = {
            'prompt': getattr(usage, 'prompt_tokens', None),
            'completion': getattr(usage, 'completion_tokens', None),
            'total': getattr(usage, 'total_tokens', None),
        }
        # 缓存命中 token（OpenRouter/官方端点在 prompt_tokens_details 里报；
        # 有值说明该渠道透传了上游前缀缓存，日志可直接观察）
        details = getattr(usage, 'prompt_tokens_details', None)
        if details is not None:
            cached = getattr(details, 'cached_tokens', None)
            if cached:
                usage_d['cached'] = cached
    return resp.choices[0].message, usage_d, cost


# ── 模型输出解析 ────────────────────────────────────────

def strip_think(text):
    """剥掉 <think>...</think> 推理段（未闭合的截断思维链也一并去掉）。

    端点可能输出思维链：解析和写历史时都要去掉，只留 Thought+Action；
    日志里的 [模型原文] 仍记录全量原文。
    """
    return re.sub(r'<think>.*?(?:</think>|\Z)', '', text, flags=re.DOTALL).strip()


def _thought_from_text(text):
    """tools 模式：从伴随 tool_call 的文本内容提取思考段。

    动作以 tool_call 为准，文本里自带的 Action 行必须剔除：否则写进历史
    后同一动作出现两遍（Thought 段一份 + 合成的 Action 一份），模型模仿
    历史就会开始每轮输出两遍 Action（实测发生过）。
    """
    t = strip_think(text).strip()
    if not t:
        return ''
    m = re.search(r'Thought\s*[:：]\s*(.*?)(?=\n\s*Action\b|\Z)', t,
                  re.DOTALL | re.IGNORECASE)
    if m:
        return m.group(1).strip()
    return re.sub(r'(?im)^[ \t]*Action\s*[:：][^\n]*$', '', t).strip()


# 解析兜底时只认这些动作名（execute_action 支持的全部别名），防止把普通文字误判成动作
KNOWN_ACTIONS = frozenset((
    'click', 'left_single', 'left_click', 'tap',
    'left_double', 'double_click', 'double',
    'right_single', 'right_click', 'right',
    'drag', 'hotkey', 'hot_key', 'key',
    'type', 'write', 'input', 'paste',
    'scroll', 'wait',
    # 打开 / 切换应用（别名表见 OPEN_APP_ACTIONS）
    'open_app', 'launch_app', 'start_app', 'open', 'launch',
    'finished', 'finish', 'done', 'call_user',
))


def _fallback_action_match(text):
    """解析兜底：Action: 行不是合法调用时，从全文找真正的动作调用。

    部分模型（如 gui-plus）会把 Action: 行写成自然语言描述，
    真正的函数调用另起一行：
        Action: 按下Enter键。
        hotkey(key='enter')
    先取"整行就是一个调用"的最后一处；没有再取全文中已知动作名
    调用的最后一处（动作通常写在结尾）。只认 KNOWN_ACTIONS，避免误报。
    """
    standalone = [m for m in re.finditer(
        r'(?m)^[ \t]*([A-Za-z_]+)[ \t]*\((?=[^()\n]*\)[ \t]*$)', text)
        if m.group(1).lower() in KNOWN_ACTIONS]
    if standalone:
        return standalone[-1]
    anywhere = [m for m in re.finditer(r'\b([A-Za-z_]+)\s*\(', text)
                if m.group(1).lower() in KNOWN_ACTIONS]
    if anywhere:
        return anywhere[-1]
    return None


def parse_model_output(text):
    """解析 'Thought: ... / Action: name(k=v, ...)' 输出。

    返回 (thought, action_name, args_dict)。
    参数串优先按 JSON 解析（tools 训练的模型即使改用文本输出，
    也常写 name({"point": [x, y], ...})），非 JSON 再退回 k=v 解析。
    """
    text = strip_think(text)  # 先剥思维链再解析

    thought = ''
    m = re.search(r'Thought\s*[:：]\s*(.*?)(?=\n\s*Action|\Z)', text,
                  re.DOTALL | re.IGNORECASE)
    if m:
        thought = m.group(1).strip()

    action_name, args = None, {}
    m = re.search(r'Action\s*[:：]\s*([A-Za-z_]+)\s*\(', text, re.IGNORECASE)
    if m is None:
        m = _fallback_action_match(text)  # gui-plus 等模型把 Action 行写成描述、调用另起一行
    if m:
        action_name = m.group(1).lower()
        start = m.end()  # '(' 之后
        depth, quote, end = 1, None, None
        for i in range(start, len(text)):
            ch = text[i]
            if quote:
                if ch == quote:
                    quote = None
            elif ch in ('"', "'"):
                quote = ch
            elif ch == '(':
                depth += 1
            elif ch == ')':
                depth -= 1
                if depth == 0:
                    end = i
                    break
        args = _parse_tool_args(text[start:end] if end is not None else text[start:])
    return thought, action_name, args


def parse_args(s):
    """解析动作参数串：key='v', key2="v2"（引号内逗号不切分）。

    括号内的逗号同样不切分：Qwen3-VL 原生输出 point=[254, 261] 这类
    裸列表坐标，按逗号硬切会把一个坐标拆成两个残片、凑不出 (x, y)。
    """
    parts, buf, quote = [], '', None
    depth = 0  # 括号深度（含花括号），>0 时的逗号属于内部
    for ch in s:
        if quote:
            buf += ch
            if ch == quote:
                quote = None
        elif ch in ('"', "'"):
            quote = ch
            buf += ch
        elif ch in '([{':
            depth += 1
            buf += ch
        elif ch in ')]}':
            depth = max(0, depth - 1)
            buf += ch
        elif ch == ',' and depth == 0:
            parts.append(buf)
            buf = ''
        else:
            buf += ch
    if buf.strip():
        parts.append(buf)

    args = {}
    for p in parts:
        m = re.match(r'\s*(\w+)\s*=\s*(.*)\s*$', p, re.DOTALL)
        if not m:
            if p.strip():
                args.setdefault('_pos', []).append(p.strip())  # 裸参数：click(955,558)
            continue
        k, v = m.group(1).lower(), m.group(2).strip()
        if len(v) >= 2 and v[0] == v[-1] and v[0] in ('"', "'"):
            v = v[1:-1]
        args[k] = v
    return args


def _parse_tool_args(raw):
    """tool_call.arguments（JSON 字符串）→ 参数 dict。

    正常是 JSON 对象；数组按裸坐标处理；解析失败退回 k=v 文本
    解析（parse_args），仍不行就整串当裸参数——extract_point 会兜底。
    """
    if not raw or not str(raw).strip():
        return {}
    s = str(raw).strip()
    try:
        v = json.loads(s)
        if isinstance(v, dict):
            return v
        if isinstance(v, (list, tuple)):
            return {'_pos': [str(x) for x in v]}
        return {'_pos': [s]}
    except (ValueError, TypeError):
        pass
    parsed = parse_args(s)
    return parsed if parsed else {'_pos': [s]}


def _looks_like_tools_error(e):
    """端点拒绝 tools 参数的典型特征（本地 vLLM 未开工具解析、网关不支持等）。"""
    low = str(e).lower()
    return 'tool' in low or 'error code: 400' in low or 'error code: 422' in low


# 坐标参数名的兼容别名（官方 point / Qwen 风格 start_box 等）
POINT_KEYS = ('point', 'start_box', 'start_point', 'position', 'coordinate')


def _num(v):
    """数值或纯数字字符串 → float；其余 None（bool 显式排除，它是 int 子类）。"""
    if isinstance(v, bool):
        return None
    if isinstance(v, (int, float)):
        return float(v)
    if isinstance(v, str) and re.fullmatch(r'-?\d+(?:\.\d+)?', v.strip()):
        return float(v)
    return None


def extract_point(args, keys=POINT_KEYS, use_pos=True):
    """从动作参数中提取坐标——各模型输出形状的统一适配层。

    依序尝试：
    1. 坐标键下的值：{"x":..,"y":..} / [x,y] / "(x,y)" / "<point>x y</point>" 均可；
    2. 顶层 x=,y= 平铺；
    3. 压平错位：{"point": 174, "y": "981"} ← {"point": {"x": 174, "y": 981}}
       （模型把嵌套坐标对象压平后，x 常留在原键上、y 落到顶层；Nex-N2.5 实测）；
    4. 裸参数兜底（取前两个数字）。
    """
    for k in keys:
        if k in args:
            pt = parse_point(args[k])
            if pt:
                return pt
    if args.get('x') is not None and args.get('y') is not None:
        pt = parse_point(f"{args['x']},{args['y']}")
        if pt:
            return pt
    # 压平错位：坐标键退化成单个数字时，另一半在顶层 y/x 上
    for k in keys:
        v = _num(args.get(k))
        if v is None:
            continue
        other_y = _num(args.get('y'))
        if other_y is not None:
            return v, other_y
        other_x = _num(args.get('x'))
        if other_x is not None:
            return other_x, v
    if use_pos:
        pos = args.get('_pos') or []
        if pos:
            nums = re.findall(r'-?\d+(?:\.\d+)?', ' '.join(pos))
            if len(nums) >= 2:
                return float(nums[0]), float(nums[1])
    return None


def parse_point(v):
    """从坐标参数提取 (x, y)。

    兼容 '(x,y)' / '<point>x y</point>' / 'x, y'；
    若给出 4 个数字（Qwen 风格框 x1,y1,x2,y2）则取框中心。
    """
    if not v:
        return None
    nums = re.findall(r'-?\d+(?:\.\d+)?', str(v))
    if len(nums) >= 4:
        x = (float(nums[0]) + float(nums[2])) / 2
        y = (float(nums[1]) + float(nums[3])) / 2
        return x, y
    if len(nums) >= 2:
        return float(nums[0]), float(nums[1])
    return None


def to_screen(pt, W, H):
    """模型输出坐标 → 屏幕坐标。

    pixel    ：坐标基于发送给模型的图片（可能被 IMG_SCALE 缩放过），等比还原；
    norm1000 ：坐标为 0~999 归一化值，按屏幕尺寸换算。
    """
    x, y = pt
    if COORD_NORM == 'norm1000':
        return x * W / 1000.0, y * H / 1000.0
    return x / IMG_SCALE, y / IMG_SCALE


def parse_instruction(cmd):
    """支持 '打开XX并输入YYY' 的便捷写法：YYY 作为 type 的兜底内容。"""
    for sep in ['并输入', '并键入']:
        if sep in cmd:
            parts = cmd.split(sep, 1)
            return parts[0].strip(), parts[1].strip()
    return cmd.strip(), None


# ---- 打开 / 激活应用 ---------------------------------

APP_WAIT_MAX = 6.0   # 启动后等窗口出现的上限（秒）
APP_POLL = 0.4       # 等待窗口时的轮询间隔（秒）

# execute_action 认的全部"打开应用"别名（文本协议解析兜底也只认这里面的名字）
OPEN_APP_ACTIONS = frozenset(("open_app", "launch_app", "start_app", "open", "launch"))

# 常见应用别名：模型给中文名 / 俗名时直接映射到可执行文件或系统协议。
# 表里没有的交给 PATH / 开始菜单快捷方式 / ShellExecute（App Paths、协议 URI）兜底。
APP_ALIASES = {
    # 系统自带
    "notepad": "notepad", "记事本": "notepad",
    "calc": "calc", "calculator": "calc", "计算器": "calc",
    "mspaint": "mspaint", "paint": "mspaint", "画图": "mspaint",
    "explorer": "explorer", "资源管理器": "explorer", "文件资源管理器": "explorer",
    "cmd": "cmd", "命令提示符": "cmd", "命令行": "cmd",
    "powershell": "powershell",
    "wt": "wt", "终端": "wt", "windows terminal": "wt",
    "taskmgr": "taskmgr", "任务管理器": "taskmgr",
    "control": "control", "控制面板": "control",
    "regedit": "regedit", "注册表": "regedit",
    "mstsc": "mstsc", "远程桌面": "mstsc",
    "snippingtool": "ms-screenclip:", "截图": "ms-screenclip:", "截图工具": "ms-screenclip:",
    "settings": "ms-settings:", "设置": "ms-settings:",
    "store": "ms-windows-store:", "应用商店": "ms-windows-store:", "微软商店": "ms-windows-store:",
    "photos": "ms-photos:", "照片": "ms-photos:",
    "camera": "microsoft.windows.camera:", "相机": "microsoft.windows.camera:",
    "clock": "ms-clock:", "时钟": "ms-clock:", "闹钟": "ms-clock:",
    "maps": "bingmaps:", "地图": "bingmaps:",
    # 常用软件（装了才打得开，没装会返回可读的失败说明）
    "edge": "msedge", "microsoft edge": "msedge", "浏览器": "msedge",
    "chrome": "chrome", "google chrome": "chrome", "谷歌浏览器": "chrome",
    "firefox": "firefox", "火狐": "firefox",
    "wechat": "WeChat", "微信": "WeChat",
    "qq": "QQ", "tim": "TIM",
    "dingtalk": "DingTalk", "钉钉": "DingTalk",
    "feishu": "Feishu", "lark": "Feishu", "飞书": "Feishu",
    "vscode": "Code", "vs code": "Code", "code": "Code",
    "word": "winword", "excel": "excel", "powerpoint": "powerpnt", "ppt": "powerpnt",
    "wps": "wps", "网易云音乐": "cloudmusic", "网易云": "cloudmusic", "qq音乐": "QQMusic",
    "steam": "steam", "obs": "obs64",
}


class WindowInfo:
    """一个顶层窗口（枚举结果）：hwnd + 所属进程 exe + 标题。"""

    __slots__ = ("hwnd", "pid", "exe", "title")

    def __init__(self, hwnd: int, pid: int = 0, exe: str = "", title: str = ""):
        self.hwnd = hwnd
        self.pid = pid
        self.exe = exe
        self.title = title

    def __repr__(self) -> str:
        return (f"WindowInfo(hwnd={self.hwnd}, pid={self.pid}, "
                f"exe={self.exe!r}, title={self.title!r})")


_win_api_cache = None  # None=没建过；{} = 非 Windows / 绑定失败；dict = 可用


def _win_api():
    """ctypes 的 Windows API 绑定（只建一次）；非 Windows 或失败返回 None。"""
    global _win_api_cache
    if _win_api_cache is not None:
        return _win_api_cache or None
    if platform.system() != "Windows":
        _win_api_cache = {}
        return None
    try:
        from ctypes import wintypes

        u32 = ctypes.WinDLL("user32", use_last_error=True)
        k32 = ctypes.WinDLL("kernel32", use_last_error=True)
        proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
        u32.EnumWindows.argtypes = [proc, wintypes.LPARAM]
        u32.EnumWindows.restype = wintypes.BOOL
        u32.IsWindowVisible.argtypes = [wintypes.HWND]
        u32.IsWindowVisible.restype = wintypes.BOOL
        u32.IsIconic.argtypes = [wintypes.HWND]
        u32.IsIconic.restype = wintypes.BOOL
        u32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
        u32.GetWindowTextLengthW.restype = ctypes.c_int
        u32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
        u32.GetWindowTextW.restype = ctypes.c_int
        u32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
        u32.GetWindowThreadProcessId.restype = wintypes.DWORD
        u32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
        u32.ShowWindow.restype = wintypes.BOOL
        u32.SetForegroundWindow.argtypes = [wintypes.HWND]
        u32.SetForegroundWindow.restype = wintypes.BOOL
        u32.BringWindowToTop.argtypes = [wintypes.HWND]
        u32.BringWindowToTop.restype = wintypes.BOOL
        u32.GetForegroundWindow.restype = wintypes.HWND
        k32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        k32.OpenProcess.restype = wintypes.HANDLE
        k32.QueryFullProcessImageNameW.argtypes = [
            wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR,
            ctypes.POINTER(wintypes.DWORD)]
        k32.QueryFullProcessImageNameW.restype = wintypes.BOOL
        k32.CloseHandle.argtypes = [wintypes.HANDLE]
        k32.CloseHandle.restype = wintypes.BOOL
        _win_api_cache = {"user32": u32, "kernel32": k32, "wintypes": wintypes}
    except Exception:
        _win_api_cache = {}
    return _win_api_cache or None


def _exe_of(api, pid: int) -> str:
    """进程 id → 可执行文件名（小写，如 wechat.exe）；拿不到（无权限等）返回空串。"""
    PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
    k32, wintypes = api["kernel32"], api["wintypes"]
    try:
        h = k32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, int(pid))
    except Exception:
        return ""
    if not h:
        return ""
    try:
        size = wintypes.DWORD(1024)
        buf = ctypes.create_unicode_buffer(1024)
        if not k32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
            return ""
        return os.path.basename(buf.value).lower()
    except Exception:
        return ""
    finally:
        try:
            k32.CloseHandle(h)
        except Exception:
            pass


def list_windows() -> list[WindowInfo]:
    """枚举可见的顶层窗口（按 z 序，最前面的在前）。非 Windows / 失败返回空列表。"""
    api = _win_api()
    if not api:
        return []
    u32, wintypes = api["user32"], api["wintypes"]
    proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    out: list[WindowInfo] = []

    def _cb(hwnd, _lparam):
        try:
            if not u32.IsWindowVisible(hwnd):
                return True
            n = int(u32.GetWindowTextLengthW(hwnd))
            title = ""
            if n > 0:
                buf = ctypes.create_unicode_buffer(n + 1)
                u32.GetWindowTextW(hwnd, buf, n + 1)
                title = (buf.value or "").strip()
            pid = wintypes.DWORD(0)
            u32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            out.append(WindowInfo(hwnd=int(hwnd), pid=int(pid.value),
                                  exe=_exe_of(api, pid.value), title=title))
        except Exception:
            pass
        return True

    try:
        cb = proc(_cb)   # 回调对象要在 EnumWindows 调用期间存活，先绑到局部变量
        u32.EnumWindows(cb, 0)
    except Exception:
        return out
    return out


def activate_window(hwnd: int) -> bool:
    """把窗口带到前台：最小化则先还原；必要时抖一下 ALT 键解除前台权限限制。"""
    api = _win_api()
    if not api:
        return False
    u32 = api["user32"]
    SW_SHOW, SW_RESTORE, VK_MENU, KEYEVENTF_KEYUP = 5, 9, 0x12, 0x0002
    try:
        u32.ShowWindow(hwnd, SW_RESTORE if u32.IsIconic(hwnd) else SW_SHOW)
        if u32.SetForegroundWindow(hwnd):
            return True
        # SetForegroundWindow 有前台权限规则（非前台进程调用常直接失败）：
        # 抖一下 ALT 键是社区常用解法，不行再退到 BringWindowToTop。
        u32.keybd_event(VK_MENU, 0, 0, 0)
        u32.keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0)
        if u32.SetForegroundWindow(hwnd):
            return True
        u32.BringWindowToTop(hwnd)
        return u32.GetForegroundWindow() == hwnd
    except Exception:
        return False


def _normalize(s) -> str:
    """应用名归一化：去引号 / 取文件名 / 去 .exe / 转小写。"""
    t = str(s or "").strip().strip("\"'")
    t = os.path.basename(t.replace("\\", "/"))
    if t.lower().endswith(".exe"):
        t = t[:-4]
    return t.strip().lower()


def _name_keys(name: str) -> list[str]:
    """一个应用名 → 一组候选匹配键（原名、文件名主干、别名目标）。"""
    keys: list[str] = []

    def add(v):
        k = _normalize(v)
        if k and k not in keys:
            keys.append(k)

    add(name)
    alias = APP_ALIASES.get(str(name or "").strip().lower()) or APP_ALIASES.get(_normalize(name))
    if alias:
        add(alias)
    return keys


def _window_match(w: WindowInfo, keys: list[str]) -> bool:
    stem = _normalize(w.exe)
    title = (w.title or "").lower()
    for k in keys:
        if not k or k.endswith(":") or "://" in k:
            continue
        if stem and (stem == k or (len(k) >= 3 and (k in stem or stem in k))):
            return True
        if len(k) >= 2 and k in title:
            return True
    return False


def _find_running(name: str, wins: list[WindowInfo]) -> WindowInfo | None:
    """在已运行的窗口里找目标应用；同类里优先标题非空的（更像主窗口）。"""
    keys = _name_keys(name)
    best = None
    for w in wins:
        if not _window_match(w, keys):
            continue
        if best is None or (not best.title and w.title):
            best = w
    return best


def find_start_menu_shortcut(name: str) -> str | None:
    """在开始菜单（用户 + 公共 Programs）里按名字找 .lnk/.url 快捷方式。

    覆盖绝大多数安装版软件（含中文名）：Windows 的应用注册表很多不在 PATH 里，
    但装完一定会在开始菜单留快捷方式。先找完全同名的，再退到包含关系。
    """
    key = _normalize(name)
    if not key:
        return None
    roots = []
    for env in ("APPDATA", "ProgramData"):
        base = os.environ.get(env)
        if base:
            roots.append(os.path.join(base, "Microsoft", "Windows", "Start Menu", "Programs"))
    partial = None
    for root in roots:
        if not os.path.isdir(root):
            continue
        for dirpath, _dirnames, filenames in os.walk(root):
            for fn in filenames:
                if not fn.lower().endswith((".lnk", ".url")):
                    continue
                stem = _normalize(os.path.splitext(fn)[0])
                if stem == key:
                    return os.path.join(dirpath, fn)
                if partial is None and len(key) >= 2 and (key in stem or stem in key):
                    partial = os.path.join(dirpath, fn)
    return partial


def resolve_app_targets(name: str) -> list[str]:
    """应用名 → 依次尝试的启动目标（路径 / 别名 / PATH / 快捷方式 / 原名兜底）。"""
    raw = str(name or "").strip().strip("\"'")
    if not raw:
        return []
    targets: list[str] = []

    def add(t):
        t = str(t or "").strip()
        if t and t not in targets:
            targets.append(t)

    if os.path.exists(raw):
        add(raw)                                   # 模型直接给了路径
    alias = APP_ALIASES.get(raw.lower()) or APP_ALIASES.get(_normalize(raw))
    if alias:
        add(alias)
    for cand in (raw, raw + ".exe"):
        p = shutil.which(cand)
        if p:
            add(p)                                 # PATH 里的可执行文件
    for cand in (raw, alias or ""):
        if cand:
            lnk = find_start_menu_shortcut(cand)
            if lnk:
                add(lnk)                           # 开始菜单快捷方式
    add(raw)                                       # ShellExecute 兜底：App Paths / 协议 URI
    return targets


def launch_target(target: str) -> bool:
    """启动一个目标（exe / 路径 / .lnk / .url / 协议 URI）；成功返回 True。

    Windows 走 ShellExecute（os.startfile）：能解析 App Paths、协议 URI 与快捷方式，
    比 subprocess 直接起 exe 覆盖更全；注册表里没有的会抛错，这里吞掉返回 False。
    """
    if not target:
        return False
    try:
        if platform.system() == "Windows":
            os.startfile(target)  # noqa: S606 —— 就是 ShellExecuteW，参数是用户/模型给的名字
        elif platform.system() == "Darwin":
            subprocess.Popen(["open", target])
        else:
            subprocess.Popen(["xdg-open", target])
        return True
    except Exception:
        return False


def open_app(name: str, *, windows=None, activate=None, launch=None,
             wait_max: float | None = None, sleep=time.sleep) -> tuple[bool, str]:
    """打开某个软件；已经在运行就切到它的窗口（还原最小化 + 置前），不重复开一个。

    顺序：先找已运行窗口（按进程名 / 窗口标题匹配）→ 别名 / PATH / 开始菜单快捷
    方式 / ShellExecute 逐个尝试启动 → 启动后轮询等窗口出现再置前。
    windows / activate / launch / sleep 是给测试注入的钩子，默认是上面的真实实现。
    """
    raw = str(name or "").strip()
    if not raw:
        return False, "open_app 缺少应用名（收到空参数）"

    win_list = windows or list_windows
    win_activate = activate or activate_window
    win_launch = launch or launch_target
    budget = APP_WAIT_MAX if wait_max is None else max(0.0, float(wait_max))

    def find():
        try:
            return _find_running(raw, win_list() or [])
        except Exception:
            return None

    hit = find()
    if hit is not None:
        if win_activate(hit.hwnd):
            label = hit.title or hit.exe or raw
            return True, f"已切到运行中的「{label}」窗口（{hit.exe or '进程未知'}）"
        return False, (f"「{hit.title or hit.exe or raw}」已经在运行，但没能把它切到前台"
                       f"（可以再试一次 open_app，或直接用坐标点任务栏图标）")

    targets = resolve_app_targets(raw)
    launched = None
    for t in targets:
        if win_launch(t):
            launched = t
            break
    if launched is None:
        tried = "、".join(targets) or raw
        return False, (f"没能打开「{raw}」：找不到这个应用（试过：{tried}）。"
                       f"可以改传完整路径（如 C:/Program Files/.../x.exe），或换一个更常见的名字。")

    if budget <= 0:
        return True, f"已启动「{raw}」（{os.path.basename(str(launched)) or launched}）"

    deadline = time.time() + budget
    while True:
        hit = find()
        if hit is not None:
            if win_activate(hit.hwnd):
                return True, f"已启动并切到「{hit.title or hit.exe or raw}」"
            return True, f"已启动「{raw}」（窗口已出现，但置前没生效，可以再试一次 open_app）"
        if time.time() >= deadline:
            break
        sleep(APP_POLL)
    return True, (f"已启动「{raw}」，但 {budget:.0f}s 内没等到窗口出现"
                  f"（界面可能还在加载，可以用 wait() 再等一会儿）")


# ── 动作执行 ───────────────────────────────────────────

def _mask_url(url):
    """日志用：隐藏 URL 查询串（防个别服务商把 token 拼在 URL 里被记入日志）。"""
    if not url:
        return url
    return re.sub(r'\?.*$', '?***', url)

def _loc(pt, W, H):
    """模型坐标 → 屏幕坐标，并钳制到屏幕范围内（防坐标幻觉越界）。

    换算后越界时告警：这是坐标系配错的典型信号（钳制会静默点到屏幕边缘），
    与其让人眼看点击偏了才发现，不如日志直接喊出来。
    """
    x, y = to_screen(pt, W, H)
    if not (0 <= x < W and 0 <= y < H):
        _warn(f"坐标 {pt} 换算后越界（{int(x)},{int(y)} 超出 {W}x{H}）——坐标系可能配错："
              f"当前 COORD_NORM={COORD_NORM}（0~999 归一化模型应设 norm1000；"
              f"绝对像素模型请确认 IMG_SCALE 与实际一致），已钳制到屏幕边缘")
    x = max(0, min(int(x), W - 1))
    y = max(0, min(int(y), H - 1))
    return x, y


def _clipboard_text(content, windows=None):
    """Windows 剪贴板按 CF_UNICODETEXT 约定用 CRLF，避免多行文本粘成一行。"""
    text = str(content)
    if windows is None:
        windows = platform.system() == 'Windows'
    if not windows:
        return text
    return text.replace('\r\n', '\n').replace('\r', '\n').replace('\n', '\r\n')


def _paste(content):
    time.sleep(0.1)
    pyperclip.copy(_clipboard_text(content))
    time.sleep(0.1)
    mod = 'command' if platform.system() == 'Darwin' else 'ctrl'
    pyautogui.hotkey(mod, 'v')


def execute_action(act, args, W, H, paste_text=None):
    """在屏幕上执行模型选择的动作。

    返回 (是否成功, 简短描述)。失败时调用方会把描述反馈给模型。
    """
    act = (act or '').lower()
    if act in OPEN_APP_ACTIONS:
        # 打开应用不需要 pyautogui：走系统 ShellExecute
        nm = ""
        for key in ("name", "app", "application", "target", "content", "value"):
            v = args.get(key)
            if isinstance(v, str) and v.strip():
                nm = v.strip()
                break
        if not nm:
            pos = args.get("_pos") or []
            if isinstance(pos, (list, tuple)) and pos:
                nm = str(pos[0]).strip()
            elif isinstance(pos, str):
                nm = pos.strip()
        if not nm:
            return False, f"open_app 缺少应用名参数（收到: {args}）"
        return open_app(nm)

    pt = extract_point(args)

    if act in ('click', 'left_single', 'left_click', 'tap'):
        if not pt:
            return False, f"click 缺少坐标参数（收到: {args}）"
        x, y = _loc(pt, W, H)
        pyautogui.moveTo(x, y, duration=0.05)
        pyautogui.click()
        return True, f"点击 ({x},{y})"

    if act in ('left_double', 'double_click', 'double'):
        if not pt:
            return False, f"left_double 缺少坐标参数（收到: {args}）"
        x, y = _loc(pt, W, H)
        pyautogui.moveTo(x, y, duration=0.05)
        pyautogui.doubleClick()
        return True, f"双击 ({x},{y})"

    if act in ('right_single', 'right_click', 'right'):
        if not pt:
            return False, f"right_single 缺少坐标参数（收到: {args}）"
        x, y = _loc(pt, W, H)
        pyautogui.moveTo(x, y, duration=0.05)
        pyautogui.click(button='right')
        return True, f"右键 ({x},{y})"

    if act == 'drag':
        sp = extract_point(args, ('start_point', 'start_box'), use_pos=False)
        ep = extract_point(args, ('end_point', 'end_box'), use_pos=False)
        if not (sp and ep):
            nums = re.findall(r'-?\d+(?:\.\d+)?', ' '.join(args.get('_pos') or []))
            if len(nums) >= 4:
                sp = (float(nums[0]), float(nums[1]))
                ep = (float(nums[2]), float(nums[3]))
        if not (sp and ep):
            return False, f"drag 缺少起止坐标参数（收到: {args}）"
        x1, y1 = _loc(sp, W, H)
        x2, y2 = _loc(ep, W, H)
        pyautogui.moveTo(x1, y1, duration=0.2)
        pyautogui.mouseDown()
        pyautogui.moveTo(x2, y2, duration=0.5)
        pyautogui.mouseUp()
        return True, f"拖拽 ({x1},{y1}) -> ({x2},{y2})"

    if act in ('hotkey', 'hot_key', 'key'):
        keys = [k for k in re.split(r'[\s+]+', (args.get('key') or '').strip()) if k]
        if not keys:
            return False, f"hotkey 缺少按键参数（收到: {args}）"
        if platform.system() == 'Darwin':
            keys = ['command' if k in ('cmd', 'command') else k for k in keys]
        else:
            keys = ['winleft' if k == 'cmd' else k for k in keys]
        pyautogui.hotkey(*keys)
        return True, f"快捷键 {'+'.join(keys)}"

    if act in ('type', 'write', 'input', 'paste'):
        content = args.get('content') or paste_text or ''
        if not content:
            return False, f"type 缺少内容参数（收到: {args}）"
        _paste(content)
        return True, f"输入 \"{content}\""

    if act == 'scroll':
        direction = (args.get('direction') or 'down').lower()
        try:
            mag = int(float(args.get('magnitude') or 5))
        except (TypeError, ValueError):
            mag = 5
        mag = max(1, min(mag, 20))
        if pt:
            x, y = _loc(pt, W, H)
            pyautogui.moveTo(x, y, duration=0.05)
        # Windows 的 mouse_event 滚轮 dwData 单位是 1/120 格（WHEEL_DELTA），
        # pyautogui 不做换算直接透传，scroll(5) 实际只滚 5/120 格 ≈ 几像素。
        # 乘 120 后 magnitude=1 恰好一格滚轮（约 3 行文本）。
        notches = mag * 120 if platform.system() == 'Windows' else mag
        pyautogui.scroll(notches if direction.startswith('up') else -notches)
        return True, f"滚动 {direction} {mag} 格"

    return False, f"未知动作 {act}（不在动作空间内）"


# ── 模式 ──────────────────────────────────────────────

def mode_screenshot():
    raw = take_screenshot()
    save_dir = RUN_DIR or PHOTOS_DIR
    timestamp = datetime.now().strftime("%Y%m%d_%H%M%S")
    filepath = os.path.join(save_dir, f"screenshot_{timestamp}.jpg")
    w, h = raw.size
    thumb = raw.resize((int(w * 0.70), int(h * 0.70)), Image.LANCZOS)
    thumb.convert('RGB').save(filepath, quality=68)
    print(filepath)
    return filepath


DEFAULT_ANALYZE_PROMPT = (
    "Analyze this screenshot in detail:\n\n"
    "1. Overall layout (top bar, sidebars, main area, bottom bar).\n"
    "2. Every visible interactive element (buttons, inputs, icons, menus) "
    "with its approximate position.\n\n"
    "Answer in Chinese, concise and clear."
)


def mode_analyze(client, custom_question=None):
    raw = take_screenshot()
    save_dir = RUN_DIR or PHOTOS_DIR
    timestamp = datetime.now().strftime("%Y%m%d_%H%M%S")
    view_path = os.path.join(save_dir, f"ai_view_analyze_{timestamp}.jpg")
    b64, _, _ = to_model_image(raw, save_path=view_path)
    prompt = custom_question if custom_question else DEFAULT_ANALYZE_PROMPT
    messages = [{"role": "user", "content": [
        {"type": "text", "text": prompt},
        {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{b64}"}},
    ]}]
    msg, _, _ = call_model(client, messages, label="分析")
    description = (msg.content or '').strip()
    print(f"截图路径：{view_path}")
    print(f"模型描述：{description}")


def mode_click(client, instruction):
    _, paste_text = parse_instruction(instruction)
    print(f"[目标] {instruction}")
    timestamp = datetime.now().strftime("%Y%m%d_%H%M%S")
    log_path = os.path.join(LOG_DIR, f"log_{timestamp}.txt")
    log_fh = open(log_path, 'w', encoding='utf-8')

    def log_write(text):
        log_fh.write(str(text) + '\n')
        log_fh.flush()

    global _RUN_LOG
    _RUN_LOG = log_write

    sw, sh = pyautogui.size()
    log_write("=" * 56)
    log_write(f"时间: {timestamp}")
    log_write(f"目标: {instruction}")
    log_write(f"模型: {MODEL}    端点: {_mask_url(API_BASE)}")
    log_write(f"配置: CALL_STYLE={CALL_STYLE}  COORD_NORM={COORD_NORM}  IMG_SCALE={IMG_SCALE}  IMG_QUALITY={IMG_QUALITY}  "
              f"HISTORY_IMG_MODE={HISTORY_IMG_MODE}  KEEP_THINK={KEEP_THINK}  "
              f"ENABLE_THINKING={ENABLE_THINKING or '未发送'}  MAX_TOKENS={MAX_TOKENS}  "
              f"TEMPERATURE={TEMPERATURE if TEMPERATURE is not None else '模型默认'}  "
              f"MAX_STEPS={MAX_STEPS}  API_WAIT_MAX={WAIT_MAX}  API_TIMEOUT={API_TIMEOUT}")
    log_write(f"屏幕: {sw}x{sh}")
    log_write("=" * 56)

    global RUN_DIR
    RUN_DIR = os.path.join(PHOTOS_DIR, f"run_{timestamp}")
    os.makedirs(RUN_DIR, exist_ok=True)

    # 轮次记录，永不裁剪：user 项 {'role','text'(不含反馈),'shot'(原始PIL截图),'b64'(当前质量编码缓存)}；
    # assistant 项 {'role','text'(去 think 后的 Thought+Action)}
    history = []
    feedback = None  # 失败反馈只随当前请求发送、不写入历史，成功后清空
    use_tools = (CALL_STYLE == 'tools')  # 端点拒绝 tools 时自动降级为文本协议
    stats = {'steps': 0, 'api_calls': 0, 'api_time': 0.0, 'tokens': 0}
    run_t0 = time.time()
    try:
        for step in range(1, MAX_STEPS + 1):
            step_t0 = time.time()
            print(f"\n--- 第 {step} 步 ---")
            log_write(f"--- [{datetime.now().strftime('%H:%M:%S')}] 第 {step} 步 ---")

            try:
                shot = take_screenshot()
            except pyautogui.FailSafeException:
                print("\n[中止] 触发紧急停止（鼠标在屏幕左上角）")
                log_write("触发 FAILSAFE 紧急停止")
                break

            b64, mw, mh = to_model_image(shot,
                                         save_path=os.path.join(RUN_DIR, f"step{step}.jpg"))
            W, H = shot.size
            img_kb = len(b64) * 3 / 4 / 1024  # base64 还原回字节数
            log_write(f"[截图] 屏幕 {W}x{H} → 发送 {mw}x{mh} JPEG q{IMG_QUALITY} "
                      f"({img_kb:.0f}KB) → step{step}.jpg")

            # 文字：首步带任务指令，之后用短句（指令已在历史首条）；反馈只进当前请求、不进历史
            base_text = USER_TEXT.format(inst=instruction) if step == 1 else CONTINUE_TEXT
            step_text = base_text
            if feedback:
                step_text += "\n\n" + feedback
                print("[反馈注入] 已把上一步失败告知模型")
                log_write(f"反馈注入: {feedback}")
            user_msg = {"role": "user", "content": [
                {"type": "text", "text": step_text},
                {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{b64}"}},
            ]}
            hist_msgs, n_aged = build_history_messages(history)
            sys_prompt = SYSTEM_PROMPT_TOOLS if use_tools else SYSTEM_PROMPT
            messages = [{"role": "system", "content": sys_prompt}] + hist_msgs + [user_msg]
            log_write(f"[请求] 消息 {len(messages)} 条（system 1 + 历史 {len(hist_msgs)} + user 1"
                      + (f"，历史降质图 {n_aged} 张" if n_aged else "")
                      + (f"，tools {len(TOOLS)} 个" if use_tools else "") + "）")

            try:
                msg, usage, api_cost = call_model(client, messages, label=f"步骤{step}",
                                                  tools=TOOLS if use_tools else None)
            except pyautogui.FailSafeException:
                raise
            except Exception as e:
                # 端点不支持 tools（本地 vLLM 未开 --enable-auto-tool-choice 等）→ 降级文本协议
                if use_tools and _looks_like_tools_error(e):
                    use_tools = False
                    print("[降级] 端点不支持 tools 参数，改用文本协议重试")
                    log_write(f"[降级] tools 请求被拒（{type(e).__name__}: {e}），本轮起改用文本协议")
                    try:
                        messages[0] = {"role": "system", "content": SYSTEM_PROMPT}
                        msg, usage, api_cost = call_model(client, messages, label=f"步骤{step}")
                    except pyautogui.FailSafeException:
                        raise
                    except Exception as e2:
                        print(f"[错误] 模型请求失败：{e2}")
                        log_write(f"[API失败] {type(e2).__name__}: {e2}")
                        time.sleep(2)
                        continue
                else:
                    print(f"[错误] 模型请求失败：{e}")
                    log_write(f"[API失败] {type(e).__name__}: {e}")
                    time.sleep(2)
                    continue

            stats['api_calls'] += 1
            stats['api_time'] += api_cost
            if usage and usage.get('total'):
                stats['tokens'] += usage['total']
            log_write(f"[API] 耗时 {api_cost:.1f}s  tokens: {usage if usage else '端点未返回用量'}")

            # tools 模式：tool_calls 优先（结构化，零解析歧义）；没有则退回文本解析
            text = (getattr(msg, 'content', None) or '').strip()
            tool_calls = getattr(msg, 'tool_calls', None) or []
            if tool_calls:
                fn = getattr(tool_calls[0], 'function', None)
                act = (getattr(fn, 'name', '') or '').strip().lower()
                raw_args = (getattr(fn, 'arguments', None) or '').strip()
                args = _parse_tool_args(raw_args)
                thought = _thought_from_text(text)
                log_write(f"[模型原文]\n<<<\n{text}\n[tool_call] {act}({raw_args})\n>>>")
                log_write(f"[解析] 动作={act}  参数={args}")
                hist_text = ((f"Thought: {thought}\n" if thought else '')
                             + f"Action: {act}({raw_args})")
            else:
                log_write(f"[模型原文]\n<<<\n{text}\n>>>")
                thought, act, args = parse_model_output(text)
                log_write(f"[解析] 动作={act}  参数={args}")
                hist_text = text
            if thought:
                print(f"[思考] {thought}")

            # 持续上下文：完整保留所有轮次，永不裁剪
            # （user 存不含反馈的文字+原始截图；assistant 默认存去 think 后的 Thought+Action，
            #   KEEP_THINK=on 时保留原始输出、思维链随每步重发；日志 [模型原文] 始终记全量）
            history.append({'role': 'user', 'text': base_text, 'shot': shot, 'b64': b64})
            history.append({'role': 'assistant',
                            'text': hist_text if KEEP_THINK == 'on' else strip_think(hist_text)})
            feedback = None  # 本轮反馈已随消息注入，用后即清

            if act in ('finished', 'finish', 'done'):
                print(f"[完成] {thought or '任务完成'}")
                log_write(f"[完成] {thought or '任务完成'}")
                break

            if act == 'call_user':
                print(f"[需人工] {thought or '模型请求用户介入'}")
                log_write(f"[需人工] {thought or '模型请求用户介入'}")
                break

            if act is None or act == 'wait':
                if act is None:
                    sec = UNKNOWN_WAIT  # 解析失败：画面没变，稍候换个姿势重试
                else:
                    sec = WAIT_MAX
                    try:
                        sec = min(WAIT_MAX, max(1, int(float(args.get('wait_sec') or WAIT_MAX))))
                    except (TypeError, ValueError):
                        sec = WAIT_MAX
                print(f"[等待] {sec}秒" + ("（模型未输出有效动作）" if act is None else ""))
                log_write(f"等待{sec}秒" + ("（解析失败）" if act is None else ""))
                if act is None:
                    if use_tools:
                        feedback = ("[System feedback] You called no tool. Call exactly one tool, "
                                    "e.g. click(point={'x': 500, 'y': 500}).")
                    else:
                        feedback = ("[System feedback] No valid action found in your last reply. "
                                    "Output exactly one action from the action space:\n"
                                    "Thought: ...\n"
                                    "Action: click(point='<point>960 540</point>')")
                    log_write("已注入格式纠正反馈")
                time.sleep(sec)
                continue

            try:
                ok, desc = execute_action(act, args, W, H, paste_text)
            except pyautogui.FailSafeException:
                print("\n[中止] 触发紧急停止（鼠标在屏幕左上角）")
                log_write("触发 FAILSAFE 紧急停止")
                break
            except Exception as e:
                ok, desc = False, f"执行出错: {e}"

            stats['steps'] += 1
            print(f"[动作] {desc}" if ok else f"[失败] {desc}")
            log_write(f"[执行] {'成功' if ok else '失败'} - {desc}")
            if ok:
                feedback = None
            else:
                feedback = (f"[System feedback] The last action {act} failed: {desc}. "
                            "Do not repeat it; re-observe the screenshot and choose a different action.")
            wait_settle()  # 画面稳定即进入下一步；模型可用 wait() 要求更长等待
        else:
            print(f"已达到最大步数 {MAX_STEPS}，停止")
            log_write(f"达到最大步数 {MAX_STEPS}")
    finally:
        log_write("=" * 56)
        log_write(f"运行统计: 动作 {stats['steps']} 次 | API 调用 {stats['api_calls']} 次 | "
                  f"tokens {stats['tokens']} | API 累计 {stats['api_time']:.1f}s | "
                  f"总耗时 {time.time() - run_t0:.1f}s")
        log_fh.close()
        print(f"\n[日志] {log_path}")
        print(f"[图片] {RUN_DIR}")


# ── 入口 ──────────────────────────────────────────────

def main():
    if len(sys.argv) < 2:
        print("用法：")
        print("  python main.py --screenshot                 全屏截图")
        print("  python main.py --analyze [问句]             截图并分析界面")
        print('  python main.py "<指令>"                    连续自动操作（如 "发微信给哥哥说你好"）')
        sys.exit(1)

    client = OpenAI(api_key=API_KEY, base_url=API_BASE)
    arg = sys.argv[1]

    if arg == '--screenshot':
        mode_screenshot()
    elif arg == '--analyze':
        question = sys.argv[2] if len(sys.argv) > 2 and not sys.argv[2].startswith('--') else None
        mode_analyze(client, question)
    else:
        mode_click(client, arg)


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        print("\n已手动中止 (Ctrl+C)")
