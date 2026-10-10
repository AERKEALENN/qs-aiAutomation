# QSai 桌面自动化

基于 [UI-TARS-1.5-7B](https://github.com/bytedance/UI-TARS) 视觉大模型的桌面自动化工具。模型直接看截图定位坐标并决定动作，完成多步骤桌面操作。

## 工作原理

1. 截取全屏 → 作为图像发给 UI-TARS
2. 默认走 **JSON Schema 工具调用**（OpenAI Function Calling 标准，`CALL_STYLE=tools`）：动作空间以 `tools` 参数下发、服务端自动套最优模板，模型返回结构化 `tool_calls`（坐标直接是 JSON 数字，零解析歧义）；`CALL_STYLE=text` 切回 `Thought: .../Action: ...` 文本协议（UI-TARS 系模型原生格式，解析带独立行兜底），端点拒绝 tools 时也会自动降级到文本协议
3. 本地解析坐标，用 pyautogui 执行点击 / 双击 / 右键 / 拖拽 / 输入 / 滚动 / 快捷键
4. 每步重新截图、携带**完整动作历史**（持续上下文，永不裁剪；任务指令只随第 1 步发送，之后用短句衔接），循环直到模型输出 `finished()`
5. 上下文瘦身：历史截图可按 `HISTORY_IMG_MODE` 降质发送（`recent2` 只保留最近 2 张高清、更早的缩一半+低质量；`text_only` 历史不带图），且只保留最近 `HISTORY_IMG_MAX` 张（默认 6，更早的退化为纯文本，prompt 不随步数无限膨胀）；失败反馈只随当轮请求发送、不占历史；历史回复只保留去 `<think>` 思维链后的 Thought+Action（`KEEP_THINK=on` 可保留）
6. 自愈机制：动作执行失败（未知动作 / 缺参数 / 异常）会作为系统反馈注入下一轮请求，模型自我纠正；模型坐标越界时自动钳制到屏幕范围内
7. 提速：动作后等画面稳定即继续（连续两帧一致即返回，上限 1.2s，不再固定 sleep 1s）；历史图编码结果缓存（同一张图不重复编码）；截图优先 mss；模型输出无法解析时等 5s 重试

不依赖 UI Automation / 控件树枚举，任何界面（包括自绘、游戏外普通应用画面）都能操作，只要模型看得清。

## 快速开始

### 1. 安装依赖

```bash
pip install -r requirements.txt
```

### 2. 部署 UI-TARS-1.5-7B

需要一个 OpenAI 兼容的视觉模型接口。常见方式：

- 本地 vLLM：`vllm serve ByteDance-Seed/UI-TARS-1.5-7B`（默认 `http://127.0.0.1:8000/v1`）
- 或任意托管了 `ui-tars-1.5-7b` 的 OpenAI 兼容平台

### 3. 配置

复制环境变量模板并填写：

```bash
cp .env.example .env
```

| 变量 | 必填 | 说明 |
|------|------|------|
| `API_BASE` | ✅ | OpenAI 兼容接口地址 |
| `MODEL` | ✅ | 模型名，如 `ui-tars-1.5-7b` |
| `API_KEY` | ✅ | API 密钥（本地部署填 `EMPTY`） |
| `API_TIMEOUT` | | 请求超时秒数，默认 `120` |
| `API_WAIT_MAX` | | `wait()` 动作最大秒数，默认 `5` |
| `MAX_STEPS` | | 最大执行步数，默认 `15` |
| `IMG_SCALE` | | 截图发给模型前的缩放（0~1]，默认 `1.0`；坐标自动还原 |
| `COORD_NORM` | | 坐标刻度：`pixel`=绝对像素（UI-TARS 系）；`norm1000`=0~999 归一化（Qwen3-VL、Nex-N2.5 Pro、Ling-3.0-flash-VL）。配错的表现是点击系统性偏移，坐标换算越界时程序会在日志里告警 |
| `IMG_QUALITY` | | 发送截图的 JPEG 压缩质量（1~100），默认 `90`；也接受 `0.75` 这类比例写法（自动换算为 75） |
| `HISTORY_IMG_MODE` | | 历史截图发送方式：`full`=全部按当前质量（默认）；`recent2`=最近 2 张高清、更早的降质（再缩一半、质量≤40）；`text_only`=历史不带图只留文字。坐标始终以当前截图为基准，历史图降质不影响定位 |
| `HISTORY_IMG_MAX` | | 历史截图最多保留张数（最近 N 张，更早的退化为纯文本），默认 `6`；`0`=不限。长任务 prompt 大小封顶，prefill 不再随步数变慢 |
| `KEEP_THINK` | | 历史回复是否保留 `<think>` 思维链：`off`=剥掉只留 Thought+Action（默认）；`on`=原样保留并随每步重发 |
| `ENABLE_THINKING` | | 思考开关（请求层面）：留空=不发字段、跟随端点默认（默认）；`on`=请求开启思考；`off`=请求关闭思考（省 token） |
| `ENABLE_THINKING_FIELD` | | 思考字段名：`enable_thinking`（默认）或 `enableThinking`，随端点而定 |
| `MAX_TOKENS` | | 单次回复 token 上限，默认 `8192`；思维链与动作共用此额度，推理模型别调小（否则想完了没额度输出动作） |
| `TEMPERATURE` | | 采样温度：留空=请求里不带该参数、跟随模型自身默认（推荐）；`0`=贪心解码。各模型官方推荐值不同（如 Ling 3.0 思考模式推荐 0.6） |
| `CALL_STYLE` | | 调用风格：`tools`=JSON Schema 工具调用（OpenAI Function Calling 标准，多模型通用，默认）；`text`=Thought/Action 文本协议（UI-TARS 系模型）。端点拒绝 tools 时自动降级 |

### 4. 使用

```bash
# 连续自动化操作
python main.py "发微信给哥哥说你好"

# 截图分析界面
python main.py --analyze "这个界面有什么功能？"

# 纯截图
python main.py --screenshot
```

支持便捷写法：`"打开记事本并输入 hello"` —— 模型执行 `type` 未给出内容时，自动使用 `并输入` 后面的文本。`type` 的 `content` 可以包含换行符，粘贴时会被保留。

## 动作空间

| 动作 | 执行 |
|------|------|
| `click(point='(x,y)')` | 移动并左键单击 |
| `left_double(point='(x,y)')` | 双击 |
| `right_single(point='(x,y)')` | 右键单击 |
| `drag(start_point=..., end_point=...)` | 按住拖拽 |
| `hotkey(key='ctrl c')` | 组合快捷键 |
| `type(content='xxx')` | 剪贴板粘贴输入（支持中文、emoji 和多行文本；Windows 下按剪贴板规范转 CRLF） |
| `open_app(name='记事本')` | 打开软件；已在运行就直接切到它的窗口（不重复开一个） |
| `scroll(point=..., direction='up/down', magnitude=n)` | 滚动 n 格滚轮（Windows 下已修正滚轮单位） |
| `wait()` | 等待界面加载（不超过 `API_WAIT_MAX`） |
| `finished()` | 任务完成，结束 |
| `call_user()` | 无法继续，请求人工介入 |

## 输出

- `photos/run_时间戳/stepN.jpg` — 每步发送给模型的截图
- `logs/log_时间戳.txt` — 详细运行日志（配置快照、每步截图信息、模型原文、解析结果与坐标、token 用量、运行统计）

## 紧急停止

把鼠标快速甩到屏幕左上角即可触发 pyautogui 的 FAILSAFE 中止。

## 许可证

MIT
