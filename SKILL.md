# SKILL.md

基于 UI-TARS-1.5-7B 视觉大模型的桌面自动化工具，模型直接看截图定位坐标，用自然语言指令完成多步骤桌面操作。

## 用法

```bash
python main.py "发微信给哥哥说你好"
```

常用指令：

```bash
python main.py "<自然语言任务>"     # 连续自动操作
python main.py --analyze "<问题>"   # 仅截图并分析界面
python main.py --screenshot         # 仅截图
```

## 工作流程

1. 截取全屏发给 UI-TARS
2. 默认 JSON Schema 工具调用（`tools` 参数下发动作空间，模型返回结构化 `tool_calls`）；`CALL_STYLE=text` 切回 UI-TARS 文本协议（解析带独立行兜底）
3. 本地解析并执行动作，每步携带完整动作历史（持续上下文，永不裁剪；任务指令只随第 1 步发送，历史截图可按 `HISTORY_IMG_MODE` 降质、且只保留最近 `HISTORY_IMG_MAX` 张（默认 6），历史回复已去思维链），循环直到 `finished()`
4. 提速：动作后等画面稳定即继续（连续两帧一致即返回，上限 1.2s）；历史图编码缓存；截图优先 mss；输出无法解析时等 5s 重试

## 配置

复制 `.env.example` 为 `.env` 并填入：

- `API_BASE` / `MODEL` / `API_KEY` — OpenAI 兼容接口（需部署 UI-TARS-1.5-7B，本地 vLLM 密钥填 `EMPTY`）
- `API_WAIT_MAX` — `wait()` 动作最大秒数
- `MAX_STEPS` — 最大执行步数
- `IMG_SCALE` — 截图缩放（1.0 原始分辨率，坐标自动还原）
- `COORD_NORM` — `pixel`（官方权重）或 `norm1000`（归一化坐标的部署，如 Qwen3-VL 系列）
- `IMG_QUALITY` — 发送截图的 JPEG 压缩质量（1~100，默认 90；也接受 0.75 这类比例写法）
- `HISTORY_IMG_MODE` — 历史截图发送方式：`full`（默认，全部高清）/ `recent2`（最近 2 张高清、更早降质）/ `text_only`（历史不带图最省 token）
- `HISTORY_IMG_MAX` — 历史截图最多保留张数（默认 6，`0`=不限）：长任务 prompt 大小封顶
- `KEEP_THINK` — 历史回复是否保留 `<think>` 思维链（`off` 默认剥掉 / `on` 保留重发）
- `ENABLE_THINKING` — 思考开关（请求层面）：留空跟随端点默认 / `on` 开思考 / `off` 关思考；字段名用 `ENABLE_THINKING_FIELD` 选 `enable_thinking`（默认）或 `enableThinking`
- `MAX_TOKENS` — 单次回复 token 上限（默认 1024，开思考时建议调大）
- `CALL_STYLE` — 调用风格：`tools`（默认，JSON 工具调用，多模型通用）/ `text`（UI-TARS 文本协议）

## 示例

```bash
# 发消息
python main.py "打开微信，给文件传输助手发送你好"

# 带内容输入
python main.py "在浏览器里打开百度并输入 Python 教程"

# 多步骤任务
python main.py "打开记事本，输入 hello world，保存到桌面"

# 分析当前界面
python main.py --analyze "这个窗口有哪些可以点击的按钮？"

# 仅截图
python main.py --screenshot
```

## 紧急停止

把鼠标快速甩到屏幕左上角即可中止。
