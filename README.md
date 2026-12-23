# QSai 桌面自动化

基于视觉大模型（兼容 DeepSeek-V4.1-Flash、OpenAI GPT-6、Anthropic Claude 5.5、Google Gemini 4/3.8、通义千问 Qwen3-VL / Qwen3.8、智谱 GLM-V、Kimi K2.6 / K2.5、豆包 Seed、UI-TARS 1.5 / 2、Holo2、UI-Venus-2、GUI-Owl 1.5、MAI-UI、Ling 3.0 等）的 Windows / Linux（X11）桌面自动化工具，使用 **Rust + Tauri** 实现。模型直接看截图定位坐标并决定动作，完成多步骤桌面操作。

> 项目已从旧版 Python 脚本完整迁移为 Rust + Tauri 桌面应用。**所有配置均在图形界面完成，不再读取 `.env` 或任何环境变量配置**：提供商、API 密钥、模型参数与全局运行设置都通过顶栏“设置”对话框编辑并保存到同目录 `providers.json`；日志与截图输出目录保持 `logs/`、`photos/`。界面基于 AERKEALENN UI 风格（黑白线稿 + 单一主题色），采用**极简 HUD**：屏幕上方只保留一个状态点和几个图标按钮，任务、运行、设置都收进二级窗口，其余区域完全透明、可点击穿透，不遮挡桌面；深浅色自动跟随系统。

## 特性

- **极简 HUD 界面**：主窗口透明铺满主屏工作区，只有可见控件接收鼠标，其余区域原生点击穿透；不使用全屏半透明遮罩或 Acrylic 雾化，屏幕始终清晰可见：
  - **顶栏**：一枚运行状态点和几个图标按钮（任务、运行、开始执行、暂停/继续、强制停止、语音、设置、关闭）；图标取自开源图标库 Lucide（ISC 协议）；配置填好后悬停“开始执行”时图标与下划线变为主题蓝，未配置完成时按钮禁用；点击“开始执行”时：没有任务则打开任务窗口；已有任务时：确认窗关闭则在其下方弹出小小的确认窗（显示任务与“是否确认启动？”），确认窗打开时再次点击开始按钮即开始 3、2、1 倒计时，倒计时结束才开始执行；**顶栏自动收起**，收起时原生窗口真正缩小为屏幕顶端正中的 200×2px 蓝色细线小窗（不再有整屏置顶透明窗，不影响浏览器网页操作），收起后只有鼠标移到这条蓝色细线本身才恢复整屏窗口并展开顶栏（打开二级窗口/确认窗/倒计时时同样展开）；HUD 内已禁用浏览器默认右键菜单；
  - **蓝色鼠标指针图标与 AI 运行光标**：应用与安装包图标为透明背景的蓝色简约鼠标指针（无尾巴的高挑圆角箭头，加粗空心描边，向左上倾斜 12°）；任务运行、AI 操作电脑期间，系统鼠标指针（箭头、文本选择、链接、缩放等常见形态）同步切换为同款蓝色指针（热点在指针尖端，并临时关闭系统鼠标指针阴影，AI 光标无阴影），手动停止、暂停、任务完成或关闭程序后自动恢复用户原来的光标与阴影设置（Linux X11 下暂不替换系统光标，保持桌面原光标）；
  - **暂停 / 继续与用户接管保护**：运行中可点击顶栏暂停按钮手动暂停/继续；**任务过程中用户一移动鼠标**，系统光标立即恢复为用户原光标并自动暂停任务；鼠标静止超过 2 秒后自动开始 3、2、1 倒计时，倒计时期间再次移动鼠标会取消倒计时并重新等待，保持静止满 3 秒才自动继续。无论手动还是自动暂停，继续后都会在重新截图观察后的下一次模型请求中明确告知 AI“刚才用户暂停过且可能操作过电脑”，并要求先根据最新屏幕重新判断，不沿用暂停前的假设；
  - **语音实时操作**：顶栏麦克风按钮开启/关闭实时语音监听（空闲时也可保持开启，收起为蓝线时蓝线轻微呼吸提示监听中）；用户说话会被实时转成文字并显示在字幕条，每段话可交给独立的“判定 AI”过滤语气词与胡言乱语（可在“设置 → 语音模式”关闭判定 AI，关闭后转写文字直接作为指令使用），有效指令在空闲时写入任务指令并直接启动任务（不经过倒计时，任务结束后语音监听仍持续，随时可以再开口启动新任务），任务运行时插入执行任务 AI 的下一步；正在 `wait` 时会被语音打断，并明确告诉模型打断时还剩多少秒。语音识别仅使用 DeepSeek 官方 ASR 接口（只复用 API Base 指向 api.deepseek.com 的提供商密钥，其他模型提供商自动排除），判定 AI 单独选择提供商与模型；
  - **任务二级窗口**：自然语言指令、示例、界面分析与单独截图；
  - **运行二级窗口**：“概览”（遥测、分析结果、最新截图）与“日志”两个标签页；
  - **设置二级窗口**：提供商、模型、密钥、语音模式与全局运行参数全部收进“设置”；二级窗口一次只开一个，点击窗口外空白区域或关闭按钮即可关闭，关闭后屏幕恢复完全可见
- **模型看不到本界面，其他截图/录屏/远程控制正常可见**：本程序自己截图时（任务每一步、界面分析、“仅截图”）仅在截图瞬间临时排除 HUD 主窗口和语音字幕浮层，截完立即恢复；模型拿到的截图与“仅截图”保存的图片里只有下层桌面/应用，没有 HUD 顶栏、二级窗口或当前决策卡片。Windows 使用 DWM `DWMWA_CLOAK` 遮盖，不使用 `SetWindowDisplayAffinity`（`WDA_EXCLUDEFROMCAPTURE/WDA_MONITOR`），因此不会触发 NVIDIA ShadowPlay/即时重放的“受保护内容”检测导致录屏中断；Linux X11 使用 XShape 把窗口临时收缩为 1×1 后截取根窗口再恢复形状。自动稳定等待期间 HUD 保持正常显示，只在比较截图时屏蔽 HUD 区域。窗口平时不隐藏、不闪烁，其他截图软件、录屏或远程控制（ToDesk、向日葵、RDP 等）都能正常截到当前看到的完整界面
- **界面永远不最小化，自动避让模型操作**：
  - 主窗口禁用系统最小化，后台守护线程一旦发现被系统快捷键等最小化会立刻恢复；
  - 任务执行时窗口只保留窄顶栏和右下角一张紧凑的“当前决策”卡片；“开始执行”按钮原地变为旋转的运行图标，旁边保留“强制停止”与“关闭”；模型操作点落到卡片上时卡片自动移到另一侧；点到顶栏时顶栏临时隐藏让位；
  - 只有动作点同时覆盖屏幕左右两侧（例如从左拖到右）时，才临时最小化界面，动作结束立即恢复并归还焦点；
  - 任务开始或键盘输入前自动把焦点让给之前的前台应用，不再用最小化来避免抢焦点
- **任务执行视图**：任务运行期间关闭所有二级窗口，顶栏“开始执行”原地变为旋转的正在执行图标并保留“强制停止”与“关闭”；右下角显示一张 320px 宽的紧凑“当前决策”卡片，只展示当前步骤最近 3 行思维链 / 思考，以及正在执行的工具（名称、参数、完成 / 失败结果或错误），不保留历史步骤；任务结束后卡片自动隐藏；模型调用 `finished()` 正常完成任务时播放一次完成动画（开始按钮变为画勾的绿色对勾并轻微弹跳、顶栏下划线扫过、状态点弹开，不新增拦截区域）
- **纯图形化配置**：无需编辑任何配置文件或设置环境变量；在“设置”中新增/编辑/删除提供商与模型、填写 API 密钥、调整全局运行设置，并在“当前使用模型”中切换
- **多提供商 / 多模型**：每个提供商可配置多个模型（内置 DeepSeek、OpenAI、Anthropic Claude、Google Gemini、通义千问 Qwen、智谱 GLM-V、Kimi、火山方舟豆包、UI-TARS 1.5/2、Holo2、UI-Venus-2、GUI-Owl 1.5、MAI-UI 等预设一键填充；Ling 3.0 等模型可自定义添加），选择自动记住；API 密钥只存本机且不回显
- **computer use 模型协议适配**：兼容标准 `tools` 工具调用、UI-TARS / Qwen 风格 `Thought/Action`（含 `<|box_start|>`、`start_box`、`box`）、Holo2 `Click(x,y)`、UI-Venus-2 `Click(box=(x,y))` / `Drag(start,end)` / `Type(text=…)`、MAI-UI 与 GUI-Owl 的 `<tool_call>` JSON（自动展开 `mobile_use` / `computer_use` 等包装工具名）以及纯 JSON 动作（`{"action":"click","coordinate":[x,y]}`，或 `{"x":485,"y":201}` 视为点击）；动作名兼容 `left_click` / `double_click` / `right_click` / `Type` / `CallUser` / `Finished` 等写法；坐标支持 `pixel`、`norm1000`（0~999）与 `norm1`（0~1，个别归一化模型）
- **OpenAI 兼容模型接入**：`tools` 工具调用（默认）与 `text` 文本协议（UI-TARS 系）双模式，端点拒绝 tools 时自动降级
- **DeepSeek 最新模型适配**：`thinking` 对象字段、`reasoning_effort`、历史 `reasoning_content` 自动回传、推理 token 统计
- **OpenAI GPT-5 / GPT-6 适配**：识别到 OpenAI 官方端点（或 `gpt-5` / `gpt-6` / `o1` / `o3` / `o4` 模型）时自动改用 `max_completion_tokens` 字段（这些推理模型会拒绝旧的 `max_tokens`），其他兼容端点保持 `max_tokens`；若端点拒绝 `tools` 自动降级文本协议
- **Kimi / 智谱 GLM 适配**：自动使用 `thinking: {"type": "enabled" | "disabled"}` 思考字段，思考开启时在多轮工具调用中自动回传历史 `reasoning_content`（Kimi K2.5/K2.6 强制要求；GLM 交错思考推荐回传）
- **自定义网关兼容**：OpenCode Go 等第三方网关不内置预设，用户可自行新增提供商；API Base 中包含 `opencode`（不区分大小写）时程序仍自动附加 `x-opencode-session` 会话头与自定义 `User-Agent`
- **15 秒首 token 超时**：流式请求，只限制首 token 等待时间；收到首 token 后继续接收完整输出，不设总时长限制；不自动重试（超时秒数可在“全局运行设置”修改）
- **坐标精确**：默认原始分辨率截图（截图缩放 1.0）+ 像素坐标（pixel），避免二次换算造成系统性点歪；坐标越界自动告警并钳制
- **多种输入方式**：点击 / 双击 / 右键 / 拖拽 / 快捷键 / 剪贴板粘贴（支持中文、emoji、多行文本）/ 滚轮 / 打开或切换应用
- **立刻强制停止**：全局 `Ctrl+C`（界面失焦也生效）、顶栏“强制停止”按钮、鼠标甩到屏幕左上角三种方式；取消在途请求/等待，仅抬起本程序实际按住的鼠标键（停止时不会额外注入右键抬起，避免误触右键菜单）
- **自适应节奏**：动作后等待画面稳定（至少观察到一次画面变化，之后连续两帧一致才继续；画面始终未变化时最多等 1.2s），不再固定 sleep；`wait()` 动作可显式等待
- **上下文瘦身**：历史截图可降质 / 限制保留张数，历史编码缓存，长任务 prompt 不无限膨胀

## 工作原理

1. Rust 后端截取主屏物理像素（Windows 为 GDI `BitBlt`，Linux X11 为 `XGetImage`）→ 缩放编码为 JPEG → 发给 OpenAI 兼容视觉模型（截图瞬间临时排除自身 HUD 窗口，因此界面不会进入模型截图；Windows 用 DWM 遮盖，Linux 用 XShape 临时收缩窗口；不使用 WDA，不会中断 NVIDIA 等录屏软件，其他截图软件/远程控制也不受影响）
2. 默认走 **JSON Schema 工具调用**（模型配置的调用风格为 `tools`）：动作空间以 `tools` 参数下发，模型返回结构化 `tool_calls`；历史按标准 Function Calling 闭环回传 `assistant(tool_calls)` + 每个 `tool_call_id` 对应的 `role=tool` 执行结果（多个工具调用按顺序全部执行；arguments 二次编码会自动还原）；模型配置为 `text` 时切回 `Thought/Action` 文本协议。兼容解析 `<thinking>`、`<tool_call>` JSON、纯 JSON 动作、`Click(x,y)` / `Click(box=(x,y))` / `start_box` 坐标等格式，带独立行兜底
3. 本地解析坐标（按 `pixel` / `norm1000` / `norm1` 约定换算到屏幕）→ 执行前做 HUD 避让（换边 / 隐藏顶栏 / 左右都碰到才临时最小化）→ 执行点击、双击、右键、拖拽、输入、滚动、快捷键、打开应用（Windows：`SendInput` / 剪贴板 / `ShellExecute`；Linux X11：XTest / X11 CLIPBOARD / `xdg-open` + `.desktop` + PATH）
4. 每步重新截图、携带完整动作历史（任务指令只随第 1 步发送），循环直到 `finished()`；流式正文与思维链增量、工具调用与结果实时推送到前端“当前决策”卡片
5. 失败的动作会作为系统反馈注入下一轮请求，模型自我纠正；未知动作 / 缺参数 / 坐标越界都会被兜底处理
6. 支持历史截图降质（`recent2`：最近 2 张高清，更早缩半 + 质量 ≤40）、限制历史截图张数（默认 6）

## 环境要求

**Windows 10 / 11（x64）**
- WebView2 Runtime（Windows 11 自带；Windows 10 通常已随 Edge 安装）
- Rust 稳定版（MSVC 工具链：`stable-x86_64-pc-windows-msvc`）
- Tauri CLI 2.x（`cargo tauri --version` 可检查；未安装：`cargo install tauri-cli --version "^2"`）
- 构建需要 Visual Studio Build Tools（MSVC 链接器）

**Linux（Debian X11 / Xorg 会话）**
- 必须运行在 X11/Xorg 会话（`echo $XDG_SESSION_TYPE` 应为 `x11`）；Wayland 原生会话不在支持范围内
- 需要开启桌面合成器（GNOME / KDE / Xfce 默认开启）以获得透明 HUD 窗口
- Rust 稳定版（`stable-x86_64-unknown-linux-gnu`）与 Tauri CLI 2.x
- Debian/Ubuntu 构建依赖：
  ```bash
  sudo apt install build-essential curl wget file pkg-config \
    libssl-dev libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev \
    libxdo-dev libayatana-appindicator3-dev libasound2-dev
  ```
- 运行期不需要 `xdotool` / `xclip` / `ydotool` 等外部工具（键鼠、剪贴板由内置 X11 后端直接实现）；`open_app` 会借助系统 `gio` / `xdg-open`（随 GTK/GLib 安装）

## 快速开始

### 1. 图形化配置（无需 `.env`）

启动程序后，所有配置都在界面中完成：

1. 点击顶栏的 **齿轮“设置”** 图标。
2. 在 **“模型与提供商”** 页签的“当前使用模型”区域选择或切换提供商与模型；点击 **“＋ 新增提供商”**，从“从预设填充”选择常用预设（DeepSeek 官方 / OpenAI 官方 / Anthropic Claude 官方 / Google Gemini 官方 / 通义千问 Qwen（阿里云百炼）/ 智谱 GLM-V / 月之暗面 Kimi 官方 / 火山方舟豆包 Seed / UI-TARS 2 火山方舟接入点 / UI-TARS 1.5 本地 / Holo2 本地 / UI-Venus-2 本地 / GUI-Owl 1.5 本地 / MAI-UI 本地），或手动填写显示名称与 API Base（OpenCode、OpenRouter 等第三方网关请直接手动新增，不内置预设）。
3. 在 **API 密钥** 填入服务商密钥（本地部署可填 `EMPTY`），可点击 **“获取模型”** 调用该提供商的 OpenAI 兼容 `/models` 接口拉取可用模型列表，勾选后一键添加到模型编辑器（编辑已有提供商且密钥留空时会沿用本机已保存的密钥，密钥只在后端使用、不回显）；也可以点击 **“添加模型”** 逐个配置，然后点击 **“保存提供商”**。
4. 在“当前使用模型”的下拉框选择当前使用的提供商与模型，选择会自动记住。
5. 如需调整首 token 超时、最大步数、截图质量、历史截图策略等，在“设置 → 全局运行设置”中修改并点击 **“保存运行设置”**。

配置保存在 `providers.json`（保存时自动写入，无需手动编辑）：

- 数据目录定位顺序：可执行文件目录/当前工作目录及其上级目录中已存在 `providers.json` 的目录 → 项目根目录（包含 `src-tauri/tauri.conf.json`）→ 可执行文件所在目录。
- 需要执行程序前把目录确认在可写位置（开发时为项目根目录；便携/安装版在可执行文件同目录）。Linux 下若可执行文件所在目录不可写（例如安装到 `/usr/bin`），会自动改存到 `$XDG_CONFIG_HOME/qsai-desktop-automation`（缺省 `~/.config/qsai-desktop-automation`），`logs/`、`photos/` 也位于该目录。
- `providers.json` 可能包含 API 密钥，已加入 `.gitignore`；界面只显示“密钥已配置/未配置密钥”，不会回显或写入日志。
- 解析失败时会给出提示并回退为空配置（不阻止重新配置），下次保存前自动备份原文件为 `providers.json.bak`。
- 旧版 `providers.json`（无 `runtime` 字段或 `active.provider` 为 `env`）会自动兼容：全局参数使用 GUI 默认值，当前选择回退到第一个已配置的提供商。
- `providers.example.json` 仅作文件格式参考，正常使用不需要手动创建或编辑它。

### 2. 开发运行

```bash
cargo tauri dev
```

### 3. 构建发布版

```bash
# 只生成可执行文件（不打包安装程序，最快）
cargo tauri build --no-bundle
# 生成可执行文件：src-tauri/target/release/qsai-desktop-automation.exe

# 生成 NSIS 安装包（已验证可用）
cargo tauri build --bundles nsis
# 产物：src-tauri/target/release/bundle/nsis/QSai Desktop Automation_2.0.0_x64-setup.exe

# 生成全部安装包（NSIS / MSI）
cargo tauri build
```

Linux（在 Debian X11 环境执行）：

```bash
# 只生成可执行文件
cargo tauri build --no-bundle
# 产物：src-tauri/target/release/qsai-desktop-automation

# 运行测试（需要可用的 X11 DISPLAY）
cargo test --manifest-path src-tauri/Cargo.toml
```

> 安装包不包含任何密钥或 `providers.json`。安装后首次启动，按上面“图形化配置”在界面中填写提供商与 API 密钥即可。

### 4. 运行测试

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

## 界面使用

- **极简 HUD**：启动后主窗口覆盖主屏工作区（无边框、无任务栏图标），但只有可见控件响应鼠标，其余区域直接点击穿透到桌面。顶栏水平居中、高 36px，未使用且鼠标不在顶栏附近时**自动收起**：收起时原生窗口本身真正缩小为屏幕顶端居中的 200×2px 蓝色细线小窗（不再有覆盖整屏的置顶透明窗口，彻底避免整屏透明窗影响 Chromium/Edge/Firefox 等浏览器网页的遮挡判定、输入、焦点与滚动），屏幕上只有这条 2px 蓝色细线属于 HUD；收起后只有鼠标移到这条蓝色细线本身才触发唤出（不再使用更宽更高的靠近区域），打开二级窗口、确认窗、倒计时或任务运行时也会自动恢复整屏 HUD 窗口并展开顶栏；展开后鼠标在顶栏范围内保持展开，离开约 2.5 秒后顶栏先收拢成主题蓝细线的动画，再真正收起为 200×2 小窗；鼠标移到蓝线上时，蓝线反向展开成完整顶栏（按钮淡入）并同步恢复点击区域。任务、运行、设置二级窗口统一位于顶栏下方居中，按内容使用不同宽度，运行窗口在概览与日志之间切换时保持稳定高度。窗口始终置顶（没有置顶开关，也没有任务栏图标，避免取消置顶后找不到窗口）。
- **顶栏（屏幕上方居中）**：运行状态点严格居中，左侧依次为 **任务**、**运行**、**开始执行**、**暂停/继续**，右侧为 **强制停止**（空闲时禁用，运行时可用）、**语音实时操作**、**设置**、**关闭**；配置填好后鼠标悬停“开始执行”图标与下划线变为主题蓝，点击后“开始执行”按钮原地变为旋转的正在执行图标并保持可见，任务/运行/设置暂时隐藏，暂停与强制停止保持可用。点击“开始执行”的逻辑：没有任务指令时打开任务窗口填写；已有任务指令时在顶栏下方弹出一个小小确认窗（显示当前任务与“是否确认启动？”，可点 × 取消）。确认窗打开时再次点击“开始执行”立即关闭确认窗并进入开始按钮正下方的 3、2、1 倒计时，倒计时结束才真正启动；确认窗关闭时点击“开始执行”会先弹出确认窗。HUD 内右键不弹出浏览器菜单。图标为开源 Lucide 线性图标。窗口常态不抢键盘焦点，且只有图标按钮本身拦截鼠标：顶栏空白、中心状态点与其余屏幕区域都会穿透到下层窗口，点击图标不会打断浏览器打字或全屏/最大化操作。
- **任务二级窗口**（点击顶栏铅笔图标）：自然语言指令输入（`Ctrl+Enter` 开始，已有任务同样需确认后再次触发）、快捷示例、“界面分析 / 截图”区域（分析问题、截图并分析、仅截图）。配置未完成时在此显示原因提示并禁用启动。已有任务的确认改为顶栏下方的小确认窗，不再占用整个任务窗口。
- **运行二级窗口**（点击顶栏图表图标）：
  - **概览**：动作步骤 / API 调用 / Tokens / 用时遥测、分析结果提示、最新截图预览；
  - **日志**：详细运行日志与清空按钮（任务运行时日志仍在后台记录，结束后可打开运行窗口切到“日志”查看）。
- **设置二级窗口**（点击顶栏齿轮图标）：“模型与提供商”页签包含当前使用模型选择、重载、提供商列表与编辑表单、**获取模型**（通过 OpenAI 兼容 `/models` 接口拉取可用模型，勾选后加入模型列表，沿用已保存密钥时不回显密钥）、可折叠的“当前配置”快照；“全局运行设置”页签调整全局运行参数（首 token 超时、wait 动作上限、最大步数、JPEG 质量、历史截图模式与数量、保留历史思维链）。二级窗口打开时不铺满整屏点击区域，点击窗口外空白区域会穿透到下层应用并使 HUD 失去焦点，二级窗口随即自动关闭（避免整屏透明窗口导致的屏幕闪烁，关闭后其余区域保持点击穿透）；一次只开一个。打开二级窗口时主窗口才激活以接受键盘输入，全部关闭后恢复不抢焦点并把焦点还给之前的应用。API 密钥始终不回显。
- **深浅跟随系统**：界面不设手动主题切换，浅色/深色外观随系统主题实时切换。
- **语音实时操作**（顶栏麦克风按钮）：
  - **开启/关闭**：点击顶栏麦克风按钮开启或关闭；开启后即使 HUD 自动收起为 200×2 蓝色细线，麦克风仍持续监听（蓝线轻微呼吸提示），说话时自动展开 HUD 显示实时字幕条（仅显示、点击穿透），处理结束后自动收起。空闲与任务运行中都可保持开启。
  - **实时转写与分段**：默认麦克风 16kHz 单声道采集，能量 VAD 自动检测说话停顿（约 0.7 秒静音或最长 20 秒切为一段）；DeepSeek ASR 官方接口本身不支持流式，因此说话过程中会每隔约 2.4 秒把当前整段音频上传获取增量转写用于实时字幕，停顿结束后上传完整一段做最终转写；环境噪声阈值会自动跟随安静帧，避免风扇、空调等持续噪声反复误触发。字幕条显示在独立的点击穿透浮层窗口中，不抢焦点、不拦截鼠标，本程序自己截图时同样临时排除该浮层。
  - **自动过滤语气词**：无论是否开启判定 AI，每段最终转写先经过本地规则过滤：清理句首/句尾、夹在句中的纯语气词及只有语气词的分句、口头禅和停顿词（如“嗯、啊、呃、那个、就是、然后”以及英文 `um`/`uh` 等），保留命令正文（如“打开那个文件”不会误删“那个”）；整段只有语气词时直接丢弃并记为已过滤，不调用模型。
  - **判定 AI 过滤（可关闭）**：开启时过滤后的转写交给“设置 → 语音模式”中单独选择的判定 AI（独立于任务执行模型），只保留明确的操作指令、补充、纠正、确认/取消等有效内容；识别幻觉、背景闲聊等会被过滤并记录日志。关闭判定 AI 后跳过该步骤，本地过滤后的转写文字直接作为指令使用。
  - **空闲时启动/补充任务**：有效语音会写入任务输入框并直接启动任务（不需要倒计时）；若输入框中是尚未执行的已有指令，会把语音作为补充追加在后面；若是上一次已执行完的旧指令，则用新语音替换（避免把新任务拼到旧任务上）。语音监听开启后不会随任务结束而关闭，任务完成后仍一直监听，随时可以再说话启动新任务。
  - **运行中插入与 wait 打断**：有效语音加入待插入队列，在执行任务 AI 的下一步请求前作为 `[用户语音指令]` 附入；若任务 AI 正在执行 `wait`，会立刻打断等待，并在下一步明确告诉模型原定等待多久、已等待多久、打断时还剩约多少秒，要求根据最新截图和语音指令重新决定。暂停中收到有效语音会自动恢复任务并插入指令。
- **任务执行视图**：任务运行时所有二级窗口自动关闭，顶栏只保留旋转的正在执行图标（原“开始执行”按钮位置）、强制停止与关闭；右下角显示一张 320px 宽的紧凑“当前决策”卡片：只显示当前步骤最近 3 行思维链 / 思考文本，以及当前正在执行的工具调用（名称、单行参数、完成 / 失败结果或错误），不展示历史步骤。模型截图看不到这张卡片（Windows 截图瞬间用 DWM 遮盖自身界面，Linux 用 XShape 临时收缩 HUD 窗口）；当模型动作点落在卡片上时，卡片自动移到屏幕另一侧；落在顶栏上时顶栏临时隐藏；只有动作同时碰到左右两侧时才临时最小化整个界面，动作结束立刻恢复。任务结束后卡片自动隐藏，顶栏恢复为极简图标栏；模型调用 `finished()` 正常完成任务时播放一次完成动画（顶栏开始按钮变为正在画勾的绿色对勾并轻微弹跳、顶栏下划线扫过、状态点弹开，不新增拦截区域，停止/出错/分析完成不播放）。
- **界面永远不最小化**：系统最小化按钮已禁用，守护线程会立即恢复任何外部最小化；仅上述“左右两侧同时被模型操作覆盖”的临时最小化例外，且动作结束立即恢复、顶栏/焦点一并还原。
- **暂停 / 继续**：任务运行中点击顶栏暂停按钮手动暂停，再点“继续”恢复（手动暂停不会自动继续）；任务过程中只要用户移动鼠标，系统光标立即变回原光标并自动暂停，暂停提示窗显示“已暂停”。鼠标静止超过 2 秒后进入 3、2、1 倒计时，倒计时中移动鼠标会取消倒计时重新回到等待阶段，保持静止满 3 秒自动继续。无论手动还是自动暂停，继续后都会先重新截图，并在下一次模型请求中告诉 AI“刚才用户暂停过且可能操作过电脑，请根据最新截图重新观察”；暂停期间不会发起新的模型请求，等待中的动作不会记为已完成。AI 自己通过模型动作移动鼠标（点击、滚动等）不会触发自动暂停，只有用户真实移动鼠标才会。
- **强制停止**：任务运行中，按全局 `Ctrl+C` 或点击顶栏“强制停止”按钮；也可把鼠标快速甩到屏幕左上角触发 FAILSAFE。停止会立刻取消在途模型请求/等待，并仅抬起本程序实际按住的鼠标键（不会额外发送右键事件，避免误触右键菜单）。
- **截图并分析**：截取当前桌面（本程序截图时会临时排除自身界面，无需最小化）发给模型分析界面元素；结果显示在“概览 → 分析结果”和日志中。
- **仅截图**：保存 70% 缩略图到 `photos/screenshot_时间戳.jpg` 并在“概览”中预览。

支持便捷写法：`"打开记事本并输入 hello"` —— 模型执行 `type` 未给出内容时，自动使用 `并输入` 后面的文本。`type` 的 `content` 可以包含换行符，粘贴时会被保留。

## 配置项

### 全局运行设置（设置 → 全局运行设置）

| 界面字段 | 存储字段 | 默认 | 说明 |
|------|------|------|------|
| 首 token 超时（秒） | `api_timeout` | `15` | 流式请求超过该时间仍未收到第一个 token 即超时；收到首 token 后继续接收直至完成，不受该值限制 |
| wait 动作上限（秒） | `wait_max` | `10` | `wait()` 动作最大秒数 |
| 最大步数 | `max_steps` | `25` | 单个任务最大执行步数 |
| JPEG 质量 | `img_quality` | `88` | 发送截图的 JPEG 压缩质量（1~100） |
| 历史截图模式 | `history_img_mode` | `recent2` | `full`=全部按当前质量；`recent2`=最近 2 张高清、更早的降质；`text_only`=历史不带图只留文字 |
| 历史截图最多张数 | `history_img_max` | `6` | 历史截图最多保留张数，`0`=不限 |
| 保留历史思维链 | `keep_think` | 关闭 | 历史回复是否保留 `<think>` 思维链：关闭=剥掉只留 Thought+Action；开启=原样保留并随每步重发 |

### 语音模式（设置 → 语音模式）

| 界面字段 | 存储字段 | 说明 |
|------|------|------|
| DeepSeek 语音识别（仅 DeepSeek 官方提供商） | `voice.asr_provider` | 仅允许 API Base 指向 `api.deepseek.com` 的提供商（其他提供商的 API Base 会被 UI 与保存校验排除），复用其密钥调用 DeepSeek 官方 ASR：`POST {API Base}/v1/tools/asr`（`https://api.deepseek.com` 或 `.../v1` 都会规范到 `/v1/tools/asr`）；支持中英文等 21 种语言自动检测，上传 16-bit PCM WAV（单段 ≤ 120 秒 / ≤ 8 MiB） |
| 启用判定 AI 过滤 | `voice.judge_enabled` | 默认开启；关闭后不要求配置判定 AI，跳过判定 AI（仍先做本地语气词过滤），转写文字直接作为指令使用 |
| 判定 AI 提供商 | `voice.judge_provider` | 独立于任务执行模型的提供商；密钥不回显、不写日志；关闭判定 AI 时不校验 |
| 判定 AI 模型 | `voice.judge_model` | 每段转写交给该模型判断是否有价值并整理成可执行指令；输出严格 JSON；关闭判定 AI 时不调用 |

- 语音设置同样保存在 `providers.json` 的 `voice` 字段中；UI 不显示、日志不记录 API 密钥。
- 阶段：DeepSeek ASR 正式不支持流式，程序采用“说话中定时重传当前段做增量字幕 + 停顿后整段定稿”的方式实现实时显示；如后续需要完全本地识别，可在现有接口上扩展 SenseVoiceSmall INT8 等本地引擎。
- 错误只写日志并短暂显示在字幕条，不保存录音文件；关闭语音监听或退出程序时会取消在途识别请求并停止麦克风采集。

### 提供商与模型（设置 → 模型与提供商）

提供商级：显示名称、API Base、API 密钥（本地部署可填 `EMPTY`；界面与日志不显示）。

每个模型独立配置：

| 界面字段 | 存储字段 | 默认 | 说明 |
|------|------|------|------|
| API 模型名 | `model` | 必填 | 发送给接口的模型名，如 `deepseek-flash`、`deepseek-v4.1-flash-fast`、`ui-tars-1.5-7b` |
| 坐标约定 | `coord_norm` | `pixel` | `pixel`=绝对像素（UI-TARS、DeepSeek、Claude、OpenAI、豆包等）；`norm1000`=0~999 归一化（Qwen3-VL / Qwen3.8、Gemini、GLM-V、Kimi K2.5/K2.6、Holo2、UI-Venus-2、GUI-Owl、Ling-3.0 等）；`norm1`=0.0~1.0 归一化（个别输出 0~1 坐标的模型/自定义端点）。配错表现为点击系统性偏移，换算越界会告警 |
| 调用风格 | `call_style` | `tools` | `tools`=JSON Schema 工具调用（多模型通用）；`text`=Thought/Action 文本协议（UI-TARS 系）。端点拒绝 tools 时自动降级 |
| 截图缩放 | `img_scale` | `1.0` | 发给模型前的截图缩放（0~1]；`pixel` 模式下系统提示、工具描述与当前用户消息都会写明实际发送图的宽高，坐标按该尺寸精确还原，非 `1.0` 缩放也能准确点击） |
| Max Tokens | `max_tokens` | `8192` | 单次回复 token 上限；思维链与动作共用额度，推理模型建议给足（DeepSeek 思考模式建议 32768 起） |
| 温度 | `temperature` | 留空 | 留空=不发该参数、跟随模型默认（推荐）；`0`=贪心解码；范围 0~2 |
| 思考开关 | `enable_thinking` | 跟随端点 | 跟随端点默认 / 开启 / 关闭；DeepSeek 端点默认开启思考 |
| 思考字段 | `enable_thinking_field` | 自动 | 自动（DeepSeek / Kimi / 智谱 GLM 用 `thinking` 对象格式 `{"type": "enabled" / "disabled"}`，否则 `enable_thinking` 布尔），也可显式选 `enable_thinking`、`enableThinking`、`thinking` |
| 思考强度 | `reasoning_effort` | 留空 | `none` / `low` / `high` / `max`；留空不发（端点默认） |
| 推理回传 | `pass_reasoning` | `auto` | `tools` 模式下是否回传历史 `reasoning_content`：`auto`=DeepSeek / Kimi / 智谱 GLM 且未关闭思考时自动回传（DeepSeek 与 Kimi K2.5/K2.6 思考+工具调用强制要求）；`on`=总是；`off`=不回传 |

> 端点特征仍按模型自动识别：端点或模型名含 `deepseek`、`moonshot`/`kimi-k2.x`、`bigmodel.cn`/`glm-4.xV`/`glm-5v` 时自动采用 `thinking` 对象字段；`auto` 推理回传覆盖 DeepSeek / Kimi / 智谱 GLM。OpenCode Go 不再是内置预设，但用户自行新增自定义提供商且 API Base 包含 `opencode`（不区分大小写，例如 `https://opencode.ai/inference/go/v1`）时，程序仍自动附加 `x-opencode-session` 会话头与自定义 `User-Agent`。

## DeepSeek 最新模型接入（DeepSeek-V4.1-Flash-1214）

在“设置 → 模型与提供商 → 新增提供商”中选择“DeepSeek 官方”预设，填写 API 密钥并保存即可。预设内容：

- API Base：`https://api.deepseek.com`
- API 模型名：`deepseek-flash`
- 坐标约定：`pixel`；调用风格：`tools`；截图缩放：`1.0`；Max Tokens：`32768`；思考强度：`low`；推理回传：`auto`

说明：

- `deepseek-flash`（DeepSeek-V4.1-Flash-1214）支持视觉输入、工具调用与 computer use；`deepseek-v4-pro` 不支持视觉，无法看截图。
- 思考模式下思维链在 `reasoning_content` 返回（日志记入 `[思维链]`，“当前决策”卡片实时显示最近几行），带 `tools` 参数时 API 要求后续请求回传历史 `reasoning_content`，程序已自动处理（推理回传 `auto`）。
- **坐标**：DeepSeek 输出原始屏幕像素坐标。请保持截图缩放 `1.0`；若缩放截图（如 0.9），程序会按比例还原导致系统性点歪。实测建议保留思考并设思考强度 `low`（比关闭思考更准且更快）。
- **OpenCode Go / OpenRouter 等第三方网关**：不内置预设；如需使用请在“新增提供商”手动填写显示名称、API Base（例如 `https://opencode.ai/inference/go/v1`）与模型/密钥。API Base 包含 `opencode`（不区分大小写）时程序会自动附加 `x-opencode-session` 会话头与自定义 `User-Agent`。

## 内置 computer use 模型预设

在“设置 → 模型与提供商 → 新增提供商 → 从预设填充”中可选择以下预设（一键填充名称、API Base 与模型参数，保存前填写自己的 API 密钥；本地部署预设的密钥为 `EMPTY`）。预设只包含官方接口与可自建模型，不再内置 OpenCode Go、OpenRouter 等第三方网关：

| 预设 | API Base | 内置模型 | 坐标 / 风格 | 说明 |
|------|----------|----------|-------------|------|
| DeepSeek 官方 | `https://api.deepseek.com` | `deepseek-flash` | pixel / tools | 32768 tokens、思考强度 `low`、`reasoning_content` 自动回传 |
| OpenAI 官方 | `https://api.openai.com/v1` | `gpt-6.3-astra`、`gpt-6.2-sol` | pixel / tools | GPT-6 视觉 + computer use；自动使用 `max_completion_tokens`；若 Chat Completions 拒绝 tools 会降级文本协议 |
| Anthropic Claude 官方 | `https://api.anthropic.com/v1` | `claude-sonnet-5-5`、`claude-opus-5-5`、`claude-haiku-5-5` | pixel / tools | 走 Anthropic 官方 OpenAI 兼容层（Chat Completions 流式 + 工具调用），支持 computer use |
| Google Gemini 官方 | `https://generativelanguage.googleapis.com/v1beta/openai` | `gemini-4-hydrogen`、`gemini-3.8-flash`、`gemini-4-carbon` | norm1000 / tools | Gemini 4 / 3.8 官方 OpenAI 兼容接口，支持 computer use / 函数调用 |
| 通义千问 Qwen（阿里云百炼） | `https://dashscope.aliyuncs.com/compatible-mode/v1` | `qwen3-vl-plus`、`qwen3-vl-flash`、`qwen3.8-flash` | norm1000 / tools | Qwen3-VL 针对 GUI agent 优化；Qwen3.8-Flash 为新一代多模态混合思考模型（默认开启思考，单次可给 32768 tokens） |
| 智谱 GLM-V（BigModel） | `https://open.bigmodel.cn/api/paas/v4` | `glm-4.6v`、`glm-4.6v-flash`（免费）、`glm-5v-turbo` | norm1000 / tools | 原生多模态 Function Calling + GUI Agent；`thinking` 对象开关，交错思考自动回传 `reasoning_content` |
| 月之暗面 Kimi 官方 | `https://api.moonshot.cn/v1` | `kimi-k2.6`、`kimi-k2.5` | norm1000 / tools | 原生多模态 + 工具调用，thinking 默认开启；`thinking` 对象开关，工具调用自动回传 `reasoning_content` |
| 火山方舟 · 豆包 Seed | `https://ark.cn-beijing.volces.com/api/v3` | `doubao-seed-2-2-turbo-261215`、`doubao-seed-2-1-pro-260915` | pixel / tools | 多模态理解、工具调用与 GUI 任务；`thinking` 对象开关 |
| UI-TARS 2（火山方舟接入点） | `https://ark.cn-beijing.volces.com/api/v3` | 占位 `ep-请替换为UI-TARS-2接入点ID` | pixel / text | 需把模型名改成方舟控制台里的 UI-TARS-2 接入点 ID；像素坐标 + Thought/Action 文本协议 |
| UI-TARS 1.5（本地/自建） | `http://127.0.0.1:8000/v1` | `ui-tars-1.5-7b` | pixel / text | 本地 vLLM/SGLang 部署 UI-TARS-1.5-7B（密钥 `EMPTY`） |
| Holo2（本地 vLLM/SGLang） | `http://127.0.0.1:8000/v1` | `Hcompany/Holo2-4B`、`Hcompany/Holo2-8B` | norm1000 / text | 支持 `Click(x, y)`、`Click(box=(x,y))` 与 JSON 坐标回复（密钥 `EMPTY`） |
| UI-Venus-2（本地 vLLM/SGLang） | `http://127.0.0.1:8000/v1` | `inclusionAI/UI-Venus-2-9B` | norm1000 / text | 支持 `Click(box=(x,y))`、`Drag(start,end)`、`Type(text=…)`、`CallUser` 等动作（密钥 `EMPTY`） |
| GUI-Owl 1.5（本地 vLLM/SGLang） | `http://127.0.0.1:8000/v1` | `mPLUG/GUI-Owl-1.5-32B-Instruct`、`mPLUG/GUI-Owl-1.5-8B-Think` | norm1000 / text | 支持 `<tool_call>` JSON、`{"action":"left_click","coordinate":[...]}` 与 `computer_use` 包装（密钥 `EMPTY`） |
| MAI-UI（本地 vLLM/SGLang） | `http://127.0.0.1:8000/v1` | `Tongyi-MAI/MAI-UI-8B` | norm1000 / text | 输出 `<thinking>` + `<tool_call>{"name":"mobile_use","arguments":{"action":"click","coordinate":[x,y]}}</tool_call>`；0~999 归一化坐标（密钥 `EMPTY`） |

> 预设只是快速填充：保存后仍可在模型编辑器中修改模型名、坐标约定、调用风格、思考字段等（例如第三方中转或自建服务使用自定义模型名）。`获取模型` 也会按模型名自动推断部分常用参数（如 `qwen`/`gemini`/`kimi`/`glm`/`ling` → norm1000，`holo2`/`ui-venus`/`gui-owl`/`mai-ui` → 文本协议）。Ling 3.0 Flash VL 等模型仍可通过“新增提供商”自定义添加（填入对应第三方或自建 OpenAI 兼容端点即可）。

## 动作空间

| 动作 | 执行 |
|------|------|
| `click(point='(x,y)')` | 移动并左键单击 |
| `left_double(point='(x,y)')` | 双击 |
| `right_single(point='(x,y)')` | 右键单击 |
| `drag(start_point=..., end_point=...)` | 按住拖拽 |
| `hotkey(key='ctrl c')` | 组合快捷键（支持 ctrl/alt/shift/win/cmd、F1~F24、方向键、编辑键、字母数字等） |
| `type(content='xxx')` | 剪贴板粘贴输入（支持中文、emoji、多行文本；Windows 剪贴板用 CRLF，Linux X11 剪贴板 UTF8_STRING 用 LF） |
| `open_app(name='记事本')` | 打开软件；已在运行就直接切到它的窗口（不重复开一个）；Linux 下支持 PATH 命令、`.desktop` 桌面项（`gio launch`）及常见中英文应用别名 |
| `scroll(point=..., direction='up/down', magnitude=n)` | 滚动 n 格滚轮（Windows 按 120 WHEEL_DELTA 换算；Linux X11 逐格发送按钮 4/5） |
| `wait(wait_sec=n)` | 等待界面加载（1~wait 动作上限 秒） |
| `finished()` | 任务完成，结束 |
| `call_user()` | 无法继续，请求人工介入 |

> 兼容别名：动作名 `left_click` / `left_single` / `tap` → `click`，`double_click` / `left_double` → 双击，`right_click` / `right_single` → 右键，`Type` / `write` / `input` / `paste` → `type`，`CallUser` → `call_user`，`Finished` / `terminate` / `done` → `finished`，`key` / `keys` → `hotkey`；参数 `box` / `coordinates` / `bbox_2d` 等坐标键、`text` 输入内容键、`amount` / `steps` 滚动格数键、数组形式按键均已兼容；原始 JSON 与 `<tool_call>` XML 动作会被统一解析。

## 输出

- `photos/run_时间戳/stepN.jpg` — 每步发送给模型的截图
- `photos/ai_view_analyze_时间戳.jpg` — 界面分析截图
- `photos/screenshot_时间戳.jpg` — “仅截图”缩略图
- `logs/log_时间戳.txt` — 详细运行日志（配置快照、每步截图信息、模型原文、解析结果与坐标、token 用量、运行统计）
- 运行日志同时实时显示在右侧“运行 → 日志”分区

## 紧急停止

- **全局 `Ctrl+C`**：立即强制停止当前运行（界面隐藏/焦点不在本程序也生效），取消在途请求与等待，日志写入 `[中止] 强制停止（Ctrl+C）`。
- **顶栏“强制停止”按钮**：同上，日志记录原因“手动停止”。
- **鼠标甩到屏幕左上角**：触发 FAILSAFE 中止。
- 强制停止时只会抬起本程序实际按下的鼠标左/右键，避免拖拽动作中途被打断导致按键卡住；未按下的右键不会发送抬起事件，因此停止任务不会误触右键点击或右键菜单。

## 项目结构

```
.
├─ ui/                        # 前端界面（原生 HTML/CSS/JS，无 Node 依赖）
│  ├─ index.html              # 极简顶栏 + 任务/运行/设置二级窗口 + 当前决策卡片
│  ├─ style.css               # 分区 HUD / 当前决策卡片 / 设置宿主样式（只使用 --ui-* Token）
│  ├─ main.js                 # 交互逻辑、系统深浅主题跟随、决策卡片事件、布局区域同步
│  ├─ voice.html / voice.js   # 独立点击穿透的语音字幕浮层窗口（不受主窗口点击区域裁剪影响）
│  └─ aerkealenn-ui/          # AERKEALENN UI 风格包（ui.core.css / ui.js / tokens / components）
├─ src-tauri/
│  ├─ Cargo.toml
│  ├─ tauri.conf.json
│  ├─ capabilities/default.json
│  ├─ assets/ai-cursor.cur     # AI 运行期间的蓝色鼠标指针系统光标（与图标同款）
│  ├─ icons/                  # 透明背景蓝色简约鼠标指针图标（PNG / ICO / 安装包）
│  └─ src/
│     ├─ main.rs              # 入口
│     ├─ lib.rs               # Tauri 命令、事件、全局热键监听
│     ├─ dock.rs              # 分区 HUD：窗口区域（点击穿透）、本程序截图时临时排除自身窗口、动作避让（换边/隐藏顶栏/临时最小化）、焦点让渡
│     ├─ config.rs            # 内置默认配置、Config 结构、数据目录定位
│     ├─ providers.rs         # 多提供商/多模型与全局运行设置、预设、providers.json 持久化
│     ├─ api.rs               # OpenAI 兼容流式请求、工具定义、流式增量回调
│     ├─ agent.rs             # 主循环、历史上下文、分析与截图模式、执行事件推送
│     ├─ parse.rs             # 文本协议 / 坐标 / 参数解析
│     ├─ screen.rs            # 主屏截屏（Windows GDI / Linux X11）、缩放、JPEG、画面稳定检测
│     ├─ input.rs             # 鼠标/键盘注入（Windows SendInput / Linux XTest）、剪贴板、Ctrl+C 检测
│     ├─ x11.rs               # Linux X11 后端：窗口几何/工作区/激活、XShape 点击穿透区域、XTest、根窗口截图、CLIPBOARD
│     ├─ cursor.rs            # AI 运行期间系统光标切换为蓝色鼠标指针，停止/完成/退出时恢复（Windows）
│     ├─ voice.rs             # 实时语音操作：麦克风采集、VAD 分段、DeepSeek ASR、可选判定 AI 与指令注入
│     ├─ apps.rs              # 窗口枚举、激活、应用启动（Windows 快捷方式/ShellExecute；Linux EWMH/.desktop/PATH）
│     └─ state.rs             # 运行状态、日志双写、强制停止、决策卡片事件
├─ providers.example.json     # providers.json 格式参考（不含真实密钥）
├─ providers.json             # 界面保存的配置（已 gitignore，可能含密钥）
├─ logs/                      # 运行日志输出（gitignore）
└─ photos/                    # 截图输出（gitignore）
```

## 许可证

MIT
