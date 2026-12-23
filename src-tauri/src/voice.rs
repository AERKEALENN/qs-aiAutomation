//! 语音实时操作：麦克风采集 → 能量 VAD 分段 → DeepSeek ASR →（可选）独立判定 AI →
//! 有效指令插入执行任务 AI（空闲时交给前端启动任务）。
//!
//! DeepSeek ASR 不支持流式，因此本模块在说话过程中按固定间隔把当前整段语音上传获取
//! 增量转写用于实时字幕；停顿结束后再上传完整一段做最终转写并交给判定 AI
//! （关闭判定 AI 时直接采用转写文本）。

use crate::api::{self, ApiError};
use crate::providers::VoiceRuntimeConfig;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const TARGET_RATE: u32 = 16_000;
const FRAME_MS: u32 = 30;
const SILENCE_END_MS: u32 = 700;
const MIN_SPEECH_MS: u32 = 240;
const MAX_UTTERANCE_SECS: f64 = 20.0;
const PREROLL_FRAMES: usize = 12;
const PARTIAL_MIN_SECS: f64 = 1.4;
const PARTIAL_INTERVAL_SECS: f64 = 2.4;

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub struct VoiceState {
    inner: Mutex<Option<VoiceSession>>,
}

struct VoiceSession {
    id: u64,
    cancel: CancellationToken,
}

impl VoiceState {
    pub fn is_active(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }
}

/// 启动语音监听线程。配置校验与密钥解析在调用前完成；密钥只保留在后端内存。
pub fn start(app: AppHandle, cfg: VoiceRuntimeConfig, state: &VoiceState) -> Result<(), String> {
    {
        let guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return Ok(());
        }
    }
    let id = NEXT_SESSION_ID.fetch_add(1, Ordering::SeqCst);
    let cancel = CancellationToken::new();
    {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(VoiceSession {
            id,
            cancel: cancel.clone(),
        });
    }
    let info = match &cfg.judge {
        Some(_) => format!(
            "[语音] 已开启实时语音监听（识别：DeepSeek ASR / {}；判定 AI：{} / {}）",
            cfg.asr_provider_name, cfg.judge_provider_name, cfg.judge_model
        ),
        None => format!(
            "[语音] 已开启实时语音监听（识别：DeepSeek ASR / {}；判定 AI：已关闭，直接采用转写文本）",
            cfg.asr_provider_name
        ),
    };
    let app2 = app.clone();
    let cancel2 = cancel.clone();
    let spawn = std::thread::Builder::new()
        .name("qsai-voice".to_string())
        .spawn(move || {
            let res = run_worker(app2.clone(), cfg, cancel2.clone());
            if let Err(e) = res {
                if !cancel2.is_cancelled() {
                    emit_log_safe(&app2, &format!("[语音] 错误：{}", e));
                    emit_voice_state(&app2, true, "error", "", &e, None);
                }
            }
            if finish_session(&app2, id) {
                emit_log_safe(&app2, "[语音] 监听已停止");
                emit_voice_state(&app2, false, "off", "", "", None);
            }
        });
    if let Err(e) = spawn {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().map(|s| s.id) == Some(id) {
            *guard = None;
        }
        return Err(format!("启动语音线程失败：{}", e));
    }
    crate::state::emit_log(&app, &info);
    emit_voice_state(&app, true, "idle", "", "", None);
    Ok(())
}

/// 关闭语音监听；取消在途请求并停止麦克风采集线程。
pub fn stop(app: &AppHandle, state: &VoiceState) {
    let session = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(session) = session {
        session.cancel.cancel();
        crate::state::emit_log(app, "[语音] 已关闭实时语音监听");
        emit_voice_state(app, false, "off", "", "", None);
    }
}

fn finish_session(app: &AppHandle, id: u64) -> bool {
    if let Some(state) = app.try_state::<VoiceState>() {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().map(|s| s.id) == Some(id) {
            *guard = None;
            return true;
        }
    }
    false
}

fn emit_log_safe(app: &AppHandle, line: &str) {
    crate::state::emit_log(app, line);
}

pub fn emit_voice_state(
    app: &AppHandle,
    active: bool,
    phase: &str,
    text: &str,
    detail: &str,
    accepted: Option<bool>,
) {
    let _ = app.emit(
        "voice-state",
        json!({
            "active": active,
            "phase": phase,
            "text": text,
            "detail": detail,
            "accepted": accepted
        }),
    );
}

// ── 音频采集与重采样 ──────────────────────────────────

fn build_input_stream(tx: mpsc::UnboundedSender<Vec<f32>>) -> Result<(cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let mut devices: Vec<cpal::Device> = Vec::new();
    if let Some(dev) = host.default_input_device() {
        devices.push(dev);
    }
    if let Ok(list) = host.input_devices() {
        for dev in list {
            devices.push(dev);
        }
    }
    if devices.is_empty() {
        return Err("未找到可用的麦克风输入设备".to_string());
    }
    let mut last_err = "读取麦克风默认配置失败".to_string();
    for device in devices {
        let supported = match device.default_input_config() {
            Ok(c) => c,
            Err(e) => {
                last_err = format!("读取麦克风默认配置失败：{}", e);
                continue;
            }
        };
        let sample_rate = supported.sample_rate();
        if sample_rate == 0 {
            last_err = "麦克风采样率无效".to_string();
            continue;
        }
        let channels = supported.channels() as usize;
        if channels == 0 {
            last_err = "麦克风声道数无效".to_string();
            continue;
        }
        let format = supported.sample_format();
        let stream_config: cpal::StreamConfig = supported.into();
        let err_fn = |err: cpal::Error| {
            eprintln!("[语音] 麦克风流错误：{}", err);
        };
        let stream_res: Result<cpal::Stream, cpal::Error> = match format {
            SampleFormat::F32 => {
                build_typed::<f32>(&device, &stream_config, channels, tx.clone(), err_fn)
            }
            SampleFormat::I16 => {
                build_typed::<i16>(&device, &stream_config, channels, tx.clone(), err_fn)
            }
            SampleFormat::I32 => {
                build_typed::<i32>(&device, &stream_config, channels, tx.clone(), err_fn)
            }
            SampleFormat::I8 => {
                build_typed::<i8>(&device, &stream_config, channels, tx.clone(), err_fn)
            }
            SampleFormat::U16 => {
                build_typed::<u16>(&device, &stream_config, channels, tx.clone(), err_fn)
            }
            SampleFormat::U8 => {
                build_typed::<u8>(&device, &stream_config, channels, tx.clone(), err_fn)
            }
            other => {
                last_err = format!("不支持的麦克风采样格式：{:?}", other);
                continue;
            }
        };
        let stream = match stream_res {
            Ok(s) => s,
            Err(e) => {
                last_err = format!("创建麦克风输入流失败：{}", e);
                continue;
            }
        };
        if let Err(e) = stream.play() {
            last_err = format!("启动麦克风采集失败：{}", e);
            continue;
        }
        return Ok((stream, sample_rate));
    }
    Err(last_err)
}

fn build_typed<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    tx: mpsc::UnboundedSender<Vec<f32>>,
    err_fn: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + 'static,
    f32: FromSample<T>,
{
    device.build_input_stream(
        config.clone(),
        move |data: &[T], _: &_| {
            if data.is_empty() {
                return;
            }
            let mut mono = Vec::with_capacity(data.len() / channels);
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|&s| f32::from_sample(s)).sum();
                mono.push(sum / channels as f32);
            }
            let _ = tx.send(mono);
        },
        err_fn,
        None,
    )
}

/// 线性插值重采样到 16kHz（单声道 f32）。
fn resample_linear(samples: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if samples.is_empty() || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return samples.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((samples.len() as f64) / ratio).floor() as usize;
    if out_len == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(out_len);
    let last = samples.len() - 1;
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = samples[idx.min(last)];
        let b = samples[(idx + 1).min(last)];
        out.push(a + (b - a) * frac);
    }
    out
}

fn encode_wav_pcm16(samples_16k: &[f32]) -> Vec<u8> {
    let data_len = samples_16k.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&TARGET_RATE.to_le_bytes());
    out.extend_from_slice(&(TARGET_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for &s in samples_16k {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn wav_from_samples(samples: &[f32], src_rate: u32) -> Vec<u8> {
    let pcm = resample_linear(samples, src_rate, TARGET_RATE);
    encode_wav_pcm16(&pcm)
}

// ── 能量 VAD 分段 ─────────────────────────────────────

#[derive(Debug)]
enum VadEvent {
    SpeechStarted,
    SpeechEnded { samples: Vec<f32>, speech_ms: u32 },
}

struct Vad {
    sample_rate: u32,
    frame_len: usize,
    pending: Vec<f32>,
    noise_floor: f32,
    noise_init: bool,
    warmup_left: u32,
    warmup_peak: f32,
    preroll: VecDeque<Vec<f32>>,
    active: bool,
    utterance: Vec<f32>,
    loud_streak: u32,
    speech_ms: u32,
    silence_ms: u32,
}

fn rms_db(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return -80.0;
    }
    let mean = frame.iter().map(|&s| s * s).sum::<f32>() / frame.len() as f32;
    (10.0 * (mean + 1e-12).log10()).clamp(-80.0, 0.0)
}

impl Vad {
    fn new(sample_rate: u32) -> Self {
        let frame_len = ((sample_rate as u64 * FRAME_MS as u64) / 1000).max(1) as usize;
        Vad {
            sample_rate,
            frame_len,
            pending: Vec::with_capacity(frame_len * 2),
            noise_floor: -55.0,
            noise_init: false,
            warmup_left: 10,
            warmup_peak: -80.0,
            preroll: VecDeque::with_capacity(PREROLL_FRAMES + 1),
            active: false,
            utterance: Vec::new(),
            loud_streak: 0,
            speech_ms: 0,
            silence_ms: 0,
        }
    }

    /// 环境噪声跟随：安静帧快速跟踪，说话帧只极慢抬升，避免持续噪声一直触发。
    fn update_noise(&mut self, db: f32) {
        if !self.noise_init {
            // 前 300ms 取峰值作为初始环境噪声：避开数字静音帧把阈值压得过低。
            self.warmup_peak = self.warmup_peak.max(db);
            self.warmup_left = self.warmup_left.saturating_sub(1);
            if self.warmup_left == 0 {
                self.noise_floor = self.warmup_peak.max(-55.0).clamp(-80.0, -15.0);
                self.noise_init = true;
            }
            return;
        }
        if db < self.noise_floor + 4.0 {
            self.noise_floor = (0.92 * self.noise_floor + 0.08 * db).clamp(-80.0, -15.0);
        } else {
            self.noise_floor =
                (self.noise_floor + 0.0005 * (db - self.noise_floor)).clamp(-80.0, -15.0);
        }
    }

    fn threshold(&self) -> f32 {
        (self.noise_floor + 9.0).clamp(-45.0, -27.0)
    }

    fn push_samples(&mut self, samples: &[f32]) -> Vec<VadEvent> {
        self.pending.extend_from_slice(samples);
        let mut events = Vec::new();
        while self.pending.len() >= self.frame_len {
            let frame: Vec<f32> = self.pending.drain(..self.frame_len).collect();
            if let Some(ev) = self.process_frame(frame) {
                events.push(ev);
            }
        }
        events
    }

    fn process_frame(&mut self, frame: Vec<f32>) -> Option<VadEvent> {
        let db = rms_db(&frame);
        self.update_noise(db);
        if !self.noise_init {
            return None;
        }
        let threshold = self.threshold();
        if !self.active {
            let loud = db > threshold;
            if loud {
                self.loud_streak = self.loud_streak.saturating_add(1);
            } else {
                self.loud_streak = 0;
            }
            self.preroll.push_back(frame);
            while self.preroll.len() > PREROLL_FRAMES {
                self.preroll.pop_front();
            }
            if self.loud_streak >= 3 {
                self.active = true;
                self.utterance.clear();
                for f in self.preroll.drain(..) {
                    self.utterance.extend_from_slice(&f);
                }
                self.speech_ms = self.loud_streak.saturating_mul(FRAME_MS);
                self.silence_ms = 0;
                self.loud_streak = 0;
                return Some(VadEvent::SpeechStarted);
            }
            return None;
        }

        let speech_like = db > threshold - 3.0;
        if speech_like {
            self.speech_ms = self.speech_ms.saturating_add(FRAME_MS);
            self.silence_ms = 0;
        } else {
            self.silence_ms = self.silence_ms.saturating_add(FRAME_MS);
        }
        self.utterance.extend_from_slice(&frame);
        let duration_ms = (self.utterance.len() as f64 * 1000.0 / self.sample_rate as f64) as u32;
        let end_by_silence = self.silence_ms >= SILENCE_END_MS;
        let end_by_len = duration_ms >= (MAX_UTTERANCE_SECS * 1000.0) as u32;
        if end_by_silence || end_by_len {
            self.active = false;
            let samples = std::mem::take(&mut self.utterance);
            let speech_ms = self.speech_ms;
            self.speech_ms = 0;
            self.silence_ms = 0;
            self.loud_streak = 0;
            self.preroll.clear();
            return Some(VadEvent::SpeechEnded { samples, speech_ms });
        }
        None
    }
}

// ── 网络任务（ASR / 判定 AI） ─────────────────────────

#[derive(Clone)]
struct NetCtx {
    app: AppHandle,
    cfg: Arc<VoiceRuntimeConfig>,
    http: Option<reqwest::Client>,
    asr_client: reqwest::Client,
    cancel: CancellationToken,
}

struct FinalJob {
    utterance_id: u64,
    samples: Vec<f32>,
    sample_rate: u32,
    partial_text: String,
}

struct PartialResult {
    utterance_id: u64,
    text: Option<String>,
}

const JUDGE_SYSTEM_PROMPT: &str = r#"你是桌面自动化软件的“语音指令筛选器”。用户正在通过实时语音操作电脑，系统会把用户每段话的语音转写交给你判断。
判断规则：
1. 过滤：语气词（嗯、啊、哦、呃、那个、就是说等）、口头禅、重复或无意义音节、语音识别误识别/幻觉、背景闲聊、与电脑操作无关的感叹或噪音、无法理解的片段。
2. 保留：包含明确操作意图、指令、目标、纠正、补充信息、确认、取消、等待或停止等可用于操作电脑的有效内容；中文、英文、中英混杂都保留完整意思。
3. 如果语音是在补充或修正当前任务，请整理成清晰、简洁、可直接执行的指令，保留关键对象、应用名、要输入的文字、数字等。
4. 不要执行任务，不要回答问题；只输出一个 JSON 对象，不要输出 Markdown 代码块或任何额外文字。
JSON 格式：{"useful": true 或 false, "instruction": "整理后的指令（useful=false 时为空字符串）", "reason": "简短原因"}"#;

#[derive(Debug, Clone, PartialEq)]
struct VoiceVerdict {
    useful: bool,
    instruction: String,
    reason: String,
}

// ── 本地语气词过滤（不依赖模型） ──────────────────────
// 语音转写常带“嗯、啊、呃、那个、就是……”等语气词或口头禅。这里用规则自动清理：
// 只清理分句首尾的语气词/口头禅和整段只有语气词的分句，保留命令正文（包括“打开那个文件”里的“那个”）。

const LEADING_FILLER_PHRASES: &[&str] = &[
    "就是那个",
    "怎么说呢",
    "怎么讲呢",
    "你知道吧",
    "你知道吗",
    "就是这个",
    "然后那个",
    "就是说",
    "那个啥",
    "这个啥",
    "怎么说",
    "怎么讲",
    "那什么",
    "你懂吧",
    "然后",
    "其实",
    "反正",
    "那个",
    "这个",
    "就是",
    "对吧",
    "是吧",
];
const TRAILING_FILLER_PHRASES: &[&str] = &[
    "就是那个",
    "怎么说呢",
    "怎么讲呢",
    "你知道吧",
    "你知道吗",
    "你懂吧",
    "那个啥",
    "这个啥",
    "那什么",
    "然后",
    "其实",
    "反正",
    "就是",
    "对吧",
    "是吧",
];
const EXTRA_FILLER_WORDS: &[&str] = &[
    "哈",
    "恩",
    "额",
    "哈哈",
    "哈哈哈",
    "哈哈哈哈",
    "呵呵",
    "嘿嘿",
    "嘻嘻",
    "噗",
    "噗嗤",
    "嗯哼",
    "啊哈",
    "哎呀",
    "哎哟",
    "喔唷",
];

fn is_leading_filler_char(c: char) -> bool {
    matches!(
        c,
        '嗯' | '唔'
            | '呃'
            | '哦'
            | '噢'
            | '喔'
            | '啊'
            | '呀'
            | '哎'
            | '唉'
            | '诶'
            | '嘿'
            | '嘛'
            | '呐'
            | '咯'
            | '喽'
            | '嘞'
            | '咦'
            | '哟'
            | '喂'
            | '哼'
    )
}

fn is_trailing_particle(c: char) -> bool {
    is_leading_filler_char(c) || matches!(c, '吧' | '啦' | '呗' | '呢')
}

fn is_pure_filler_char(c: char) -> bool {
    is_trailing_particle(c) || matches!(c, '哈')
}

fn is_filler_segment(seg: &str) -> bool {
    if seg.is_empty() {
        return true;
    }
    if EXTRA_FILLER_WORDS.contains(&seg) {
        return true;
    }
    if LEADING_FILLER_PHRASES.contains(&seg) || TRAILING_FILLER_PHRASES.contains(&seg) {
        return true;
    }
    seg.chars().all(is_pure_filler_char)
}

fn strip_filler_edges(mut s: &str) -> &str {
    loop {
        let before = s;
        s = s.trim();
        for p in LEADING_FILLER_PHRASES {
            if let Some(rest) = s.strip_prefix(p) {
                s = rest;
                break;
            }
        }
        if let Some(c) = s.chars().next() {
            if is_leading_filler_char(c) {
                s = &s[c.len_utf8()..];
            }
        }
        for p in TRAILING_FILLER_PHRASES {
            if let Some(rest) = s.strip_suffix(p) {
                s = rest;
                break;
            }
        }
        if let Some(c) = s.chars().last() {
            if is_trailing_particle(c) {
                s = &s[..s.len() - c.len_utf8()];
            }
        }
        if s == before {
            break;
        }
    }
    s.trim()
}

fn is_hard_interjection(c: char) -> bool {
    // 几乎只作语气词使用的字，即使夹在句子中间（转写未加标点时）也可以安全删除。
    matches!(
        c,
        '嗯' | '呃' | '唔' | '哦' | '噢' | '喔' | '诶' | '啊' | '呀'
    )
}

fn clean_voice_segment(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || is_filler_segment(s) {
        return None;
    }
    let s = strip_filler_edges(s);
    if s.is_empty() || is_filler_segment(s) {
        return None;
    }
    let s: String = s.chars().filter(|c| !is_hard_interjection(*c)).collect();
    let s = s.trim();
    if s.is_empty() || is_filler_segment(s) {
        return None;
    }
    Some(s.to_string())
}

fn is_clause_separator(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '，' | ','
                | '。'
                | '.'
                | '！'
                | '!'
                | '？'
                | '?'
                | '、'
                | '；'
                | ';'
                | '：'
                | ':'
                | '…'
        )
}

fn choose_separator(pending: &str) -> String {
    if pending.is_empty() {
        return String::new();
    }
    if let Some((idx, p)) = pending.char_indices().find(|(_, c)| !c.is_whitespace()) {
        let after = &pending[idx + p.len_utf8()..];
        if after.chars().any(|c| c.is_whitespace()) {
            format!("{} ", p)
        } else {
            p.to_string()
        }
    } else {
        " ".to_string()
    }
}

fn english_filler_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:uh[\s-]+huh|you\s+know|i\s+mean|um+|uh+|a+h+|hm+|mm+|mhm+)\b")
            .unwrap()
    })
}

/// 自动过滤转写中的语气词、口头禅、停顿词与纯噪声；返回清理后的文本，若没有有效内容则返回空字符串。
fn filter_filler_words(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let en_cleaned = english_filler_regex().replace_all(trimmed, " ");
    let text = en_cleaned.as_ref();

    fn flush_segment(
        raw_seg: &str,
        pending: &mut String,
        out: &mut String,
        have_output: &mut bool,
    ) {
        if raw_seg.is_empty() {
            return;
        }
        if let Some(cleaned) = clean_voice_segment(raw_seg) {
            if *have_output {
                out.push_str(&choose_separator(pending));
            }
            out.push_str(&cleaned);
            *have_output = true;
            pending.clear();
        }
    }

    let mut out = String::new();
    let mut pending = String::new();
    let mut raw_seg = String::new();
    let mut have_output = false;
    for ch in text.chars() {
        if is_clause_separator(ch) {
            if !raw_seg.is_empty() {
                flush_segment(&raw_seg, &mut pending, &mut out, &mut have_output);
                raw_seg.clear();
            }
            pending.push(ch);
        } else {
            raw_seg.push(ch);
        }
    }
    if !raw_seg.is_empty() {
        flush_segment(&raw_seg, &mut pending, &mut out, &mut have_output);
    }
    out.trim().to_string()
}

fn extract_json_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_bool_value(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_lowercase().as_str() {
            "true" | "yes" | "1" | "useful" | "有效" => Some(true),
            "false" | "no" | "0" | "useless" | "无效" => Some(false),
            _ => None,
        },
        Value::Number(n) => n.as_i64().map(|x| x != 0),
        _ => None,
    }
}

fn parse_judge_reply(text: &str) -> Option<VoiceVerdict> {
    let cleaned = text.trim();
    let json_slice = extract_json_object(cleaned).unwrap_or(cleaned);
    let v: Value = serde_json::from_str(json_slice).ok()?;
    let useful_val = v
        .get("useful")
        .or_else(|| v.get("is_useful"))
        .or_else(|| v.get("valid"))
        .or_else(|| v.get("accept"))?;
    let useful = parse_bool_value(useful_val)?;
    let instruction = v
        .get("instruction")
        .or_else(|| v.get("command"))
        .or_else(|| v.get("text"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let reason = v
        .get("reason")
        .or_else(|| v.get("why"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Some(VoiceVerdict {
        useful,
        instruction: if useful { instruction } else { String::new() },
        reason,
    })
}

async fn judge_transcript(
    ctx: &NetCtx,
    transcript: &str,
    task_instruction: &str,
) -> Result<VoiceVerdict, ApiError> {
    let task_desc = if task_instruction.trim().is_empty() {
        "（当前空闲，没有正在执行的任务）"
    } else {
        task_instruction.trim()
    };
    let user = format!(
        "当前任务：{}\n\n用户这段语音的转写：\n「{}」",
        task_desc, transcript
    );
    let messages = vec![
        json!({"role": "system", "content": JUDGE_SYSTEM_PROMPT}),
        json!({"role": "user", "content": user}),
    ];
    let Some(judge_cfg) = ctx.cfg.judge.as_ref() else {
        return Err(ApiError::Other("判定 AI 已关闭".to_string()));
    };
    let Some(http) = ctx.http.as_ref() else {
        return Err(ApiError::Other("判定 AI HTTP 客户端未初始化".to_string()));
    };
    let reply = api::call_model(http, judge_cfg, &messages, None, &ctx.cancel).await?;
    let content = reply.content.trim();
    if content.is_empty() {
        return Err(ApiError::Other("判定 AI 返回了空内容".to_string()));
    }
    parse_judge_reply(content).ok_or_else(|| {
        let brief: String = content.chars().take(200).collect();
        ApiError::Other(format!("无法解析判定 AI 输出：{}", brief))
    })
}

async fn process_final(ctx: &NetCtx, job: FinalJob) {
    let app = &ctx.app;
    let wav = wav_from_samples(&job.samples, job.sample_rate);
    let asr_res = api::transcribe_deepseek(
        &ctx.asr_client,
        &ctx.cfg.asr_url,
        &ctx.cfg.asr_key,
        wav,
        &ctx.cancel,
    )
    .await;
    if ctx.cancel.is_cancelled() {
        return;
    }
    let transcript = match asr_res {
        Ok(t) => t.trim().to_string(),
        Err(ApiError::Cancelled) => return,
        Err(ApiError::Other(e)) => {
            emit_log_safe(app, &format!("[语音] 语音识别失败：{}", e));
            emit_voice_state(app, true, "error", &job.partial_text, &e, None);
            return;
        }
    };
    if transcript.is_empty() {
        emit_log_safe(app, "[语音] 识别结果为空，已过滤");
        emit_voice_state(app, true, "filtered", "", "未识别到有效文字", Some(false));
        return;
    }
    emit_log_safe(app, &format!("[语音] 转写：{}", transcript));

    // 先做本地语气词/口头禅自动过滤：整段只有语气词时直接丢弃，不调用判定 AI；
    // 清理后的文本再交给（可选）判定 AI 或直接作为指令使用。
    let cleaned = filter_filler_words(&transcript);
    if cleaned.is_empty() {
        emit_log_safe(
            app,
            &format!("[语音] 已过滤语气词（无有效内容）：{}", transcript),
        );
        emit_voice_state(
            app,
            true,
            "filtered",
            &transcript,
            "仅语气词或无有效内容",
            Some(false),
        );
        return;
    }
    if cleaned != transcript {
        emit_log_safe(
            app,
            &format!("[语音] 自动过滤语气词：{} → {}", transcript, cleaned),
        );
    }

    let instruction = if ctx.cfg.judge.is_some() {
        emit_voice_state(app, true, "judging", &transcript, "", None);
        let task_instruction = crate::state::active_run_handle(app)
            .filter(|h| h.allow_pause)
            .map(|h| h.task_instruction())
            .unwrap_or_default();
        let verdict = match judge_transcript(ctx, &cleaned, &task_instruction).await {
            Ok(v) => v,
            Err(ApiError::Cancelled) => return,
            Err(ApiError::Other(e)) => {
                emit_log_safe(app, &format!("[语音] 判定 AI 失败：{}", e));
                emit_voice_state(app, true, "error", &transcript, &e, None);
                return;
            }
        };
        if ctx.cancel.is_cancelled() {
            return;
        }
        if !verdict.useful {
            let reason = if verdict.reason.is_empty() {
                "无有效指令".to_string()
            } else {
                verdict.reason
            };
            emit_log_safe(app, &format!("[语音] 已过滤：{}（{}）", transcript, reason));
            emit_voice_state(app, true, "filtered", &transcript, &reason, Some(false));
            return;
        }
        let instruction = if verdict.instruction.trim().is_empty() {
            cleaned.clone()
        } else {
            verdict.instruction.trim().to_string()
        };
        emit_log_safe(app, &format!("[语音] 判定有效：{}", instruction));
        instruction
    } else {
        emit_log_safe(
            app,
            &format!("[语音] 判定 AI 已关闭，直接采用转写：{}", cleaned),
        );
        cleaned.clone()
    };

    if let Some(handle) = crate::state::active_run_handle(app) {
        if !handle.allow_pause {
            let reason = "当前正在分析界面，暂不插入语音指令";
            emit_log_safe(app, &format!("[语音] 已过滤：{}（{}）", transcript, reason));
            emit_voice_state(app, true, "filtered", &transcript, reason, Some(false));
            return;
        }
        if handle.aborted.load(Ordering::SeqCst) {
            return;
        }
        if handle.is_paused() {
            crate::state::trigger_resume(app, "收到语音指令");
        }
        if handle.push_voice_directive(&instruction) {
            emit_log_safe(
                app,
                &format!("[语音注入] 已加入待插入队列：{}", instruction),
            );
            emit_voice_state(app, true, "injected", &transcript, &instruction, Some(true));
        }
        return;
    }

    emit_log_safe(
        app,
        &format!("[语音] 空闲：语音指令将用于启动任务：{}", instruction),
    );
    emit_voice_state(
        app,
        true,
        "idle_start",
        &transcript,
        &instruction,
        Some(true),
    );
    let _ = app.emit(
        "voice-idle-command",
        json!({"instruction": instruction, "transcript": transcript}),
    );
    let _ = job.utterance_id;
}

// ── 主循环与生命周期 ──────────────────────────────────

fn run_worker(
    app: AppHandle,
    cfg: VoiceRuntimeConfig,
    cancel: CancellationToken,
) -> Result<(), String> {
    let (audio_tx, mut audio_rx) = mpsc::unbounded_channel::<Vec<f32>>();
    let (setup_tx, setup_rx) = std::sync::mpsc::sync_channel::<Result<u32, String>>(1);
    let audio_cancel = cancel.clone();
    let audio_thread = std::thread::Builder::new()
        .name("qsai-voice-audio".to_string())
        .spawn(move || match build_input_stream(audio_tx) {
            Ok((stream, sample_rate)) => {
                let _ = setup_tx.send(Ok(sample_rate));
                while !audio_cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(50));
                }
                drop(stream);
            }
            Err(e) => {
                let _ = setup_tx.send(Err(e));
            }
        })
        .map_err(|e| format!("启动麦克风线程失败：{}", e))?;

    let sample_rate = match setup_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            let _ = audio_thread.join();
            return Err(e);
        }
        Err(_) => {
            cancel.cancel();
            let _ = audio_thread.join();
            return Err("打开麦克风超时".to_string());
        }
    };

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("创建语音运行时失败：{}", e))?;
    let res = rt.block_on(run_voice_loop(
        app,
        Arc::new(cfg),
        cancel.clone(),
        &mut audio_rx,
        sample_rate,
    ));
    cancel.cancel();
    drop(rt);
    let _ = audio_thread.join();
    res
}

async fn run_voice_loop(
    app: AppHandle,
    cfg: Arc<VoiceRuntimeConfig>,
    cancel: CancellationToken,
    audio_rx: &mut mpsc::UnboundedReceiver<Vec<f32>>,
    sample_rate: u32,
) -> Result<(), String> {
    let http = match cfg.judge.as_ref() {
        Some(judge) => Some(api::build_http_client(judge)?),
        None => None,
    };
    let asr_client = reqwest::Client::builder()
        .user_agent("QSai-Desktop-Automation/2.0")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| format!("创建语音识别 HTTP 客户端失败：{}", e))?;
    let ctx = NetCtx {
        app: app.clone(),
        cfg: cfg.clone(),
        http,
        asr_client,
        cancel: cancel.clone(),
    };

    let (final_tx, mut final_rx) = mpsc::unbounded_channel::<FinalJob>();
    let final_ctx = ctx.clone();
    let final_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = final_ctx.cancel.cancelled() => break,
                job = final_rx.recv() => {
                    let Some(job) = job else { break; };
                    if final_ctx.cancel.is_cancelled() { break; }
                    process_final(&final_ctx, job).await;
                }
            }
        }
    });

    let (partial_tx, mut partial_rx) = mpsc::unbounded_channel::<PartialResult>();
    let mut vad = Vad::new(sample_rate);
    let mut utterance_id: u64 = 0;
    let mut partial_inflight = false;
    let mut last_partial_secs = 0.0f64;
    let mut partial_text = String::new();

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            maybe_chunk = audio_rx.recv() => {
                let Some(chunk) = maybe_chunk else { break; };
                for ev in vad.push_samples(&chunk) {
                    match ev {
                        VadEvent::SpeechStarted => {
                            utterance_id = utterance_id.wrapping_add(1).max(1);
                            partial_text.clear();
                            last_partial_secs = 0.0;
                            emit_voice_state(&app, true, "speech", "", "", None);
                        }
                        VadEvent::SpeechEnded { samples, speech_ms } => {
                            if speech_ms < MIN_SPEECH_MS || samples.is_empty() {
                                partial_text.clear();
                                emit_voice_state(&app, true, "idle", "", "", None);
                            } else {
                                emit_voice_state(&app, true, "transcribing", &partial_text, "", None);
                                let _ = final_tx.send(FinalJob {
                                    utterance_id,
                                    samples,
                                    sample_rate,
                                    partial_text: partial_text.clone(),
                                });
                                partial_text.clear();
                            }
                        }
                    }
                }
                if vad.active && !partial_inflight {
                    let speech_secs = vad.utterance.len() as f64 / sample_rate as f64;
                    if speech_secs >= PARTIAL_MIN_SECS
                        && speech_secs - last_partial_secs >= PARTIAL_INTERVAL_SECS
                    {
                        let snapshot = vad.utterance.clone();
                        let id = utterance_id;
                        partial_inflight = true;
                        last_partial_secs = speech_secs;
                        let pctx = ctx.clone();
                        let ptx = partial_tx.clone();
                        tokio::spawn(async move {
                            let wav = wav_from_samples(&snapshot, sample_rate);
                            let res = api::transcribe_deepseek(
                                &pctx.asr_client,
                                &pctx.cfg.asr_url,
                                &pctx.cfg.asr_key,
                                wav,
                                &pctx.cancel,
                            )
                            .await;
                            let text = match res {
                                Ok(t) => Some(t),
                                Err(_) => None,
                            };
                            let _ = ptx.send(PartialResult { utterance_id: id, text });
                        });
                    }
                }
            }
            res = partial_rx.recv() => {
                let Some(p) = res else { break; };
                partial_inflight = false;
                if p.utterance_id == utterance_id && vad.active {
                    if let Some(text) = p.text {
                        let text = text.trim().to_string();
                        if !text.is_empty() {
                            partial_text = text;
                            emit_voice_state(&app, true, "speech", &partial_text, "", None);
                        }
                    }
                }
            }
        }
    }

    drop(final_tx);
    drop(partial_tx);
    cancel.cancel();
    let _ = final_task.await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_and_wav_header_are_valid() {
        let src: Vec<f32> = (0..4800).map(|i| (i as f32 / 4800.0) * 0.5).collect();
        let res = resample_linear(&src, 48_000, 16_000);
        assert_eq!(res.len(), 1600);
        let wav = encode_wav_pcm16(&[0.0, 0.5, -0.5]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(wav[24], (16_000u32 & 0xff) as u8);
        assert_eq!(wav[40..44], 6u32.to_le_bytes());
    }

    #[test]
    fn vad_detects_speech_and_ends_after_silence() {
        let rate = 16_000u32;
        let mut vad = Vad::new(rate);
        let silence = vec![0.0f32; (rate as usize * 30) / 1000];
        let speech: Vec<f32> = (0..(rate as usize * 30) / 1000)
            .map(|i| (i as f32 * 0.3).sin() * 0.35)
            .collect();
        // feed 1 second silence to settle noise floor
        let mut events = Vec::new();
        for _ in 0..33 {
            events.extend(vad.push_samples(&silence));
        }
        assert!(events.is_empty());
        assert!(!vad.active);
        for _ in 0..4 {
            events.extend(vad.push_samples(&speech));
        }
        assert!(events.iter().any(|e| matches!(e, VadEvent::SpeechStarted)));
        assert!(vad.active);
        // 2 seconds speech then 1 second silence
        for _ in 0..60 {
            events.extend(vad.push_samples(&speech));
        }
        let mut ended = None;
        for _ in 0..35 {
            for ev in vad.push_samples(&silence) {
                if let VadEvent::SpeechEnded { samples, speech_ms } = ev {
                    ended = Some((samples.len(), speech_ms));
                }
            }
            if ended.is_some() {
                break;
            }
        }
        let (len, speech_ms) = ended.expect("speech should end after silence");
        assert!(len > rate as usize);
        assert!(speech_ms >= MIN_SPEECH_MS);
        assert!(!vad.active);
    }

    #[test]
    fn vad_ignores_steady_ambient_noise_but_hears_speech() {
        let rate = 16_000u32;
        let mut vad = Vad::new(rate);
        let frame_len = ((rate as usize * 30) / 1000).max(1);
        let ambient: Vec<f32> = (0..frame_len)
            .map(|i| {
                let x = i as f32;
                (x * 0.11).sin() * 0.008 + (x * 0.37).sin() * 0.014
            })
            .collect();
        let mut events = Vec::new();
        for _ in 0..150 {
            events.extend(vad.push_samples(&ambient));
        }
        assert!(!vad.active, "steady ambient noise must not start speech");
        assert!(events.is_empty());

        let speech: Vec<f32> = (0..frame_len)
            .map(|i| (i as f32 * 0.3).sin() * 0.3)
            .collect();
        for _ in 0..5 {
            events.extend(vad.push_samples(&speech));
        }
        assert!(
            events.iter().any(|e| matches!(e, VadEvent::SpeechStarted)),
            "real speech above the adapted noise floor should start"
        );
    }

    #[test]
    fn parse_judge_reply_handles_fences_and_types() {
        let v = parse_judge_reply(
            "```json\n{\"useful\": true, \"instruction\": \"打开记事本\", \"reason\": \"指令\"}\n```",
        )
        .unwrap();
        assert!(v.useful);
        assert_eq!(v.instruction, "打开记事本");
        assert_eq!(v.reason, "指令");

        let v = parse_judge_reply("{\"useful\": \"false\", \"reason\": \"语气词\"}").unwrap();
        assert!(!v.useful);
        assert!(v.instruction.is_empty());

        let v = parse_judge_reply(
            "思考一下... {\"is_useful\": true, \"command\": \"点击保存\", \"why\": \"操作\"}",
        )
        .unwrap();
        assert!(v.useful);
        assert_eq!(v.instruction, "点击保存");
        assert_eq!(v.reason, "操作");

        assert!(parse_judge_reply("not json").is_none());
    }

    #[test]
    fn filler_filter_removes_noise_and_keeps_command_text() {
        assert_eq!(filter_filler_words("嗯，打开记事本"), "打开记事本");
        assert_eq!(filter_filler_words("呃那个打开记事本啊"), "打开记事本");
        assert_eq!(filter_filler_words("嗯嗯嗯..."), "");
        assert_eq!(filter_filler_words("那个，那个，打开计算器"), "打开计算器");
        assert_eq!(
            filter_filler_words("打开记事本，嗯，然后输入你好"),
            "打开记事本，输入你好"
        );
        assert_eq!(filter_filler_words("打开那个文件"), "打开那个文件");
        assert_eq!(filter_filler_words("点击保存吧"), "点击保存");
        assert_eq!(filter_filler_words("打开记事本啊"), "打开记事本");
        assert_eq!(
            filter_filler_words("打开设置然后嗯点击保存"),
            "打开设置然后点击保存"
        );
        assert_eq!(filter_filler_words("打开记事本。"), "打开记事本");
        assert_eq!(filter_filler_words("Um, open Notepad. Uh"), "open Notepad");
        assert_eq!(
            filter_filler_words("打开记事本然后输入你好"),
            "打开记事本然后输入你好"
        );
        assert_eq!(filter_filler_words("查看账户额度"), "查看账户额度");
        assert_eq!(filter_filler_words("哈尔滨天气"), "哈尔滨天气");
        assert_eq!(filter_filler_words("哈哈，嗯，啊"), "");
        assert_eq!(filter_filler_words("请打开“记事本”"), "请打开“记事本”");
        assert_eq!(filter_filler_words("   "), "");
    }

    #[test]
    fn extract_json_object_handles_nested_and_escaped_braces() {
        let s = "prefix {\"instruction\": \"type {a}\", \"useful\": true} suffix";
        assert_eq!(
            extract_json_object(s).unwrap(),
            "{\"instruction\": \"type {a}\", \"useful\": true}"
        );
    }
}
