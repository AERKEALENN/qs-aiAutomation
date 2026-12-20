use crate::config::{Config, ConfigSummary};
use crate::input;
use crate::providers::ProviderStore;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PauseMode {
    None = 0,
    Manual = 1,
    Auto = 2,
}

impl PauseMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => PauseMode::Manual,
            2 => PauseMode::Auto,
            _ => PauseMode::None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            PauseMode::None => "",
            PauseMode::Manual => "manual",
            PauseMode::Auto => "auto",
        }
    }
}

pub struct RunHandle {
    /// 强制停止信号（永久取消，直到本次任务结束）。
    pub cancel: CancellationToken,
    /// 当前阶段的中断信号：暂停时取消在途请求/等待，恢复后换成一个新的 token。
    pub interrupt: Mutex<CancellationToken>,
    pub aborted: AtomicBool,
    pub paused: AtomicBool,
    pub pause_mode: AtomicU8,
    /// 恢复后需要在下一次发给模型的请求里提示“用户暂停过且可能操作过电脑”。
    pub resume_notice: AtomicBool,
    /// 仅任务执行允许暂停；界面分析等短操作不参与暂停状态机。
    pub allow_pause: bool,
    /// 当前任务指令（供语音判定 AI 作为上下文参考；不参与日志脱敏之外的用途）。
    pub task_instruction: Mutex<String>,
    /// 语音实时操作判定有效后待插入的指令队列（在下一步模型请求前取出并附入）。
    pub voice_directives: Mutex<VecDeque<String>>,
    /// 收到语音指令时唤醒正在 wait 的任务循环。
    pub voice_wake: Notify,
}

impl RunHandle {
    pub fn new(allow_pause: bool) -> Self {
        RunHandle {
            cancel: CancellationToken::new(),
            interrupt: Mutex::new(CancellationToken::new()),
            aborted: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            pause_mode: AtomicU8::new(PauseMode::None as u8),
            resume_notice: AtomicBool::new(false),
            allow_pause,
            task_instruction: Mutex::new(String::new()),
            voice_directives: Mutex::new(VecDeque::new()),
            voice_wake: Notify::new(),
        }
    }

    pub fn set_task_instruction(&self, instruction: &str) {
        *self
            .task_instruction
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = instruction.trim().to_string();
    }

    pub fn task_instruction(&self) -> String {
        self.task_instruction
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 把一段已验证有效的语音指令加入待插入队列，并唤醒可能正在 wait 的执行循环。
    pub fn push_voice_directive(&self, instruction: &str) -> bool {
        if self.aborted.load(Ordering::SeqCst) {
            return false;
        }
        let text = instruction.trim();
        if text.is_empty() {
            return false;
        }
        self.voice_directives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(text.to_string());
        self.voice_wake.notify_one();
        true
    }

    pub fn has_voice_directives(&self) -> bool {
        !self
            .voice_directives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }

    pub fn take_voice_directives(&self) -> Vec<String> {
        let mut q = self
            .voice_directives
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        q.drain(..).collect()
    }

    pub fn interrupt_token(&self) -> CancellationToken {
        self.interrupt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn cancel_interrupt(&self) {
        self.interrupt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancel();
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn pause_mode(&self) -> PauseMode {
        PauseMode::from_u8(self.pause_mode.load(Ordering::SeqCst))
    }

    pub fn take_resume_notice(&self) -> bool {
        self.resume_notice.swap(false, Ordering::SeqCst)
    }

    fn mark_resumed(&self) {
        {
            let mut guard = self.interrupt.lock().unwrap_or_else(|e| e.into_inner());
            *guard = CancellationToken::new();
        }
        self.pause_mode
            .store(PauseMode::None as u8, Ordering::SeqCst);
        self.resume_notice.store(true, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }
}

/// 串行化暂停/继续/停止的短暂状态切换，避免 watcher 与手动按钮同时触发时重复处理。
static PAUSE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub steps: u32,
    pub api_calls: u32,
    pub tokens: u64,
    pub api_time: f64,
    pub elapsed: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    Finished,
    NeedUser,
    Stopped,
    MaxSteps,
    Error,
}

impl RunOutcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunOutcome::Finished => "finished",
            RunOutcome::NeedUser => "need_user",
            RunOutcome::Stopped => "stopped",
            RunOutcome::MaxSteps => "max_steps",
            RunOutcome::Error => "error",
        }
    }
}

pub struct LogSink {
    pub file: Mutex<File>,
}

pub struct AppState {
    pub store: Mutex<ProviderStore>,
    pub base_dir: PathBuf,
    pub run: Mutex<Option<Arc<RunHandle>>>,
    pub log_sink: Mutex<Option<Arc<LogSink>>>,
}

impl AppState {
    pub fn new(store: ProviderStore, base_dir: PathBuf) -> Self {
        AppState {
            store: Mutex::new(store),
            base_dir,
            run: Mutex::new(None),
            log_sink: Mutex::new(None),
        }
    }

    pub fn current_config(&self) -> Result<Config, String> {
        self.store.lock().unwrap().active_config()
    }

    pub fn config_summary(&self) -> ConfigSummary {
        let store = self.store.lock().unwrap();
        let res = store.active_config();
        let sel = store.active_selection();
        let mut summary = ConfigSummary::from_result(&res, &self.base_dir);
        summary.provider_id = sel.provider_id;
        summary.provider_name = sel.provider_name;
        summary.model_id = sel.model_id;
        summary
    }
}

/// 双写日志：标准输出（调试）、当前运行日志文件（若在任务中）、以及前端 UI 事件。
pub fn emit_log(app: &AppHandle, text: &str) {
    let _ = writeln!(std::io::stdout(), "{}", text);
    if let Some(state) = app.try_state::<AppState>() {
        let sink_opt = { state.log_sink.lock().unwrap().clone() };
        if let Some(sink) = sink_opt {
            if let Ok(mut f) = sink.file.lock() {
                let _ = writeln!(f, "{}", text);
                let _ = f.flush();
            }
        }
    }
    let _ = app.emit("log", serde_json::json!({ "line": text }));
}

pub fn emit_state(app: &AppHandle, state: &str, kind: &str, message: &str) {
    let _ = app.emit(
        "run-state",
        serde_json::json!({ "state": state, "kind": kind, "message": message }),
    );
}

/// 暂停状态事件：前端据此切换暂停按钮、状态点、暂停提示与自动继续 3、2、1 倒计时。
pub fn emit_pause_state(
    app: &AppHandle,
    paused: bool,
    mode: &str,
    phase: &str,
    countdown: Option<u32>,
    reason: &str,
) {
    let _ = app.emit(
        "pause-state",
        serde_json::json!({
            "paused": paused,
            "mode": mode,
            "phase": phase,
            "countdown": countdown,
            "reason": reason
        }),
    );
}

pub fn emit_stats(app: &AppHandle, stats: &Stats) {
    let _ = app.emit("stats", stats);
}

pub fn emit_preview(app: &AppHandle, path: &str, data_url: &str, label: &str) {
    let _ = app.emit(
        "preview",
        serde_json::json!({ "path": path, "data_url": data_url, "label": label }),
    );
}

// ── 任务执行视图事件（当前决策卡片：模型思考 + 工具调用） ─────

pub fn emit_exec_step(app: &AppHandle, step: u32) {
    let _ = app.emit("exec-step", serde_json::json!({ "step": step }));
}

pub fn emit_exec_delta(app: &AppHandle, step: u32, kind: &str, delta: &str) {
    let _ = app.emit(
        "exec-delta",
        serde_json::json!({ "step": step, "kind": kind, "delta": delta }),
    );
}

pub fn emit_exec_reply(app: &AppHandle, step: u32, reasoning: &str, text: &str) {
    let _ = app.emit(
        "exec-reply",
        serde_json::json!({ "step": step, "reasoning": reasoning, "text": text }),
    );
}

pub fn emit_exec_tool_call(app: &AppHandle, step: u32, index: usize, name: &str, arguments: &str) {
    let _ = app.emit(
        "exec-tool-call",
        serde_json::json!({
            "step": step,
            "index": index,
            "name": name,
            "arguments": arguments
        }),
    );
}

pub fn emit_exec_tool_result(app: &AppHandle, step: u32, index: usize, ok: bool, result: &str) {
    let _ = app.emit(
        "exec-tool-result",
        serde_json::json!({
            "step": step,
            "index": index,
            "ok": ok,
            "result": result
        }),
    );
}

pub fn emit_exec_error(app: &AppHandle, step: u32, message: &str) {
    let _ = app.emit(
        "exec-error",
        serde_json::json!({ "step": step, "message": message }),
    );
}

pub fn begin_run(state: &AppState, allow_pause: bool) -> Result<Arc<RunHandle>, String> {
    let mut run = state.run.lock().unwrap();
    if run.is_some() {
        return Err("已有任务正在运行，请先等待结束或点击强制停止".to_string());
    }
    let handle = Arc::new(RunHandle::new(allow_pause));
    *run = Some(handle.clone());
    Ok(handle)
}

pub fn active_run_handle(app: &AppHandle) -> Option<Arc<RunHandle>> {
    app.try_state::<AppState>()
        .and_then(|state| state.run.lock().unwrap().clone())
}

pub fn is_run_active(app: &AppHandle) -> bool {
    active_run_handle(app).is_some()
}

/// 暂停当前任务：立刻取消在途模型请求/等待，抬起本程序按下的鼠标键并恢复用户原来的系统光标。
/// 返回 true 表示本次调用真正进入了暂停状态。
pub fn trigger_pause(app: &AppHandle, mode: PauseMode, reason: &str) -> bool {
    let _guard = PAUSE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(handle) = active_run_handle(app) else {
        return false;
    };
    if !handle.allow_pause || handle.aborted.load(Ordering::SeqCst) {
        return false;
    }
    if handle.paused.swap(true, Ordering::SeqCst) {
        return false;
    }
    handle.pause_mode.store(mode as u8, Ordering::SeqCst);
    handle.cancel_interrupt();
    input::release_mouse_buttons();
    crate::cursor::set_ai_cursor(false);
    let phase = if mode == PauseMode::Auto {
        "waiting"
    } else {
        "manual"
    };
    let label = if mode == PauseMode::Auto {
        "自动暂停"
    } else {
        "手动暂停"
    };
    emit_log(app, &format!("[暂停] {}（{}）", label, reason));
    emit_pause_state(app, true, mode.as_str(), phase, None, reason);
    true
}

/// 继续已暂停的任务：恢复 AI 蓝色光标，并标记下一次模型请求需要提示用户可能操作过电脑。
pub fn trigger_resume(app: &AppHandle, reason: &str) -> bool {
    let _guard = PAUSE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(handle) = active_run_handle(app) else {
        return false;
    };
    if handle.aborted.load(Ordering::SeqCst) || !handle.paused.load(Ordering::SeqCst) {
        return false;
    }
    handle.mark_resumed();
    crate::cursor::set_ai_cursor(true);
    emit_log(
        app,
        &format!(
            "[继续] 恢复执行（{}）；下一次模型请求会告知用户暂停过且可能操作过电脑",
            reason
        ),
    );
    emit_pause_state(app, false, "", "", None, reason);
    true
}

/// 立刻强制停止：取消当前请求/等待、抬起鼠标键、写日志并通知前端（不杀进程）。
pub fn trigger_stop(app: &AppHandle, reason: &str) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let handle = { state.run.lock().unwrap().clone() };
    let Some(handle) = handle else {
        crate::cursor::set_ai_cursor(false);
        input::release_mouse_buttons();
        return;
    };
    if handle.aborted.swap(true, Ordering::SeqCst) {
        return;
    }
    handle.cancel.cancel();
    handle.cancel_interrupt();
    handle
        .pause_mode
        .store(PauseMode::None as u8, Ordering::SeqCst);
    handle.paused.store(false, Ordering::SeqCst);
    input::release_mouse_buttons();
    crate::cursor::set_ai_cursor(false);
    emit_pause_state(app, false, "", "", None, reason);
    emit_log(app, &format!("[中止] 强制停止（{}）", reason));
    emit_state(app, "stopped", "stop", reason);
}

pub fn cleanup_run(app: &AppHandle, handle: &Arc<RunHandle>) {
    handle.paused.store(false, Ordering::SeqCst);
    handle
        .pause_mode
        .store(PauseMode::None as u8, Ordering::SeqCst);
    if let Some(state) = app.try_state::<AppState>() {
        {
            let mut run = state.run.lock().unwrap();
            if let Some(cur) = run.as_ref() {
                if Arc::ptr_eq(cur, handle) {
                    *run = None;
                }
            }
        }
        state.log_sink.lock().unwrap().take();
    }
    input::release_mouse_buttons();
    crate::cursor::set_ai_cursor(false);
}
