mod agent;
mod api;
mod apps;
mod config;
mod cursor;
mod dock;
mod input;
mod parse;
mod providers;
mod screen;
mod state;
mod voice;
#[cfg(target_os = "linux")]
mod x11;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

use config::ConfigSummary;
use providers::{ProviderInput, ProviderStore, ProvidersView, RuntimeSettings, VoiceSettings};
use state::{emit_log, emit_preview, emit_state, AppState, PauseMode, RunOutcome};

#[tauri::command]
fn get_config_summary(state: State<'_, AppState>) -> ConfigSummary {
    state.config_summary()
}

#[tauri::command]
fn get_providers(state: State<'_, AppState>) -> ProvidersView {
    state.store.lock().unwrap().view()
}

#[tauri::command]
fn select_model(
    state: State<'_, AppState>,
    provider: String,
    model: String,
) -> Result<ConfigSummary, String> {
    {
        let mut store = state.store.lock().unwrap();
        store.select(&provider, &model)?;
    }
    Ok(state.config_summary())
}

#[tauri::command]
fn save_provider(
    state: State<'_, AppState>,
    provider: ProviderInput,
) -> Result<ProvidersView, String> {
    let mut store = state.store.lock().unwrap();
    store.save_provider(provider)?;
    Ok(store.view())
}

#[tauri::command]
fn delete_provider(state: State<'_, AppState>, id: String) -> Result<ProvidersView, String> {
    let mut store = state.store.lock().unwrap();
    store.delete_provider(&id)?;
    Ok(store.view())
}

#[tauri::command]
fn save_runtime(
    state: State<'_, AppState>,
    runtime: RuntimeSettings,
) -> Result<ProvidersView, String> {
    let mut store = state.store.lock().unwrap();
    store.save_runtime(runtime)?;
    Ok(store.view())
}

#[tauri::command]
fn reload_config(state: State<'_, AppState>) -> ProvidersView {
    let mut store = state.store.lock().unwrap();
    *store = ProviderStore::load(&state.base_dir);
    store.view()
}

#[tauri::command]
fn save_voice_settings(
    state: State<'_, AppState>,
    voice: VoiceSettings,
) -> Result<ProvidersView, String> {
    let mut store = state.store.lock().unwrap();
    store.save_voice_settings(voice)?;
    Ok(store.view())
}

#[tauri::command]
fn start_voice(
    app: AppHandle,
    state: State<'_, AppState>,
    voice_state: State<'_, voice::VoiceState>,
) -> Result<(), String> {
    let cfg = {
        let store = state.store.lock().unwrap();
        store.voice_runtime()?
    };
    voice::start(app, cfg, &voice_state)
}

#[tauri::command]
fn stop_voice(app: AppHandle, voice_state: State<'_, voice::VoiceState>) {
    voice::stop(&app, &voice_state);
}

#[tauri::command]
fn get_voice_status(voice_state: State<'_, voice::VoiceState>) -> bool {
    voice_state.is_active()
}

/// 从供应商的 OpenAI 兼容 `/models` 端点获取可用模型名列表。
/// 编辑已有提供商且密钥留空时沿用本机已保存的密钥；密钥只在后端使用，不会返回前端或写入日志。
#[tauri::command]
async fn fetch_models(
    state: State<'_, AppState>,
    api_base: String,
    api_key: Option<String>,
    provider_id: Option<String>,
    clear_api_key: Option<bool>,
) -> Result<Vec<String>, String> {
    let typed_key = api_key.unwrap_or_default().trim().to_string();
    let key = if !typed_key.is_empty() {
        typed_key
    } else if !clear_api_key.unwrap_or(false) {
        let id = provider_id.unwrap_or_default();
        let store = state.store.lock().unwrap();
        store.api_key_for(&id).unwrap_or_default()
    } else {
        String::new()
    };
    if key.trim().is_empty() {
        return Err("请先填写 API 密钥（编辑已有提供商时可留空沿用已保存密钥）".to_string());
    }
    let is_opencode_go = config::is_opencode_go_base(&api_base);
    api::fetch_models(&api_base, &key, is_opencode_go).await
}

#[tauri::command]
async fn start_task(
    app: AppHandle,
    state: State<'_, AppState>,
    instruction: String,
) -> Result<(), String> {
    let cfg = state.current_config()?;
    let instruction = instruction.trim().to_string();
    if instruction.is_empty() {
        return Err("请输入任务指令".to_string());
    }
    let handle = state::begin_run(state.inner(), true)?;
    handle.set_task_instruction(&instruction);
    emit_state(&app, "running", "task", &instruction);
    // AI 操作电脑期间：系统鼠标指针切换为应用同款蓝色鼠标指针图标。
    cursor::set_ai_cursor(true);
    // 界面不最小化，只在开始时把前台焦点让给之前被操作的应用（如记事本）。
    dock::yield_focus(&app);
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let _cursor_guard = cursor::AiCursorGuard;
        let outcome = if handle.cancel.is_cancelled() {
            RunOutcome::Stopped
        } else {
            agent::run_click(app2.clone(), cfg, handle.clone(), instruction).await
        };
        state::cleanup_run(&app2, &handle);
        dock::restore_auto_side(&app2);
        emit_state(&app2, outcome.as_str(), "task", "");
    });
    Ok(())
}

#[tauri::command]
async fn analyze(
    app: AppHandle,
    state: State<'_, AppState>,
    question: Option<String>,
) -> Result<(), String> {
    let cfg = state.current_config()?;
    let handle = state::begin_run(state.inner(), false)?;
    emit_state(
        &app,
        "running",
        "analyze",
        question.as_deref().unwrap_or(""),
    );
    // 本程序截图会自动排除软件自己的窗口，无需最小化即可截到干净屏幕。
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let (outcome, _text) = if handle.cancel.is_cancelled() {
            (RunOutcome::Stopped, None)
        } else {
            agent::run_analyze(app2.clone(), cfg, handle.clone(), question).await
        };
        state::cleanup_run(&app2, &handle);
        emit_state(&app2, outcome.as_str(), "analyze", "");
    });
    Ok(())
}

#[tauri::command]
fn stop_task(app: AppHandle) {
    state::trigger_stop(&app, "手动停止");
}

#[tauri::command]
fn pause_task(app: AppHandle) -> bool {
    state::trigger_pause(&app, PauseMode::Manual, "点击暂停按钮")
}

#[tauri::command]
fn resume_task(app: AppHandle) -> bool {
    state::trigger_resume(&app, "用户点击继续")
}

#[tauri::command]
async fn take_screenshot(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<screen::SavedScreenshot, String> {
    let cfg = state.current_config()?;
    let res = tokio::task::spawn_blocking(move || screen::capture_single(&cfg))
        .await
        .map_err(|e| format!("截图任务失败：{}", e))?;
    let out = res?;
    emit_log(&app, &format!("[截图] 已保存 {}", out.path));
    emit_preview(&app, &out.path, &out.data_url, "截图");
    Ok(out)
}

fn start_global_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        let mut prev_ctrl_c = false;
        let mut prev_corner = false;
        let mut last_cursor = input::cursor_pos();
        let mut prev_mouse_busy = false;
        let mut was_paused = false;
        let mut auto_pause_pos: Option<(i32, i32)> = None;
        let mut auto_last_move = Instant::now();
        let mut auto_countdown_start: Option<Instant> = None;
        let mut auto_countdown_shown = 0u32;
        loop {
            std::thread::sleep(Duration::from_millis(30));
            // 记录非本程序的前台窗口，供任务开始/键盘动作前归还焦点。
            dock::track_foreground();
            // 界面永远不应最小化：被系统快捷键等最小化时立即恢复。
            dock::guard_not_minimized(&app);
            // 主屏分辨率/工作区变化（切分辨率、缩放、远程桌面改变大小）时修正 HUD 窗口。
            dock::sync_display_work_area(&app);
            let combo = input::ctrl_c_down();
            if combo
                && !prev_ctrl_c
                && !input::INPUT_BUSY.load(Ordering::SeqCst)
                && state::is_run_active(&app)
            {
                state::trigger_stop(&app, "Ctrl+C");
            }
            prev_ctrl_c = combo;

            // FAILSAFE：运行中鼠标甩到屏幕左上角立即中止
            let corner = input::failsafe_hit();
            if corner && !prev_corner && state::is_run_active(&app) {
                state::trigger_stop(&app, "鼠标在屏幕左上角");
            }
            prev_corner = corner;

            let cur = input::cursor_pos();
            if let Some((x, y)) = cur {
                let near = dock::pointer_in_reveal_zone(&app, x, y);
                dock::update_pointer_near_top(&app, near);
            }

            // 仅任务执行参与“用户移动鼠标 → 自动暂停 → 静止 2 秒 + 倒计时 3 秒 → 自动继续”。
            let Some(handle) = state::active_run_handle(&app).filter(|h| h.allow_pause) else {
                last_cursor = cur;
                prev_mouse_busy = false;
                was_paused = false;
                auto_pause_pos = None;
                auto_countdown_start = None;
                auto_countdown_shown = 0;
                continue;
            };
            if handle.aborted.load(Ordering::SeqCst) {
                last_cursor = cur;
                prev_mouse_busy = false;
                was_paused = false;
                auto_pause_pos = None;
                auto_countdown_start = None;
                auto_countdown_shown = 0;
                continue;
            }
            let paused = handle.is_paused();
            let mode = handle.pause_mode();

            if !paused {
                // 刚恢复/刚开始：跳过一拍，避免点击“继续”时鼠标在按钮上移动被误判成再次暂停。
                if was_paused {
                    was_paused = false;
                    prev_mouse_busy = input::mouse_input_busy();
                    last_cursor = cur;
                    auto_pause_pos = None;
                    auto_countdown_start = None;
                    auto_countdown_shown = 0;
                    continue;
                }
                auto_pause_pos = None;
                auto_countdown_start = None;
                auto_countdown_shown = 0;
                if input::mouse_input_busy() {
                    last_cursor = cur;
                    prev_mouse_busy = true;
                } else if prev_mouse_busy {
                    prev_mouse_busy = false;
                    last_cursor = cur;
                } else if let (Some(c), Some(prev)) = (cur, last_cursor) {
                    if c != prev {
                        last_cursor = cur;
                        auto_pause_pos = Some(c);
                        auto_last_move = Instant::now();
                        if state::trigger_pause(&app, PauseMode::Auto, "检测到用户移动鼠标")
                        {
                            was_paused = true;
                        }
                    }
                }
                continue;
            }

            was_paused = true;
            prev_mouse_busy = false;
            last_cursor = cur;
            if mode != PauseMode::Auto {
                // 手动暂停：不自动继续，不启动倒计时；等用户点击继续按钮。
                auto_pause_pos = None;
                auto_countdown_start = None;
                auto_countdown_shown = 0;
                continue;
            }

            if auto_pause_pos.is_none() {
                auto_pause_pos = cur;
            }
            let (Some(c), Some(prev)) = (cur, auto_pause_pos) else {
                continue;
            };
            if c != prev {
                // 暂停期间用户又动了鼠标：重置“静止 2 秒”计时；若正在倒计时则取消倒计时回到等待阶段。
                auto_pause_pos = Some(c);
                auto_last_move = Instant::now();
                if auto_countdown_start.take().is_some() {
                    auto_countdown_shown = 0;
                    state::emit_pause_state(
                        &app,
                        true,
                        "auto",
                        "waiting",
                        None,
                        "检测到鼠标移动，重新等待鼠标静止",
                    );
                }
            } else if let Some(start) = auto_countdown_start {
                let elapsed_ms = start.elapsed().as_millis();
                if elapsed_ms >= 3000 {
                    auto_countdown_start = None;
                    auto_countdown_shown = 0;
                    state::trigger_resume(&app, "鼠标静止超过 5 秒（等待 2 秒 + 倒计时 3 秒）");
                } else {
                    let remaining = 3 - (elapsed_ms / 1000) as u32;
                    if remaining != auto_countdown_shown {
                        auto_countdown_shown = remaining;
                        state::emit_pause_state(
                            &app,
                            true,
                            "auto",
                            "countdown",
                            Some(remaining),
                            "鼠标保持静止，倒计时结束后自动继续",
                        );
                    }
                }
            } else if auto_last_move.elapsed() >= Duration::from_millis(2000) {
                auto_countdown_start = Some(Instant::now());
                auto_countdown_shown = 3;
                state::emit_pause_state(
                    &app,
                    true,
                    "auto",
                    "countdown",
                    Some(3),
                    "鼠标保持静止，倒计时结束后自动继续",
                );
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    screen::init_dpi_awareness();
    tauri::Builder::default()
        .setup(|app| {
            // 清理可能残留的自定义系统光标，恢复用户原来的光标方案。
            cursor::restore_system_cursors();
            let base_dir = config::find_base_dir();
            let store = ProviderStore::load(&base_dir);
            app.manage(AppState::new(store, base_dir));
            app.manage(dock::DockState::default());
            app.manage(voice::VoiceState::default());

            // 无边框半透明分区 HUD：铺满主屏工作区，仅可见分区接收鼠标，启动隐藏后再显示避免闪位。
            dock::init_main_window(app.handle());
            // 语音字幕独立为点击穿透的小浮层窗口：主窗口受 SetWindowRgn 裁剪无法显示非点击区域。
            dock::init_voice_overlay(app.handle());

            let app_handle = app.handle().clone();
            start_global_watcher(app_handle.clone());

            // 调试模式控制台 Ctrl+C（全局物理键盘 Ctrl+C 由 watcher 负责）
            tauri::async_runtime::spawn(async move {
                loop {
                    if tokio::signal::ctrl_c().await.is_err() {
                        break;
                    }
                    state::trigger_stop(&app_handle, "Ctrl+C");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config_summary,
            get_providers,
            select_model,
            save_provider,
            delete_provider,
            save_runtime,
            reload_config,
            save_voice_settings,
            start_voice,
            stop_voice,
            get_voice_status,
            fetch_models,
            start_task,
            analyze,
            stop_task,
            pause_task,
            resume_task,
            take_screenshot,
            dock::get_dock_info,
            dock::get_pointer_near_top,
            dock::sync_hud_regions,
            dock::set_hud_compact,
            dock::set_hud_interactive,
            dock::set_voice_overlay,
            dock::close_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running QSai Desktop Automation");
}
