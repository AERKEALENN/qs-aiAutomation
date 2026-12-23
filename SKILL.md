# SKILL.md

基于视觉大模型的 Windows / Linux（X11）桌面自动化工具（Rust + Tauri）。模型直接看截图定位坐标，用自然语言指令完成多步骤桌面操作，支持 DeepSeek-V4.1-Flash / OpenAI GPT-6 / Anthropic Claude 5.5 / Google Gemini 4/3.8 / 通义千问 Qwen3-VL、Qwen3.8 / 智谱 GLM-V / Kimi K2.6、K2.5 / 豆包 Seed / UI-TARS 1.5、2 / Holo2 / UI-Venus-2 / GUI-Owl 1.5 / MAI-UI / Ling-3.0 等。

## 运行方式

```bash
# 开发运行（弹出桌面界面）
cargo tauri dev

# 构建可执行文件
cargo tauri build --no-bundle
# Windows 产物：src-tauri/target/release/qsai-desktop-automation.exe
# Linux 产物：  src-tauri/target/release/qsai-desktop-automation

# 运行测试
cargo test --manifest-path src-tauri/Cargo.toml
```

Linux 需要 X11/Xorg 会话（不支持原生 Wayland）与桌面合成器；Debian/Ubuntu 构建依赖：
`sudo apt install build-essential curl wget file pkg-config libssl-dev libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev libxdo-dev libayatana-appindicator3-dev libasound2-dev`。
Linux 键鼠/截图/HUD 区域/剪贴板分别使用 XTest/XGetImage/XShape/CLIPBOARD（内置 x11rb，无需 xdotool/xclip）；`open_app` 使用 PATH、`.desktop` 与 `gio`/`xdg-open`；Linux 暂不替换系统光标，保持桌面原光标。

界面操作：

- **极简 HUD**：启动后透明窗口覆盖主屏工作区，只有可见控件接收鼠标，其余区域点击穿透；界面基于 AERKEALENN UI 风格（黑白线稿、单一主题色、深浅色跟随系统），不使用全屏半透明遮罩或 Acrylic 雾化，屏幕始终清晰可见；窗口默认始终置顶且无任务栏图标，未提供置顶开关，避免取消置顶后找不到窗口：
  - **顶栏自动收起**（屏幕上方水平居中、展开时 36px 高）：未使用且鼠标不在顶栏附近时自动收起——原生窗口真正缩成屏幕顶端居中的 200×2px 蓝色细线小窗（不是整屏透明窗盖住桌面，因此不会影响浏览器网页的输入/遮挡/滚动），只有这 2px 细线属于 HUD；收起后只有鼠标移到这 200×2 蓝色细线本身才触发唤出，打开二级窗口/确认窗/倒计时、任务运行时也会恢复整屏 HUD 窗口并展开顶栏；展开后鼠标在顶栏范围内保持展开，离开约 2.5 秒后播放顶栏收拢成蓝线的动画并收起回 200×2 小窗，鼠标移到蓝线上时蓝线反向展开成完整顶栏（按钮淡入）；
  - **顶栏**（展开时）：中心是一枚不接收点击的运行状态点（颜色表示空闲 / 运行中 / 已暂停 / 完成 / 停止 / 出错），左侧为 **任务 / 运行 / 开始执行 / 暂停继续**，右侧为 **强制停止 / 语音实时操作 / 设置 / 关闭**，均取自开源 Lucide 图标库（ISC）；配置填好时悬停“开始执行”图标与下划线变为主题蓝，未配置完成时按钮禁用；点击“开始执行”：空任务时弹出任务窗口；已有任务时，确认窗关闭则弹出小小确认窗，确认窗打开时再次点击开始按钮立即开始按钮下方的 3、2、1 倒计时，倒计时结束才执行；运行中“开始执行”原地变为旋转的正在执行图标且保持可见，任务/运行/设置暂时隐藏，暂停与强制停止保持可用；只有图标按钮本身拦截鼠标，顶栏空白、中心状态点和下方区域都原生点击穿透，点击图标不抢键盘焦点；二级窗口打开时仍只保留窗口与顶栏的点击区域（不铺满整屏，避免闪烁），点击窗口外空白区域后窗口失焦即自动关闭，全部关闭后焦点自动还给之前的应用；HUD 内禁用浏览器默认右键菜单；
  - **任务二级窗口**（铅笔图标）：自然语言指令（`Ctrl+Enter` 启动，已有任务同样需确认并再次触发）、快捷示例、“界面分析 / 截图”；
  - **运行二级窗口**（图表图标）：“概览”（遥测 / 分析结果 / 最新截图）与“日志”两个标签页；
  - **设置二级窗口**（齿轮图标）：全部配置；二级窗口一次只开一个，点击窗口外空白区域（窗口失焦）或关闭按钮即可关闭，任务运行时自动关闭。所有二级窗口都在顶栏下方居中，按内容使用合适宽度，运行窗口切换页签时保持稳定高度。
- **纯图形化配置**：不使用 `.env` 或任何环境变量。点击顶栏“设置”打开设置对话框：
  - “模型与提供商”页签：在“当前使用模型”切换提供商/模型；新增/编辑/删除 OpenAI 兼容提供商及其模型（内置 DeepSeek 官方、OpenAI 官方、Anthropic Claude 官方、Google Gemini 官方、通义千问 Qwen、智谱 GLM-V、月之暗面 Kimi、火山方舟豆包 Seed、UI-TARS 2 接入点、UI-TARS 1.5 本地、Holo2 本地、UI-Venus-2 本地、GUI-Owl 1.5 本地、MAI-UI 本地预设一键填充；OpenCode、OpenRouter 等第三方网关不内置预设，可手动新增自定义提供商，Ling 3.0 等模型也可自定义添加），填写 API 密钥；提供商表单支持 **“获取模型”**：调用 `{API Base}/models` 拉取可用模型名，勾选后一键添加到模型编辑器（编辑已有提供商且密钥留空时沿用本机已保存密钥，密钥只在后端使用、不回显不写日志）；保存后自动写入同目录 `providers.json`；可展开“当前配置”查看生效参数快照
  - “全局运行设置”页签：首 token 超时、wait 动作上限、最大步数、JPEG 质量、历史截图模式与数量、是否保留历史思维链
  - “语音模式”页签：选择 DeepSeek 语音识别复用的提供商（仅列出 API Base 指向 `api.deepseek.com` 的提供商，调用官方 `/v1/tools/asr`，密钥复用且不回显）；可开关判定 AI 过滤，开启时选择独立的判定 AI 提供商/模型，关闭时经本地语气词过滤后的文字直接作为指令使用
- **语音实时操作**：顶栏麦克风按钮开启/关闭（空闲与运行中均可开启；收起为蓝线时轻微呼吸提示）。16kHz 单声道采集 + 能量 VAD 分段；说话中每约 2.4 秒把当前段上传 DeepSeek ASR 获取增量实时字幕，停顿约 0.7 秒后整段定稿；每段文字先用本地规则自动过滤语气词/口头禅（如“嗯、啊、呃、那个、就是、然后”及英文 `um`/`uh`，也清理夹在句中的纯语气词；整段只有语气词直接丢弃并记为已过滤），再交给独立的判定 AI（严格 JSON）过滤无意义内容与整理指令（可在语音设置关闭判定 AI，关闭后直接采用本地过滤后的转写文字），有效指令空闲时写入任务指令并直接启动任务（不经过倒计时；任务结束后语音监听仍持续，随时可再开口启动新任务），任务运行时进入待插入队列，在下一步请求中作为“用户语音指令”注入；正在 `wait` 时立即打断并告诉模型原定、已等待和剩余秒数；暂停中收到有效语音自动恢复。字幕条显示在独立点击穿透浮层窗口中，不抢焦点、不拦截鼠标（本程序截图时同样排除）；关闭语音或退出时取消在途请求并停止采集
- **任务执行视图**：任务运行时关闭全部二级窗口，顶栏只保留旋转的正在执行图标（原“开始执行”按钮原地变化）、强制停止与关闭；右下角显示 320px 宽的紧凑“当前决策”卡片——只显示当前步骤最近 3 行思维链 / 思考和正在执行的工具调用（名称 / 单行参数 / 结果或错误），不保留历史步骤；任务结束后卡片自动隐藏，顶栏恢复为极简图标栏；模型调用 `finished()` 正常完成任务时播放一次完成动画（顶栏开始按钮变为正在画勾的绿色对勾并轻微弹跳、顶栏下划线扫过、状态点弹开，不新增拦截区域，停止/出错/分析完成不播放）
- **蓝色鼠标指针图标与 AI 运行光标**：应用与安装包图标是透明背景的蓝色简约鼠标指针（无尾巴的高挑圆角箭头，加粗空心描边，整体向左上倾斜 12°，蓝色渐变）；Windows 下任务运行、AI 操作电脑期间，系统光标（箭头 / 文本选择 / 链接 / 缩放等常见形态）全部切换为同款蓝色指针（热点在指针尖端），并临时关闭 Windows 鼠标指针阴影使 AI 光标无阴影；手动停止、暂停、任务完成或关闭程序后自动恢复用户原光标与阴影设置（Linux 下暂不替换系统光标）
- **模型截图看不到界面、其他截图软件正常可见、界面不最小化**：本程序自己截图时（任务每一步、界面分析、仅截图）仅在截图瞬间临时排除主窗口与语音字幕浮层，截完立即恢复，所以模型截图与“仅截图”看不到 HUD，而其他截图软件/录屏/远程控制（含 Windows 上的 NVIDIA ShadowPlay/即时重放）都能正常看到和录制完整界面；Windows 使用 DWM `DWMWA_CLOAK` 遮盖且不使用 `SetWindowDisplayAffinity`（WDA 会触发 NVIDIA 录屏保护并中止录制）；Linux X11 使用 XShape 临时把 HUD 窗口收缩为 1×1 后截取根窗口再恢复形状。动作后的自动稳定等待保持 HUD 显示，只在比较截图时屏蔽 HUD 区域；主窗口禁用系统最小化并在后台守护恢复；模型动作点落在当前决策卡片上时卡片会自动换到屏幕另一侧，落在顶栏上临时隐藏顶栏，只有动作同时覆盖左右两侧时才临时最小化，动作结束立即恢复并归还焦点
- 顶栏开始执行或在任务二级窗口的指令框中按 `Ctrl+Enter` 启动任务：空任务先填写；已有任务时确认窗关闭则先弹出小确认窗，确认窗打开时再次点击开始（或再次按 `Ctrl+Enter`）才进入开始按钮下方的 3、2、1 倒计时，倒计时结束才执行；在任务二级窗口点击“截图并分析” / “仅截图”分析当前桌面或保存截图
- **暂停 / 继续**：任务运行中点击顶栏暂停/继续按钮可手动暂停或恢复；任务过程中用户移动鼠标时，系统光标立即恢复原光标并自动暂停，鼠标静止超过 2 秒后显示 3、2、1 倒计时，倒计时期间再次移动鼠标会取消倒计时重新等待，保持静止 3 秒后自动继续。无论手动还是自动暂停，继续后都会先重新截取最新屏幕，并在下一次模型请求中明确告知 AI“刚才用户暂停过且可能操作过电脑”，要求先根据最新截图重新观察；暂停期间不发新请求，未完成的 wait 动作不写入历史；AI 自己移动鼠标不会触发自动暂停
- 运行中按全局 `Ctrl+C` 或点击“强制停止”立刻停止；鼠标甩到屏幕左上角触发 FAILSAFE

## 工作流程

1. 截取全屏（物理像素）发给模型（Windows GDI；Linux X11 `XGetImage` 根窗口）
2. 默认 JSON Schema 工具调用（`tools` 参数下发动作空间，模型返回结构化 `tool_calls`；历史按标准 `assistant(tool_calls)` + `role=tool` 结果回传，兼容 arguments 二次编码）；模型配置为 `text` 时切回 UI-TARS 文本协议。兼容 `<thinking>` / `<tool_call>` JSON / 纯 JSON 动作 / `Click(x,y)` / `Click(box=(x,y))` / `start_box` 等格式，动作名与参数别名自动规范化
3. 本地解析并执行动作（Windows：SendInput / 剪贴板 / ShellExecute；Linux X11：XTest / CLIPBOARD / PATH + `.desktop` + `xdg-open`）；执行前做 HUD 避让；流式正文/思维链增量与工具调用/结果推送到“当前决策”卡片；每步携带完整动作历史（任务指令只随第 1 步发送；历史截图按“全局运行设置”中的模式降质/限制张数，历史回复默认去思维链），循环直到 `finished()`
4. 提速：动作后等画面稳定即继续（至少观察到一次画面变化后，连续两帧一致才返回；画面始终未变化时最多等 1.2s）；历史图编码缓存；输出无法解析时等 5s 重试

## 配置（全部在图形界面完成）

数据保存在程序数据目录的 `providers.json`（开发时为项目根目录，安装版为 exe 同目录；`logs/`、`photos/` 也在同目录；Linux 下若可执行文件目录不可写则回退到 `$XDG_CONFIG_HOME/qsai-desktop-automation` 或 `~/.config/qsai-desktop-automation`）。`providers.json` 可能包含 API 密钥，已 gitignore；界面与日志不回显密钥；解析失败会提示并回退，保存前自动备份 `providers.json.bak`。`providers.example.json` 仅作格式参考，无需手动编辑。

### 全局运行设置（设置 → 全局运行设置）

- **首 token 超时**（`api_timeout`，默认 15 秒）：流式请求只限制首 token 等待时间，收到首 token 后继续接收完整输出
- **wait 动作上限**（`wait_max`，默认 10 秒）：`wait()` 动作最大等待秒数
- **最大步数**（`max_steps`，默认 25）：单任务最多执行步数
- **JPEG 质量**（`img_quality`，默认 88，1~100）：发送截图的压缩质量
- **历史截图模式**（`history_img_mode`，默认 `recent2`）：`full` 全部保留 / `recent2` 最近 2 张高清、更早降质 / `text_only` 历史不带图
- **历史截图最多张数**（`history_img_max`，默认 6，`0`=不限）
- **保留历史思维链**（`keep_think`，默认关闭）：是否保留历史回复的 `<think>` 内容

### 语音模式（设置 → 语音模式）

- `voice.asr_provider`：仅支持 API Base 指向 `api.deepseek.com` 的提供商（UI 与保存校验都会排除其他提供商）；复用该提供商的 API Base 与密钥调用 DeepSeek 官方语音转文字 `POST {API Base}/v1/tools/asr`（16-bit PCM WAV，自动语言检测，单段 ≤ 120 秒 / ≤ 8 MiB；非流式，程序用分段重传显示实时字幕）
- `voice.judge_enabled`：是否启用判定 AI，默认 `true`；设为 `false` 时跳过判定 AI，本地语气词过滤后的转写文字直接作为指令使用
- `voice.judge_provider` / `voice.judge_model`：独立于任务模型的判定 AI，过滤无意义语音并整理有效指令（关闭判定 AI 时不校验、不调用）
- 配置保存在 `providers.json` 的 `voice` 字段；密钥不返回前端、不写日志

### 提供商与模型（设置 → 模型与提供商）

- 提供商级：显示名称、API Base、API 密钥（本地部署可填 `EMPTY`）
- 模型级：
  - `coord_norm` 坐标约定：`pixel`（绝对像素，UI-TARS / DeepSeek / Claude / OpenAI / 豆包等）、`norm1000`（0~999 归一化，Qwen3-VL / Qwen3.8 / Gemini / GLM-V / Kimi / Holo2 / UI-Venus-2 / GUI-Owl / Ling-3.0 等）或 `norm1`（0.0~1.0 归一化，个别输出 0~1 坐标的模型）
  - `call_style` 调用风格：`tools`（默认，JSON Schema 工具调用，多模型通用）或 `text`（UI-TARS 系 Thought/Action 文本协议）；端点拒绝 tools 时自动降级
  - `img_scale` 截图缩放（默认 1.0 原始分辨率）；`pixel` 模式下系统提示、工具描述与当前用户消息都会写明实际发送图的宽高（如 1536x864），坐标按实际发送图尺寸精确还原，非 1.0 缩放也能准确点击
  - `max_tokens` 单次回复 token 上限（默认 8192，开思考建议调大，DeepSeek 思考模式建议 32768 起）
  - `temperature` 采样温度：留空=模型默认；0~2
  - `enable_thinking` 思考开关：跟随端点默认 / 开启 / 关闭；`enable_thinking_field` 思考字段：自动（DeepSeek / Kimi / 智谱 GLM 用 `thinking` 对象，否则 `enable_thinking`）/ `enable_thinking` / `enableThinking` / `thinking`
  - `reasoning_effort` 思考强度：`none` / `low` / `high` / `max`（留空=端点默认）
  - `pass_reasoning` 推理回传：`auto`（DeepSeek / Kimi / 智谱 GLM 开启思考时自动回传历史 `reasoning_content`）/ `on` / `off`
- 响应字段适配：OpenAI 官方端点或 `gpt-5` / `gpt-6` / `o1` / `o3` / `o4` 模型自动发送 `max_completion_tokens`（拒绝旧 `max_tokens`），其他端点保持 `max_tokens`
- DeepSeek 最新模型：选“DeepSeek 官方”预设（`https://api.deepseek.com` + `deepseek-flash` + `pixel` + `tools` + 32768 + `low`）；`deepseek-v4-pro` 不支持视觉
- 其他内置预设：OpenAI 官方（GPT-6，`max_completion_tokens`）、Anthropic Claude 官方（OpenAI 兼容层，Claude 5.5 系列）、Google Gemini 官方（Gemini 4/3.8，norm1000）、通义千问 Qwen（qwen3-vl-plus/flash、qwen3.8-flash）、智谱 GLM-V（glm-4.6v/flash、glm-5v-turbo）、月之暗面 Kimi（kimi-k2.6/2.5，自动回传 reasoning_content）、火山方舟豆包 Seed（2.2-turbo / 2.1-pro）与 UI-TARS 2 接入点、UI-TARS 1.5 本地、Holo2、UI-Venus-2、GUI-Owl 1.5、MAI-UI（norm1000）
- OpenCode / OpenRouter 等第三方网关不再内置预设：在“新增提供商”手动填写即可；API Base 包含 `opencode`（不区分大小写）时程序自动附加 `x-opencode-session` 与专用 `User-Agent`，`ling` 等模型可自定义添加

## 示例任务

- `在桌面新建文本文档并输入 hello world`
- `打开微信，给文件传输助手发送你好`
- `在浏览器里打开百度并输入 Python 教程`
- `打开记事本，输入 hello world，保存到桌面`
- 分析界面：点击顶栏铅笔图标打开任务二级窗口，在“分析问题”填 `这个窗口有哪些可以点击的按钮？` 点击“截图并分析”
- 仅截图：点击“仅截图”

## 紧急停止

- 全局 `Ctrl+C`：立刻强制停止当前运行（界面失焦也生效），取消在途请求/等待，仅抬起本程序实际按住的鼠标键（不注入多余右键事件）
- 顶栏红色“强制停止”按钮：同上
- 鼠标快速甩到屏幕左上角：触发 FAILSAFE 中止
