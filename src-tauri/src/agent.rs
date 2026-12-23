use chrono::Local;
use image::RgbImage;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::api::{self, ApiError};
use crate::apps;
use crate::config::{CallStyle, Config, HistoryImgMode};
use crate::input;
use crate::parse::{
    canonical_action, extract_app_name, extract_point, format_args, looks_like_tools_error,
    normalize_tool_arguments, parse_instruction, parse_model_output, parse_tool_args, strip_think,
    thought_from_text, to_screen, POINT_KEYS,
};
use crate::screen;
use crate::state::{
    emit_log, emit_preview, emit_stats, trigger_stop, AppState, LogSink, RunHandle, RunOutcome,
    Stats,
};

const UNKNOWN_WAIT: u64 = 5;
const CONTINUE_TEXT: &str = "Continue. Output the next action.";
/// 每次暂停恢复后随下一次模型请求发送的提示：用户可能移动过鼠标甚至操作过电脑，必须重新观察。
const RESUME_NOTICE: &str = "[用户暂停] 刚才任务被暂停过，用户可能在暂停期间操作过电脑或移动过鼠标。请先根据最新截图重新观察当前屏幕状态与已完成进度，不要假设屏幕仍与暂停前相同；如果用户已经手动完成了任务，请直接调用 finished()（文本模式输出 Action: finished()），否则从当前状态继续完成任务。";
const DEFAULT_ANALYZE_PROMPT: &str = "Analyze this screenshot in detail:\n\n1. Overall layout (top bar, sidebars, main area, bottom bar).\n2. Every visible interactive element (buttons, inputs, icons, menus) with its approximate position.\n\nAnswer in Chinese, concise and clear.";

const SYSTEM_PROMPT_BASE: &str = r#"You are a GUI agent. You are given a task and your action history, with screenshots. Perform the next action to complete the task.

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
- If a user voice instruction is injected in the message, treat it as the latest user intent and adjust your plan accordingly.

## Output Format

Thought: ...
Action: click(point='<point>500 500</point>')
"#;

const SYSTEM_PROMPT_TOOLS_BASE: &str = r#"You are a GUI agent operating a computer desktop. Each turn you receive the task, your action history, and a full screenshot. Call exactly one tool per turn to complete the task.

## Rules
- Before calling, state briefly what you see and what you will do.
- Aim at the center of the target element.
- Never repeat a failed action; re-observe and try a different one.
- If the UI is loading or unchanged, call wait().
- type() pastes at the current focus; focus the right input field first. Its content may contain newline characters and they are preserved.
- To launch an app or bring an already-running window to the front, call open_app(name='...') instead of hunting for its icon.
- Prefer the shortest path.
- If a user voice instruction is injected in the message, treat it as the latest user intent and adjust your plan accordingly.

## Termination
- finished: only with visible evidence of success.
- call_user: only when truly stuck.
"#;

fn coord_format(cfg: &Config, model_w: u32, model_h: u32) -> String {
    match cfg.coord_norm {
        crate::config::CoordNorm::Norm1000 => "\n## Coordinate Format\n- Coordinates in actions are normalized to the 0~999 range relative to the screenshot you receive (0 = left/top edge, 999 = right/bottom edge).".to_string(),
        crate::config::CoordNorm::Norm1 => "\n## Coordinate Format\n- Coordinates in actions are normalized to the 0.0~1.0 range relative to the screenshot you receive (0.0 = left/top edge, 1.0 = right/bottom edge).".to_string(),
        crate::config::CoordNorm::Pixel => {
            let (mw, mh) = (model_w.max(1), model_h.max(1));
            format!(
                "\n## Coordinate Format\n- Coordinates in actions are absolute pixels on the screenshot you receive. The current screenshot is exactly {mw}x{mh} pixels (width x height); give x in 0..={} and y in 0..={} in this {mw}x{mh} pixel grid. Do not assume a different resolution. Earlier history screenshots may be smaller thumbnails; always measure on the latest screenshot.",
                mw.saturating_sub(1),
                mh.saturating_sub(1)
            )
        }
    }
}

fn system_prompt_text(cfg: &Config, model_w: u32, model_h: u32) -> String {
    format!(
        "{}{}",
        SYSTEM_PROMPT_BASE,
        coord_format(cfg, model_w, model_h)
    )
}

fn system_prompt_tools(cfg: &Config, model_w: u32, model_h: u32) -> String {
    format!(
        "{}{}",
        SYSTEM_PROMPT_TOOLS_BASE,
        coord_format(cfg, model_w, model_h)
    )
}

/// pixel 模式下随当前用户消息再次明确截图尺寸，避免模型自行猜测分辨率。
fn screenshot_size_hint(cfg: &Config, model_w: u32, model_h: u32) -> Option<String> {
    if cfg.coord_norm != crate::config::CoordNorm::Pixel {
        return None;
    }
    let (mw, mh) = (model_w.max(1), model_h.max(1));
    Some(format!(
        "[Screenshot] The attached screenshot is exactly {mw}x{mh} pixels (width x height). Give all coordinates as absolute pixels in this {mw}x{mh} image, not the original screen resolution."
    ))
}

fn user_text(instruction: &str) -> String {
    format!(
        "Perform the next action according to the screenshot and your action history.\n\nInstruction: {}",
        instruction
    )
}

fn log_thought(app: &AppHandle, thought: &str, reasoning: &str) {
    if thought.is_empty() && reasoning.is_empty() {
        return;
    }
    let src = if !thought.is_empty() {
        thought
    } else {
        reasoning
    };
    let shown = if src.chars().count() > 300 {
        let mut s: String = src.chars().take(300).collect();
        s.push('…');
        s
    } else {
        src.to_string()
    };
    emit_log(app, &format!("[思考] {}", shown));
}

async fn sleep_cancel_secs(secs: u64, cancel: &CancellationToken) -> bool {
    tokio::select! {
        _ = cancel.cancelled() => false,
        _ = tokio::time::sleep(Duration::from_secs(secs)) => true,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaitOutcome {
    Completed,
    Cancelled,
    VoiceInterrupted,
}

/// wait 动作专用睡眠：可被强制停止/暂停（cancel token）或用户语音指令（voice_wake）打断。
async fn sleep_cancel_secs_voice(
    secs: u64,
    cancel: &CancellationToken,
    handle: &RunHandle,
) -> WaitOutcome {
    if cancel.is_cancelled() {
        return WaitOutcome::Cancelled;
    }
    if handle.has_voice_directives() {
        return WaitOutcome::VoiceInterrupted;
    }
    let sleep = tokio::time::sleep(Duration::from_secs(secs));
    tokio::pin!(sleep);
    loop {
        if cancel.is_cancelled() {
            return WaitOutcome::Cancelled;
        }
        if handle.has_voice_directives() {
            return WaitOutcome::VoiceInterrupted;
        }
        let notified = handle.voice_wake.notified();
        tokio::pin!(notified);
        tokio::select! {
            _ = cancel.cancelled() => return WaitOutcome::Cancelled,
            _ = &mut notified => {
                if handle.has_voice_directives() {
                    return WaitOutcome::VoiceInterrupted;
                }
            }
            _ = &mut sleep => return WaitOutcome::Completed,
        }
    }
}

fn wait_remaining_secs(sec: u64, elapsed: f64) -> f64 {
    (sec as f64 - elapsed).max(0.0)
}

/// 等待被用户语音打断时附在下一轮请求里的说明（含打断时剩余秒数）。
fn wait_interrupt_notice(sec: u64, elapsed: f64) -> String {
    let remaining = wait_remaining_secs(sec, elapsed);
    format!(
        "[语音打断等待] 你刚才的 wait 被用户的语音指令打断：原定等待 {} 秒，已等待约 {:.1} 秒，打断时还剩约 {:.1} 秒。不要假设等待已经完成；请根据最新截图与用户语音指令决定下一步，如仍需等待请重新调用 wait。",
        sec, elapsed, remaining
    )
}

/// 在构建下一步请求文本时，把等待打断说明和待插入的语音指令附到 step_text，并写日志。
fn append_voice_injections(
    app: &AppHandle,
    step_text: &mut String,
    handle: &RunHandle,
    pending_wait_notice: &mut Option<String>,
) {
    if let Some(notice) = pending_wait_notice.take() {
        step_text.push_str("\n\n");
        step_text.push_str(&notice);
        emit_log(app, &format!("[语音注入] {}", notice));
    }
    let directives = handle.take_voice_directives();
    if directives.is_empty() {
        return;
    }
    step_text.push_str(
        "\n\n[用户语音指令] 用户刚才通过语音补充了以下指令，请结合当前最新屏幕优先执行：\n",
    );
    for (i, d) in directives.iter().enumerate() {
        if directives.len() > 1 {
            step_text.push_str(&format!("{}. {}", i + 1, d));
        } else {
            step_text.push_str(d);
        }
        if i + 1 < directives.len() {
            step_text.push('\n');
        }
    }
    emit_log(
        app,
        &format!(
            "[语音注入] 已插入 {} 条语音指令：{}",
            directives.len(),
            directives.join("；")
        ),
    );
}

/// 暂停时阻塞等待直至继续；返回 false 表示等待期间任务被强制停止。
async fn wait_if_paused(app: &AppHandle, handle: &RunHandle) -> bool {
    if !handle.is_paused() {
        return !handle.cancel.is_cancelled();
    }
    emit_log(app, "[暂停] 任务已暂停，等待继续 ...");
    while handle.is_paused() {
        if handle.cancel.is_cancelled() {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    !handle.cancel.is_cancelled()
}

/// 真正由“暂停”触发的中断：若不是强制停止，则等待恢复后返回 true，由调用方重新观察当前截图/重试。
async fn wait_after_pause_interrupt(app: &AppHandle, handle: &RunHandle) -> bool {
    if handle.cancel.is_cancelled() {
        return false;
    }
    if !wait_if_paused(app, handle).await {
        return false;
    }
    emit_log(
        app,
        "[暂停] 继续后重新观察当前屏幕，并告知模型用户可能操作过电脑",
    );
    true
}

fn fmt_scale(v: f64) -> String {
    let s = format!("{}", v);
    if s.contains('.') {
        s
    } else {
        format!("{}.0", s)
    }
}

// ── 历史上下文 ─────────────────────────────────────────

#[derive(Clone, Debug)]
struct HistoryToolCall {
    id: String,
    name: String,
    /// 模型返回的原始 JSON 参数串（回传 history 时保持原样）。
    arguments: String,
    /// 动作执行结果，作为 role=tool 的 content 回传给模型。
    result: String,
}

enum HistoryEntry {
    User {
        text: String,
        shot: Arc<RgbImage>,
        b64: Option<String>,
        b64_aged: Option<String>,
    },
    Assistant {
        text: String,
        reasoning: String,
        /// tools 模式下模型返回的 tool_calls（含执行结果）；文本模式为 None。
        tool_calls: Option<Vec<HistoryToolCall>>,
    },
}

/// 把当前步的截图与已实际执行的工具调用写入历史，保证暂停后继续/重试时不会重复执行已完成的动作。
fn push_tool_step_history(
    history: &mut Vec<HistoryEntry>,
    base_text: &str,
    shot: &Arc<RgbImage>,
    b64: &str,
    text: &str,
    reasoning: &str,
    calls: Vec<HistoryToolCall>,
) {
    history.push(HistoryEntry::User {
        text: base_text.to_string(),
        shot: shot.clone(),
        b64: Some(b64.to_string()),
        b64_aged: None,
    });
    history.push(HistoryEntry::Assistant {
        text: text.to_string(),
        reasoning: reasoning.to_string(),
        tool_calls: Some(calls),
    });
}

/// 把 history 记录重建为 messages（不含 system 与当前 user 消息）。
/// tools 模式严格按 OpenAI Function Calling 规范回传：
/// assistant(tool_calls) → 每个 tool_call_id 一条 role=tool 结果 → 下一条 user。
/// 坐标换算永远以最后一张（当前步）截图为基准，历史图缩小不影响定位。
fn build_history_messages(
    history: &mut [HistoryEntry],
    cfg: &Config,
    pass_reasoning: bool,
    use_tools: bool,
) -> Result<(Vec<Value>, usize), String> {
    let n_user = history
        .iter()
        .filter(|m| matches!(m, HistoryEntry::User { .. }))
        .count();
    let mut msgs: Vec<Value> = Vec::new();
    let mut n_aged = 0usize;
    let mut u = 0usize;

    for entry in history.iter_mut() {
        match entry {
            HistoryEntry::User {
                text,
                shot,
                b64,
                b64_aged,
            } => {
                u += 1;
                let fresh = n_user - u;
                if cfg.history_img_mode == HistoryImgMode::TextOnly
                    || (cfg.history_img_max > 0 && fresh >= cfg.history_img_max)
                {
                    msgs.push(json!({
                        "role": "user",
                        "content": [{"type": "text", "text": text}]
                    }));
                    continue;
                }
                let b64h: String;
                if cfg.history_img_mode == HistoryImgMode::Full || fresh < 2 {
                    if b64.is_none() {
                        let enc = screen::to_model_image(shot.as_ref(), cfg, None, None, None)?.0;
                        *b64 = Some(enc);
                    }
                    b64h = b64.clone().unwrap();
                } else {
                    if b64_aged.is_none() {
                        let q = cfg.img_quality.min(screen::HIST_AGE_QUALITY);
                        let enc = screen::to_model_image(
                            shot.as_ref(),
                            cfg,
                            None,
                            Some(cfg.img_scale * screen::HIST_AGE_SCALE),
                            Some(q),
                        )?
                        .0;
                        *b64_aged = Some(enc);
                    }
                    b64h = b64_aged.clone().unwrap();
                    n_aged += 1;
                }
                msgs.push(json!({
                    "role": "user",
                    "content": [
                        {"type": "text", "text": text},
                        {"type": "image_url", "image_url": {"url": screen::data_url_from_b64(&b64h)}}
                    ]
                }));
            }
            HistoryEntry::Assistant {
                text,
                reasoning,
                tool_calls,
            } => {
                if use_tools {
                    if let Some(calls) = tool_calls.as_ref().filter(|c| !c.is_empty()) {
                        let mut amsg = Map::new();
                        amsg.insert("role".to_string(), json!("assistant"));
                        amsg.insert("content".to_string(), json!(text));
                        if pass_reasoning {
                            amsg.insert("reasoning_content".to_string(), json!(reasoning));
                        }
                        let tcs: Vec<Value> = calls
                            .iter()
                            .map(|c| {
                                json!({
                                    "id": c.id,
                                    "type": "function",
                                    "function": {
                                        "name": c.name,
                                        "arguments": c.arguments
                                    }
                                })
                            })
                            .collect();
                        amsg.insert("tool_calls".to_string(), Value::Array(tcs));
                        msgs.push(Value::Object(amsg));
                        for c in calls {
                            msgs.push(json!({
                                "role": "tool",
                                "tool_call_id": c.id,
                                "content": c.result
                            }));
                        }
                        continue;
                    }
                }
                // 文本协议（或 tools 降级后的历史）：把工具调用还原成 Thought/Action 文本
                let content = match tool_calls.as_ref().and_then(|c| c.first()) {
                    Some(first) if !use_tools => {
                        let thought = thought_from_text(text);
                        if thought.is_empty() {
                            format!("Action: {}({})", first.name, first.arguments)
                        } else {
                            format!(
                                "Thought: {}\nAction: {}({})",
                                thought, first.name, first.arguments
                            )
                        }
                    }
                    _ => text.clone(),
                };
                let mut amsg = Map::new();
                amsg.insert("role".to_string(), json!("assistant"));
                amsg.insert("content".to_string(), json!(content));
                if pass_reasoning {
                    amsg.insert("reasoning_content".to_string(), json!(reasoning));
                }
                msgs.push(Value::Object(amsg));
            }
        }
    }
    Ok((msgs, n_aged))
}

// ── 坐标换算与警告 ─────────────────────────────────────

fn loc(
    app: &AppHandle,
    cfg: &Config,
    pt: (f64, f64),
    w: i32,
    h: i32,
    model_w: i32,
    model_h: i32,
) -> (i32, i32) {
    let (x, y) = to_screen(
        pt,
        w as f64,
        h as f64,
        model_w.max(1) as f64,
        model_h.max(1) as f64,
        cfg,
    );
    if !(x >= 0.0 && x < w as f64 && y >= 0.0 && y < h as f64) {
        emit_log(
            app,
            &format!(
                "[警告] 坐标 ({}, {}) 换算后越界（{},{} 超出 {}x{}）——坐标系可能配错：当前 COORD_NORM={}（0~999 归一化模型应设 norm1000；绝对像素模型请确认 IMG_SCALE 与实际一致），已钳制到屏幕边缘",
                pt.0, pt.1, x as i32, y as i32, w, h, cfg.coord_norm.as_str()
            ),
        );
    }
    let xi = (x as i32).clamp(0, w - 1);
    let yi = (y as i32).clamp(0, h - 1);
    (xi, yi)
}

// ── 动作执行 ──────────────────────────────────────────

enum ActionOutcome {
    Ok(String),
    Fail(String),
    Failsafe,
}

fn parse_scroll_magnitude(args: &Map<String, Value>) -> i32 {
    let mut f: Option<f64> = None;
    for key in ["magnitude", "amount", "steps", "delta", "distance", "count"] {
        if let Some(v) = args.get(key) {
            let parsed = match v {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse::<f64>().ok(),
                _ => None,
            };
            if parsed.map(|x| x != 0.0 && x.is_finite()).unwrap_or(false) {
                f = parsed;
                break;
            }
        }
    }
    let v = match f {
        Some(x) => x.abs(),
        None => 5.0,
    };
    (v as i32).clamp(1, 20)
}

fn parse_wait_sec(args: &Map<String, Value>, wait_max: u32) -> u64 {
    let mut f: Option<f64> = None;
    for key in ["wait_sec", "seconds", "sec", "duration", "time", "wait"] {
        if let Some(v) = args.get(key) {
            let parsed = match v {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse::<f64>().ok(),
                _ => None,
            };
            if parsed.map(|x| x != 0.0 && x.is_finite()).unwrap_or(false) {
                f = parsed;
                break;
            }
        }
    }
    let v = match f {
        Some(x) => x,
        None => wait_max as f64,
    };
    (v as i64).clamp(1, wait_max.max(1) as i64) as u64
}

fn string_arg(args: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        match args.get(*key) {
            Some(Value::String(s)) if !s.is_empty() => return Some(s.clone()),
            Some(Value::Number(n)) => return Some(n.to_string()),
            _ => {}
        }
    }
    None
}

fn hotkey_tokens(args: &Map<String, Value>) -> Vec<String> {
    let raw = string_arg(
        args,
        &[
            "key",
            "keys",
            "hotkey",
            "keys_combo",
            "combination",
            "shortcut",
        ],
    )
    .unwrap_or_default();
    let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']');
    let mut keys: Vec<String> = Regex::new(r#"[\s,+]+|["']"#)
        .unwrap()
        .split(trimmed)
        .filter(|s| !s.is_empty())
        .map(|s| {
            if s == "cmd" || s == "command" {
                "winleft".to_string()
            } else {
                s.to_string()
            }
        })
        .collect();
    if keys.is_empty() {
        if let Some(Value::Array(arr)) = args.get("keys") {
            keys = arr
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if s == "cmd" || s == "command" {
                        "winleft".to_string()
                    } else {
                        s
                    }
                })
                .collect();
        }
    }
    keys
}

const OPEN_APP_ACTIONS: &[&str] = &["open_app", "launch_app", "start_app", "open", "launch"];

async fn execute_action(
    app: &AppHandle,
    cfg: &Config,
    act: &str,
    args: &Map<String, Value>,
    w: i32,
    h: i32,
    model_w: i32,
    model_h: i32,
    paste_text: Option<&str>,
    cancel: &CancellationToken,
) -> ActionOutcome {
    if input::failsafe_hit() {
        return ActionOutcome::Failsafe;
    }
    let act = act.to_lowercase();

    if OPEN_APP_ACTIONS.contains(&act.as_str()) {
        let Some(nm) = extract_app_name(args) else {
            return ActionOutcome::Fail(format!(
                "open_app 缺少应用名参数（收到: {}）",
                format_args(args)
            ));
        };
        return match apps::open_app(&nm, cancel).await {
            Ok(desc) => ActionOutcome::Ok(desc),
            Err(desc) => ActionOutcome::Fail(desc),
        };
    }

    let pt = extract_point(args, POINT_KEYS, true);

    if matches!(act.as_str(), "click" | "left_single" | "left_click" | "tap") {
        let Some(pt) = pt else {
            return ActionOutcome::Fail(format!(
                "click 缺少坐标参数（收到: {}）",
                format_args(args)
            ));
        };
        let (x, y) = loc(app, cfg, pt, w, h, model_w, model_h);
        let guard = crate::dock::precede_action(app, &[(x, y)]).await;
        input::click(x, y);
        crate::dock::finish_action(app, guard).await;
        return ActionOutcome::Ok(format!("点击 ({},{})", x, y));
    }

    if matches!(act.as_str(), "left_double" | "double_click" | "double") {
        let Some(pt) = pt else {
            return ActionOutcome::Fail(format!(
                "left_double 缺少坐标参数（收到: {}）",
                format_args(args)
            ));
        };
        let (x, y) = loc(app, cfg, pt, w, h, model_w, model_h);
        let guard = crate::dock::precede_action(app, &[(x, y)]).await;
        input::double_click(x, y);
        crate::dock::finish_action(app, guard).await;
        return ActionOutcome::Ok(format!("双击 ({},{})", x, y));
    }

    if matches!(act.as_str(), "right_single" | "right_click" | "right") {
        let Some(pt) = pt else {
            return ActionOutcome::Fail(format!(
                "right_single 缺少坐标参数（收到: {}）",
                format_args(args)
            ));
        };
        let (x, y) = loc(app, cfg, pt, w, h, model_w, model_h);
        let guard = crate::dock::precede_action(app, &[(x, y)]).await;
        input::right_click(x, y);
        crate::dock::finish_action(app, guard).await;
        return ActionOutcome::Ok(format!("右键 ({},{})", x, y));
    }

    if act == "drag" {
        let mut sp = extract_point(
            args,
            &[
                "start_point",
                "start_box",
                "start_coordinate",
                "start_coords",
                "start",
                "from",
            ],
            false,
        );
        let mut ep = extract_point(
            args,
            &[
                "end_point",
                "end_box",
                "end_coordinate",
                "end_coords",
                "end",
                "to",
            ],
            false,
        );
        if sp.is_none() || ep.is_none() {
            let num = |k: &str| args.get(k).and_then(crate::parse::value_num);
            if let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                (num("x1"), num("y1"), num("x2"), num("y2"))
            {
                sp = Some((x1, y1));
                ep = Some((x2, y2));
            }
        }
        if !(sp.is_some() && ep.is_some()) {
            if let Some(Value::Array(pos)) = args.get("_pos") {
                let joined = pos
                    .iter()
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let nums: Vec<f64> = Regex::new(r"-?\d+(?:\.\d+)?")
                    .unwrap()
                    .find_iter(&joined)
                    .filter_map(|m| m.as_str().parse::<f64>().ok())
                    .collect();
                if nums.len() >= 4 {
                    sp = Some((nums[0], nums[1]));
                    ep = Some((nums[2], nums[3]));
                }
            }
        }
        let (Some(sp), Some(ep)) = (sp, ep) else {
            return ActionOutcome::Fail(format!(
                "drag 缺少起止坐标参数（收到: {}）",
                format_args(args)
            ));
        };
        let (x1, y1) = loc(app, cfg, sp, w, h, model_w, model_h);
        let (x2, y2) = loc(app, cfg, ep, w, h, model_w, model_h);
        let guard = crate::dock::precede_action(app, &[(x1, y1), (x2, y2)]).await;
        input::drag(x1, y1, x2, y2, cancel);
        crate::dock::finish_action(app, guard).await;
        return ActionOutcome::Ok(format!("拖拽 ({},{}) -> ({},{})", x1, y1, x2, y2));
    }

    if matches!(act.as_str(), "hotkey" | "hot_key" | "key") {
        let keys = hotkey_tokens(args);
        if keys.is_empty() {
            return ActionOutcome::Fail(format!(
                "hotkey 缺少按键参数（收到: {}）",
                format_args(args)
            ));
        }
        crate::dock::ensure_not_our_foreground(app);
        return match input::press_hotkey(&keys) {
            Ok(()) => ActionOutcome::Ok(format!("快捷键 {}", keys.join("+"))),
            Err(e) => ActionOutcome::Fail(format!("执行出错: {}", e)),
        };
    }

    if matches!(act.as_str(), "type" | "write" | "input" | "paste") {
        let content = string_arg(args, &["content", "text", "value", "input", "message"])
            .filter(|s| !s.is_empty())
            .or_else(|| paste_text.map(|s| s.to_string()))
            .unwrap_or_default();
        if content.is_empty() {
            return ActionOutcome::Fail(format!(
                "type 缺少内容参数（收到: {}）",
                format_args(args)
            ));
        }
        crate::dock::ensure_not_our_foreground(app);
        return match input::paste_text(&content) {
            Ok(()) => ActionOutcome::Ok(format!("输入 \"{}\"", content)),
            Err(e) => ActionOutcome::Fail(format!("执行出错: {}", e)),
        };
    }

    if act == "scroll" {
        let direction = args
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("down")
            .to_lowercase();
        let mag = parse_scroll_magnitude(args);
        let pt_xy = pt.map(|p| loc(app, cfg, p, w, h, model_w, model_h));
        let points: Vec<(i32, i32)> = match pt_xy {
            Some((x, y)) => vec![(x, y)],
            None => input::cursor_pos().into_iter().collect(),
        };
        let guard = crate::dock::precede_action(app, &points).await;
        input::scroll(pt_xy, &direction, mag);
        crate::dock::finish_action(app, guard).await;
        return ActionOutcome::Ok(format!("滚动 {} {} 格", direction, mag));
    }

    ActionOutcome::Fail(format!("未知动作 {}（不在动作空间内）", act))
}

// ── 点击自动化主循环 ──────────────────────────────────

pub async fn run_click(
    app: AppHandle,
    cfg: Config,
    handle: Arc<RunHandle>,
    instruction: String,
) -> RunOutcome {
    let (_paste_task, paste_text) = parse_instruction(&instruction);
    emit_log(&app, &format!("[目标] {}", instruction));
    let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let logs_dir = cfg.base_dir.join("logs");
    let photos_dir = cfg.base_dir.join("photos");
    let run_dir = photos_dir.join(format!("run_{}", timestamp));
    if let Err(e) = fs::create_dir_all(&logs_dir) {
        let msg = format!("创建日志目录失败：{}", e);
        emit_log(&app, &format!("[错误] {}", msg));
        crate::state::emit_exec_error(&app, 0, &msg);
        return RunOutcome::Error;
    }
    if let Err(e) = fs::create_dir_all(&run_dir) {
        let msg = format!("创建截图目录失败：{}", e);
        emit_log(&app, &format!("[错误] {}", msg));
        crate::state::emit_exec_error(&app, 0, &msg);
        return RunOutcome::Error;
    }
    let log_path = logs_dir.join(format!("log_{}.txt", timestamp));
    match File::create(&log_path) {
        Ok(f) => {
            if let Some(state) = app.try_state::<AppState>() {
                *state.log_sink.lock().unwrap() = Some(Arc::new(LogSink {
                    file: Mutex::new(f),
                }));
            }
        }
        Err(e) => {
            let msg = format!("创建日志文件失败：{}", e);
            emit_log(&app, &format!("[错误] {}", msg));
            crate::state::emit_exec_error(&app, 0, &msg);
            return RunOutcome::Error;
        }
    }

    let (sw, sh) = screen::screen_size();
    emit_log(&app, "=".repeat(56).as_str());
    emit_log(&app, &format!("时间: {}", timestamp));
    emit_log(&app, &format!("目标: {}", instruction));
    emit_log(
        &app,
        &format!(
            "模型: {}    端点: {}",
            cfg.model,
            crate::config::mask_url(&cfg.api_base)
        ),
    );
    emit_log(
        &app,
        &format!(
            "配置: CALL_STYLE={}  COORD_NORM={}  IMG_SCALE={}  IMG_QUALITY={}  HISTORY_IMG_MODE={}  KEEP_THINK={}  ENABLE_THINKING={}  ENABLE_THINKING_FIELD={}  REASONING_EFFORT={}  PASS_REASONING={}  MAX_TOKENS={}  TEMPERATURE={}  MAX_STEPS={}  API_WAIT_MAX={}  API_TIMEOUT(首token)={}",
            cfg.call_style.as_str(),
            cfg.coord_norm.as_str(),
            fmt_scale(cfg.img_scale),
            cfg.img_quality,
            cfg.history_img_mode.as_str(),
            if cfg.keep_think { "on" } else { "off" },
            cfg.enable_thinking_display(),
            cfg.enable_thinking_field,
            cfg.reasoning_effort_display(),
            cfg.pass_reasoning.as_str(),
            cfg.max_tokens,
            cfg.temperature_display(),
            cfg.max_steps,
            cfg.wait_max,
            cfg.api_timeout
        ),
    );
    emit_log(&app, &format!("屏幕: {}x{}", sw, sh));
    emit_log(&app, "=".repeat(56).as_str());

    let run_t0 = Instant::now();
    let mut stats = Stats::default();
    let mut history: Vec<HistoryEntry> = Vec::new();
    let mut feedback: Option<String> = None;
    let mut pending_wait_notice: Option<String> = None;
    let mut use_tools = cfg.call_style == CallStyle::Tools;

    let outcome = 'run: {
        let http = match api::build_http_client(&cfg) {
            Ok(c) => c,
            Err(e) => {
                emit_log(&app, &format!("[错误] {}", e));
                crate::state::emit_exec_error(&app, 0, &e);
                break 'run RunOutcome::Error;
            }
        };

        'steps: for step in 1..=cfg.max_steps {
            if handle.cancel.is_cancelled() {
                break 'run RunOutcome::Stopped;
            }
            let mut step_attempt = 0u32;
            'retry: loop {
                step_attempt += 1;
                if handle.cancel.is_cancelled() {
                    break 'run RunOutcome::Stopped;
                }
                // 若当前处于暂停状态，先等待继续；恢复后重新截取最新屏幕。
                if !wait_if_paused(&app, &handle).await {
                    break 'run RunOutcome::Stopped;
                }
                if step_attempt == 1 {
                    emit_log(
                        &app,
                        &format!(
                            "--- [{}] 第 {} 步 ---",
                            Local::now().format("%H:%M:%S"),
                            step
                        ),
                    );
                } else {
                    emit_log(
                        &app,
                        &format!(
                            "--- [{}] 第 {} 步（暂停后重新观察） ---",
                            Local::now().format("%H:%M:%S"),
                            step
                        ),
                    );
                }
                crate::state::emit_exec_step(&app, step as u32);

                let shot = match screen::capture_screen() {
                    Ok(s) => Arc::new(s),
                    Err(e) => {
                        let msg = format!("截图失败：{}", e);
                        emit_log(&app, &format!("[错误] {}", msg));
                        crate::state::emit_exec_error(&app, step as u32, &msg);
                        break 'run RunOutcome::Error;
                    }
                };
                let (w_u, h_u) = shot.dimensions();
                let (w, h) = (w_u as i32, h_u as i32);

                let step_rel = format!("step{}.jpg", step);
                let step_path = run_dir.join(&step_rel);
                let (b64, mw, mh, bytes_len) =
                    match screen::to_model_image(&shot, &cfg, Some(&step_path), None, None) {
                        Ok(v) => v,
                        Err(e) => {
                            let msg = format!("截图编码失败：{}", e);
                            emit_log(&app, &format!("[错误] {}", msg));
                            crate::state::emit_exec_error(&app, step as u32, &msg);
                            break 'run RunOutcome::Error;
                        }
                    };
                let data_url = screen::data_url_from_b64(&b64);
                emit_preview(
                    &app,
                    &step_path.display().to_string(),
                    &data_url,
                    &format!("第 {} 步", step),
                );
                let img_kb = bytes_len as f64 / 1024.0;
                emit_log(
                    &app,
                    &format!(
                        "[截图] 屏幕 {}x{} → 发送 {}x{} JPEG q{} ({:.0}KB) → {}",
                        w_u, h_u, mw, mh, cfg.img_quality, img_kb, step_rel
                    ),
                );

                // 文字：首步带任务指令，之后用短句；反馈只进当前请求、不进历史
                let base_text = if step == 1 {
                    user_text(&instruction)
                } else {
                    CONTINUE_TEXT.to_string()
                };
                let mut step_text = base_text.clone();
                if let Some(fb) = &feedback {
                    step_text.push_str("\n\n");
                    step_text.push_str(fb);
                    emit_log(&app, "[反馈注入] 已把上一步失败告知模型");
                    emit_log(&app, &format!("反馈注入: {}", fb));
                }
                // 暂停恢复后的第一次模型请求：明确告诉模型用户暂停过且可能操作过电脑。
                // 这条提示只进入当前请求，不写入历史消息；恢复后的新截图保证模型基于最新画面重新判断。
                if handle.take_resume_notice() {
                    step_text.push_str("\n\n");
                    step_text.push_str(RESUME_NOTICE);
                    emit_log(
                    &app,
                    "[反馈注入] 已告知模型：刚才用户暂停过且可能操作过电脑，请基于最新截图重新观察",
                );
                }
                append_voice_injections(&app, &mut step_text, &handle, &mut pending_wait_notice);
                if let Some(hint) = screenshot_size_hint(&cfg, mw, mh) {
                    step_text.push_str("\n\n");
                    step_text.push_str(&hint);
                }
                let user_msg = json!({
                    "role": "user",
                    "content": [
                        {"type": "text", "text": step_text},
                        {"type": "image_url", "image_url": {"url": data_url}}
                    ]
                });
                let pass_reasoning = cfg.should_pass_reasoning(use_tools);
                let (hist_msgs, n_aged) =
                    match build_history_messages(&mut history, &cfg, pass_reasoning, use_tools) {
                        Ok(v) => v,
                        Err(e) => {
                            let msg = format!("历史消息编码失败：{}", e);
                            emit_log(&app, &format!("[错误] {}", msg));
                            crate::state::emit_exec_error(&app, step as u32, &msg);
                            break 'run RunOutcome::Error;
                        }
                    };
                let all_tools = api::build_tools(&cfg, mw, mh);
                let sys_prompt = if use_tools {
                    system_prompt_tools(&cfg, mw, mh)
                } else {
                    system_prompt_text(&cfg, mw, mh)
                };
                let mut messages: Vec<Value> = Vec::with_capacity(hist_msgs.len() + 2);
                messages.push(json!({"role": "system", "content": sys_prompt}));
                messages.extend(hist_msgs.iter().cloned());
                messages.push(user_msg.clone());
                let mut req_log = format!(
                    "[请求] 消息 {} 条（system 1 + 历史 {} + user 1",
                    messages.len(),
                    hist_msgs.len()
                );
                if n_aged > 0 {
                    req_log.push_str(&format!("，历史降质图 {} 张", n_aged));
                }
                if use_tools {
                    req_log.push_str(&format!("，tools {} 个", all_tools.len()));
                }
                req_log.push('）');
                emit_log(&app, &req_log);

                let label = format!("步骤{}", step);
                emit_log(
                    &app,
                    &format!(
                        "[API] {} 请求 {} (首token超时 {}s) ...",
                        label, cfg.model, cfg.api_timeout
                    ),
                );
                let mut on_delta = |kind: &str, delta: &str| {
                    crate::state::emit_exec_delta(&app, step as u32, kind, delta);
                };
                // 请求使用当前阶段中断 token：暂停与强制停止都会中断在途流式请求。
                let interrupt = handle.interrupt_token();
                let call_res = api::call_model_streaming(
                    &http,
                    &cfg,
                    &messages,
                    if use_tools {
                        Some(all_tools.as_slice())
                    } else {
                        None
                    },
                    &interrupt,
                    &mut on_delta,
                )
                .await;

                let reply = match call_res {
                    Ok(r) => r,
                    Err(ApiError::Cancelled) => {
                        if handle.cancel.is_cancelled() {
                            break 'run RunOutcome::Stopped;
                        }
                        if !wait_after_pause_interrupt(&app, &handle).await {
                            break 'run RunOutcome::Stopped;
                        }
                        continue 'retry;
                    }
                    Err(ApiError::Other(e)) if use_tools && looks_like_tools_error(&e) => {
                        use_tools = false;
                        emit_log(&app, "[降级] 端点不支持 tools 参数，改用文本协议重试");
                        emit_log(
                            &app,
                            &format!("[降级] tools 请求被拒（{}），本轮起改用文本协议", e),
                        );
                        let (hist2, _) =
                            match build_history_messages(&mut history, &cfg, false, false) {
                                Ok(v) => v,
                                Err(e2) => {
                                    let msg = format!("历史消息编码失败：{}", e2);
                                    emit_log(&app, &format!("[错误] {}", msg));
                                    crate::state::emit_exec_error(&app, step as u32, &msg);
                                    break 'run RunOutcome::Error;
                                }
                            };
                        messages = vec![
                            json!({"role": "system", "content": system_prompt_text(&cfg, mw, mh)}),
                        ];
                        messages.extend(hist2);
                        messages.push(user_msg.clone());
                        emit_log(
                            &app,
                            &format!(
                                "[API] {} 请求 {} (首token超时 {}s) ...",
                                label, cfg.model, cfg.api_timeout
                            ),
                        );
                        match api::call_model_streaming(
                            &http,
                            &cfg,
                            &messages,
                            None,
                            &interrupt,
                            &mut on_delta,
                        )
                        .await
                        {
                            Ok(r) => r,
                            Err(ApiError::Cancelled) => {
                                if handle.cancel.is_cancelled() {
                                    break 'run RunOutcome::Stopped;
                                }
                                if !wait_after_pause_interrupt(&app, &handle).await {
                                    break 'run RunOutcome::Stopped;
                                }
                                continue 'retry;
                            }
                            Err(ApiError::Other(e2)) => {
                                emit_log(&app, &format!("[错误] 模型请求失败：{}", e2));
                                emit_log(&app, &format!("[API失败] {}", e2));
                                crate::state::emit_exec_error(
                                    &app,
                                    step as u32,
                                    &format!("模型请求失败：{}", e2),
                                );
                                if !sleep_cancel_secs(2, &handle.cancel).await {
                                    break 'run RunOutcome::Stopped;
                                }
                                continue 'steps;
                            }
                        }
                    }
                    Err(ApiError::Other(e)) => {
                        emit_log(&app, &format!("[错误] 模型请求失败：{}", e));
                        emit_log(&app, &format!("[API失败] {}", e));
                        crate::state::emit_exec_error(
                            &app,
                            step as u32,
                            &format!("模型请求失败：{}", e),
                        );
                        if !sleep_cancel_secs(2, &handle.cancel).await {
                            break 'run RunOutcome::Stopped;
                        }
                        continue 'steps;
                    }
                };

                // 响应刚到达时若已进入暂停，不执行本步动作；继续后重新截图并重新请求本步。
                if handle.is_paused() {
                    if !wait_after_pause_interrupt(&app, &handle).await {
                        break 'run RunOutcome::Stopped;
                    }
                    continue 'retry;
                }

                let ft = match reply.first_token_secs {
                    Some(t) => format!("（首token {:.1}s）", t),
                    None => String::new(),
                };
                emit_log(
                    &app,
                    &format!("[API] {} 响应耗时 {:.1}s{}", label, reply.cost_secs, ft),
                );
                stats.api_calls += 1;
                stats.api_time += reply.cost_secs;
                if let Some(u) = &reply.usage {
                    if let Some(t) = u.total {
                        stats.tokens += t;
                    }
                }
                emit_log(
                    &app,
                    &format!(
                        "[API] 耗时 {:.1}s  tokens: {}",
                        reply.cost_secs,
                        reply
                            .usage
                            .as_ref()
                            .map(|u| u.to_log_string())
                            .unwrap_or_else(|| "端点未返回用量".to_string())
                    ),
                );
                stats.elapsed = run_t0.elapsed().as_secs_f64();
                emit_stats(&app, &stats);

                let reasoning = reply.reasoning.trim().to_string();
                if !reasoning.is_empty() {
                    emit_log(&app, &format!("[思维链]\n<<<\n{}\n>>>", reasoning));
                }
                let text = reply.content.trim().to_string();

                if !reply.tool_calls.is_empty() {
                    // 标准 Function Calling 流程：执行全部 tool_calls，
                    // 下一步请求回传 assistant(tool_calls) + 每个 tool_call_id 的 role=tool 结果。
                    let thought = thought_from_text(&text);
                    let mut tc_log = String::new();
                    for tc in &reply.tool_calls {
                        tc_log.push_str(&format!(
                            "\n[tool_call] {}({})",
                            tc.name.trim().to_lowercase(),
                            tc.arguments.trim()
                        ));
                    }
                    emit_log(&app, &format!("[模型原文]\n<<<\n{}{}\n>>>", text, tc_log));
                    if reply.tool_calls.len() > 1 {
                        emit_log(
                            &app,
                            &format!(
                                "[提示] 模型返回 {} 个工具调用，将按顺序全部执行",
                                reply.tool_calls.len()
                            ),
                        );
                    }
                    log_thought(&app, &thought, &reasoning);
                    crate::state::emit_exec_reply(&app, step as u32, &reasoning, &thought);
                    for (i, tc) in reply.tool_calls.iter().enumerate() {
                        crate::state::emit_exec_tool_call(
                            &app,
                            step as u32,
                            i,
                            &tc.name.trim().to_lowercase(),
                            tc.arguments.trim(),
                        );
                    }

                    let mut used_ids: Vec<String> = Vec::new();
                    let mut hist_calls: Vec<HistoryToolCall> = Vec::new();
                    for (i, tc) in reply.tool_calls.iter().enumerate() {
                        // 每个动作执行前检查暂停：暂停后重新观察最新屏幕，不执行暂停前未开始的动作。
                        if handle.is_paused() {
                            if !wait_after_pause_interrupt(&app, &handle).await {
                                break 'run RunOutcome::Stopped;
                            }
                            if hist_calls.is_empty() {
                                continue 'retry;
                            }
                            // 本步已有动作真实执行过：把这些结果纳入历史，下一步在最新截图上继续（不重复已执行动作）。
                            push_tool_step_history(
                                &mut history,
                                &base_text,
                                &shot,
                                &b64,
                                &text,
                                &reasoning,
                                hist_calls,
                            );
                            feedback = None;
                            continue 'steps;
                        }
                        let mut tc_id = tc.id.trim().to_string();
                        if tc_id.is_empty() || used_ids.contains(&tc_id) {
                            let mut n = i;
                            loop {
                                tc_id = format!("call_{}_{}", step, n);
                                if !used_ids.contains(&tc_id) {
                                    break;
                                }
                                n += 1;
                            }
                        }
                        used_ids.push(tc_id.clone());

                        let name = tc.name.trim().to_string();
                        let act_lower = canonical_action(&name);
                        let raw_args = tc.arguments.trim().to_string();
                        let stored_args = normalize_tool_arguments(&raw_args);
                        let args = parse_tool_args(&raw_args);
                        emit_log(
                            &app,
                            &format!("[解析] 动作={}  参数={}", act_lower, format_args(&args)),
                        );

                        if matches!(act_lower.as_str(), "finished" | "finish" | "done") {
                            crate::state::emit_exec_tool_result(
                                &app,
                                step as u32,
                                i,
                                true,
                                "任务完成",
                            );
                            let msg = if thought.is_empty() {
                                "任务完成".to_string()
                            } else {
                                thought.clone()
                            };
                            emit_log(&app, &format!("[完成] {}", msg));
                            break 'run RunOutcome::Finished;
                        }
                        if act_lower == "call_user" {
                            crate::state::emit_exec_tool_result(
                                &app,
                                step as u32,
                                i,
                                true,
                                "请求人工介入",
                            );
                            let msg = if thought.is_empty() {
                                "模型请求用户介入".to_string()
                            } else {
                                thought.clone()
                            };
                            emit_log(&app, &format!("[需人工] {}", msg));
                            break 'run RunOutcome::NeedUser;
                        }

                        if act_lower == "wait" {
                            let sec = parse_wait_sec(&args, cfg.wait_max);
                            emit_log(&app, &format!("[等待] {}秒", sec));
                            let wait_token = handle.interrupt_token();
                            let wait_started = Instant::now();
                            let wait_res = sleep_cancel_secs_voice(sec, &wait_token, &handle).await;
                            if wait_res != WaitOutcome::Completed {
                                if handle.cancel.is_cancelled() {
                                    crate::state::emit_exec_tool_result(
                                        &app,
                                        step as u32,
                                        i,
                                        false,
                                        "已停止",
                                    );
                                    break 'run RunOutcome::Stopped;
                                }
                                if wait_res == WaitOutcome::VoiceInterrupted && !handle.is_paused()
                                {
                                    let elapsed = wait_started.elapsed().as_secs_f64();
                                    let remaining = wait_remaining_secs(sec, elapsed);
                                    emit_log(
                                        &app,
                                        &format!(
                                            "[等待] 被用户语音打断（原定 {} 秒，还剩约 {:.1} 秒）",
                                            sec, remaining
                                        ),
                                    );
                                    pending_wait_notice = Some(wait_interrupt_notice(sec, elapsed));
                                    crate::state::emit_exec_tool_result(
                                        &app,
                                        step as u32,
                                        i,
                                        false,
                                        &format!("被用户语音打断，还剩约 {:.1} 秒", remaining),
                                    );
                                    hist_calls.push(HistoryToolCall {
                                        id: tc_id,
                                        name,
                                        arguments: stored_args,
                                        result: format!(
                                            "INTERRUPTED_BY_USER_VOICE: 等待被用户语音打断，原定 {} 秒，打断时还剩约 {:.1} 秒",
                                            sec, remaining
                                        ),
                                    });
                                    push_tool_step_history(
                                        &mut history,
                                        &base_text,
                                        &shot,
                                        &b64,
                                        &text,
                                        &reasoning,
                                        hist_calls,
                                    );
                                    feedback = None;
                                    continue 'steps;
                                }
                                // 暂停打断了等待：不把等待记为已完成，恢复后重新观察当前屏幕。
                                if !wait_after_pause_interrupt(&app, &handle).await {
                                    break 'run RunOutcome::Stopped;
                                }
                                if hist_calls.is_empty() {
                                    feedback = None;
                                    continue 'retry;
                                }
                                push_tool_step_history(
                                    &mut history,
                                    &base_text,
                                    &shot,
                                    &b64,
                                    &text,
                                    &reasoning,
                                    hist_calls,
                                );
                                feedback = None;
                                continue 'steps;
                            }
                            feedback = None;
                            crate::state::emit_exec_tool_result(
                                &app,
                                step as u32,
                                i,
                                true,
                                &format!("已等待 {} 秒", sec),
                            );
                            hist_calls.push(HistoryToolCall {
                                id: tc_id,
                                name,
                                arguments: stored_args,
                                result: format!("OK: waited {}s", sec),
                            });
                            continue;
                        }

                        if handle.cancel.is_cancelled() {
                            crate::state::emit_exec_tool_result(
                                &app,
                                step as u32,
                                i,
                                false,
                                "已停止",
                            );
                            break 'run RunOutcome::Stopped;
                        }
                        let action_res = execute_action(
                            &app,
                            &cfg,
                            &act_lower,
                            &args,
                            w,
                            h,
                            mw as i32,
                            mh as i32,
                            paste_text.as_deref(),
                            &handle.cancel,
                        )
                        .await;
                        if handle.cancel.is_cancelled() {
                            crate::state::emit_exec_tool_result(
                                &app,
                                step as u32,
                                i,
                                false,
                                "已停止",
                            );
                            break 'run RunOutcome::Stopped;
                        }
                        let result_text = match action_res {
                            ActionOutcome::Failsafe => {
                                crate::state::emit_exec_tool_result(
                                    &app,
                                    step as u32,
                                    i,
                                    false,
                                    "触发急停",
                                );
                                trigger_stop(&app, "鼠标在屏幕左上角");
                                break 'run RunOutcome::Stopped;
                            }
                            ActionOutcome::Ok(desc) => {
                                stats.steps += 1;
                                emit_log(&app, &format!("[执行] 成功 - {}", desc));
                                crate::state::emit_exec_tool_result(
                                    &app,
                                    step as u32,
                                    i,
                                    true,
                                    &desc,
                                );
                                feedback = None;
                                format!("OK: {}", desc)
                            }
                            ActionOutcome::Fail(desc) => {
                                stats.steps += 1;
                                emit_log(&app, &format!("[执行] 失败 - {}", desc));
                                crate::state::emit_exec_tool_result(
                                    &app,
                                    step as u32,
                                    i,
                                    false,
                                    &desc,
                                );
                                feedback = Some(format!(
                                "[System feedback] The last action {} failed: {}. Do not repeat it; re-observe the screenshot and choose a different action.",
                                act_lower, desc
                            ));
                                format!("ERROR: {}", desc)
                            }
                        };
                        hist_calls.push(HistoryToolCall {
                            id: tc_id,
                            name,
                            arguments: stored_args,
                            result: result_text,
                        });
                        // 动作执行期间被暂停：已经发生的动作记入历史，继续后在最新截图上重新观察（下一步会带暂停提示）。
                        if handle.is_paused() {
                            if !wait_after_pause_interrupt(&app, &handle).await {
                                break 'run RunOutcome::Stopped;
                            }
                            push_tool_step_history(
                                &mut history,
                                &base_text,
                                &shot,
                                &b64,
                                &text,
                                &reasoning,
                                hist_calls,
                            );
                            feedback = None;
                            continue 'steps;
                        }
                    }

                    push_tool_step_history(
                        &mut history,
                        &base_text,
                        &shot,
                        &b64,
                        &text,
                        &reasoning,
                        hist_calls,
                    );
                    stats.elapsed = run_t0.elapsed().as_secs_f64();
                    emit_stats(&app, &stats);
                    if !handle.is_paused() {
                        screen::wait_settle(&app, &handle.cancel).await;
                    }
                    if handle.cancel.is_cancelled() {
                        break 'run RunOutcome::Stopped;
                    }
                    continue 'steps;
                }

                emit_log(&app, &format!("[模型原文]\n<<<\n{}\n>>>", text));
                let (thought, act, args) = parse_model_output(&text);
                let act_display = act.clone().unwrap_or_else(|| "None".to_string());
                emit_log(
                    &app,
                    &format!("[解析] 动作={}  参数={}", act_display, format_args(&args)),
                );
                log_thought(&app, &thought, &reasoning);
                let display_thought = if thought.is_empty() {
                    thought_from_text(&text)
                } else {
                    thought.clone()
                };
                crate::state::emit_exec_reply(&app, step as u32, &reasoning, &display_thought);
                let act_lower = act.clone().unwrap_or_default();
                if act.is_some() {
                    crate::state::emit_exec_tool_call(
                        &app,
                        step as u32,
                        0,
                        &act_lower,
                        &format_args(&args),
                    );
                }

                let mut hist_text = text.clone();
                if !use_tools
                    && cfg.keep_think
                    && !reasoning.is_empty()
                    && !hist_text.contains("<think>")
                {
                    hist_text = format!("<think>{}</think>\n{}", reasoning, hist_text);
                }
                let stored = if cfg.keep_think {
                    hist_text
                } else {
                    strip_think(&hist_text)
                };

                if matches!(act_lower.as_str(), "finished" | "finish" | "done") {
                    crate::state::emit_exec_tool_result(&app, step as u32, 0, true, "任务完成");
                    let msg = if thought.is_empty() {
                        "任务完成".to_string()
                    } else {
                        thought.clone()
                    };
                    emit_log(&app, &format!("[完成] {}", msg));
                    break 'run RunOutcome::Finished;
                }
                if act_lower == "call_user" {
                    crate::state::emit_exec_tool_result(&app, step as u32, 0, true, "请求人工介入");
                    let msg = if thought.is_empty() {
                        "模型请求用户介入".to_string()
                    } else {
                        thought.clone()
                    };
                    emit_log(&app, &format!("[需人工] {}", msg));
                    break 'run RunOutcome::NeedUser;
                }

                if act.is_none() || act_lower == "wait" {
                    if handle.is_paused() {
                        if !wait_after_pause_interrupt(&app, &handle).await {
                            break 'run RunOutcome::Stopped;
                        }
                        continue 'retry;
                    }
                    let mut next_feedback: Option<String> = None;
                    let (sec, failed_parse) = if act.is_none() {
                        let fb = if use_tools {
                            "[System feedback] You called no tool. Call exactly one tool, e.g. click(point={'x': 500, 'y': 500}).".to_string()
                        } else {
                            "[System feedback] No valid action found in your last reply. Output exactly one action from the action space:\nThought: ...\nAction: click(point='<point>960 540</point>')".to_string()
                        };
                        next_feedback = Some(fb);
                        emit_log(&app, "已注入格式纠正反馈");
                        (UNKNOWN_WAIT, true)
                    } else {
                        (parse_wait_sec(&args, cfg.wait_max), false)
                    };
                    let suffix = if failed_parse {
                        "（模型未输出有效动作）"
                    } else {
                        ""
                    };
                    emit_log(&app, &format!("[等待] {}秒{}", sec, suffix));
                    if failed_parse {
                        crate::state::emit_exec_error(
                            &app,
                            step as u32,
                            "未解析到有效动作，已要求模型重试",
                        );
                    }
                    let wait_token = handle.interrupt_token();
                    let wait_started = Instant::now();
                    let wait_res = sleep_cancel_secs_voice(sec, &wait_token, &handle).await;
                    if wait_res != WaitOutcome::Completed {
                        if handle.cancel.is_cancelled() {
                            if act.is_some() {
                                crate::state::emit_exec_tool_result(
                                    &app,
                                    step as u32,
                                    0,
                                    false,
                                    "已停止",
                                );
                            }
                            break 'run RunOutcome::Stopped;
                        }
                        if wait_res == WaitOutcome::VoiceInterrupted && !handle.is_paused() {
                            let elapsed = wait_started.elapsed().as_secs_f64();
                            let remaining = wait_remaining_secs(sec, elapsed);
                            emit_log(
                                &app,
                                &format!(
                                    "[等待] 被用户语音打断（原定 {} 秒，还剩约 {:.1} 秒）",
                                    sec, remaining
                                ),
                            );
                            pending_wait_notice = Some(wait_interrupt_notice(sec, elapsed));
                            if act.is_some() {
                                crate::state::emit_exec_tool_result(
                                    &app,
                                    step as u32,
                                    0,
                                    false,
                                    &format!("被用户语音打断，还剩约 {:.1} 秒", remaining),
                                );
                            }
                            if failed_parse {
                                feedback = next_feedback;
                                continue 'retry;
                            }
                            // 保留本步任务上下文，下一步请求会附上打断说明与语音指令。
                            history.push(HistoryEntry::User {
                                text: base_text,
                                shot: shot.clone(),
                                b64: Some(b64.clone()),
                                b64_aged: None,
                            });
                            history.push(HistoryEntry::Assistant {
                                text: stored,
                                reasoning: reasoning.clone(),
                                tool_calls: None,
                            });
                            feedback = None;
                            continue 'steps;
                        }
                        // 暂停打断等待：不把本次等待写入历史，恢复后重新截图并重试本步。
                        if !wait_after_pause_interrupt(&app, &handle).await {
                            break 'run RunOutcome::Stopped;
                        }
                        continue 'retry;
                    }
                    history.push(HistoryEntry::User {
                        text: base_text,
                        shot: shot.clone(),
                        b64: Some(b64.clone()),
                        b64_aged: None,
                    });
                    history.push(HistoryEntry::Assistant {
                        text: stored,
                        reasoning: reasoning.clone(),
                        tool_calls: None,
                    });
                    feedback = if failed_parse { next_feedback } else { None };
                    if act.is_some() {
                        crate::state::emit_exec_tool_result(
                            &app,
                            step as u32,
                            0,
                            true,
                            &format!("已等待 {} 秒", sec),
                        );
                    }
                    continue 'steps;
                }

                // 执行真实动作前若已暂停：不记历史、不执行动作，恢复后重新截图并重试本步。
                if handle.is_paused() {
                    if !wait_after_pause_interrupt(&app, &handle).await {
                        break 'run RunOutcome::Stopped;
                    }
                    continue 'retry;
                }
                history.push(HistoryEntry::User {
                    text: base_text,
                    shot: shot.clone(),
                    b64: Some(b64.clone()),
                    b64_aged: None,
                });
                history.push(HistoryEntry::Assistant {
                    text: stored,
                    reasoning: reasoning.clone(),
                    tool_calls: None,
                });

                if handle.cancel.is_cancelled() {
                    crate::state::emit_exec_tool_result(&app, step as u32, 0, false, "已停止");
                    break 'run RunOutcome::Stopped;
                }
                let action_res = execute_action(
                    &app,
                    &cfg,
                    &act_lower,
                    &args,
                    w,
                    h,
                    mw as i32,
                    mh as i32,
                    paste_text.as_deref(),
                    &handle.cancel,
                )
                .await;
                if handle.cancel.is_cancelled() {
                    crate::state::emit_exec_tool_result(&app, step as u32, 0, false, "已停止");
                    break 'run RunOutcome::Stopped;
                }
                match action_res {
                    ActionOutcome::Failsafe => {
                        crate::state::emit_exec_tool_result(
                            &app,
                            step as u32,
                            0,
                            false,
                            "触发急停",
                        );
                        trigger_stop(&app, "鼠标在屏幕左上角");
                        break 'run RunOutcome::Stopped;
                    }
                    ActionOutcome::Ok(desc) => {
                        stats.steps += 1;
                        emit_log(&app, &format!("[执行] 成功 - {}", desc));
                        crate::state::emit_exec_tool_result(&app, step as u32, 0, true, &desc);
                        feedback = None;
                    }
                    ActionOutcome::Fail(desc) => {
                        stats.steps += 1;
                        emit_log(&app, &format!("[执行] 失败 - {}", desc));
                        crate::state::emit_exec_tool_result(&app, step as u32, 0, false, &desc);
                        feedback = Some(format!(
                        "[System feedback] The last action {} failed: {}. Do not repeat it; re-observe the screenshot and choose a different action.",
                        act_lower, desc
                    ));
                    }
                }
                stats.elapsed = run_t0.elapsed().as_secs_f64();
                emit_stats(&app, &stats);
                if handle.is_paused() {
                    if !wait_after_pause_interrupt(&app, &handle).await {
                        break 'run RunOutcome::Stopped;
                    }
                }
                if !handle.is_paused() {
                    screen::wait_settle(&app, &handle.cancel).await;
                }
                if handle.cancel.is_cancelled() {
                    break 'run RunOutcome::Stopped;
                }
                continue 'steps;
            } // 'retry
        } // 'steps
        if handle.cancel.is_cancelled() {
            RunOutcome::Stopped
        } else {
            emit_log(&app, &format!("已达到最大步数 {}，停止", cfg.max_steps));
            RunOutcome::MaxSteps
        }
    };

    let total_elapsed = run_t0.elapsed().as_secs_f64();
    stats.elapsed = total_elapsed;
    emit_log(&app, "=".repeat(56).as_str());
    emit_log(
        &app,
        &format!(
            "运行统计: 动作 {} 次 | API 调用 {} 次 | tokens {} | API 累计 {:.1}s | 总耗时 {:.1}s",
            stats.steps, stats.api_calls, stats.tokens, stats.api_time, total_elapsed
        ),
    );
    emit_stats(&app, &stats);
    emit_log(&app, &format!("[日志] {}", log_path.display()));
    emit_log(&app, &format!("[图片] {}", run_dir.display()));
    outcome
}

// ── 界面分析 ──────────────────────────────────────────

pub async fn run_analyze(
    app: AppHandle,
    cfg: Config,
    handle: Arc<RunHandle>,
    question: Option<String>,
) -> (RunOutcome, Option<String>) {
    emit_log(&app, "[分析] 截取当前屏幕并分析界面 ...");
    let shot = match screen::capture_screen() {
        Ok(s) => s,
        Err(e) => {
            emit_log(&app, &format!("[错误] 截图失败：{}", e));
            return (RunOutcome::Error, None);
        }
    };
    let (w_u, h_u) = shot.dimensions();
    let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let photos_dir = cfg.base_dir.join("photos");
    if let Err(e) = fs::create_dir_all(&photos_dir) {
        emit_log(&app, &format!("[错误] 创建截图目录失败：{}", e));
        return (RunOutcome::Error, None);
    }
    let view_path = photos_dir.join(format!("ai_view_analyze_{}.jpg", timestamp));
    let (b64, mw, mh, bytes_len) =
        match screen::to_model_image(&shot, &cfg, Some(&view_path), None, None) {
            Ok(v) => v,
            Err(e) => {
                emit_log(&app, &format!("[错误] 截图编码失败：{}", e));
                return (RunOutcome::Error, None);
            }
        };
    let view_path_str = view_path.display().to_string();
    let data_url = screen::data_url_from_b64(&b64);
    emit_preview(&app, &view_path_str, &data_url, "界面分析");
    emit_log(
        &app,
        &format!(
            "[截图] 屏幕 {}x{} → 发送 {}x{} JPEG q{} ({:.0}KB) → {}",
            w_u,
            h_u,
            mw,
            mh,
            cfg.img_quality,
            bytes_len as f64 / 1024.0,
            view_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("ai_view_analyze.jpg")
        ),
    );

    let prompt = question
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty())
        .unwrap_or_else(|| DEFAULT_ANALYZE_PROMPT.to_string());
    let messages = vec![json!({
        "role": "user",
        "content": [
            {"type": "text", "text": prompt},
            {"type": "image_url", "image_url": {"url": data_url}}
        ]
    })];

    let http = match api::build_http_client(&cfg) {
        Ok(c) => c,
        Err(e) => {
            emit_log(&app, &format!("[错误] {}", e));
            return (RunOutcome::Error, None);
        }
    };
    emit_log(
        &app,
        &format!(
            "[API] 分析 请求 {} (首token超时 {}s) ...",
            cfg.model, cfg.api_timeout
        ),
    );
    match api::call_model(&http, &cfg, &messages, None, &handle.cancel).await {
        Ok(reply) => {
            let ft = match reply.first_token_secs {
                Some(t) => format!("（首token {:.1}s）", t),
                None => String::new(),
            };
            emit_log(
                &app,
                &format!("[API] 分析 响应耗时 {:.1}s{}", reply.cost_secs, ft),
            );
            emit_log(
                &app,
                &format!(
                    "[API] 耗时 {:.1}s  tokens: {}",
                    reply.cost_secs,
                    reply
                        .usage
                        .as_ref()
                        .map(|u| u.to_log_string())
                        .unwrap_or_else(|| "端点未返回用量".to_string())
                ),
            );
            let description = reply.content.trim().to_string();
            emit_log(&app, &format!("截图路径：{}", view_path_str));
            emit_log(&app, &format!("模型描述：{}", description));
            let _ = app.emit(
                "analyze-result",
                json!({"text": description, "path": view_path_str}),
            );
            (RunOutcome::Finished, Some(description))
        }
        Err(ApiError::Cancelled) => (RunOutcome::Stopped, None),
        Err(ApiError::Other(e)) => {
            emit_log(&app, &format!("[错误] 模型请求失败：{}", e));
            emit_log(&app, &format!("[API失败] {}", e));
            (RunOutcome::Error, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cfg() -> Config {
        Config {
            base_dir: std::path::PathBuf::from("."),
            api_base: "http://localhost/v1".into(),
            model: "m".into(),
            api_key: "k".into(),
            api_timeout: 15,
            max_steps: 15,
            wait_max: 5,
            img_scale: 1.0,
            img_quality: 90,
            coord_norm: crate::config::CoordNorm::Pixel,
            history_img_mode: HistoryImgMode::Full,
            keep_think: false,
            is_deepseek: true,
            is_opencode_go: false,
            opencode_session: "s".into(),
            enable_thinking: None,
            enable_thinking_field: "thinking".into(),
            reasoning_effort: None,
            pass_reasoning: crate::config::PassReasoning::Auto,
            max_tokens: 8192,
            temperature: None,
            call_style: CallStyle::Tools,
            history_img_max: 6,
        }
    }

    fn sample_tool_history() -> Vec<HistoryEntry> {
        vec![HistoryEntry::Assistant {
            text: "I will click".into(),
            reasoning: "need click".into(),
            tool_calls: Some(vec![
                HistoryToolCall {
                    id: "call_1".into(),
                    name: "click".into(),
                    arguments: r#"{"point":{"x":1,"y":2}}"#.into(),
                    result: "OK: 点击 (1,2)".into(),
                },
                HistoryToolCall {
                    id: "call_2".into(),
                    name: "wait".into(),
                    arguments: "{}".into(),
                    result: "OK: waited 1s".into(),
                },
            ]),
        }]
    }

    #[test]
    fn pixel_prompt_reports_exact_model_image_size() {
        let mut cfg = test_cfg();
        cfg.img_scale = 0.8;
        let sys = system_prompt_tools(&cfg, 1536, 864);
        assert!(sys.contains("1536x864"));
        assert!(sys.contains("0..=1535"));
        let hint = screenshot_size_hint(&cfg, 1536, 864).unwrap();
        assert!(hint.contains("1536x864"));
        cfg.coord_norm = crate::config::CoordNorm::Norm1000;
        assert!(screenshot_size_hint(&cfg, 1536, 864).is_none());
        assert!(!system_prompt_tools(&cfg, 1536, 864).contains("1536x864"));
    }

    #[test]
    fn history_uses_standard_tool_call_messages() {
        let cfg = test_cfg();
        let mut history = sample_tool_history();
        let (msgs, _) = build_history_messages(&mut history, &cfg, true, true).unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["role"], "assistant");
        assert_eq!(msgs[0]["content"], "I will click");
        assert_eq!(msgs[0]["reasoning_content"], "need click");
        let tcs = msgs[0]["tool_calls"].as_array().unwrap();
        assert_eq!(tcs.len(), 2);
        assert_eq!(tcs[0]["id"], "call_1");
        assert_eq!(tcs[0]["type"], "function");
        assert_eq!(tcs[0]["function"]["name"], "click");
        assert_eq!(
            tcs[0]["function"]["arguments"],
            r#"{"point":{"x":1,"y":2}}"#
        );
        assert_eq!(msgs[1]["role"], "tool");
        assert_eq!(msgs[1]["tool_call_id"], "call_1");
        assert_eq!(msgs[1]["content"], "OK: 点击 (1,2)");
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "call_2");
        assert_eq!(msgs[2]["content"], "OK: waited 1s");
    }

    #[test]
    fn history_falls_back_to_text_protocol() {
        let cfg = test_cfg();
        let mut history = sample_tool_history();
        let (msgs, _) = build_history_messages(&mut history, &cfg, false, false).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["role"], "assistant");
        assert!(msgs[0].get("tool_calls").is_none());
        assert_eq!(
            msgs[0]["content"],
            "Thought: I will click\nAction: click({\"point\":{\"x\":1,\"y\":2}})"
        );
    }

    #[test]
    fn wait_interrupt_notice_reports_remaining_seconds() {
        let notice = wait_interrupt_notice(10, 2.5);
        assert!(notice.contains("原定等待 10 秒"));
        assert!(notice.contains("已等待约 2.5 秒"));
        assert!(notice.contains("还剩约 7.5 秒"));
        assert!((wait_remaining_secs(10, 12.0) - 0.0).abs() < 1e-9);
        let n2 = wait_interrupt_notice(5, 0.2);
        assert!(n2.contains("还剩约 4.8 秒"));
    }

    #[tokio::test]
    async fn wait_wakes_on_voice_directive() {
        let handle = Arc::new(RunHandle::new(true));
        let cancel = CancellationToken::new();
        let h = handle.clone();
        let feeder = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            assert!(h.push_voice_directive("点击保存"));
        });
        let started = Instant::now();
        let outcome = sleep_cancel_secs_voice(5, &cancel, &handle).await;
        assert_eq!(outcome, WaitOutcome::VoiceInterrupted);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(handle.take_voice_directives(), vec!["点击保存".to_string()]);
        feeder.await.unwrap();
    }

    #[test]
    fn wait_sec_parsing() {
        let mut args = Map::new();
        assert_eq!(parse_wait_sec(&args, 10), 10);
        args.insert("wait_sec".into(), json!(3));
        assert_eq!(parse_wait_sec(&args, 10), 3);
        args.insert("wait_sec".into(), json!(99));
        assert_eq!(parse_wait_sec(&args, 10), 10);
        args.insert("wait_sec".into(), json!(0));
        assert_eq!(parse_wait_sec(&args, 10), 10);
        args.insert("wait_sec".into(), json!("2.9"));
        assert_eq!(parse_wait_sec(&args, 10), 2);
        args.insert("wait_sec".into(), json!("abc"));
        assert_eq!(parse_wait_sec(&args, 10), 10);
    }

    #[test]
    fn action_argument_aliases_support_computer_use_models() {
        let mut args = Map::new();
        args.insert("amount".to_string(), Value::String("3".to_string()));
        assert_eq!(parse_scroll_magnitude(&args), 3);
        let mut args = Map::new();
        args.insert("steps".to_string(), json!(-7));
        assert_eq!(parse_scroll_magnitude(&args), 7);
        let mut args = Map::new();
        args.insert("keys".to_string(), serde_json::json!(["ctrl", "c"]));
        assert_eq!(
            hotkey_tokens(&args),
            vec!["ctrl".to_string(), "c".to_string()]
        );
        let mut args = Map::new();
        args.insert(
            "key".to_string(),
            Value::String("Control + Shift + Esc".to_string()),
        );
        assert_eq!(
            hotkey_tokens(&args),
            vec![
                "Control".to_string(),
                "Shift".to_string(),
                "Esc".to_string()
            ]
        );
    }

    #[test]
    fn scroll_magnitude_clamped() {
        let mut args = Map::new();
        assert_eq!(parse_scroll_magnitude(&args), 5);
        args.insert("magnitude".into(), json!(0));
        assert_eq!(parse_scroll_magnitude(&args), 5);
        args.insert("magnitude".into(), json!(100));
        assert_eq!(parse_scroll_magnitude(&args), 20);
        args.insert("magnitude".into(), json!("3"));
        assert_eq!(parse_scroll_magnitude(&args), 3);
    }
}
