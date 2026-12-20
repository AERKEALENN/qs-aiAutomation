# AERKEALENN UI · 风格合同

> 这份文件给 AI 和人类协作者共读。目标：读完这一页，就能在别的项目里写出同一套界面。
> `tokens.css` 是唯一数值来源；本文与 CSS 冲突时，以 CSS 为准。

---

## 1. 一句话风格

**黑白线稿 + 一个主题色。**

黑是线，白是纸，灰是纸上的淡层。控件使用半透明白色（深色主题为半透明黑色）毛玻璃表面，层级仍用线、留白和字重解决，不用大圆角。
主题色只在「动作发生」的地方出现：焦点、悬停、选中、少量状态。平时保持黑白。

---

## 2. 十条硬规则

1. **只用 `ui-*` 类和 `--ui-*` 变量。** 不在页面里写十六进制颜色、`rgb()` 或随手定的间距。
2. **线是主角。** 优先用 `border-top` / `border-bottom` / `border-left` 表达层级，不用 `box-shadow` 堆卡片。浮层（下拉菜单、对话框）可以用 `--ui-shadow-md` / `--ui-shadow-lg` 表达高度；内容卡片不要用阴影。
3. **主题色只做动作。** 焦点线、悬停下划线、选中态可以用；大面积背景、整块按钮、标题不要用。
4. **按钮 = 文字 + 下划线。** 主按钮不是蓝底白字，而是字更重、线更实；危险按钮才用危险色。
5. **控件 = 半透明毛玻璃 + 线。** 浅色主题为半透明白色，深色主题为半透明黑色；输入框保留纯黑底线，聚焦只把底线换成主题色。
6. **卡片 = 上下 2px 黑横线 + 左右 2px、16% 黑的侧线。** 四边连接，没有阴影、没有圆角。上传区、表格、卡片骨架屏、下拉菜单面板沿用同款外框；浮层仍可保留阴影。
7. **标签 = 下划线。** 不用方框、胶囊、彩色底。
8. **提示条 = 左侧色线 + 底部软线。** 不用整块浅色背景。
9. **一个区域只有一个主按钮。** 其余用次要按钮、幽灵按钮或危险按钮。
10. **状态不能只靠颜色。** 必须配文字或图标；动效克制，并尊重 `prefers-reduced-motion`。

---

## 3. 硬数字

| 项 | 值 | Token |
| --- | --- | --- |
| 间距阶梯 | 4 / 8 / 12 / 16 / 20 / 24 / 32 / 40 / 48 / 64 | `--ui-space-1` … `--ui-space-16` |
| 控件高度 | 30 / 36 / 44 | `--ui-control-sm` / `--ui-control-md` / `--ui-control-lg` |
| 字阶 | 12 / 13 / 14 / 16 / 20 / 26 / 34 / 44 | `--ui-text-xs` … `--ui-text-display` |
| 线宽 | 下划线 2px、强调 3px；卡片四边 2px | `--ui-underline-width` / `--ui-underline-width-strong` |
| 圆角 | 默认 0；例外 1–6px | `--ui-radius-xs` … `--ui-radius-xl` |
| 动效时长 | 140 / 200 / 280 / 440 | `--ui-duration-fast` / `base` / `slow` / `slower` |
| 动效模糊 | 8px | `--ui-motion-blur` |
| 动效位移 | 12px | `--ui-motion-shift` |
| 内容宽度 | 72rem | `--ui-content-max` |

补充：

- 中文正文不小于 **14px**，辅助文字不小于 **12px**。
- 行高：紧凑 1.15，常规 1.4，正文 1.65。
- 标题字重 **600**，不要用 700 / 800；标题字距 `-0.01em` 到 `-0.02em`。
- 不要发明第 4 种控件高度，也不要把 36px 的控件塞进 44px 的槽里。

---

## 4. 颜色语义

只记语义，不记色值。浅色 / 深色由 `data-ui-theme` 切换，组件里不要写死颜色。

| Token | 用途 |
| --- | --- |
| `--ui-color-bg` | 页面底色 |
| `--ui-color-surface` | 卡片、浮层的半透明毛玻璃表面 |
| `--ui-color-surface-raised` | 更实的半透明浮层表面 |
| `--ui-color-surface-sunken` | 比页面更沉的半透明层 |
| `--ui-color-field` | 输入框和按钮的半透明浅层 |
| `--ui-glass-blur` / `--ui-glass-saturate` | 毛玻璃模糊与饱和度 |
| `--ui-color-text` | 主文字 |
| `--ui-color-text-muted` | 次要文字、说明 |
| `--ui-color-text-faint` | 占位符、极弱信息 |
| `--ui-color-line` | 纯黑（深色主题为纯白）的线 |
| `--ui-color-line-soft` | 分隔线、标签底线 |
| `--ui-color-card-side` | 卡片及同框控件的左右侧线，16% 黑 |
| `--ui-table-divider-inset` | 表格列分隔线上下留空，10px |
| `--ui-color-border` / `--ui-color-border-strong` | 中性边框 |
| `--ui-color-accent` | 主题色：焦点、悬停、选中 |
| `--ui-color-accent-hover` | 主题色悬停 |
| `--ui-color-accent-soft` | 主题色的极淡底，少量使用 |
| `--ui-color-action` | 主操作的黑（深色主题为白） |
| `--ui-color-success` / `warning` / `danger` / `info` | 状态色，只配文字、线、点 |

换主题色时，只覆盖这一组：

```css
:root {
  --ui-color-accent: #1569ff;
  --ui-color-accent-hover: #0c4dd0;
  --ui-color-accent-soft: #ecf3ff;
}
```

深色主题：

```html
<html lang="zh-CN" data-ui-theme="dark">
```

不要为深色主题单独写组件覆盖；Token 已经处理了。

---

## 5. 字体

| 角色 | Token | 字体 |
| --- | --- | --- |
| 正文、控件 | `--ui-font-sans` | 阿里巴巴普惠体 3.0（400 / 500 / 600） |
| 标题、展示、编号 | `--ui-font-display` | MiSans（500 / 600） |
| 代码、计数、小标记 | `--ui-font-mono` | JetBrains Mono / Cascadia Code / Consolas |

- 标题用 `--ui-font-display`，字重 600；正文用 `--ui-font-sans`，字重 400 / 500。
- 字体文件不随风格包分发，先用系统回退：`PingFang SC` → `Microsoft YaHei`。
- 需要精确排版时，把源项目的 `fonts-puhuiti.css` / `fonts-misans.css` 放到同目录，再用 `ui.core.css` 在入口里 `@import`；或者改成外部 woff2 的 `@font-face`。单文件 `ui.dist.css` 不能再加 `@import`，要配字体就换 `ui.core.css`。
- **不要让 AI 读字体 CSS**：两个文件合计约 34MB，读不完也没有信息量。

---

## 6. 组件清单与标准写法

### 6.1 按钮

```html
<button class="ui-button ui-button--primary" type="button">保存更改</button>
<button class="ui-button" type="button">预览</button>
<button class="ui-button ui-button--ghost" type="button">取消</button>
<button class="ui-button ui-button--danger" type="button">删除</button>
```

- 尺寸：`ui-button--sm` / `ui-button--lg`，默认中号。
- 主按钮：一个区域只出现一次。
- 幽灵按钮：用于第三层级动作；平时不画线，悬停才出现。
- 危险按钮：只用于删除、撤销、不可恢复的操作。
- 按钮使用 `--ui-color-field` 的半透明毛玻璃背景；幽灵按钮保持透明。不要自行加圆角、阴影或图标底板，按钮的「抬起」由 CSS 完成。

### 6.2 表单

```html
<label class="ui-field">
  <span class="ui-field__label">项目名称</span>
  <input class="ui-input" type="text" placeholder="例如：界面规范">
  <span class="ui-field__hint">会显示在项目卡片上。</span>
</label>
```

选择器：

```html
<label class="ui-field">
  <span class="ui-field__label">控件尺寸</span>
  <span class="ui-select">
    <select class="ui-select__control">
      <option>小号</option>
      <option selected>中号</option>
      <option>大号</option>
    </select>
  </span>
</label>
```

多行文本：

```html
<label class="ui-field">
  <span class="ui-field__label">项目说明</span>
  <textarea class="ui-textarea" rows="3" placeholder="这个项目解决什么问题？"></textarea>
  <span class="ui-field__hint">0 / 200</span>
</label>
```

单行起步、随内容加宽的多行文本：

```html
<textarea class="ui-textarea ui-textarea--widen" rows="1" wrap="off"
  style="--ui-textarea-grow-max: 22rem; --ui-textarea-grow-max-height: 20rem"></textarea>
```

- 宽度上限 `--ui-textarea-grow-max`，高度上限 `--ui-textarea-grow-max-height`；到上限后各自滚动。
- 这个变体需要 `ui.js` 里的 `syncWidenTextareas()`；动态插入内容后调用一次 `UI.syncWidenTextareas(root)`。
- 校验失败：`aria-invalid="true"`，错误文字用 `.ui-field__error`。
- 禁用：原生 `disabled`，不要自己加灰色类。

### 6.3 选择控件

```html
<label class="ui-choice">
  <input class="ui-choice__input" type="checkbox" checked>
  <span class="ui-choice__box"></span>
  <span class="ui-choice__text">接收更新通知</span>
</label>

<label class="ui-switch">
  <input class="ui-switch__input" type="checkbox" checked>
  <span class="ui-switch__track"></span>
  <span class="ui-choice__text">公开作品</span>
</label>

<label class="ui-field">
  <span class="ui-field__label">导出质量</span>
  <span class="ui-slider">
    <input class="ui-slider__input" type="range" data-suffix="%" min="0" max="100" value="68">
    <span class="ui-slider__value">68%</span>
  </span>
</label>

<label class="ui-upload">
  <input class="ui-upload__input" type="file">
  <span class="ui-upload__box">
    <span class="ui-upload__title">点击选择文件</span>
    <span class="ui-upload__hint">支持 PDF、PNG，单个不超过 10MB</span>
  </span>
</label>
```

- 单选在 `.ui-choice` 上再加 `ui-choice--radio`。
- 滑块数值由 `ui.js` 同步；`data-suffix` 控制后缀。
- 上传的 `input` 不要删，视觉由 `.ui-upload__box` 承担。

### 6.4 状态与反馈

```html
<span class="ui-badge ui-badge--success">已完成</span>

<div class="ui-alert ui-alert--warning">
  <span class="ui-alert__icon" aria-hidden="true">!</span>
  <div>
    <strong class="ui-alert__title">有未保存的更改</strong>
    <p class="ui-alert__text">离开前请先保存，否则修改会丢失。</p>
  </div>
</div>

<div class="ui-progress" role="progressbar"
     aria-valuenow="64" aria-valuemin="0" aria-valuemax="100">
  <span class="ui-progress__bar" style="width:64%"></span>
</div>

<span class="ui-spinner" role="status">
  <span class="ui-spinner__frame" aria-hidden="true"></span>
  <span>正在加载</span>
</span>
```

- 标签变体：`--accent` / `--success` / `--warning` / `--danger` / `--outline` / `--dot`。
- 提示条变体：`--info` / `--success` / `--warning` / `--danger`。
- 进度条宽度用内联 `style` 传值，颜色仍然来自 Token。
- 骨架屏用 `.ui-skeleton`、`.ui-skeleton__line`，宽度用内联 `style`。
- 空状态用 `.ui-empty`，里面放一个记号、一句说明、一个动作；不要画插画。

轻提示由 JS 创建，不要手写：

```html
<button class="ui-button" type="button" data-toast="已保存修改">保存</button>
<button class="ui-button" type="button" data-toast="保存失败" data-toast-type="danger">保存</button>
```

### 6.5 容器与导航

卡片：

```html
<article class="ui-card">
  <div class="ui-card__header">
    <h3 class="ui-card__title">界面规范</h3>
    <span class="ui-badge ui-badge--success">进行中</span>
  </div>
  <div class="ui-card__body">
    <p>把按钮、输入框和反馈状态收进同一套 Token。</p>
  </div>
  <div class="ui-card__footer">
    <button class="ui-button ui-button--primary ui-button--sm" type="button">继续</button>
  </div>
</article>
```

下拉菜单：

```html
<details class="ui-menu">
  <summary class="ui-button ui-button--ghost ui-menu__trigger" aria-haspopup="menu">
    <span>更多操作</span>
    <span class="ui-menu__caret" aria-hidden="true">▾</span>
  </summary>
  <div class="ui-menu__panel" role="menu" aria-label="项目操作">
    <button class="ui-menu__item" type="button" role="menuitem">重命名</button>
    <button class="ui-menu__item" type="button" role="menuitem">复制链接</button>
    <div class="ui-menu__sep" role="separator"></div>
    <button class="ui-menu__item ui-menu__item--danger" type="button" role="menuitem">删除项目</button>
  </div>
</details>
```

折叠面板：

```html
<details class="ui-accordion" name="faq" open>
  <summary class="ui-accordion__trigger">如何替换主题色？</summary>
  <div class="ui-accordion__panel">
    改 --ui-color-accent 这一组变量，焦点线和悬停下划线会一起变。
  </div>
</details>
```

标签页：

```html
<div class="ui-tabs" data-tabs>
  <div class="ui-tabs__list" role="tablist" aria-label="项目视图">
    <button class="ui-tabs__tab" type="button" role="tab" aria-selected="true">概览</button>
    <button class="ui-tabs__tab" type="button" role="tab" aria-selected="false">活动</button>
  </div>
  <div class="ui-tabs__panel" role="tabpanel">项目状态...</div>
  <div class="ui-tabs__panel" role="tabpanel" hidden>最近 7 天...</div>
</div>
```

对话框：

```html
<button class="ui-button ui-button--primary" type="button"
        data-dialog-open aria-haspopup="dialog">打开对话框</button>

<dialog class="ui-dialog" aria-label="重命名项目">
  <div class="ui-dialog__surface">
    <div class="ui-dialog__head">
      <h3 class="ui-dialog__title">重命名项目</h3>
      <button class="ui-dialog__close" type="button" data-dialog-close aria-label="关闭">×</button>
    </div>
    <div class="ui-dialog__body">...</div>
    <div class="ui-dialog__foot">
      <button class="ui-button" type="button" data-dialog-close>取消</button>
      <button class="ui-button ui-button--primary" type="button" data-dialog-close>保存</button>
    </div>
  </div>
</dialog>
```

其余组件的最小结构：

- 面包屑：`.ui-breadcrumb` > `.ui-breadcrumb__list` > `.ui-breadcrumb__item`。
- 步骤条：`.ui-steps` > `.ui-steps__item`，已完成加 `.is-done`，当前项加 `aria-current="step"`；竖向加 `.ui-steps--vertical`。
- 表格：`.ui-table-wrap` > `.ui-table`；内容全部居中，数字列加 `.is-numeric`；列间竖线为 1px 浅灰、上下各留 10px，居中夹在两列之间。
- 分页：`.ui-pagination` > `.ui-pagination__item`，当前页加 `aria-current="page"`。
- 头像：`.ui-avatar`；图片用 `.ui-avatar__image`；在线点用 `.ui-avatar__status`。
- 空状态：`.ui-empty` > `.ui-empty__mark` + `.ui-empty__title` + `.ui-empty__text`。

---

## 7. 动效

三层，按需选：

| 类 / 属性 | 用途 |
| --- | --- |
| `.ui-enter` | 一次性入场：渐显 + 8px 模糊 + 12px 上滑，440ms |
| `.ui-exit` | 一次性离场：模糊 + 轻微上移，200ms |
| `.ui-reveal` + `data-ui-reveal` | 滚动进入；由 `ui.js` 的 IntersectionObserver 触发 |
| `.ui-stagger` | 给同一组 `.ui-enter` / `.ui-reveal` 加错峰延迟：第 2 项起每项 +70ms，第 8 项起 490ms |
| `.ui-loop` | 循环演示，只在标本馆用，真实页面不要长时间循环 |

方向修饰：`--fade` / `--left` / `--right` / `--down`。延迟用内联变量：

```html
<article class="ui-enter ui-enter--left" style="--ui-motion-delay: 80ms">...</article>

<div class="ui-stagger">
  <div class="ui-enter">第一项</div>
  <div class="ui-enter">第二项</div>
</div>

<article data-ui-reveal data-ui-reveal-delay="80">滚动进入时渐显</article>
```

规则：

- 入场 200–440ms，离场更快；不要超过 500ms。
- 只做渐显、模糊、短距离滑动；不做弹跳、缩放、旋转、发光。
- 菜单、折叠面板、对话框、标签页、Toast 的开合已经由 CSS + `ui.js` 处理，不要重写。
- 所有动效都要在 `prefers-reduced-motion: reduce` 下退化为「直接出现 / 直接消失」。

---

## 8. 页面配方

布局类可以自己起名，但数值必须来自 Token。一个典型页面：

```html
<main class="page">
  <header class="page__head">
    <p class="page__eyebrow">项目设置</p>
    <h1 class="page__title">界面规范</h1>
    <p class="page__lead">把按钮、输入框和反馈状态收进同一套 Token。</p>
    <div class="page__actions">
      <button class="ui-button" type="button">预览</button>
      <button class="ui-button ui-button--primary" type="button">保存更改</button>
    </div>
  </header>

  <section class="page__section">
    <h2 class="page__section-title">基本信息</h2>
    <label class="ui-field">...</label>
  </section>
</main>
```

```css
.page {
  width: min(100% - 2 * var(--ui-space-6), var(--ui-content-max));
  margin-inline: auto;
  padding-block: var(--ui-space-10);
}

.page__head {
  display: grid;
  gap: var(--ui-space-3);
  padding-bottom: var(--ui-space-6);
  border-bottom: var(--ui-underline-width) solid var(--ui-color-line);
}

.page__title {
  margin: 0;
  font-family: var(--ui-font-display);
  font-size: var(--ui-text-3xl);
  font-weight: 600;
  line-height: var(--ui-leading-tight);
  letter-spacing: -0.02em;
}

.page__section {
  padding-block: var(--ui-space-8);
  border-bottom: 1px solid var(--ui-color-line-soft);
}
```

页面层面的约定：

- 用「线 + 留白」分区，不要给每个区块套卡片。
- 表单区域最宽约 40rem；表格可以占满内容宽度。
- 空状态、加载态、错误态都要有，不要只做成功路径。
- 响应式优先用 `min(100%, …)`、`grid` 的 `auto-fit` 和换行；不要缩小字号来硬塞。
- 响应式不要缩小字号来硬塞；触控目标不要小于 30px，移动端优先用 44px 的大号控件。

---

## 9. 反例：看到就改

- 主题色整块按钮、白字、圆角 → 改成文字 + 下划线，主按钮只加粗字和线。
- 卡片圆角 + 阴影 + 彩色边框 → 改成上下 2px 黑线、左右 2px 的 16% 黑侧线，去掉阴影和圆角。
- 输入框四边边框 + 圆角 + 纯白底 → 半透明毛玻璃 + 黑色底线。
- 标签胶囊、彩色底、方框 → 文字 + 下划线。
- 提示条整块浅色背景 + 圆角 → 左侧色线 + 底部软线。
- 页面里出现第二个强调色（紫、绿、橙）当主色 → 只保留一个主题色，其余用黑白灰。
- 渐变、玻璃拟态、发光、拟物阴影 → 全部去掉。
- 标题 700 / 800、字距拉得很开 → 600，字距 `-0.01em` 到 `-0.02em`。
- 弹跳、缩放、旋转、超过 500ms 的入场 → 渐显 + 轻微模糊 + 12px 内的滑动。
- 只用颜色表达成功 / 失败 → 加文字或图标。
- 为了「丰富」加图标圆底、彩色小方块、装饰插画 → 用线和留白。
- 直接改 `tokens.css` 里的颜色来适配单个页面 → 先确认是不是主题级改动。

---

## 10. 给 AI 的工作流

### 开始前

1. 读本文。
2. 读 `tokens.css`。
3. 只读你要用的组件 CSS（例如 `components/button.css`、`components/input.css`）。
4. 不要读 `fonts-*.css`，不要读整个展厅的 `assets/`，除非你要看更多示例。

### 写的时候

- 先找现成类，再考虑新样式；能组合就不新建组件。
- 新布局 CSS 的颜色只能来自 Token；间距优先用 Token，布局尺寸可以用 `%` / `fr` / `ch` / `min()`。
- 不重命名 `ui-*` 类，不覆盖组件内部结构；需要变体时加 `ui-*--modifier`。
- 不改 `tokens.css` 来适配单个功能；换主题是独立任务。
- React / Vue 里保持同样的类名和 DOM 结构；不要用 CSS-in-JS 把类名换成哈希。
- Tailwind 项目里优先用现成 `ui-*` 类；必须写 arbitrary value 时用 `var(--ui-*)`，不要复制色值。

### 交付时

在回复里列出：

1. 用到的组件类；
2. 新写的 CSS（如果有）；
3. 任何偏离本文的地方，以及原因。

### 自检

- [ ] 页面里没有十六进制颜色（`tokens.css` 之外）。
- [ ] 一个区域只有一个主按钮。
- [ ] 按钮是文字 + 下划线，悬停时文字上移、线变粗。
- [ ] 控件使用半透明毛玻璃，输入框保留黑色底线，聚焦只换线色。
- [ ] 卡片上下为 2px 黑线、左右为 2px 的 16% 黑侧线，四边连接，没有阴影和圆角。
- [ ] 标签是下划线，不是方框。
- [ ] 提示条是左侧色线 + 底部软线。
- [ ] 只有一个主题色，没有第二个强调色。
- [ ] 动效时长和位移来自 Token，`prefers-reduced-motion` 下正常。
- [ ] 中文正文不小于 14px，辅助文字不小于 12px。
- [ ] 深色主题下没有写死的浅色背景或深色文字。
- [ ] 交互组件用的是 `data-*` 属性和 `ui.js`，没有另写一套。

---

## 11. 文件地图

```text
aerkealenn-ui/
  STYLE.md          本文，AI 先读
  ui.core.css       入口：tokens + base + components + motion（不含字体）
  ui.dist.css       单文件版：内容同上，适合直接丢进一个页面
  tokens.css        唯一数值来源
  base.css          可选的基础排版
  motion.css        动效工具类
  ui.js             可选行为：标签页、菜单、折叠、对话框、Toast、自动加宽
  components/       每个组件一个 CSS
```

入口二选一，不要同时引：

```html
<!-- 方式 A：多文件，便于按需改 -->
<link rel="stylesheet" href="/docs/aerkealenn-ui/ui.core.css">

<!-- 方式 B：单文件，复制最省事 -->
<link rel="stylesheet" href="/docs/aerkealenn-ui/ui.dist.css">

<script src="/docs/aerkealenn-ui/ui.js" defer></script>
```

最小页面：

```html
<!doctype html>
<html lang="zh-CN" data-ui-theme="light">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>示例</title>
  <link rel="stylesheet" href="/docs/aerkealenn-ui/ui.core.css">
</head>
<body>
  <main class="page">
    <h1 class="page__title">示例</h1>
    <button class="ui-button ui-button--primary" type="button">保存更改</button>
  </main>
  <script src="/docs/aerkealenn-ui/ui.js" defer></script>
</body>
</html>
```
