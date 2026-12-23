const $ = (id) => document.getElementById(id);

const instructionEl = $("instruction");
const questionEl = $("question");
const btnStart = $("btnStart");
const btnPause = $("btnPause");
const btnStop = $("btnStop");
const btnAnalyze = $("btnAnalyze");
const btnShot = $("btnShot");
const btnClearLog = $("btnClearLog");
const logEl = $("log");
const logPathEl = $("logPath");
const stateBadge = $("stateBadge");
const configErrorEl = $("configError");
const configErrorText = $("configErrorText");
const configListEl = $("configList");
const previewImg = $("previewImg");
const previewEmpty = $("previewEmpty");
const previewPath = $("previewPath");
const previewLabel = $("previewLabel");
const resultBox = $("resultBox");
const resultText = $("resultText");
const statSteps = $("statSteps");
const statApi = $("statApi");
const statTokens = $("statTokens");
const statElapsed = $("statElapsed");

const providerSelect = $("providerSelect");
const modelSelect = $("modelSelect");
const providerHint = $("providerHint");
const btnReload = $("btnReload");
const btnSettings = $("btnSettings");
const providerModal = $("providerModal");
const btnCloseModal = $("btnCloseModal");
const taskModal = $("taskModal");
const runModal = $("runModal");
const btnCloseTask = $("btnCloseTask");
const btnCloseRun = $("btnCloseRun");
const startConfirmBox = $("startConfirmBox");
const startConfirmTask = $("startConfirmTask");
const btnCancelStart = $("btnCancelStart");
const countdownBox = $("countdownBox");
const countdownNum = $("countdownNum");
const pauseBox = $("pauseBox");
const pauseTitle = $("pauseTitle");
const pauseSub = $("pauseSub");
const pauseCount = $("pauseCount");
const btnAddProvider = $("btnAddProvider");
const providerListErrorEl = $("providerListError");
const providerListErrorText = $("providerListErrorText");
const providerList = $("providerList");
const providerFormWrap = $("providerFormWrap");
const providerFormTitle = $("providerFormTitle");
const providerFormErrorEl = $("providerFormError");
const providerFormErrorText = $("providerFormErrorText");
const presetField = $("presetField");
const presetSelect = $("presetSelect");
const pfName = $("pfName");
const pfBase = $("pfBase");
const pfKey = $("pfKey");
const pfKeyHint = $("pfKeyHint");
const pfClearKeyWrap = $("pfClearKeyWrap");
const pfClearKey = $("pfClearKey");
const btnFetchModels = $("btnFetchModels");
const fetchedModelsWrap = $("fetchedModelsWrap");
const fetchedSummary = $("fetchedSummary");
const fetchedModelList = $("fetchedModelList");
const btnFetchSelectAll = $("btnFetchSelectAll");
const btnFetchAddSelected = $("btnFetchAddSelected");
const btnFetchClose = $("btnFetchClose");
const btnAddModel = $("btnAddModel");
const modelEditorList = $("modelEditorList");
const btnSaveProvider = $("btnSaveProvider");
const btnCancelProvider = $("btnCancelProvider");

const runtimeFormErrorEl = $("runtimeFormError");
const runtimeFormErrorText = $("runtimeFormErrorText");
const rsTimeout = $("rsTimeout");
const rsWaitMax = $("rsWaitMax");
const rsMaxSteps = $("rsMaxSteps");
const rsImgQuality = $("rsImgQuality");
const rsHistoryMode = $("rsHistoryMode");
const rsHistoryMax = $("rsHistoryMax");
const rsKeepThink = $("rsKeepThink");
const btnSaveRuntime = $("btnSaveRuntime");

const btnTask = $("btnTask");
const btnRun = $("btnRun");
const btnVoice = $("btnVoice");
const btnClose = $("btnClose");
const voicePanel = $("voicePanel");
const voiceStatusEl = $("voiceStatus");
const voiceHint = $("voiceHint");
const voiceTextEl = $("voiceText");
const voiceDetailEl = $("voiceDetail");
const voiceFormErrorEl = $("voiceFormError");
const voiceFormErrorText = $("voiceFormErrorText");
const vsAsrProvider = $("vsAsrProvider");
const vsJudgeEnabled = $("vsJudgeEnabled");
const vsJudgeProvider = $("vsJudgeProvider");
const vsJudgeModel = $("vsJudgeModel");
const vsJudgeHint = $("vsJudgeHint");
const btnSaveVoice = $("btnSaveVoice");
const zoneTop = $("zoneTop");
const execView = $("execView");
const execStepNo = $("execStepNo");
const execStatusEl = $("execStatus");
const execThinkEl = $("execThink");
const execToolEl = $("execTool");
const execToolNameEl = $("execToolName");
const execToolStatusEl = $("execToolStatus");
const execToolArgsEl = $("execToolArgs");
const execToolResultEl = $("execToolResult");
const execErrorEl = $("execError");
const topStep = $("topStep");
const tabOverview = $("tabOverview");
const tabLog = $("tabLog");
const panelOverview = $("panelOverview");
const panelLog = $("panelLog");

const STATE_TEXT = {
  idle: ["空闲", "idle"],
  running: ["运行中", "running"],
  paused: ["已暂停", "paused"],
  finished: ["已完成", "finished"],
  need_user: ["需人工", "need_user"],
  stopped: ["已停止", "stopped"],
  max_steps: ["达到最大步数", "max_steps"],
  error: ["出错", "error"],
};

const DEFAULT_MODEL = {
  id: "",
  name: "",
  model: "",
  coord_norm: "pixel",
  call_style: "tools",
  img_scale: 1,
  max_tokens: 8192,
  temperature: null,
  enable_thinking: null,
  enable_thinking_field: null,
  reasoning_effort: null,
  pass_reasoning: "auto",
};

let tauriInvoke = null;
let tauriListen = null;
let configOk = false;
let running = false;
let runKind = null;
let startedAt = 0;
let elapsedTimer = null;
let lastStats = { steps: 0, api_calls: 0, tokens: 0, elapsed: 0 };
let providersView = null;
let editingProviderId = null;
let formModels = [];
let runtimeDirty = false;
let voiceDirty = false;
let voiceActive = false;
let voiceHold = false;
let voiceHoldTimer = null;
/// 语音字幕独立浮层上一次同步的可见状态与内容指纹，避免重复通知后端。
let voiceOverlayShown = false;
let voiceOverlayKey = "";
/// 任务刚结束、前端 run-state 尚未消化时到达的语音指令：等界面回到空闲立即启动。
let pendingVoiceInstruction = "";
let lastExecutedInstruction = "";
let systemThemeMq = null;
let dockSide = "right";
let hitSyncScheduled = false;
let hudInteractive = false;
let startConfirm = false;
let countdownState = null;
let runPaused = false;
let pauseMode = "";
let pausePhase = "";
let barCollapsed = false;
let barNear = false;
let barHover = false;
let barInitialHold = true;
let barCollapseTimer = null;
let barCollapseAnimTimer = null;
let barExpandAnimTimer = null;
/// 收起/展开动画期间使用覆盖整条顶栏的点击区域，保证缩放中的背景完整可见、不被窗口裁剪。
let barCollapsePayload = null;
let barExpandPayload = null;
/// 顶栏离开后多久自动收起（给用户留出从顶栏移向下方窗口/浏览器的时间）。
const BAR_AUTO_COLLAPSE_MS = 2500;
/// 顶栏收起/展开成蓝色细线的动画时长（与 style.css 的 hud-bar-* 保持一致）。
const BAR_COLLAPSE_ANIM_MS = 220;
const BAR_EXPAND_ANIM_MS = 220;
/// 模型结束任务时的完成动画时长（与 style.css 的 hud-finish-* 保持一致）。
let finishAnimTimer = null;
const FINISH_ANIM_MS = 1500;

/// 原生主窗口当前是否已缩成屏幕顶端居中的 200×2 蓝色细线小窗（收起态）。
let windowCompact = false;
/// 窗口形态切换与区域同步严格串行，避免旧区域/旧尺寸覆盖新布局。
let hudWindowQueue = Promise.resolve();
/// 正在为打开二级窗口恢复整屏 HUD 窗口。
let dialogOpening = false;
let fetchedModels = [];
let execState = { step: 0, status: "准备中", reasoning: "", content: "", reply: "", tools: [], toolCount: 0, error: "" };

// 禁用 HUD 的浏览器默认右键菜单（输入框、面板、空白处都不弹出浏览器菜单）。
window.addEventListener(
  "contextmenu",
  (event) => {
    event.preventDefault();
    event.stopPropagation();
  },
  true
);

function errText(e) {
  if (typeof e === "string") return e;
  if (e && typeof e.message === "string") return e.message;
  try {
    return JSON.stringify(e);
  } catch (_) {
    return String(e);
  }
}

function toast(message, type) {
  try {
    if (window.UI && typeof window.UI.toast === "function") {
      window.UI.toast(message, type);
    }
  } catch (_) {
    /* 轻提示失败不影响主流程 */
  }
}

// ── 主题跟随系统 ──────────────────────────────────────

function applySystemTheme() {
  const dark = !!(systemThemeMq && systemThemeMq.matches);
  if (dark) {
    document.documentElement.setAttribute("data-ui-theme", "dark");
  } else {
    document.documentElement.removeAttribute("data-ui-theme");
  }
}

// ── 分区 HUD：布局同步 / 窗口区域 / 决策卡片与顶栏避让 ─────────

function applyDockInfo(info) {
  if (!info) return;
  dockSide = info.side === "left" ? "left" : "right";
  document.body.dataset.dockSide = dockSide;
  scheduleHitSync();
}

function rectPayload(el, inflate) {
  if (!el || !el.getClientRects().length) return null;
  const r = el.getBoundingClientRect();
  if (r.width < 1 || r.height < 1) return null;
  const pad = inflate || 0;
  return {
    x: Math.round(r.left - pad),
    y: Math.round(r.top - pad),
    w: Math.round(r.width + pad * 2),
    h: Math.round(r.height + pad * 2),
  };
}

function collectHitRects() {
  const rects = [];
  for (const el of document.querySelectorAll("[data-hit]")) {
    const pad = el.tagName === "DIALOG" ? 4 : el.classList.contains("top-icon-btn") ? 2 : 0;
    const r = rectPayload(el, pad);
    if (r) rects.push(r);
  }
  // 只有实际可见的控件进入窗口区域：顶栏空白与状态点、关闭的二级窗口、
  // 以及对话框以外的区域都不拦截鼠标，点击由系统原生穿透到下层应用。
  // 二级窗口打开时不铺满整屏点击区域（避免屏幕闪烁），窗口失焦后自动关闭。
  return rects;
}

function hudDialogOpen() {
  return !!(
    (taskModal && taskModal.open) ||
    (runModal && runModal.open) ||
    (providerModal && providerModal.open)
  );
}

// ── 顶栏自动收起：收起时把主窗口真正缩成屏幕顶端的 200×2 蓝色细线小窗，
//    鼠标移到蓝色细线或打开二级窗口时先恢复整屏窗口再展开顶栏 ───────────────

function barMustStayOpen() {
  return (
    running ||
    dialogOpening ||
    barHover ||
    hudDialogOpen() ||
    startConfirm ||
    !!countdownState ||
    voiceHold ||
    document.body.classList.contains("is-bar-tucked")
  );
}

function clearBarCollapseTimer() {
  if (barCollapseTimer) {
    clearTimeout(barCollapseTimer);
    barCollapseTimer = null;
  }
}

function prefersReducedMotion() {
  return !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
}

/// 取消正在进行的“顶栏收成蓝线”动画并还原顶栏（不改变原生窗口尺寸）。
function cancelBarCollapseAnim() {
  if (barCollapseAnimTimer) {
    clearTimeout(barCollapseAnimTimer);
    barCollapseAnimTimer = null;
  }
  barCollapsePayload = null;
  document.body.classList.remove("is-bar-collapsing");
  if (zoneTop) {
    zoneTop.style.removeProperty("--bar-collapse-sx");
    zoneTop.style.removeProperty("--bar-collapse-sy");
    zoneTop.style.removeProperty("--bar-collapse-ty");
  }
  syncVoiceOverlay();
}

/// 取消正在进行的“蓝线展开成顶栏”动画并清理临时状态。
function cancelBarExpandAnim() {
  if (barExpandAnimTimer) {
    clearTimeout(barExpandAnimTimer);
    barExpandAnimTimer = null;
  }
  barExpandPayload = null;
  document.body.classList.remove("is-bar-expanding");
  if (zoneTop) {
    zoneTop.style.removeProperty("--bar-expand-sx");
    zoneTop.style.removeProperty("--bar-expand-sy");
    zoneTop.style.removeProperty("--bar-expand-ty");
  }
  syncVoiceOverlay();
}

function cancelBarAnims() {
  cancelBarCollapseAnim();
  cancelBarExpandAnim();
}

function barIsCompactOrCollapsing() {
  return (
    barCollapsed ||
    windowCompact ||
    document.body.classList.contains("is-bar-collapsed") ||
    document.body.classList.contains("is-bar-collapsing") ||
    document.body.classList.contains("is-bar-expanding")
  );
}

/// 串行执行所有改变主窗口尺寸/区域的后端调用，保证顺序与前端 DOM 状态一致。
function runHudWindowStep(step) {
  const next = hudWindowQueue.then(step).catch((e) => {
    console.warn("hud window step failed:", e);
  });
  hudWindowQueue = next;
  return next;
}

function hudLayoutPayload() {
  // 收起/展开动画期间窗口区域覆盖整条顶栏，避免缩放中的背景被按钮镂空区域裁掉。
  if (document.body.classList.contains("is-bar-collapsing") && barCollapsePayload) {
    return barCollapsePayload;
  }
  if (document.body.classList.contains("is-bar-expanding") && barExpandPayload) {
    return barExpandPayload;
  }
  const executing = document.body.classList.contains("is-executing");
  const tucked = document.body.classList.contains("is-bar-tucked");
  const collapsing = document.body.classList.contains("is-bar-collapsing");
  const collapsed = document.body.classList.contains("is-bar-collapsed");
  return {
    hit: collapsing ? [] : collectHitRects(),
    panel: executing ? rectPayload(execView) : null,
    bar: !tucked && !collapsed && !collapsing ? rectPayload(zoneTop) : null,
  };
}

/// 动画期间的临时窗口区域：覆盖从屏幕顶端的蓝线到完整顶栏的整块范围。
function barAnimPayload(base, rect) {
  const cx = rect.left + rect.width / 2;
  const left = Math.min(rect.left, cx - 100);
  const right = Math.max(rect.right, cx + 100);
  return {
    ...base,
    hit: [
      {
        x: Math.floor(left) - 1,
        y: 0,
        w: Math.ceil(right - left) + 2,
        h: Math.ceil(rect.bottom) + 1,
      },
    ],
  };
}

/// 把主窗口缩回整屏工作区并显示顶栏（已被收起/缩成小窗时）。仅入队，不等待。
function restoreHudWindowStep() {
  return runHudWindowStep(async () => {
    cancelBarAnims();
    if (!tauriInvoke) return;
    if (windowCompact) {
      await tauriInvoke("set_hud_compact", { compact: false });
      windowCompact = false;
    }
    document.body.classList.remove("is-bar-collapsed");
    syncVoiceOverlay();
    await tauriInvoke("sync_hud_regions", hudLayoutPayload());
  });
}

/// 收起动画播完（或无需动画）后才真正切到蓝线视图并让后端把窗口缩成 200×2。
function finishBarCollapse() {
  barCollapseAnimTimer = null;
  cancelBarCollapseAnim();
  if (!barCollapsed) {
    document.body.classList.remove("is-bar-collapsed");
    return;
  }
  document.body.classList.add("is-bar-collapsed");
  syncVoiceOverlay();
  if (!tauriInvoke) return;
  runHudWindowStep(async () => {
    if (!barCollapsed) return;
    await tauriInvoke("sync_hud_regions", hudLayoutPayload());
    if (!barCollapsed) return;
    if (!windowCompact) {
      await tauriInvoke("set_hud_compact", { compact: true });
      windowCompact = true;
    }
  });
}

/// 在整屏透明窗口内把顶栏收窄、压扁成屏幕顶端的蓝色细线，再交给后端缩窗口。
function startBarCollapse() {
  cancelBarAnims();
  document.body.classList.remove("is-bar-collapsed");
  if (!tauriInvoke || !zoneTop || prefersReducedMotion()) {
    finishBarCollapse();
    return;
  }
  const rect = zoneTop.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) {
    finishBarCollapse();
    return;
  }
  // 目标就是收起后的 200×2 蓝线；按比例缩放顶栏并把它移到窗口顶端。
  const sx = Math.min(1, 200 / rect.width);
  const sy = Math.min(1, 2 / rect.height);
  zoneTop.style.setProperty("--bar-collapse-sx", sx.toFixed(4));
  zoneTop.style.setProperty("--bar-collapse-sy", sy.toFixed(4));
  zoneTop.style.setProperty("--bar-collapse-ty", `${-rect.top}px`);
  const animPayload = barAnimPayload(hudLayoutPayload(), rect);
  // 读一次布局让初始状态生效，再加入动画类，避免跳帧。
  void zoneTop.offsetWidth;
  barCollapsePayload = animPayload;
  document.body.classList.add("is-bar-collapsing");
  syncVoiceOverlay();
  runHudWindowStep(() => tauriInvoke("sync_hud_regions", animPayload));
  barCollapseAnimTimer = setTimeout(finishBarCollapse, BAR_COLLAPSE_ANIM_MS);
}

/// 展开动画播完（或无需动画）后移除临时类，并把点击区域收回到真实控件。
function finishBarExpand() {
  barExpandAnimTimer = null;
  cancelBarExpandAnim();
  if (!tauriInvoke || barCollapsed || document.body.classList.contains("is-bar-collapsed")) {
    return;
  }
  const payload = hudLayoutPayload();
  runHudWindowStep(() => tauriInvoke("sync_hud_regions", payload));
}

/// 从 200×2 蓝线状态反向展开成完整顶栏：先让蓝线变宽变高并恢复底色，内容随后淡入。
function startBarExpand(payload) {
  cancelBarExpandAnim();
  if (!zoneTop || prefersReducedMotion()) return false;
  const rect = zoneTop.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return false;
  const sx = Math.min(1, 200 / rect.width);
  const sy = Math.min(1, 2 / rect.height);
  zoneTop.style.setProperty("--bar-expand-sx", sx.toFixed(4));
  zoneTop.style.setProperty("--bar-expand-sy", sy.toFixed(4));
  zoneTop.style.setProperty("--bar-expand-ty", `${-rect.top}px`);
  void zoneTop.offsetWidth;
  // 动画期间保留完整顶栏条带作为窗口区域，点击不抖动、背景也不会被裁剪。
  barExpandPayload = barAnimPayload(payload || hudLayoutPayload(), rect);
  document.body.classList.add("is-bar-expanding");
  barExpandAnimTimer = setTimeout(finishBarExpand, BAR_EXPAND_ANIM_MS);
  return true;
}

function setBarCollapsed(collapsed) {
  const next = !!collapsed && !barMustStayOpen();
  if (barCollapsed === next) return;
  barCollapsed = next;
  if (barCollapsed) barHover = false;
  if (!tauriInvoke) {
    cancelBarAnims();
    document.body.classList.toggle("is-bar-collapsed", barCollapsed);
    if (!barCollapsed) startBarExpand();
    return;
  }
  if (barCollapsed) {
    startBarCollapse();
  } else {
    // 只有从 200×2 蓝线小窗恢复时才播放展开动画；收起动画中途取消则直接还原顶栏。
    const animateExpand = windowCompact || document.body.classList.contains("is-bar-collapsed");
    cancelBarAnims();
    // 先恢复整屏窗口，再移除收起样式，最后播放蓝线展开成顶栏的动画并同步点击区域。
    runHudWindowStep(async () => {
      if (windowCompact) {
        await tauriInvoke("set_hud_compact", { compact: false });
        windowCompact = false;
      }
      if (barCollapsed) return;
      document.body.classList.remove("is-bar-collapsed");
      syncVoiceOverlay();
      const payload = hudLayoutPayload();
      const animating = animateExpand && startBarExpand(payload);
      const toSync = animating && barExpandPayload ? barExpandPayload : payload;
      await tauriInvoke("sync_hud_regions", toSync);
    });
  }
}

function updateBarAutoCollapse() {
  if (barMustStayOpen() || barNear || barInitialHold) {
    clearBarCollapseTimer();
    setBarCollapsed(false);
    return;
  }
  if (barCollapsed || barCollapseTimer) return;
  barCollapseTimer = setTimeout(() => {
    barCollapseTimer = null;
    if (!barNear && !barInitialHold && !barMustStayOpen()) {
      setBarCollapsed(true);
    } else if (!barMustStayOpen()) {
      setBarCollapsed(false);
    }
  }, BAR_AUTO_COLLAPSE_MS);
}

function handleBarProximity(near) {
  const next = !!near;
  if (barNear === next) return;
  barNear = next;
  if (barNear) {
    barInitialHold = false;
    clearBarCollapseTimer();
    setBarCollapsed(false);
  } else {
    updateBarAutoCollapse();
  }
}

// 顶栏常态为不抢焦点窗口：点图标不会把键盘焦点从浏览器/正在操作的窗口夺走。
// 打开二级窗口时才允许激活主窗口以支持输入，全部关闭后恢复并把焦点还给之前的应用。
function syncHudInteraction() {
  if (!tauriInvoke) return;
  const interactive = hudDialogOpen();
  if (interactive === hudInteractive) return;
  hudInteractive = interactive;
  tauriInvoke("set_hud_interactive", { interactive }).catch((e) => {
    console.warn("set_hud_interactive failed:", e);
  });
}

function syncHitRegions() {
  if (!tauriInvoke) return;
  syncVoiceOverlay();
  runHudWindowStep(() => tauriInvoke("sync_hud_regions", hudLayoutPayload()));
}

function scheduleHitSync() {
  if (hitSyncScheduled || !tauriInvoke) return;
  hitSyncScheduled = true;
  const run = () => {
    hitSyncScheduled = false;
    syncHitRegions();
  };
  if (typeof requestAnimationFrame === "function") requestAnimationFrame(run);
  else setTimeout(run, 16);
}

function observeHudLayout() {
  window.addEventListener("resize", () => {
    scheduleHitSync();
    positionCountdown();
  });
  if (typeof ResizeObserver !== "function") return;
  const ro = new ResizeObserver(() => scheduleHitSync());
  for (const el of document.querySelectorAll("[data-hit], .ui-dialog__surface")) {
    ro.observe(el);
  }
  ro.observe(document.body);
}

async function handleClose() {
  if (!tauriInvoke) return;
  cancelCountdown();
  try {
    await tauriInvoke("close_app");
  } catch (e) {
    appendLog(`[错误] 关闭失败：${errText(e)}`);
  }
}

function setAlert(el, textEl, message) {
  if (!el || !textEl) return;
  if (message) {
    textEl.textContent = message;
    el.classList.remove("hidden");
  } else {
    textEl.textContent = "";
    el.classList.add("hidden");
  }
}

function classifyLog(line) {
  const t = line.trim();
  if (!t) return "";
  if (t.startsWith("[警告]")) return "l-warn";
  if (
    t.startsWith("[错误]") ||
    t.startsWith("[API失败]") ||
    t.startsWith("[失败]") ||
    t.startsWith("[中止]") ||
    t.startsWith("[需人工]")
  )
    return "l-err";
  if (t.startsWith("[完成]") || t.startsWith("[语音注入]")) return "l-ok";
  if (t.startsWith("[语音]")) return "l-api";
  if (t.startsWith("[执行]")) return t.includes("失败") ? "l-err" : "l-ok";
  if (t.startsWith("[思维链]") || t.startsWith("[思考]")) return "l-think";
  if (t.startsWith("[API]")) return "l-api";
  if (t.startsWith("---")) return "l-step";
  if (
    t.startsWith("===") ||
    t.startsWith("[日志]") ||
    t.startsWith("[图片]") ||
    t.startsWith("[配置]") ||
    t.startsWith("[界面]") ||
    t.startsWith("运行统计")
  )
    return "l-dim";
  return "";
}

function appendLog(line) {
  const text = line == null ? "" : String(line);
  const nearBottom = logEl.scrollHeight - logEl.scrollTop - logEl.clientHeight < 80;
  const div = document.createElement("div");
  div.className = "log-line " + classifyLog(text);
  div.textContent = text;
  logEl.appendChild(div);
  while (logEl.childElementCount > 1500) {
    logEl.removeChild(logEl.firstElementChild);
  }
  if (nearBottom) {
    logEl.scrollTop = logEl.scrollHeight;
  }
}

function clearLog() {
  logEl.innerHTML = "";
}

function setPreview(dataUrl, path, label) {
  if (!dataUrl) return;
  previewImg.src = dataUrl;
  previewImg.classList.remove("hidden");
  previewEmpty.classList.add("hidden");
  previewPath.textContent = path || "";
  previewPath.title = path || "";
  previewLabel.textContent = label ? `· ${label}` : "";
}

function showResult(text, path) {
  resultBox.classList.remove("hidden");
  resultText.textContent = text || "(空)";
  if (path) previewPath.title = path;
}

function resetStats() {
  lastStats = { steps: 0, api_calls: 0, tokens: 0, elapsed: 0 };
  statSteps.textContent = "0";
  statApi.textContent = "0";
  statTokens.textContent = "0";
  statElapsed.textContent = "0.0s";
}

function stopTimer() {
  if (elapsedTimer) {
    clearInterval(elapsedTimer);
    elapsedTimer = null;
  }
}

function startTimer() {
  stopTimer();
  elapsedTimer = setInterval(() => {
    if (!running) return;
    statElapsed.textContent = `${((performance.now() - startedAt) / 1000).toFixed(1)}s`;
  }, 100);
}

function setStartConfirm(on, instruction) {
  const next = !!on;
  if (!next && !startConfirm) {
    if (startConfirmBox) startConfirmBox.classList.add("hidden");
    return;
  }
  if (next && startConfirmTask) {
    const text = String(instruction == null ? instructionEl.value : instruction).trim();
    startConfirmTask.textContent = text || "（未填写任务）";
    startConfirmTask.title = text || "";
  }
  const changed = startConfirm !== next;
  startConfirm = next;
  if (startConfirm) document.body.dataset.startConfirm = "true";
  else delete document.body.dataset.startConfirm;
  if (startConfirmBox) startConfirmBox.classList.toggle("hidden", !startConfirm);
  if (changed) updateButtons();
  updateBarAutoCollapse();
  scheduleHitSync();
}

function positionCountdown() {
  if (!countdownBox || countdownBox.classList.contains("hidden")) return;
  const r = btnStart.getBoundingClientRect();
  countdownBox.style.left = `${Math.round(r.left + r.width / 2)}px`;
  countdownBox.style.top = `${Math.round(r.bottom + 10)}px`;
}

function restartCountdownAnim() {
  if (!countdownNum) return;
  countdownNum.classList.remove("is-tick");
  void countdownNum.offsetWidth;
  countdownNum.classList.add("is-tick");
}

function cancelCountdown() {
  if (!countdownState) return;
  clearTimeout(countdownState.timer);
  countdownState = null;
  delete document.body.dataset.countdown;
  if (countdownBox) countdownBox.classList.add("hidden");
  updateBarAutoCollapse();
  scheduleHitSync();
  updateButtons();
}

function updateButtons() {
  const counting = !!countdownState;
  document.body.dataset.configOk = configOk ? "true" : "false";
  btnStart.disabled = !configOk || running || counting;
  if (running && runPaused) {
    btnStart.title = "已暂停（Ctrl+C 仍可强制停止）";
    btnStart.setAttribute("aria-label", "已暂停");
  } else if (running) {
    btnStart.title = "正在执行…（Ctrl+C 或右侧方块可强制停止）";
    btnStart.setAttribute("aria-label", "正在执行");
  } else if (counting) {
    btnStart.title = "倒计时中，即将开始执行…";
    btnStart.setAttribute("aria-label", "倒计时中");
  } else if (startConfirm) {
    btnStart.title = "再次点击开始按钮启动（先 3、2、1 倒计时）";
    btnStart.setAttribute("aria-label", "再次点击确认启动");
  } else {
    btnStart.title = "开始执行（Ctrl+Enter）";
    btnStart.setAttribute("aria-label", "开始执行");
  }
  btnAnalyze.disabled = !configOk || running || counting;
  btnShot.disabled = !configOk || running || counting;
  btnStop.disabled = !running;
  if (btnPause) {
    btnPause.disabled = !(running && runKind === "task");
    if (runPaused) {
      btnPause.title = "继续执行（会告知 AI 刚才暂停过且可能操作过电脑）";
      btnPause.setAttribute("aria-label", "继续执行");
    } else {
      btnPause.title = "暂停任务";
      btnPause.setAttribute("aria-label", "暂停任务");
    }
  }
  providerSelect.disabled = !providersView || running || counting || providerSelect.options.length === 0;
  modelSelect.disabled = !providersView || running || counting || modelSelect.options.length === 0;
  btnReload.disabled = running || counting;
  btnAddProvider.disabled = running || counting;
  btnSaveProvider.disabled = running || counting;
  btnCancelProvider.disabled = running || counting;
  btnSaveRuntime.disabled = running || counting;
  if (btnSaveVoice) btnSaveVoice.disabled = running || counting;
  if (btnFetchModels) btnFetchModels.disabled = running || counting;
  if (btnFetchAddSelected) btnFetchAddSelected.disabled = running || counting;
  if (btnTask) btnTask.disabled = running || counting;
  if (btnRun) btnRun.disabled = running || counting;
  if (btnSettings) btnSettings.disabled = running || counting;
}

function setBadge(text, stateKey) {
  const key = stateKey || "idle";
  stateBadge.dataset.state = key;
  stateBadge.title = text;
  stateBadge.setAttribute("aria-label", text);
  document.body.dataset.runState = key;
}

function clearPauseUI() {
  runPaused = false;
  pauseMode = "";
  pausePhase = "";
  delete document.body.dataset.paused;
  if (pauseBox) pauseBox.classList.add("hidden");
  if (pauseCount) pauseCount.classList.add("hidden");
}

function setRunningUI(isRunning, kind) {
  const wasRunning = running;
  running = isRunning;
  runKind = kind || runKind;
  if (isRunning) {
    if (startConfirm) setStartConfirm(false);
    closeProviderModal(true);
    closeSecondaryDialog(taskModal, true);
    closeSecondaryDialog(runModal, true);
    clearPauseUI();
    if (!wasRunning) {
      startedAt = performance.now();
      resetStats();
      startTimer();
    }
    setBadge(runKind === "analyze" ? "分析中" : "运行中", "running");
    if (runKind === "task") beginExecView();
  } else {
    stopTimer();
    clearPauseUI();
  }
  if (isRunning) clearFinishAnimation();
  if (voiceHint) voiceHint.textContent = running ? "任务运行中" : "空闲";
  syncVoiceOverlay();
  updateBarAutoCollapse();
  updateButtons();
}

/// 结束任务完成动画：移除状态类并清掉定时器（新任务开始或再次结束时调用）。
function clearFinishAnimation() {
  if (finishAnimTimer) {
    clearTimeout(finishAnimTimer);
    finishAnimTimer = null;
  }
  document.body.classList.remove("is-task-finished");
}

/// 模型调用 finished 结束任务时播放一次完成动画：开始按钮变为画勾的绿色对勾、顶栏下划线扫过、状态点弹开。
function playFinishAnimation() {
  clearFinishAnimation();
  // 先让移除状态类生效，保证连续两次完成任务时动画都能从头播放。
  void zoneTop.offsetWidth;
  document.body.classList.add("is-task-finished");
  finishAnimTimer = setTimeout(() => {
    finishAnimTimer = null;
    document.body.classList.remove("is-task-finished");
  }, FINISH_ANIM_MS);
}

function finishRunUI(state, message) {
  running = false;
  stopTimer();
  clearFinishAnimation();
  const elapsed = startedAt ? (performance.now() - startedAt) / 1000 : 0;
  if (elapsed > 0) {
    statElapsed.textContent = `${elapsed.toFixed(1)}s`;
  }
  endExecView();
  clearPauseUI();
  if (startConfirm) setStartConfirm(false);
  const [text, cls] = STATE_TEXT[state] || [state || "空闲", "idle"];
  setBadge(text, cls);
  if (state === "finished" && runKind === "task") playFinishAnimation();
  if (state === "stopped" && message) {
    stateBadge.title = message;
  } else {
    stateBadge.title = "";
  }
  if (voiceActive) {
    // 任务结束不关闭语音：监听保持开启，随时可以再说一条指令直接启动新任务。
    if (voiceStatusEl) voiceStatusEl.textContent = "语音监听中";
    if (voiceHint) voiceHint.textContent = "空闲";
    syncVoiceOverlay();
  }
  updateBarAutoCollapse();
  updateButtons();
  scheduleHitSync();
  if (pendingVoiceInstruction && !running) {
    const pending = pendingVoiceInstruction;
    pendingVoiceInstruction = "";
    // 收尾事件刚结束，下一拍直接按语音指令启动新任务（语音启动不经过倒计时）。
    setTimeout(() => {
      if (!running) startVoiceTask(pending);
    }, 0);
  }
}

async function executeTask(instruction) {
  if (running || !configOk) {
    updateButtons();
    return;
  }
  lastExecutedInstruction = String(instruction || "").trim();
  setRunningUI(true, "task");
  try {
    await tauriInvoke("start_task", { instruction });
  } catch (e) {
    finishRunUI("idle");
    appendLog(`[错误] ${errText(e)}`);
  }
}

function beginCountdown(instruction) {
  if (running || countdownState || !configOk || !tauriInvoke) return;
  const text = String(instruction || "").trim();
  if (!text) return;
  closeProviderModal(true);
  closeSecondaryDialog(taskModal, true);
  closeSecondaryDialog(runModal, true);
  setStartConfirm(false);

  const token = {};
  countdownState = { token, instruction: text, timer: null };
  document.body.dataset.countdown = "true";
  countdownNum.textContent = "3";
  restartCountdownAnim();
  countdownBox.classList.remove("hidden");
  positionCountdown();
  updateBarAutoCollapse();
  scheduleHitSync();
  updateButtons();

  let n = 3;
  const tick = () => {
    if (!countdownState || countdownState.token !== token) return;
    n -= 1;
    if (n > 0) {
      countdownNum.textContent = String(n);
      restartCountdownAnim();
      countdownState.timer = setTimeout(tick, 1000);
      return;
    }
    countdownState = null;
    delete document.body.dataset.countdown;
    countdownBox.classList.add("hidden");
    scheduleHitSync();
    executeTask(text);
  };
  countdownState.timer = setTimeout(tick, 1000);
}

function handleStart() {
  if (running || countdownState || !configOk) return;
  const instruction = instructionEl.value.trim();
  if (!instruction) {
    setStartConfirm(false);
    openHudDialog(taskModal);
    appendLog("[警告] 请先输入任务指令");
    instructionEl.focus();
    return;
  }
  if (!startConfirm) {
    setStartConfirm(true, instruction);
    return;
  }
  beginCountdown(instruction);
}

async function handleAnalyze() {
  if (running || !configOk) return;
  resultBox.classList.add("hidden");
  setRunningUI(true, "analyze");
  const q = questionEl.value.trim();
  try {
    await tauriInvoke("analyze", { question: q ? q : null });
  } catch (e) {
    finishRunUI("idle");
    appendLog(`[错误] ${errText(e)}`);
  }
}

async function handleShot() {
  if (running || !configOk) return;
  btnShot.disabled = true;
  try {
    const out = await tauriInvoke("take_screenshot");
    if (out && out.data_url) {
      setPreview(out.data_url, out.path, "截图");
    }
  } catch (e) {
    appendLog(`[错误] ${errText(e)}`);
  } finally {
    updateButtons();
  }
}

async function handleStop() {
  try {
    await tauriInvoke("stop_task");
  } catch (e) {
    appendLog(`[错误] ${errText(e)}`);
  }
}

async function handlePause() {
  if (!running || runKind !== "task" || !tauriInvoke) return;
  try {
    if (runPaused) {
      await tauriInvoke("resume_task");
    } else {
      await tauriInvoke("pause_task");
    }
  } catch (e) {
    appendLog(`[错误] 切换暂停状态失败：${errText(e)}`);
  }
}

function restartPauseCountAnim() {
  if (!pauseCount) return;
  pauseCount.classList.remove("is-tick");
  void pauseCount.offsetWidth;
  pauseCount.classList.add("is-tick");
}

// 后端 pause-state：手动暂停保持等待继续；用户移动鼠标触发自动暂停后，静止 2 秒 + 3、2、1 倒计时再自动继续。
function applyPauseState(payload) {
  if (!payload || typeof payload.paused !== "boolean") return;
  const shouldPause = payload.paused;
  runPaused = shouldPause;
  pauseMode = shouldPause ? payload.mode || "manual" : "";
  pausePhase = shouldPause ? payload.phase || "manual" : "";
  const count = payload.countdown == null ? null : Number(payload.countdown);

  if (shouldPause) {
    document.body.dataset.paused = "true";
    const counting = pausePhase === "countdown" && count != null;
    setBadge(counting ? "即将继续" : "已暂停", "paused");
    if (pauseBox) {
      pauseBox.classList.remove("hidden");
      pauseBox.dataset.phase = counting ? "countdown" : pausePhase || "manual";
    }
    if (pauseTitle) {
      pauseTitle.textContent = counting ? "即将继续" : "已暂停";
    }
    if (pauseSub) {
      if (pauseMode === "manual") {
        pauseSub.textContent = "手动暂停 · 点击继续按钮恢复（会告知 AI 你暂停过且可能操作过电脑）";
      } else if (counting) {
        pauseSub.textContent = "保持鼠标静止，倒计时结束后自动继续，并告知 AI 你暂停过";
      } else {
        pauseSub.textContent = "检测到用户移动鼠标 · 静止 2 秒后开始 3 秒继续倒计时";
      }
    }
    if (pauseCount) {
      if (counting) {
        const text = String(count);
        const changed = pauseCount.textContent !== text;
        pauseCount.textContent = text;
        pauseCount.classList.remove("hidden");
        if (changed) restartPauseCountAnim();
      } else {
        pauseCount.classList.add("hidden");
        pauseCount.textContent = "";
      }
    }
    if (running && runKind === "task") {
      setExecStatus(counting ? `暂停中 · ${count} 秒后继续` : pauseMode === "manual" ? "已暂停（手动）" : "已暂停（等待鼠标静止）");
    }
  } else {
    delete document.body.dataset.paused;
    if (pauseBox) pauseBox.classList.add("hidden");
    if (pauseCount) pauseCount.classList.add("hidden");
    if (running) {
      setBadge(runKind === "analyze" ? "分析中" : "运行中", "running");
      if (runKind === "task") setExecStatus("继续执行中…");
    }
  }
  updateButtons();
  scheduleHitSync();
}

// ── 语音实时操作（顶部麦克风按钮 / 实时字幕条 / 语音设置） ──

function clearVoiceHoldTimer() {
  if (voiceHoldTimer) {
    clearTimeout(voiceHoldTimer);
    voiceHoldTimer = null;
  }
}

function setVoiceButtonState(active) {
  if (!btnVoice) return;
  btnVoice.classList.toggle("is-active", active);
  btnVoice.setAttribute("aria-pressed", active ? "true" : "false");
  btnVoice.title = active
    ? "语音实时操作：监听中（点击关闭）"
    : "语音实时操作：已关闭（先在“设置 → 语音模式”配置，再点击开启）";
  btnVoice.setAttribute("aria-label", active ? "关闭语音实时操作" : "开启语音实时操作");
}

/// 将主窗口计算的语音字幕内容同步到独立点击穿透浮层窗口；不可见时隐藏浮层。
function syncVoiceOverlay() {
  if (!tauriInvoke || !voicePanel) return;
  const cls = document.body.classList;
  const hiddenByBar =
    barCollapsed ||
    windowCompact ||
    cls.contains("is-bar-collapsed") ||
    cls.contains("is-bar-tucked") ||
    cls.contains("is-bar-collapsing") ||
    cls.contains("is-bar-expanding");
  const visible = !!voiceActive && !voicePanel.classList.contains("hidden") && !hiddenByBar;
  if (!visible && !voiceOverlayShown) return;
  const payload = {
    visible,
    tone: voicePanel.dataset.tone || "",
    status: voiceStatusEl ? voiceStatusEl.textContent || "" : "",
    hint: voiceHint ? voiceHint.textContent || "" : "",
    text: voiceTextEl ? voiceTextEl.textContent || "" : "",
    detail: voiceDetailEl ? voiceDetailEl.textContent || "" : "",
  };
  const key = JSON.stringify(payload);
  if (key === voiceOverlayKey) return;
  voiceOverlayKey = key;
  voiceOverlayShown = visible;
  tauriInvoke("set_voice_overlay", payload).catch((e) => {
    console.warn("set_voice_overlay failed:", e);
  });
}

function handleVoiceState(payload) {
  const p = payload || {};
  const active = !!p.active;
  const phase = String(p.phase || (active ? "idle" : "off"));
  voiceActive = active;
  document.body.classList.toggle("is-voice-on", active);
  setVoiceButtonState(active);
  if (!active) {
    clearVoiceHoldTimer();
    voiceHold = false;
    if (voicePanel) {
      voicePanel.classList.add("hidden");
      delete voicePanel.dataset.tone;
    }
    if (voiceStatusEl) voiceStatusEl.textContent = "语音监听中";
    if (voiceTextEl) voiceTextEl.textContent = "";
    if (voiceDetailEl) voiceDetailEl.textContent = "";
    updateBarAutoCollapse();
    syncVoiceOverlay();
    scheduleHitSync();
    return;
  }
  if (phase !== "idle" && voicePanel) voicePanel.classList.remove("hidden");
  const statusMap = {
    idle: "语音监听中",
    speech: "正在聆听…",
    transcribing: "正在转写…",
    judging: "判定 AI 分析中…",
    filtered: "已过滤",
    injected: "已接收语音指令",
    idle_start: "已生成任务指令",
    error: "语音出错",
  };
  if (voiceStatusEl) voiceStatusEl.textContent = statusMap[phase] || "语音监听中";
  if (voiceHint) {
    voiceHint.textContent = running ? "任务运行中" : "空闲";
  }
  if (voiceTextEl) voiceTextEl.textContent = typeof p.text === "string" ? p.text : "";
  if (voiceDetailEl) {
    let detail = typeof p.detail === "string" ? p.detail : "";
    if (phase === "injected" && detail) detail = `将插入任务 AI：${detail}`;
    if (phase === "idle_start" && detail) detail = `将以该指令启动任务：${detail}`;
    voiceDetailEl.textContent = detail;
  }
  if (phase === "error" && p.detail) {
    const msg = String(p.detail);
    toast(msg.length > 160 ? `${msg.slice(0, 160)}…` : msg, "danger");
  }
  if (voicePanel) {
    delete voicePanel.dataset.tone;
    if (phase === "filtered") voicePanel.dataset.tone = "muted";
    else if (phase === "injected" || phase === "idle_start") voicePanel.dataset.tone = "ok";
    else if (phase === "error") voicePanel.dataset.tone = "error";
    else if (phase === "speech" || phase === "transcribing" || phase === "judging")
      voicePanel.dataset.tone = "accent";
  }
  if (phase === "speech" || phase === "transcribing" || phase === "judging") {
    clearVoiceHoldTimer();
    voiceHold = true;
    updateBarAutoCollapse();
  } else if (
    phase === "filtered" ||
    phase === "injected" ||
    phase === "idle_start" ||
    phase === "error"
  ) {
    clearVoiceHoldTimer();
    voiceHold = true;
    updateBarAutoCollapse();
    voiceHoldTimer = setTimeout(() => {
      voiceHoldTimer = null;
      voiceHold = false;
      if (voicePanel) {
        voicePanel.classList.add("hidden");
        delete voicePanel.dataset.tone;
      }
      updateBarAutoCollapse();
      syncVoiceOverlay();
      scheduleHitSync();
    }, 2800);
  } else if (phase === "idle") {
    clearVoiceHoldTimer();
    voiceHold = false;
    if (voicePanel) {
      voicePanel.classList.add("hidden");
      delete voicePanel.dataset.tone;
    }
    updateBarAutoCollapse();
  }
  syncVoiceOverlay();
  scheduleHitSync();
}

function startVoiceTask(instruction) {
  const text = String(instruction || "").trim();
  if (!text || running) return;
  if (!configOk) {
    appendLog("[警告] 语音指令已识别，但任务模型尚未配置，无法启动任务");
    return;
  }
  const prev = instructionEl.value.trim();
  const stale = !!prev && !!lastExecutedInstruction && prev === lastExecutedInstruction;
  const combined = !prev || stale ? text : `${prev}\n${text}`;
  instructionEl.value = combined;
  if (countdownState) cancelCountdown();
  appendLog(`[语音] 空闲：使用语音指令直接启动任务：${text}`);
  executeTask(combined);
}

function handleVoiceIdleCommand(payload) {
  const p = payload || {};
  const instruction = String(p.instruction || "").trim();
  if (!instruction) return;
  if (running) {
    pendingVoiceInstruction = pendingVoiceInstruction
      ? `${pendingVoiceInstruction}\n${instruction}`
      : instruction;
    appendLog(`[语音] 任务正在收尾，结束后立即按语音指令启动：${instruction}`);
    return;
  }
  startVoiceTask(instruction);
}

async function handleVoiceToggle() {
  if (!tauriInvoke) return;
  try {
    if (voiceActive) {
      await tauriInvoke("stop_voice");
    } else {
      await tauriInvoke("start_voice");
    }
  } catch (e) {
    const msg = errText(e);
    appendLog(`[错误] 无法开启语音实时操作：${msg}`);
    toast(msg, "danger");
  }
}

function isDeepSeekAsrProvider(p) {
  return String((p && p.api_base) || "")
    .toLowerCase()
    .includes("deepseek");
}

function fillVoiceProviderSelect(sel, providers, desired, preferDeepseek) {
  if (!sel) return "";
  sel.innerHTML = "";
  for (const p of providers || []) {
    const opt = document.createElement("option");
    opt.value = p.id;
    opt.textContent = `${p.name}${p.api_key_set ? "" : " · 未配置密钥"}`;
    sel.appendChild(opt);
  }
  const has = (id) => !!id && Array.from(sel.options).some((o) => o.value === id);
  if (has(desired)) {
    sel.value = desired;
  } else if (preferDeepseek) {
    const ds = (providers || []).find(isDeepSeekAsrProvider);
    if (ds) sel.value = ds.id;
  }
  if (sel.selectedIndex < 0 && sel.options.length) sel.selectedIndex = 0;
  return sel.value;
}

function fillVoiceJudgeModels(p, desired) {
  if (!vsJudgeModel) return;
  vsJudgeModel.innerHTML = "";
  if (!p) return;
  for (const m of p.models || []) {
    const opt = document.createElement("option");
    opt.value = m.id;
    opt.textContent = modelOptionText(m);
    vsJudgeModel.appendChild(opt);
  }
  const has = (id) => !!id && Array.from(vsJudgeModel.options).some((o) => o.value === id);
  if (has(desired)) {
    vsJudgeModel.value = desired;
  } else if (vsJudgeModel.options.length) {
    vsJudgeModel.selectedIndex = 0;
  }
}

function syncVoiceJudgeControls() {
  const enabled = vsJudgeEnabled ? vsJudgeEnabled.checked : true;
  if (vsJudgeProvider) vsJudgeProvider.disabled = !enabled;
  if (vsJudgeModel) vsJudgeModel.disabled = !enabled;
  if (vsJudgeHint) {
    vsJudgeHint.textContent = enabled
      ? "每说一段话先由 DeepSeek 转成文字，再交给该模型判断是否有价值；胡言乱语和语气词会被过滤。"
      : "判定 AI 已关闭：DeepSeek 转写文字将直接作为语音指令使用，不再过滤语气词或胡言乱语。";
  }
}

function renderVoiceForm(force) {
  if (!providersView || !vsAsrProvider) return;
  if (!force && voiceDirty) return;
  const providers = providersView.providers || [];
  const v = providersView.voice || {};
  const asrProviders = providers.filter(isDeepSeekAsrProvider);
  fillVoiceProviderSelect(vsAsrProvider, asrProviders, v.asr_provider || "", true);
  const desiredJudgeProvider = v.judge_provider || providersView.active_provider || "";
  const judgeProviderId = fillVoiceProviderSelect(
    vsJudgeProvider,
    providers,
    desiredJudgeProvider,
    false
  );
  const jp = providers.find((p) => p.id === judgeProviderId);
  const desiredModel =
    jp && v.judge_provider === judgeProviderId
      ? v.judge_model || ""
      : jp && jp.id === providersView.active_provider
        ? providersView.active_model || ""
        : "";
  fillVoiceJudgeModels(jp, desiredModel);
  if (vsJudgeEnabled) vsJudgeEnabled.checked = v.judge_enabled !== false;
  syncVoiceJudgeControls();
  voiceDirty = false;
  setAlert(voiceFormErrorEl, voiceFormErrorText, "");
}

function readVoiceForm() {
  const asr_provider = vsAsrProvider ? vsAsrProvider.value : "";
  const judge_enabled = vsJudgeEnabled ? vsJudgeEnabled.checked : true;
  const judge_provider = vsJudgeProvider ? vsJudgeProvider.value : "";
  const judge_model = vsJudgeModel ? vsJudgeModel.value : "";
  if (!asr_provider) {
    throw new Error(
      "语音识别仅支持 DeepSeek 官方接口：请先在“模型与提供商”中添加 API Base 指向 api.deepseek.com 且已填写 API 密钥的提供商"
    );
  }
  if (judge_enabled && (!judge_provider || !judge_model)) throw new Error("请选择判定 AI 的提供商和模型");
  return { judge_enabled, asr_provider, judge_provider, judge_model };
}

async function saveVoiceForm() {
  setAlert(voiceFormErrorEl, voiceFormErrorText, "");
  try {
    const voice = readVoiceForm();
    if (btnSaveVoice) btnSaveVoice.disabled = true;
    providersView = await tauriInvoke("save_voice_settings", { voice });
    voiceDirty = false;
    await loadProviders();
    renderVoiceForm(true);
    appendLog("[配置] 已保存语音模式设置");
    toast("已保存语音设置");
  } catch (e) {
    setAlert(voiceFormErrorEl, voiceFormErrorText, errText(e));
  } finally {
    if (!running && btnSaveVoice) btnSaveVoice.disabled = false;
  }
}

function allowVoiceJudgeInputs() {
  voiceDirty = true;
  setAlert(voiceFormErrorEl, voiceFormErrorText, "");
}

function addConfigRow(label, value) {
  const dtEl = document.createElement("dt");
  dtEl.textContent = label;
  const ddEl = document.createElement("dd");
  ddEl.textContent = value == null ? "-" : String(value);
  configListEl.appendChild(dtEl);
  configListEl.appendChild(ddEl);
}

// ── 运行分区标签页（概览 / 日志） ────────────────────────

function selectZoneTab(which) {
  const overview = which !== "log";
  if (tabOverview) {
    tabOverview.setAttribute("aria-selected", overview ? "true" : "false");
    tabOverview.tabIndex = overview ? 0 : -1;
  }
  if (tabLog) {
    tabLog.setAttribute("aria-selected", overview ? "false" : "true");
    tabLog.tabIndex = overview ? -1 : 0;
  }
  if (panelOverview) panelOverview.hidden = !overview;
  if (panelLog) panelLog.hidden = overview;
  if (!overview) {
    logEl.scrollTop = logEl.scrollHeight;
  }
  scheduleHitSync();
}

// ── 任务执行视图（右下角紧凑卡片：只显示当前步骤的决策片段与工具调用） ──

const EXEC_THINK_PLACEHOLDER = "等待模型输出当前决策…";

function isExecuting() {
  return document.body.classList.contains("is-executing");
}

function newExecState() {
  return {
    step: 0,
    status: "准备中",
    reasoning: "",
    content: "",
    reply: "",
    tools: [],
    toolCount: 0,
    error: "",
  };
}

function setExecStatus(text) {
  execState.status = text;
  execStatusEl.textContent = text;
  execStatusEl.classList.toggle("is-ok", text === "已执行");
  execStatusEl.classList.toggle("is-fail", text === "执行失败" || text === "出错");
}

function execChooseThink() {
  if (execState.reply.trim()) return execState.reply;
  if (execState.content.trim()) return execState.content;
  return execState.reasoning;
}

function renderExecThink() {
  const text = execChooseThink().trim();
  execThinkEl.textContent = text || EXEC_THINK_PLACEHOLDER;
  execThinkEl.classList.toggle("is-placeholder", !text);
  // 还没有任何决策文本时，如果已经在调用工具，就不占一行显示占位提示
  execThinkEl.classList.toggle("hidden", !text && execState.toolCount > 0);
  if (text) execThinkEl.scrollTop = execThinkEl.scrollHeight;
}

function renderExecTool() {
  if (!execState.toolCount) {
    execToolEl.classList.add("hidden");
    return;
  }
  // 顺序执行多个工具调用时显示当前正在执行的那个；全部结束后显示最后一个结果
  let shown = null;
  for (let i = 0; i < execState.toolCount; i++) {
    const t = execState.tools[i];
    if (t && !t.done) {
      shown = t;
      break;
    }
  }
  if (!shown) {
    for (let i = execState.toolCount - 1; i >= 0; i--) {
      if (execState.tools[i]) {
        shown = execState.tools[i];
        break;
      }
    }
  }
  if (!shown) {
    execToolEl.classList.add("hidden");
    return;
  }
  execToolEl.classList.remove("hidden");
  execToolNameEl.textContent = shown.name || "tool";
  execToolNameEl.title = shown.name || "";
  const hasArgs = !!shown.args;
  execToolArgsEl.textContent = shown.args || "";
  execToolArgsEl.title = shown.args || "";
  execToolArgsEl.classList.toggle("hidden", !hasArgs);
  if (shown.done) {
    execToolStatusEl.textContent = shown.ok ? "完成" : "失败";
    execToolStatusEl.classList.toggle("is-fail", !shown.ok);
    const resultText = shown.result || (shown.ok ? "完成" : "失败");
    execToolResultEl.textContent = resultText;
    execToolResultEl.title = resultText;
    execToolResultEl.classList.toggle("is-fail", !shown.ok);
    execToolResultEl.classList.remove("hidden");
  } else {
    execToolStatusEl.textContent = "执行中";
    execToolStatusEl.classList.remove("is-fail");
    execToolResultEl.classList.add("hidden");
    execToolResultEl.textContent = "";
    execToolResultEl.title = "";
  }
}

function renderExecError() {
  const message = execState.error;
  execErrorEl.textContent = message;
  execErrorEl.title = message;
  execErrorEl.classList.toggle("hidden", !message);
}

function resetExecView(step) {
  execState = newExecState();
  execState.step = step;
  const label = `STEP ${String(step).padStart(2, "0")}`;
  execStepNo.textContent = label;
  topStep.textContent = label;
  topStep.classList.remove("hidden");
  setExecStatus("准备中");
  renderExecThink();
  renderExecTool();
  renderExecError();
}

function ensureExecStep(step) {
  if (execState.step !== step) resetExecView(step);
}

function beginExecView() {
  if (isExecuting()) return;
  document.body.classList.add("is-executing");
  document.body.classList.remove("is-bar-tucked");
  execView.classList.remove("hidden");
  resetExecView(0);
  scheduleHitSync();
}

function endExecView() {
  if (!isExecuting()) return;
  document.body.classList.remove("is-executing");
  document.body.classList.remove("is-bar-tucked");
  execView.classList.add("hidden");
  topStep.classList.add("hidden");
  execState = newExecState();
  scheduleHitSync();
}

function handleExecStep(payload) {
  const step = Number(payload.step) || 0;
  if (step <= 0) return;
  ensureExecStep(step);
  setExecStatus("模型中…");
}

function handleExecDelta(payload) {
  const step = Number(payload.step) || 0;
  const delta = typeof payload.delta === "string" ? payload.delta : "";
  if (step <= 0 || !delta) return;
  ensureExecStep(step);
  if (payload.kind === "reasoning") execState.reasoning += delta;
  else execState.content += delta;
  setExecStatus(payload.kind === "reasoning" ? "思考中…" : "生成中…");
  renderExecThink();
}

function handleExecReply(payload) {
  const step = Number(payload.step) || 0;
  if (step <= 0) return;
  ensureExecStep(step);
  const reasoning = typeof payload.reasoning === "string" ? payload.reasoning.trim() : "";
  const text = typeof payload.text === "string" ? payload.text.trim() : "";
  if (reasoning) execState.reasoning = reasoning;
  if (text) execState.content = text;
  execState.reply = text || reasoning;
  if (execState.reply) renderExecThink();
  setExecStatus("思考完成");
}

function handleExecToolCall(payload) {
  const step = Number(payload.step) || 0;
  const index = Number(payload.index) || 0;
  if (step <= 0) return;
  ensureExecStep(step);
  const name = String(payload.name || "tool").trim().toLowerCase();
  const args = typeof payload.arguments === "string" ? payload.arguments.trim() : "";
  execState.tools[index] = { name, args, done: false, ok: true, result: "" };
  execState.toolCount = Math.max(execState.toolCount, index + 1);
  setExecStatus("调用工具");
  renderExecThink();
  renderExecTool();
}

function handleExecToolResult(payload) {
  const step = Number(payload.step) || 0;
  const index = Number(payload.index) || 0;
  if (step <= 0) return;
  ensureExecStep(step);
  const t =
    execState.tools[index] ||
    (execState.tools[index] = { name: "动作", args: "", done: false, ok: true, result: "" });
  execState.toolCount = Math.max(execState.toolCount, index + 1);
  const ok = payload.ok !== false;
  const result = typeof payload.result === "string" ? payload.result : "";
  t.done = true;
  t.ok = ok;
  t.result = result;
  const pending = execState.tools.some((tool) => tool && !tool.done);
  if (!pending) {
    const failed = execState.tools.some((tool) => tool && tool.done && !tool.ok);
    setExecStatus(failed ? "执行失败" : "已执行");
  }
  renderExecThink();
  renderExecTool();
}

function handleExecError(payload) {
  const step = Number(payload.step) || 0;
  const message = typeof payload.message === "string" ? payload.message : "";
  if (!message) return;
  if (step > 0) ensureExecStep(step);
  execState.error = message;
  setExecStatus("出错");
  renderExecError();
}

// ── 提供商 / 模型选择 ─────────────────────────────────

function coordNormLabel(norm) {
  if (norm === "norm1000") return "0~999 归一化";
  if (norm === "norm1") return "0~1 归一化";
  return "屏幕像素";
}

function cloneModel(m) {
  const norm = m && m.coord_norm;
  return {
    id: m && m.id ? String(m.id) : "",
    name: m && m.name ? String(m.name) : "",
    model: m && m.model ? String(m.model) : "",
    coord_norm: norm === "norm1000" || norm === "norm1" ? norm : "pixel",
    call_style: m && m.call_style === "text" ? "text" : "tools",
    img_scale: m && m.img_scale != null ? Number(m.img_scale) : 1,
    max_tokens: m && m.max_tokens != null ? Number(m.max_tokens) : 8192,
    temperature: m && m.temperature != null ? Number(m.temperature) : null,
    enable_thinking:
      m && m.enable_thinking === true ? true : m && m.enable_thinking === false ? false : null,
    enable_thinking_field: m && m.enable_thinking_field ? String(m.enable_thinking_field) : null,
    reasoning_effort: m && m.reasoning_effort ? String(m.reasoning_effort) : null,
    pass_reasoning: m && m.pass_reasoning ? String(m.pass_reasoning) : "auto",
  };
}

function modelOptionText(m) {
  return m.name && m.name !== m.model ? `${m.name}（${m.model}）` : m.model;
}

function renderProviderHint(p) {
  if (!providersView) {
    providerHint.textContent = "";
    return;
  }
  if (!p) {
    providerHint.textContent =
      (providersView.providers || []).length > 0
        ? "未找到当前提供商"
        : "尚未配置提供商，点击“设置”新增提供商并填写 API 密钥";
    providerHint.title = "";
    return;
  }
  const parts = [];
  const m = (p.models || []).find((x) => x.id === modelSelect.value);
  if (m) {
    const coord = coordNormLabel(m.coord_norm);
    parts.push(`${m.model} · ${coord} · ${m.call_style} · Max ${m.max_tokens} tokens`);
    if (m.reasoning_effort) parts.push(`思考强度 ${m.reasoning_effort}`);
  } else {
    parts.push("该提供商没有模型，请在设置中新增");
  }
  if (!p.api_key_set) {
    parts.push("未配置 API 密钥（打开“设置”编辑该提供商填写）");
  }
  providerHint.textContent = parts.join(" · ");
  providerHint.title = `${p.name} @ ${p.api_base}`;
}

function fillModelSelect(p, desiredModel) {
  modelSelect.innerHTML = "";
  if (!p) return;
  for (const m of p.models || []) {
    const opt = document.createElement("option");
    opt.value = m.id;
    opt.textContent = modelOptionText(m);
    modelSelect.appendChild(opt);
  }
  if (desiredModel && (p.models || []).some((m) => m.id === desiredModel)) {
    modelSelect.value = desiredModel;
  } else if (modelSelect.options.length) {
    modelSelect.selectedIndex = 0;
  }
}

function renderProviderSelects() {
  providerSelect.innerHTML = "";
  modelSelect.innerHTML = "";
  const view = providersView;
  if (!view || !Array.isArray(view.providers)) {
    providerHint.textContent = "";
    updateButtons();
    return;
  }
  for (const p of view.providers) {
    const opt = document.createElement("option");
    opt.value = p.id;
    opt.textContent = `${p.name}${p.api_key_set ? "" : " · 未配置密钥"}`;
    providerSelect.appendChild(opt);
  }
  if (view.active_provider) {
    providerSelect.value = view.active_provider;
  }
  if (providerSelect.selectedIndex < 0 && view.providers.length) {
    providerSelect.selectedIndex = 0;
  }
  const activeId = providerSelect.value;
  const activeP = view.providers.find((p) => p.id === activeId);
  if (activeP) {
    const desired = activeP.id === view.active_provider ? view.active_model : "";
    fillModelSelect(activeP, desired);
  }
  renderProviderHint(activeP);
  updateButtons();
}

async function loadProviders() {
  try {
    providersView = await tauriInvoke("get_providers");
    renderProviderSelects();
    renderRuntimeForm(false);
    renderVoiceForm(false);
    if (providerModal.open) {
      renderProviderList();
    }
  } catch (e) {
    appendLog(`[错误] 读取提供商配置失败：${errText(e)}`);
  }
}

async function applySelection(provider, model) {
  if (!provider || !model) return;
  try {
    await tauriInvoke("select_model", { provider, model });
    await loadProviders();
    await loadConfig();
    appendLog(`[配置] 已切换模型：${provider} / ${model}`);
  } catch (e) {
    appendLog(`[错误] 切换模型失败：${errText(e)}`);
    await loadProviders();
    await loadConfig();
  }
}

async function handleProviderChange() {
  if (!providersView || running) return;
  const pid = providerSelect.value;
  const p = providersView.providers.find((x) => x.id === pid);
  if (!p) {
    renderProviderSelects();
    return;
  }
  if (!p.models || !p.models.length) {
    renderProviderHint(p);
    updateButtons();
    appendLog(`[警告] 提供商「${p.name}」没有模型，请先在设置中新增`);
    return;
  }
  const desired =
    p.id === providersView.active_provider &&
    p.models.some((m) => m.id === providersView.active_model)
      ? providersView.active_model
      : p.models[0].id;
  fillModelSelect(p, desired);
  renderProviderHint(p);
  updateButtons();
  await applySelection(pid, desired);
}

async function handleModelChange() {
  if (!providersView || running) return;
  const p = providersView.providers.find((x) => x.id === providerSelect.value);
  renderProviderHint(p);
  await applySelection(providerSelect.value, modelSelect.value);
}

async function reloadAll() {
  if (running) return;
  try {
    providersView = await tauriInvoke("reload_config");
    runtimeDirty = false;
    voiceDirty = false;
    renderProviderSelects();
    renderRuntimeForm(true);
    renderVoiceForm(true);
    if (providerModal.open) {
      hideProviderForm();
      renderProviderList();
    }
    await loadConfig();
    appendLog("[配置] 已重新读取 providers.json");
    toast("已重新加载配置");
  } catch (e) {
    appendLog(`[错误] 重新加载配置失败：${errText(e)}`);
  }
}

// ── 设置对话框 ────────────────────────────────────────

function selectConfigTab(index) {
  const tabsRoot = providerModal.querySelector("[data-tabs]");
  if (!tabsRoot) return;
  const tabs = Array.from(tabsRoot.querySelectorAll(".ui-tabs__tab"));
  const panels = Array.from(tabsRoot.querySelectorAll(".ui-tabs__panel"));
  tabs.forEach((tab, i) => {
    tab.setAttribute("aria-selected", i === index ? "true" : "false");
    tab.tabIndex = i === index ? 0 : -1;
  });
  panels.forEach((panel, i) => {
    panel.hidden = i !== index;
  });
}

function showProviderModalNow() {
  setStartConfirm(false);
  hideProviderForm();
  runtimeDirty = false;
  voiceDirty = false;
  renderProviderList();
  renderRuntimeForm(true);
  renderVoiceForm(true);
  selectConfigTab(0);
  closeSecondaryDialog(taskModal, true);
  closeSecondaryDialog(runModal, true);
  if (!providerModal.open) {
    providerModal.showModal();
  }
  updateBarAutoCollapse();
  syncHudInteraction();
  scheduleHitSync();
}

function openProviderModal() {
  if (running || countdownState) return;
  if (!barIsCompactOrCollapsing()) {
    showProviderModalNow();
    return;
  }
  // 收起态下主窗口只有 200×2：先把整屏 HUD 窗口和顶栏恢复出来，再显示设置对话框。
  dialogOpening = true;
  clearBarCollapseTimer();
  barCollapsed = false;
  restoreHudWindowStep().then(() => {
    dialogOpening = false;
    if (running || countdownState) {
      updateBarAutoCollapse();
      return;
    }
    showProviderModalNow();
  });
}

function handleProviderModalClosed() {
  hideProviderForm();
  updateBarAutoCollapse();
  syncHudInteraction();
  scheduleHitSync();
}

function closeProviderModal(immediate) {
  if (!providerModal.open) return;
  if (immediate) {
    providerModal.close();
    return;
  }
  if (window.UI && typeof window.UI.closeDialog === "function") {
    window.UI.closeDialog(providerModal);
  } else {
    providerModal.close();
  }
}

function closeSecondaryDialog(dialog, immediate) {
  if (!dialog || !dialog.open) return;
  if (immediate || !window.UI || typeof window.UI.closeDialog !== "function") {
    dialog.close();
    return;
  }
  window.UI.closeDialog(dialog);
}

/// 点击二级窗口外的空白区域时，点击会穿透到下层应用并使 HUD 窗口失去焦点；
/// 通过窗口失焦事件关闭当前二级窗口，无需把整屏都纳入 HUD 点击区域。
function closeOpenHudDialogOnBlur() {
  if (!hudDialogOpen()) return;
  if (providerModal && providerModal.open) {
    closeProviderModal(false);
  } else if (taskModal && taskModal.open) {
    closeSecondaryDialog(taskModal, false);
  } else if (runModal && runModal.open) {
    closeSecondaryDialog(runModal, false);
  }
}

function showHudDialogNow(dialog) {
  setStartConfirm(false);
  closeProviderModal(true);
  for (const other of [taskModal, runModal, providerModal]) {
    if (other !== dialog) closeSecondaryDialog(other, true);
  }
  if (!dialog.open) dialog.showModal();
  updateBarAutoCollapse();
  syncHudInteraction();
  scheduleHitSync();
}

// 二级窗口一次只开一个，避免多个模态叠加遮挡屏幕。
function openHudDialog(dialog) {
  if (running || !dialog) return;
  if (!barIsCompactOrCollapsing()) {
    showHudDialogNow(dialog);
    return;
  }
  // 收起态下主窗口只有 200×2：先把整屏 HUD 窗口和顶栏恢复出来，再显示二级窗口。
  dialogOpening = true;
  clearBarCollapseTimer();
  barCollapsed = false;
  restoreHudWindowStep().then(() => {
    dialogOpening = false;
    if (running) {
      updateBarAutoCollapse();
      return;
    }
    showHudDialogNow(dialog);
  });
}

function hideFetchedModels() {
  fetchedModels = [];
  if (fetchedModelsWrap) fetchedModelsWrap.classList.add("hidden");
  if (fetchedModelList) fetchedModelList.innerHTML = "";
}

function hideProviderForm() {
  editingProviderId = null;
  formModels = [];
  hideFetchedModels();
  providerFormWrap.classList.add("hidden");
  setAlert(providerFormErrorEl, providerFormErrorText, "");
  modelEditorList.innerHTML = "";
}

// ── 获取模型：调用 OpenAI 兼容 /models 接口，勾选后加入模型编辑器 ──

function inferFetchedModel(modelId) {
  const m = cloneModel(DEFAULT_MODEL);
  m.model = modelId;
  m.name = modelId;
  const low = modelId.toLowerCase();
  if (low.includes("ui-tars")) {
    m.call_style = "text";
    m.pass_reasoning = "off";
  } else if (low.includes("holo2") || low.includes("ui-venus") || low.includes("gui-owl")) {
    m.coord_norm = "norm1000";
    m.call_style = "text";
    m.pass_reasoning = "off";
  } else if (low.includes("mai-ui")) {
    m.coord_norm = "norm1000";
    m.call_style = "text";
    m.pass_reasoning = "off";
  } else if (low.includes("glm-") || low.includes("kimi")) {
    m.coord_norm = "norm1000";
    m.enable_thinking_field = "thinking";
    m.pass_reasoning = "auto";
  } else if (low.includes("qwen") || low.includes("ling-") || low.includes("gemini")) {
    m.coord_norm = "norm1000";
  }
  return m;
}

function updateFetchSelectAllLabel() {
  if (!btnFetchSelectAll || !fetchedModelList) return;
  const boxes = Array.from(fetchedModelList.querySelectorAll('input[type="checkbox"]:not(:disabled)'));
  const allChecked = boxes.length > 0 && boxes.every((cb) => cb.checked);
  btnFetchSelectAll.textContent = allChecked ? "取消全选" : "全选";
}

function renderFetchedModels() {
  if (!fetchedModelList || !fetchedSummary || !fetchedModelsWrap) return;
  const existing = new Set(
    formModels
      .map((m) => (m.model || "").trim())
      .filter((x) => !!x)
  );
  fetchedModelList.innerHTML = "";
  let addedCount = 0;
  for (const id of fetchedModels) {
    const already = existing.has(id);
    if (already) addedCount += 1;
    const item = document.createElement("label");
    item.className = "fetched-item" + (already ? " is-added" : "");
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.value = id;
    cb.disabled = already;
    cb.checked = already;
    const name = document.createElement("span");
    name.className = "fetched-model-id";
    name.textContent = id;
    name.title = id;
    item.append(cb, name);
    if (already) {
      const tag = document.createElement("span");
      tag.className = "fetched-tag";
      tag.textContent = "已添加";
      item.appendChild(tag);
    }
    fetchedModelList.appendChild(item);
  }
  fetchedSummary.textContent =
    `接口返回 ${fetchedModels.length} 个模型` +
    (addedCount ? `（${addedCount} 个已添加）` : "") +
    " · 勾选后点击“添加所选”";
  updateFetchSelectAllLabel();
  fetchedModelsWrap.classList.remove("hidden");
}

async function handleFetchModels() {
  if (!tauriInvoke || running || countdownState) return;
  setAlert(providerFormErrorEl, providerFormErrorText, "");
  syncModelsFromDom();
  const apiBase = pfBase.value.trim();
  if (!/^https?:\/\//i.test(apiBase)) {
    showFormError("请先填写以 http:// 或 https:// 开头的 API Base，再获取模型");
    return;
  }
  const typedKey = pfKey.value.trim();
  const clearKey = pfClearKey.checked;
  const editingP = editingProviderId
    ? (providersView && providersView.providers || []).find((p) => p.id === editingProviderId)
    : null;
  if (!typedKey && (!editingP || !editingP.api_key_set || clearKey)) {
    showFormError("请先填写 API 密钥，再获取模型（API 密钥只在后端使用，不会显示或写入日志）");
    return;
  }
  const oldText = btnFetchModels.textContent;
  btnFetchModels.disabled = true;
  btnFetchModels.textContent = "获取中…";
  try {
    const models = await tauriInvoke("fetch_models", {
      apiBase,
      apiKey: typedKey || null,
      providerId: editingProviderId,
      clearApiKey: clearKey,
    });
    if (!Array.isArray(models) || !models.length) {
      throw new Error("接口没有返回可用模型");
    }
    // 只保留模型名字符串，避免把任何密钥类字段带进前端。
    fetchedModels = models.map((x) => String(x || "").trim()).filter((x) => !!x);
    if (!fetchedModels.length) throw new Error("接口没有返回可用模型");
    renderFetchedModels();
    appendLog(`[配置] 已从接口获取 ${fetchedModels.length} 个可用模型`);
    toast(`获取到 ${fetchedModels.length} 个模型`);
  } catch (e) {
    showFormError(`获取模型失败：${errText(e)}`);
  } finally {
    btnFetchModels.textContent = oldText;
    btnFetchModels.disabled = running || !!countdownState;
  }
}

function toggleFetchSelectAll() {
  if (!fetchedModelList) return;
  const boxes = Array.from(fetchedModelList.querySelectorAll('input[type="checkbox"]:not(:disabled)'));
  if (!boxes.length) return;
  const allChecked = boxes.every((cb) => cb.checked);
  for (const cb of boxes) cb.checked = !allChecked;
  updateFetchSelectAllLabel();
}

function addSelectedFetchedModels() {
  if (!fetchedModelList) return;
  syncModelsFromDom();
  const chosen = Array.from(
    fetchedModelList.querySelectorAll('input[type="checkbox"]:not(:disabled):checked')
  ).map((cb) => cb.value);
  if (!chosen.length) {
    showFormError("请先勾选要添加的模型");
    return;
  }
  let added = 0;
  for (const id of chosen) {
    if (formModels.some((m) => (m.model || "").trim() === id)) continue;
    formModels.push(inferFetchedModel(id));
    added += 1;
  }
  if (!added) {
    showFormError("所选模型已在模型列表中");
    return;
  }
  renderModelEditor();
  hideFetchedModels();
  setAlert(providerFormErrorEl, providerFormErrorText, "");
  appendLog(`[配置] 已从接口获取结果中添加 ${added} 个模型`);
  toast(`已添加 ${added} 个模型`);
}

function showFormError(msg) {
  setAlert(providerFormErrorEl, providerFormErrorText, msg);
}

function showListError(msg) {
  setAlert(providerListErrorEl, providerListErrorText, msg);
}

function renderProviderList() {
  providerList.innerHTML = "";
  if (!providersView) return;
  setAlert(providerListErrorEl, providerListErrorText, providersView.error || "");

  const list = providersView.providers || [];
  if (!list.length) {
    const empty = document.createElement("div");
    empty.className = "ui-empty ui-empty--compact";
    const mark = document.createElement("span");
    mark.className = "ui-empty__mark";
    mark.setAttribute("aria-hidden", "true");
    mark.textContent = "＋";
    const title = document.createElement("p");
    title.className = "ui-empty__title";
    title.textContent = "还没有提供商";
    const text = document.createElement("p");
    text.className = "ui-empty__text";
    text.textContent = "点击“新增提供商”，从预设一键填充或手动填写；保存后即可在“当前使用模型”选择。";
    const action = document.createElement("button");
    action.type = "button";
    action.className = "ui-button ui-button--sm";
    action.textContent = "新增提供商";
    action.addEventListener("click", startAddProvider);
    empty.append(mark, title, text, action);
    providerList.appendChild(empty);
    return;
  }

  for (const p of list) {
    const item = document.createElement("div");
    item.className = "provider-item";

    const head = document.createElement("div");
    head.className = "provider-item-head";

    const title = document.createElement("div");
    title.className = "provider-item-title";
    const nameSpan = document.createElement("span");
    nameSpan.textContent = p.name;
    title.appendChild(nameSpan);
    if (p.id === providersView.active_provider) {
      const activeTag = document.createElement("span");
      activeTag.className = "ui-badge ui-badge--accent";
      activeTag.textContent = "当前使用";
      title.appendChild(activeTag);
    }
    const keyTag = document.createElement("span");
    keyTag.className =
      "ui-badge " + (p.api_key_set ? "ui-badge--success" : "ui-badge--warning");
    keyTag.textContent = p.api_key_set ? "密钥已配置" : "未配置密钥";
    title.appendChild(keyTag);

    const actions = document.createElement("div");
    actions.className = "provider-item-actions";
    const editBtn = document.createElement("button");
    editBtn.type = "button";
    editBtn.className = "ui-button ui-button--ghost ui-button--sm";
    editBtn.textContent = "编辑";
    editBtn.addEventListener("click", () => startEditProvider(p.id));
    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "ui-button ui-button--danger ui-button--sm";
    delBtn.textContent = "删除";
    delBtn.addEventListener("click", () => handleDeleteProvider(p.id));
    actions.append(editBtn, delBtn);

    head.append(title, actions);
    item.appendChild(head);

    const meta = document.createElement("div");
    meta.className = "provider-item-meta";
    const modelNames =
      (p.models || []).map((m) => `${m.name}（${m.model}）`).join(" · ") || "无模型";
    meta.textContent = `${p.api_base} · 模型：${modelNames}`;
    item.appendChild(meta);

    if (p.error) {
      const err = document.createElement("div");
      err.className = "provider-item-error";
      err.textContent = p.error;
      item.appendChild(err);
    }
    providerList.appendChild(item);
  }
}

async function handleDeleteProvider(id) {
  const p = providersView && providersView.providers.find((x) => x.id === id);
  if (!p) return;
  if (!confirm(`确定删除提供商「${p.name}」及其 ${p.models.length} 个模型？`)) return;
  try {
    providersView = await tauriInvoke("delete_provider", { id });
    hideProviderForm();
    renderProviderList();
    renderProviderSelects();
    await loadProviders();
    await loadConfig();
    appendLog(`[配置] 已删除提供商：${p.name}`);
    toast(`已删除提供商：${p.name}`);
  } catch (e) {
    showListError(`删除失败：${errText(e)}`);
  }
}

function populatePresets() {
  presetSelect.innerHTML = "";
  const blank = document.createElement("option");
  blank.value = "";
  blank.textContent = "自定义（空白）";
  presetSelect.appendChild(blank);
  const presets = (providersView && providersView.presets) || [];
  for (const pr of presets) {
    const opt = document.createElement("option");
    opt.value = pr.key;
    opt.textContent = `${pr.name} — ${pr.note}`;
    presetSelect.appendChild(opt);
  }
}

function startAddProvider() {
  editingProviderId = null;
  providerFormTitle.textContent = "新增提供商";
  setAlert(providerFormErrorEl, providerFormErrorText, "");
  hideFetchedModels();
  populatePresets();
  presetField.classList.remove("hidden");
  presetSelect.value = "";
  pfName.value = "";
  pfBase.value = "";
  pfKey.value = "";
  pfKey.disabled = false;
  pfKey.placeholder = "sk-... 或 EMPTY";
  pfKeyHint.textContent = "只保存在本机 providers.json，界面和日志不会显示。";
  pfClearKey.checked = false;
  pfClearKeyWrap.classList.add("hidden");
  formModels = [cloneModel(DEFAULT_MODEL)];
  renderModelEditor();
  providerFormWrap.classList.remove("hidden");
  providerFormWrap.scrollIntoView({ block: "nearest" });
  pfName.focus();
}

function applySelectedPreset() {
  const key = presetSelect.value;
  if (!key) return;
  const presets = (providersView && providersView.presets) || [];
  const pr = presets.find((x) => x.key === key);
  if (!pr) return;
  hideFetchedModels();
  pfName.value = pr.name || "";
  pfBase.value = pr.api_base || "";
  pfKey.value = pr.api_key || "";
  pfKey.disabled = false;
  pfClearKey.checked = false;
  setAlert(providerFormErrorEl, providerFormErrorText, "");
  formModels = (pr.models || []).map(cloneModel);
  if (!formModels.length) formModels = [cloneModel(DEFAULT_MODEL)];
  renderModelEditor();
}

function startEditProvider(id) {
  const p = providersView && providersView.providers.find((x) => x.id === id);
  if (!p) return;
  editingProviderId = id;
  providerFormTitle.textContent = `编辑提供商：${p.name}`;
  setAlert(providerFormErrorEl, providerFormErrorText, "");
  hideFetchedModels();
  presetField.classList.add("hidden");
  presetSelect.innerHTML = "";
  pfName.value = p.name || "";
  pfBase.value = p.api_base || "";
  pfKey.value = "";
  pfKey.disabled = false;
  pfKey.placeholder = p.api_key_set ? "留空保持现有密钥" : "sk-... 或 EMPTY";
  pfKeyHint.textContent = p.api_key_set
    ? "已保存密钥；留空保持不变，填写新值可替换。"
    : "该提供商尚未配置密钥，请填写。";
  pfClearKey.checked = false;
  pfClearKeyWrap.classList.remove("hidden");
  formModels = (p.models || []).map(cloneModel);
  if (!formModels.length) formModels = [cloneModel(DEFAULT_MODEL)];
  renderModelEditor();
  providerFormWrap.classList.remove("hidden");
  providerFormWrap.scrollIntoView({ block: "nearest" });
  pfName.focus();
}

function makeSelectEl(options, value) {
  const sel = document.createElement("select");
  sel.className = "ui-select__control";
  for (const [val, text] of options) {
    const opt = document.createElement("option");
    opt.value = val;
    opt.textContent = text;
    sel.appendChild(opt);
  }
  const target = value == null ? "" : String(value);
  if (options.some(([val]) => val === target)) sel.value = target;
  else sel.selectedIndex = 0;
  return sel;
}

function makeInputEl(type, value, placeholder) {
  const input = document.createElement("input");
  input.className = "ui-input";
  input.type = type;
  if (value != null) input.value = String(value);
  if (placeholder) input.placeholder = placeholder;
  return input;
}

function labelField(text, control) {
  const label = document.createElement("label");
  label.className = "ui-field";
  const span = document.createElement("span");
  span.className = "ui-field__label";
  span.textContent = text;
  if (control.tagName === "SELECT") {
    const wrap = document.createElement("span");
    wrap.className = "ui-select";
    wrap.appendChild(control);
    label.append(span, wrap);
  } else {
    label.append(span, control);
  }
  return label;
}

function renderModelEditor() {
  modelEditorList.innerHTML = "";
  formModels.forEach((m, idx) => {
    const item = document.createElement("div");
    item.className = "model-item";

    const row = document.createElement("div");
    row.className = "model-row";
    const nameInp = makeInputEl("text", m.name || "", "显示名称（留空=模型名）");
    nameInp.classList.add("m-name");
    const modelInp = makeInputEl("text", m.model || "", "API 模型名，例如 deepseek-flash");
    modelInp.classList.add("m-model");
    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "ui-button ui-button--ghost ui-button--sm";
    delBtn.textContent = "删除模型";
    delBtn.addEventListener("click", () => {
      syncModelsFromDom();
      formModels.splice(idx, 1);
      renderModelEditor();
    });
    row.append(labelField("显示名称", nameInp), labelField("API 模型名", modelInp), delBtn);
    item.appendChild(row);

    const grid = document.createElement("div");
    grid.className = "model-grid";

    const coordSel = makeSelectEl(
      [
        ["pixel", "pixel · 绝对像素"],
        ["norm1000", "norm1000 · 0~999 归一化"],
        ["norm1", "norm1 · 0~1 归一化"],
      ],
      m.coord_norm
    );
    coordSel.classList.add("m-coord");
    grid.appendChild(labelField("坐标约定", coordSel));

    const callSel = makeSelectEl(
      [
        ["tools", "tools · JSON 工具调用"],
        ["text", "text · Thought/Action 文本"],
      ],
      m.call_style
    );
    callSel.classList.add("m-call");
    grid.appendChild(labelField("调用风格", callSel));

    const maxInp = makeInputEl("number", m.max_tokens, "");
    maxInp.min = "1";
    maxInp.step = "1";
    maxInp.classList.add("m-max");
    grid.appendChild(labelField("Max Tokens", maxInp));

    const scaleInp = makeInputEl("number", m.img_scale, "");
    scaleInp.min = "0.01";
    scaleInp.max = "1";
    scaleInp.step = "0.01";
    scaleInp.classList.add("m-scale");
    grid.appendChild(labelField("截图缩放 IMG_SCALE", scaleInp));

    let thinkVal = "inherit";
    if (m.enable_thinking === true) thinkVal = "on";
    else if (m.enable_thinking === false) thinkVal = "off";
    const thinkSel = makeSelectEl(
      [
        ["inherit", "跟随端点默认"],
        ["on", "开启思考"],
        ["off", "关闭思考"],
      ],
      thinkVal
    );
    thinkSel.classList.add("m-think");
    grid.appendChild(labelField("思考开关", thinkSel));

    const fieldSel = makeSelectEl(
      [
        ["", "自动（DeepSeek / Kimi / GLM → thinking）"],
        ["enable_thinking", "enable_thinking"],
        ["enableThinking", "enableThinking"],
        ["thinking", "thinking（对象：DeepSeek / Kimi / GLM / 豆包）"],
      ],
      m.enable_thinking_field || ""
    );
    fieldSel.classList.add("m-field");
    grid.appendChild(labelField("思考字段", fieldSel));

    const effortSel = makeSelectEl(
      [
        ["", "留空（端点默认）"],
        ["none", "none"],
        ["low", "low"],
        ["high", "high"],
        ["max", "max"],
      ],
      m.reasoning_effort || ""
    );
    effortSel.classList.add("m-effort");
    grid.appendChild(labelField("思考强度", effortSel));

    const passSel = makeSelectEl(
      [
        ["auto", "auto"],
        ["on", "on"],
        ["off", "off"],
      ],
      m.pass_reasoning
    );
    passSel.classList.add("m-pass");
    grid.appendChild(labelField("推理回传", passSel));

    const tempInp = makeInputEl(
      "text",
      m.temperature == null ? "" : m.temperature,
      "留空=模型默认，0~2"
    );
    tempInp.classList.add("m-temp");
    grid.appendChild(labelField("温度 TEMPERATURE", tempInp));

    item.appendChild(grid);
    modelEditorList.appendChild(item);
  });
}

function syncModelsFromDom() {
  const items = modelEditorList.querySelectorAll(".model-item");
  items.forEach((el, idx) => {
    if (!formModels[idx]) return;
    const m = formModels[idx];
    m.name = el.querySelector(".m-name").value.trim();
    m.model = el.querySelector(".m-model").value.trim();
    m.coord_norm = el.querySelector(".m-coord").value;
    m.call_style = el.querySelector(".m-call").value;
    m.max_tokens = Number(el.querySelector(".m-max").value);
    m.img_scale = Number(el.querySelector(".m-scale").value);
    const tempRaw = el.querySelector(".m-temp").value.trim();
    m.temperature = tempRaw === "" ? null : Number(tempRaw);
    const think = el.querySelector(".m-think").value;
    m.enable_thinking = think === "on" ? true : think === "off" ? false : null;
    m.enable_thinking_field = el.querySelector(".m-field").value || null;
    m.reasoning_effort = el.querySelector(".m-effort").value || null;
    m.pass_reasoning = el.querySelector(".m-pass").value || "auto";
  });
}

function readModels() {
  syncModelsFromDom();
  if (!formModels.length) throw new Error("至少需要配置一个模型");
  return formModels.map((m, idx) => {
    const model = (m.model || "").trim();
    if (!model) throw new Error(`第 ${idx + 1} 个模型缺少 API 模型名`);
    const maxTokens = Number(m.max_tokens);
    if (!Number.isInteger(maxTokens) || maxTokens <= 0) {
      throw new Error(`模型「${model}」的 Max Tokens 必须是正整数`);
    }
    const scale = Number(m.img_scale);
    if (!Number.isFinite(scale) || !(scale > 0 && scale <= 1)) {
      throw new Error(`模型「${model}」的截图缩放必须在 (0, 1] 范围内`);
    }
    let temp = m.temperature;
    if (temp !== null && temp !== undefined) {
      if (!Number.isFinite(temp) || temp < 0 || temp > 2) {
        throw new Error(`模型「${model}」的温度应在 0~2 之间`);
      }
    } else {
      temp = null;
    }
    return {
      id: (m.id || "").trim(),
      name: (m.name || "").trim() || model,
      model,
      coord_norm: ["pixel", "norm1000", "norm1"].includes(m.coord_norm) ? m.coord_norm : "pixel",
      call_style: m.call_style === "text" ? "text" : "tools",
      img_scale: scale,
      max_tokens: maxTokens,
      temperature: temp,
      enable_thinking: m.enable_thinking === true ? true : m.enable_thinking === false ? false : null,
      enable_thinking_field: m.enable_thinking_field || null,
      reasoning_effort: m.reasoning_effort || null,
      pass_reasoning: ["auto", "on", "off"].includes(m.pass_reasoning) ? m.pass_reasoning : "auto",
    };
  });
}

async function saveProviderForm() {
  setAlert(providerFormErrorEl, providerFormErrorText, "");
  try {
    const models = readModels();
    const name = pfName.value.trim();
    if (!name) throw new Error("请填写提供商显示名称");
    const apiBase = pfBase.value.trim();
    if (!/^https?:\/\//i.test(apiBase)) {
      throw new Error("API Base 必须以 http:// 或 https:// 开头");
    }
    const keyVal = pfKey.value.trim();
    const payload = {
      id: editingProviderId,
      name,
      api_base: apiBase,
      api_key: keyVal ? keyVal : null,
      clear_api_key: pfClearKey.checked,
      models,
    };
    btnSaveProvider.disabled = true;
    providersView = await tauriInvoke("save_provider", { provider: payload });
    appendLog(`[配置] 已保存提供商：${name}`);
    toast(`已保存提供商：${name}`);
    hideProviderForm();
    renderProviderList();
    await loadProviders();
    await loadConfig();
  } catch (e) {
    showFormError(errText(e));
  } finally {
    if (!running) btnSaveProvider.disabled = false;
  }
}

// ── 全局运行设置 ──────────────────────────────────────

function renderRuntimeForm(force) {
  if (!providersView || !providersView.runtime) return;
  if (!force && runtimeDirty) return;
  const rt = providersView.runtime;
  rsTimeout.value = String(rt.api_timeout);
  rsWaitMax.value = String(rt.wait_max);
  rsMaxSteps.value = String(rt.max_steps);
  rsImgQuality.value = String(rt.img_quality);
  rsHistoryMode.value = ["full", "recent2", "text_only"].includes(rt.history_img_mode)
    ? rt.history_img_mode
    : "recent2";
  rsHistoryMax.value = String(rt.history_img_max);
  rsKeepThink.checked = !!rt.keep_think;
  runtimeDirty = false;
}

function readRuntimeForm() {
  const timeout = Number(rsTimeout.value);
  if (!Number.isInteger(timeout) || timeout <= 0) {
    throw new Error("首 token 超时必须为正整数（秒）");
  }
  const waitMax = Number(rsWaitMax.value);
  if (!Number.isInteger(waitMax) || waitMax < 0) {
    throw new Error("wait 动作上限必须为非负整数（秒）");
  }
  const maxSteps = Number(rsMaxSteps.value);
  if (!Number.isInteger(maxSteps) || maxSteps <= 0) {
    throw new Error("最大步数必须为正整数");
  }
  const quality = Number(rsImgQuality.value);
  if (!Number.isInteger(quality) || quality < 1 || quality > 100) {
    throw new Error("JPEG 质量必须为 1~100 的整数");
  }
  const historyMax = Number(rsHistoryMax.value);
  if (!Number.isInteger(historyMax) || historyMax < 0) {
    throw new Error("历史截图最多张数必须为非负整数（0=不限）");
  }
  return {
    api_timeout: timeout,
    wait_max: waitMax,
    max_steps: maxSteps,
    img_quality: quality,
    history_img_mode: rsHistoryMode.value,
    history_img_max: historyMax,
    keep_think: rsKeepThink.checked,
  };
}

async function saveRuntimeForm() {
  setAlert(runtimeFormErrorEl, runtimeFormErrorText, "");
  try {
    const runtime = readRuntimeForm();
    btnSaveRuntime.disabled = true;
    providersView = await tauriInvoke("save_runtime", { runtime });
    runtimeDirty = false;
    renderRuntimeForm(true);
    renderProviderSelects();
    await loadProviders();
    await loadConfig();
    appendLog("[配置] 已保存全局运行设置");
    toast("已保存运行设置");
  } catch (e) {
    setAlert(runtimeFormErrorEl, runtimeFormErrorText, errText(e));
  } finally {
    if (!running) btnSaveRuntime.disabled = false;
  }
}

// ── 配置摘要 ──────────────────────────────────────────

async function loadConfig() {
  try {
    const c = await tauriInvoke("get_config_summary");
    configListEl.innerHTML = "";
    if (!c.ok) {
      configOk = false;
      setAlert(
        configErrorEl,
        configErrorText,
        c.error || "尚未完成配置，请在“设置”中添加提供商并填写 API 密钥"
      );
      if (c.provider_name) {
        addConfigRow("当前提供商", c.provider_name);
      }
      addConfigRow("运行目录", c.base_dir || "-");
      updateButtons();
      return;
    }
    configOk = true;
    setAlert(configErrorEl, configErrorText, "");
    const coordLabel = coordNormLabel(c.coord_norm);

    const rows = [
      ["提供商", c.provider_name || "-"],
      ["模型", c.model],
      ["端点", c.api_base],
      ["调用风格", c.call_style],
      ["坐标约定", `${c.coord_norm}（${coordLabel}）`],
      ["截图缩放", c.img_scale],
      ["JPEG 质量", c.img_quality],
      ["首token超时", `${c.api_timeout}s`],
      ["最大步数", c.max_steps],
      ["wait 上限", `${c.wait_max}s`],
      ["思考开关", c.enable_thinking],
      ["思考字段", c.enable_thinking_field],
      ["思考强度", c.reasoning_effort],
      ["推理回传", c.pass_reasoning],
      ["Max Tokens", c.max_tokens],
      ["温度", c.temperature == null ? "模型默认" : c.temperature],
      [
        "历史截图",
        `${c.history_img_mode}（最多 ${c.history_img_max > 0 ? c.history_img_max : "不限"} 张）`,
      ],
      ["保留思维链", c.keep_think ? "on" : "off"],
      ["DeepSeek 端点", c.is_deepseek ? "是（自动回传 reasoning_content）" : "否"],
      ["OpenCode 兼容网关（地址含 opencode 自动识别）", c.is_opencode_go ? "是（自动带会话头/UA）" : "否"],
      ["API 密钥", c.api_key_set ? "已配置（不显示）" : "未配置"],
      ["运行目录", c.base_dir],
    ];
    for (const [label, value] of rows) {
      addConfigRow(label, value);
    }
    updateButtons();
  } catch (e) {
    configOk = false;
    setAlert(configErrorEl, configErrorText, `读取配置失败：${errText(e)}`);
    updateButtons();
  }
}

function bindEvents() {
  if (zoneTop) {
    // 鼠标真正停在展开的顶栏控件上时保持展开；离开顶栏后交给自动收起计时。
    zoneTop.addEventListener("pointerenter", () => {
      barHover = true;
      clearBarCollapseTimer();
      setBarCollapsed(false);
    });
    zoneTop.addEventListener("pointerleave", () => {
      barHover = false;
      updateBarAutoCollapse();
    });
  }
  btnStart.addEventListener("click", handleStart);
  if (btnPause) btnPause.addEventListener("click", handlePause);
  btnStop.addEventListener("click", handleStop);
  if (btnVoice) btnVoice.addEventListener("click", handleVoiceToggle);
  btnAnalyze.addEventListener("click", handleAnalyze);
  btnShot.addEventListener("click", handleShot);
  btnClearLog.addEventListener("click", clearLog);

  providerSelect.addEventListener("change", handleProviderChange);
  modelSelect.addEventListener("change", handleModelChange);
  btnReload.addEventListener("click", reloadAll);
  btnSettings.addEventListener("click", openProviderModal);
  btnCloseModal.addEventListener("click", () => closeProviderModal(false));
  providerModal.addEventListener("close", handleProviderModalClosed);
  btnTask.addEventListener("click", () => {
    setStartConfirm(false);
    openHudDialog(taskModal);
  });
  btnRun.addEventListener("click", () => {
    setStartConfirm(false);
    openHudDialog(runModal);
  });
  if (btnCancelStart) {
    btnCancelStart.addEventListener("click", () => {
      setStartConfirm(false);
    });
  }
  btnCloseTask.addEventListener("click", () => closeSecondaryDialog(taskModal, false));
  btnCloseRun.addEventListener("click", () => closeSecondaryDialog(runModal, false));
  taskModal.addEventListener("close", () => {
    updateBarAutoCollapse();
    syncHudInteraction();
    scheduleHitSync();
  });
  runModal.addEventListener("close", () => {
    updateBarAutoCollapse();
    syncHudInteraction();
    scheduleHitSync();
  });
  btnClose.addEventListener("click", handleClose);
  if (tabOverview) tabOverview.addEventListener("click", () => selectZoneTab("overview"));
  if (tabLog) tabLog.addEventListener("click", () => selectZoneTab("log"));
  btnAddProvider.addEventListener("click", startAddProvider);
  presetSelect.addEventListener("change", applySelectedPreset);
  btnAddModel.addEventListener("click", () => {
    syncModelsFromDom();
    formModels.push(cloneModel(DEFAULT_MODEL));
    renderModelEditor();
  });
  if (btnFetchModels) btnFetchModels.addEventListener("click", handleFetchModels);
  if (btnFetchSelectAll) btnFetchSelectAll.addEventListener("click", toggleFetchSelectAll);
  if (btnFetchAddSelected) btnFetchAddSelected.addEventListener("click", addSelectedFetchedModels);
  if (btnFetchClose) btnFetchClose.addEventListener("click", hideFetchedModels);
  if (fetchedModelList) {
    fetchedModelList.addEventListener("change", (event) => {
      if (event.target && event.target.type === "checkbox") updateFetchSelectAllLabel();
    });
  }
  btnSaveProvider.addEventListener("click", saveProviderForm);
  btnCancelProvider.addEventListener("click", hideProviderForm);
  pfClearKey.addEventListener("change", () => {
    pfKey.disabled = pfClearKey.checked;
    if (pfClearKey.checked) pfKey.value = "";
  });

  for (const el of [
    rsTimeout,
    rsWaitMax,
    rsMaxSteps,
    rsImgQuality,
    rsHistoryMode,
    rsHistoryMax,
    rsKeepThink,
  ]) {
    const markDirty = () => {
      runtimeDirty = true;
      setAlert(runtimeFormErrorEl, runtimeFormErrorText, "");
    };
    el.addEventListener("input", markDirty);
    el.addEventListener("change", markDirty);
  }
  btnSaveRuntime.addEventListener("click", saveRuntimeForm);

  if (vsAsrProvider) vsAsrProvider.addEventListener("change", allowVoiceJudgeInputs);
  if (vsJudgeEnabled) {
    vsJudgeEnabled.addEventListener("change", () => {
      syncVoiceJudgeControls();
      allowVoiceJudgeInputs();
    });
  }
  if (vsJudgeProvider) {
    vsJudgeProvider.addEventListener("change", () => {
      const p = providersView && (providersView.providers || []).find((x) => x.id === vsJudgeProvider.value);
      fillVoiceJudgeModels(p, p && p.id === providersView.active_provider ? providersView.active_model : "");
      allowVoiceJudgeInputs();
    });
  }
  if (vsJudgeModel) vsJudgeModel.addEventListener("change", allowVoiceJudgeInputs);
  if (btnSaveVoice) btnSaveVoice.addEventListener("click", saveVoiceForm);

  instructionEl.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      handleStart();
    }
  });
  questionEl.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      handleAnalyze();
    }
  });
  for (const btn of document.querySelectorAll(".example")) {
    btn.addEventListener("click", () => {
      instructionEl.value = btn.dataset.text || "";
      instructionEl.focus();
    });
  }
}

async function init() {
  systemThemeMq = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;
  applySystemTheme();
  if (systemThemeMq) {
    if (systemThemeMq.addEventListener) {
      systemThemeMq.addEventListener("change", applySystemTheme);
    } else if (systemThemeMq.addListener) {
      systemThemeMq.addListener(applySystemTheme);
    }
  }
  setBadge("空闲", "idle");
  bindEvents();
  if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.event) {
    setAlert(
      configErrorEl,
      configErrorText,
      "未检测到 Tauri 运行时。请通过 `cargo tauri dev` 或打包后的程序启动，不要直接用浏览器打开 index.html。"
    );
    return;
  }
  tauriInvoke = window.__TAURI__.core.invoke;
  tauriListen = window.__TAURI__.event.listen;

  // 二级窗口打开时窗口会激活并接收键盘焦点；点击窗口外空白区域后焦点离开 HUD，
  // 通过原生窗口失焦事件关闭二级窗口（兼容 WebView2 的 window blur 事件）。
  await tauriListen("tauri://blur", () => closeOpenHudDialogOnBlur());
  window.addEventListener("blur", () => closeOpenHudDialogOnBlur());

  await tauriListen("log", (event) => {
    const payload = event.payload || {};
    appendLog(payload.line ?? "");
  });
  await tauriListen("stats", (event) => {
    const s = event.payload || {};
    lastStats = s;
    statSteps.textContent = String(s.steps ?? 0);
    statApi.textContent = String(s.api_calls ?? 0);
    statTokens.textContent = String(s.tokens ?? 0);
    if (!running) {
      statElapsed.textContent = `${Number(s.elapsed || 0).toFixed(1)}s`;
    }
  });
  await tauriListen("preview", (event) => {
    const p = event.payload || {};
    setPreview(p.data_url, p.path, p.label);
  });
  await tauriListen("run-state", (event) => {
    const p = event.payload || {};
    if (p.state === "running") {
      setRunningUI(true, p.kind || runKind || "task");
    } else {
      finishRunUI(p.state, p.message || "");
    }
  });
  await tauriListen("analyze-result", (event) => {
    const p = event.payload || {};
    showResult(p.text || "", p.path || "");
  });
  await tauriListen("exec-step", (event) => handleExecStep(event.payload || {}));
  await tauriListen("exec-delta", (event) => handleExecDelta(event.payload || {}));
  await tauriListen("exec-reply", (event) => handleExecReply(event.payload || {}));
  await tauriListen("exec-tool-call", (event) => handleExecToolCall(event.payload || {}));
  await tauriListen("exec-tool-result", (event) => handleExecToolResult(event.payload || {}));
  await tauriListen("exec-error", (event) => handleExecError(event.payload || {}));
  await tauriListen("dock-info", (event) => applyDockInfo(event.payload || {}));
  await tauriListen("pause-state", (event) => applyPauseState(event.payload || {}));
  await tauriListen("voice-state", (event) => handleVoiceState(event.payload || {}));
  await tauriListen("voice-idle-command", (event) => handleVoiceIdleCommand(event.payload || {}));
  await tauriListen("hud-bar-proximity", (event) => {
    const p = event.payload || {};
    handleBarProximity(!!p.near);
  });
  await tauriListen("hud-layout-refresh", () => {
    positionCountdown();
    scheduleHitSync();
  });
  await tauriListen("hud-tuck", (event) => {
    const p = event.payload || {};
    document.body.classList.toggle("is-bar-tucked", !!p.bar);
    if (p.bar) {
      barHover = false;
      clearBarCollapseTimer();
    }
    updateBarAutoCollapse();
    scheduleHitSync();
  });

  observeHudLayout();
  try {
    applyDockInfo(await tauriInvoke("get_dock_info"));
  } catch (e) {
    appendLog(`[警告] 读取界面状态失败：${errText(e)}`);
  }
  try {
    barNear = !!(await tauriInvoke("get_pointer_near_top"));
  } catch (_) {
    barNear = false;
  }
  updateBarAutoCollapse();
  // 启动后先展示顶栏一小段时间便于发现，随后自动收起为顶端 2px 蓝色细线。
  setTimeout(() => {
    barInitialHold = false;
    updateBarAutoCollapse();
  }, 1400);
  scheduleHitSync();
  await loadProviders();
  await loadConfig();
  try {
    const active = !!(await tauriInvoke("get_voice_status"));
    handleVoiceState({ active, phase: active ? "idle" : "off", text: "", detail: "" });
  } catch (_) {
    handleVoiceState({ active: false, phase: "off", text: "", detail: "" });
  }
  scheduleHitSync();
  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(() => scheduleHitSync()).catch(() => {});
  }
  setTimeout(scheduleHitSync, 150);
}

document.addEventListener("DOMContentLoaded", init);
