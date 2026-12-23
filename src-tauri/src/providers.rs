use crate::config::{CallStyle, Config, CoordNorm, HistoryImgMode, PassReasoning};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const PROVIDERS_FILE: &str = "providers.json";

fn default_pixel() -> CoordNorm {
    CoordNorm::Pixel
}

fn default_tools() -> CallStyle {
    CallStyle::Tools
}

fn default_scale() -> f64 {
    1.0
}

fn default_max_tokens() -> u32 {
    8192
}

fn default_pass_reasoning() -> PassReasoning {
    PassReasoning::Auto
}

fn default_version() -> u32 {
    1
}

fn default_api_timeout() -> u64 {
    15
}

fn default_wait_max() -> u32 {
    10
}

fn default_max_steps() -> u32 {
    25
}

fn default_img_quality() -> u8 {
    88
}

fn default_history_img_mode() -> HistoryImgMode {
    HistoryImgMode::Recent2
}

fn default_history_img_max() -> usize {
    6
}

fn default_judge_enabled() -> bool {
    true
}

/// 全局运行设置（对所有提供商/模型生效，在“设置 → 全局运行设置”中编辑）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RuntimeSettings {
    #[serde(default = "default_api_timeout")]
    pub api_timeout: u64,
    #[serde(default = "default_wait_max")]
    pub wait_max: u32,
    #[serde(default = "default_max_steps")]
    pub max_steps: u32,
    #[serde(default = "default_img_quality")]
    pub img_quality: u8,
    #[serde(default = "default_history_img_mode")]
    pub history_img_mode: HistoryImgMode,
    #[serde(default = "default_history_img_max")]
    pub history_img_max: usize,
    #[serde(default)]
    pub keep_think: bool,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        RuntimeSettings {
            api_timeout: default_api_timeout(),
            wait_max: default_wait_max(),
            max_steps: default_max_steps(),
            img_quality: default_img_quality(),
            history_img_mode: default_history_img_mode(),
            history_img_max: default_history_img_max(),
            keep_think: false,
        }
    }
}

fn validate_runtime(rt: &RuntimeSettings) -> Result<(), String> {
    if rt.api_timeout == 0 {
        return Err("首 token 超时（API_TIMEOUT）必须大于 0 秒".to_string());
    }
    if rt.max_steps == 0 {
        return Err("最大步数（MAX_STEPS）必须大于 0".to_string());
    }
    if !(1..=100).contains(&rt.img_quality) {
        return Err("JPEG 质量（IMG_QUALITY）必须在 1~100 范围内".to_string());
    }
    Ok(())
}

/// 单个模型的完整参数（保存在 providers.json 的 provider.models 中）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ModelConfig {
    /// 提供商内唯一 ID；留空时按 model 名自动生成。
    #[serde(default)]
    pub id: String,
    /// 界面显示名称；留空时等于 model。
    #[serde(default)]
    pub name: String,
    /// 发送给 API 的模型名。
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_pixel")]
    pub coord_norm: CoordNorm,
    #[serde(default = "default_tools")]
    pub call_style: CallStyle,
    #[serde(default = "default_scale")]
    pub img_scale: f64,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_thinking: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_thinking_field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default = "default_pass_reasoning")]
    pub pass_reasoning: PassReasoning,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub api_base: String,
    /// 内联 API 密钥；不会返回给前端，也不会写入日志。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key: String,
    #[serde(default)]
    pub models: Vec<ModelConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct ActiveSelectionFile {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
}

/// 语音识别固定调用 DeepSeek 官方 `POST {API Base}/v1/tools/asr`：
/// 只有 API Base 指向 DeepSeek 的提供商才具备该接口，不能使用其他模型提供商。
pub fn is_deepseek_asr_base(api_base: &str) -> bool {
    api_base.trim().to_ascii_lowercase().contains("deepseek")
}

/// 语音实时操作设置（保存在 providers.json 的 voice 中）。
/// 语音识别固定调用 DeepSeek 官方 ASR 接口，密钥复用所选提供商；
/// 判定 AI 单独选择提供商与模型，与当前任务执行模型解耦；可关闭判定 AI 直接采用转写文本。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct VoiceSettings {
    #[serde(default = "default_judge_enabled")]
    pub judge_enabled: bool,
    #[serde(default)]
    pub asr_provider: String,
    #[serde(default)]
    pub judge_provider: String,
    #[serde(default)]
    pub judge_model: String,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        VoiceSettings {
            judge_enabled: true,
            asr_provider: String::new(),
            judge_provider: String::new(),
            judge_model: String::new(),
        }
    }
}

/// 启动语音模式时解析出的运行时配置（包含密钥，仅在内存中使用，不返回前端/不写日志）。
pub struct VoiceRuntimeConfig {
    pub asr_provider_name: String,
    pub asr_url: String,
    pub asr_key: String,
    pub judge_provider_name: String,
    pub judge_model: String,
    /// 关闭判定 AI 时为 None，语音转写会直接作为指令使用。
    pub judge: Option<Config>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProvidersFile {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub active: ActiveSelectionFile,
    #[serde(default)]
    pub runtime: RuntimeSettings,
    #[serde(default)]
    pub voice: VoiceSettings,
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
}

impl Default for ProvidersFile {
    fn default() -> Self {
        ProvidersFile {
            version: 1,
            active: ActiveSelectionFile::default(),
            runtime: RuntimeSettings::default(),
            voice: VoiceSettings::default(),
            providers: Vec::new(),
        }
    }
}

/// 前端保存提供商时提交的数据。api_key 留空表示保持现有内联密钥。
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub api_base: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: Option<bool>,
    #[serde(default)]
    pub models: Vec<ModelConfig>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProviderView {
    pub id: String,
    pub name: String,
    pub api_base: String,
    pub api_key_set: bool,
    pub models: Vec<ModelConfig>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProviderPreset {
    pub key: String,
    pub name: String,
    pub note: String,
    pub api_base: String,
    /// 仅本地预设会填 EMPTY 之类的占位值，不包含真实密钥。
    pub api_key: String,
    pub models: Vec<ModelConfig>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProvidersView {
    pub active_provider: String,
    pub active_model: String,
    pub providers: Vec<ProviderView>,
    pub presets: Vec<ProviderPreset>,
    pub runtime: RuntimeSettings,
    pub voice: VoiceSettings,
    pub base_dir: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Selection {
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
}

pub struct ProviderStore {
    base_dir: PathBuf,
    file: ProvidersFile,
    file_exists: bool,
    file_invalid: bool,
    load_error: Option<String>,
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if c == '-' || c == '_' || c == '.' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').trim_matches('.').to_string();
    trimmed.chars().take(64).collect()
}

fn normalize_model(mut m: ModelConfig, idx: usize) -> Result<ModelConfig, String> {
    m.id = m.id.trim().to_string();
    m.name = m.name.trim().to_string();
    m.model = m.model.trim().to_string();
    if m.model.is_empty() {
        return Err(format!("第 {} 个模型的 API 模型名不能为空", idx + 1));
    }
    if m.name.is_empty() {
        m.name = m.model.clone();
    }
    if m.id.is_empty() {
        let s = slugify(&m.model);
        m.id = if s.is_empty() {
            format!("model{}", idx + 1)
        } else {
            s
        };
    }
    if !(m.img_scale > 0.0 && m.img_scale <= 1.0) || !m.img_scale.is_finite() {
        return Err(format!(
            "模型「{}」的截图缩放（IMG_SCALE）必须在 (0, 1] 范围内",
            m.model
        ));
    }
    if m.max_tokens == 0 {
        return Err(format!("模型「{}」的 Max Tokens 必须为正整数", m.model));
    }
    if let Some(t) = m.temperature {
        if !t.is_finite() || !(0.0..=2.0).contains(&t) {
            return Err(format!("模型「{}」的温度应在 0~2 之间", m.model));
        }
    }
    m.reasoning_effort = m
        .reasoning_effort
        .take()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    if let Some(eff) = &m.reasoning_effort {
        if !matches!(eff.as_str(), "none" | "low" | "high" | "max") {
            return Err(format!(
                "模型「{}」的思考强度只能是 none / low / high / max",
                m.model
            ));
        }
    }
    m.enable_thinking_field = m
        .enable_thinking_field
        .take()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(field) = &m.enable_thinking_field {
        if !matches!(
            field.as_str(),
            "enable_thinking" | "enableThinking" | "thinking"
        ) {
            return Err(format!(
                "模型「{}」的思考字段只能是 enable_thinking / enableThinking / thinking",
                m.model
            ));
        }
    }
    Ok(m)
}

fn normalize_provider(
    mut p: ProviderConfig,
    require_models: bool,
) -> Result<ProviderConfig, String> {
    p.name = p.name.trim().to_string();
    if p.name.is_empty() {
        return Err("提供商名称不能为空".to_string());
    }
    p.api_base = p.api_base.trim().trim_end_matches('/').to_string();
    if p.api_base.is_empty() {
        return Err("API Base 不能为空".to_string());
    }
    let low = p.api_base.to_lowercase();
    if !(low.starts_with("http://") || low.starts_with("https://")) {
        return Err("API Base 必须以 http:// 或 https:// 开头".to_string());
    }
    p.api_key = p.api_key.trim().to_string();
    p.id = p.id.trim().to_string();
    if p.id.is_empty() {
        let s = slugify(&p.name);
        p.id = if s.is_empty() {
            format!(
                "provider_{}",
                &uuid::Uuid::new_v4().simple().to_string()[..8]
            )
        } else {
            s
        };
    }
    if require_models && p.models.is_empty() {
        return Err("至少需要配置一个模型".to_string());
    }
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut models: Vec<ModelConfig> = Vec::with_capacity(p.models.len());
    for (i, m) in p.models.into_iter().enumerate() {
        let m = normalize_model(m, i)?;
        let base_id = m.id.clone();
        let mut model = m;
        let mut n = 2;
        while used_ids.contains(&model.id) {
            model.id = format!("{}-{}", base_id, n);
            n += 1;
        }
        used_ids.insert(model.id.clone());
        models.push(model);
    }
    p.models = models;
    Ok(p)
}

impl ProviderStore {
    pub fn load(base_dir: &Path) -> Self {
        let path = base_dir.join(PROVIDERS_FILE);
        let mut file_exists = path.is_file();
        let mut file_invalid = false;
        let mut load_error: Option<String> = None;
        let mut file = ProvidersFile::default();

        if file_exists {
            match fs::read_to_string(&path) {
                Ok(raw) => match serde_json::from_str::<ProvidersFile>(&raw) {
                    Ok(f) => file = f,
                    Err(e) => {
                        file_invalid = true;
                        load_error = Some(format!(
                            "{} 解析失败：{}（已回退为空配置；保存配置前会先备份原文件 providers.json.bak）",
                            PROVIDERS_FILE, e
                        ));
                    }
                },
                Err(e) => {
                    file_exists = false;
                    load_error = Some(format!("读取 {} 失败：{}", PROVIDERS_FILE, e));
                }
            }
        }

        let mut warnings: Vec<String> = Vec::new();
        if let Err(e) = validate_runtime(&file.runtime) {
            warnings.push(format!("全局运行设置无效：{}（已回退默认值）", e));
            file.runtime = RuntimeSettings::default();
        }

        let mut valid: Vec<ProviderConfig> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        for (i, p) in file.providers.into_iter().enumerate() {
            let label = if p.name.trim().is_empty() {
                format!("第 {} 个提供商", i + 1)
            } else {
                p.name.trim().to_string()
            };
            match normalize_provider(p, true) {
                Ok(p) => {
                    if seen_ids.contains(&p.id) {
                        warnings.push(format!("提供商「{}」ID 重复（{}），已忽略", p.name, p.id));
                    } else {
                        seen_ids.insert(p.id.clone());
                        valid.push(p);
                    }
                }
                Err(e) => warnings.push(format!("提供商「{}」无效：{}", label, e)),
            }
        }
        file.providers = valid;
        if !warnings.is_empty() {
            file_invalid = true;
            let more = warnings.join("；");
            load_error = Some(match load_error {
                Some(prev) => format!("{}；{}", prev, more),
                None => format!("{}（保存配置前会先备份原文件 providers.json.bak）", more),
            });
        }

        let mut store = ProviderStore {
            base_dir: base_dir.to_path_buf(),
            file,
            file_exists,
            file_invalid,
            load_error,
        };
        store.normalize_active();
        store.sanitize_voice();
        store
    }

    fn resolve_active(&self) -> Option<(&ProviderConfig, &ModelConfig)> {
        if self.file.providers.is_empty() {
            return None;
        }
        let p = self
            .file
            .providers
            .iter()
            .find(|p| p.id == self.file.active.provider)
            .or_else(|| self.file.providers.first())?;
        let m = p
            .models
            .iter()
            .find(|m| m.id == self.file.active.model)
            .or_else(|| p.models.first())?;
        Some((p, m))
    }

    fn normalize_active(&mut self) {
        if let Some((p, m)) = self.resolve_active() {
            self.file.active = ActiveSelectionFile {
                provider: p.id.clone(),
                model: m.id.clone(),
            };
        } else {
            self.file.active = ActiveSelectionFile::default();
        }
    }

    pub fn active_selection(&self) -> Selection {
        if let Some((p, m)) = self.resolve_active() {
            Selection {
                provider_id: p.id.clone(),
                provider_name: p.name.clone(),
                model_id: m.id.clone(),
            }
        } else {
            Selection {
                provider_id: String::new(),
                provider_name: String::new(),
                model_id: String::new(),
            }
        }
    }

    fn build_config(&self, p: &ProviderConfig, m: &ModelConfig) -> Result<Config, String> {
        let key = p.api_key.trim();
        if key.is_empty() {
            return Err(format!(
                "提供商「{}」未配置 API 密钥：请点击“设置”编辑该提供商并填写 API 密钥",
                p.name
            ));
        }
        let rt = &self.file.runtime;
        let mut cfg = Config::builtin_defaults(&self.base_dir);
        cfg.base_dir = self.base_dir.clone();
        cfg.api_base = p.api_base.clone();
        cfg.model = m.model.clone();
        cfg.api_key = key.to_string();
        cfg.coord_norm = m.coord_norm;
        cfg.call_style = m.call_style;
        cfg.img_scale = m.img_scale;
        cfg.max_tokens = m.max_tokens;
        cfg.temperature = m.temperature;
        cfg.enable_thinking = m.enable_thinking;
        cfg.pass_reasoning = m.pass_reasoning;
        cfg.api_timeout = rt.api_timeout;
        cfg.wait_max = rt.wait_max;
        cfg.max_steps = rt.max_steps;
        cfg.img_quality = rt.img_quality;
        cfg.history_img_mode = rt.history_img_mode;
        cfg.history_img_max = rt.history_img_max;
        cfg.keep_think = rt.keep_think;
        let base_low = cfg.api_base.to_lowercase();
        let model_low = cfg.model.to_lowercase();
        cfg.is_deepseek = base_low.contains("deepseek") || model_low.contains("deepseek");
        cfg.is_opencode_go = crate::config::is_opencode_go_base(&cfg.api_base);
        cfg.enable_thinking_field = m.enable_thinking_field.clone().unwrap_or_else(|| {
            if cfg.uses_thinking_object() {
                "thinking".to_string()
            } else {
                "enable_thinking".to_string()
            }
        });
        cfg.reasoning_effort = m.reasoning_effort.clone();
        Ok(cfg)
    }

    pub fn active_config(&self) -> Result<Config, String> {
        let Some((p, m)) = self.resolve_active() else {
            return Err("尚未配置任何提供商：请点击“设置”新增提供商并填写 API 密钥".to_string());
        };
        self.build_config(p, m)
    }

    /// 按提供商 ID + 模型 ID 构建独立调用配置（供语音判定 AI 等独立模型使用）。
    pub fn config_for(&self, provider_id: &str, model_id: &str) -> Result<Config, String> {
        let provider_id = provider_id.trim();
        let model_id = model_id.trim();
        let p = self
            .file
            .providers
            .iter()
            .find(|p| p.id == provider_id)
            .ok_or_else(|| format!("未知提供商：{}", provider_id))?;
        let m = p
            .models
            .iter()
            .find(|m| m.id == model_id)
            .ok_or_else(|| format!("提供商「{}」中不存在模型：{}", p.name, model_id))?;
        self.build_config(p, m)
    }

    /// 解析语音实时操作运行时配置：DeepSeek ASR 复用所选提供商密钥，判定 AI 独立配置。
    pub fn voice_runtime(&self) -> Result<VoiceRuntimeConfig, String> {
        let v = &self.file.voice;
        let asr_id = if !v.asr_provider.trim().is_empty() {
            v.asr_provider.trim().to_string()
        } else {
            self.file
                .providers
                .iter()
                .find(|p| is_deepseek_asr_base(&p.api_base) && !p.api_key.trim().is_empty())
                .map(|p| p.id.clone())
                .ok_or_else(|| {
                    "请先在“设置 → 语音模式”选择用于 DeepSeek 语音识别的提供商".to_string()
                })?
        };
        let ap = self
            .file
            .providers
            .iter()
            .find(|p| p.id == asr_id)
            .ok_or_else(|| format!("语音识别所选提供商不存在：{}", asr_id))?;
        if !is_deepseek_asr_base(&ap.api_base) {
            return Err(format!(
                "语音识别仅支持 DeepSeek 官方接口：提供商「{}」的 API Base 需指向 api.deepseek.com（当前：{}）",
                ap.name, ap.api_base
            ));
        }
        let asr_key = ap.api_key.trim().to_string();
        if asr_key.is_empty() {
            return Err(format!("语音识别所选提供商「{}」未配置 API 密钥", ap.name));
        }
        let judge_provider = v.judge_provider.trim();
        let judge_model = v.judge_model.trim();
        if !v.judge_enabled {
            return Ok(VoiceRuntimeConfig {
                asr_provider_name: ap.name.clone(),
                asr_url: crate::api::deepseek_asr_url(&ap.api_base),
                asr_key,
                judge_provider_name: String::new(),
                judge_model: String::new(),
                judge: None,
            });
        }
        if judge_provider.is_empty() || judge_model.is_empty() {
            return Err(
                "请先在“设置 → 语音模式”选择判定 AI 的提供商和模型，或关闭判定 AI".to_string(),
            );
        }
        let judge_provider_cfg = self
            .file
            .providers
            .iter()
            .find(|p| p.id == judge_provider)
            .ok_or_else(|| format!("判定 AI 所选提供商不存在：{}", judge_provider))?;
        let judge = self.config_for(judge_provider, judge_model)?;
        Ok(VoiceRuntimeConfig {
            asr_provider_name: ap.name.clone(),
            asr_url: crate::api::deepseek_asr_url(&ap.api_base),
            asr_key,
            judge_provider_name: judge_provider_cfg.name.clone(),
            judge_model: judge.model.clone(),
            judge: Some(judge),
        })
    }

    pub fn save_voice_settings(&mut self, mut voice: VoiceSettings) -> Result<(), String> {
        voice.asr_provider = voice.asr_provider.trim().to_string();
        voice.judge_provider = voice.judge_provider.trim().to_string();
        voice.judge_model = voice.judge_model.trim().to_string();
        if voice.asr_provider.is_empty() {
            return Err("请选择 DeepSeek 语音识别使用的提供商".to_string());
        }
        let ap = self
            .file
            .providers
            .iter()
            .find(|p| p.id == voice.asr_provider)
            .ok_or_else(|| format!("语音识别所选提供商不存在：{}", voice.asr_provider))?;
        if !is_deepseek_asr_base(&ap.api_base) {
            return Err(format!(
                "语音识别仅支持 DeepSeek 官方接口：提供商「{}」的 API Base 需指向 api.deepseek.com（当前：{}）",
                ap.name, ap.api_base
            ));
        }
        if ap.api_key.trim().is_empty() {
            return Err(format!("语音识别所选提供商「{}」未配置 API 密钥", ap.name));
        }
        if voice.judge_enabled {
            if voice.judge_provider.is_empty() || voice.judge_model.is_empty() {
                return Err("请选择判定 AI 的提供商和模型，或关闭判定 AI".to_string());
            }
            let jp = self
                .file
                .providers
                .iter()
                .find(|p| p.id == voice.judge_provider)
                .ok_or_else(|| format!("判定 AI 所选提供商不存在：{}", voice.judge_provider))?;
            if !jp.models.iter().any(|m| m.id == voice.judge_model) {
                return Err(format!(
                    "判定 AI 所选提供商「{}」中不存在模型：{}",
                    jp.name, voice.judge_model
                ));
            }
            if jp.api_key.trim().is_empty() {
                return Err(format!("判定 AI 所选提供商「{}」未配置 API 密钥", jp.name));
            }
        }
        self.file.voice = voice;
        self.persist()?;
        Ok(())
    }

    fn sanitize_voice(&mut self) {
        let asr_ok = self
            .file
            .providers
            .iter()
            .any(|p| p.id == self.file.voice.asr_provider && is_deepseek_asr_base(&p.api_base));
        if !asr_ok {
            self.file.voice.asr_provider.clear();
        }
        let judge_ok = self.file.providers.iter().any(|p| {
            p.id == self.file.voice.judge_provider
                && p.models.iter().any(|m| m.id == self.file.voice.judge_model)
        });
        if !judge_ok {
            self.file.voice.judge_provider.clear();
            self.file.voice.judge_model.clear();
        }
    }

    pub fn view(&self) -> ProvidersView {
        let providers = self
            .file
            .providers
            .iter()
            .map(|p| ProviderView {
                id: p.id.clone(),
                name: p.name.clone(),
                api_base: p.api_base.clone(),
                api_key_set: !p.api_key.trim().is_empty(),
                models: p.models.clone(),
                error: None,
            })
            .collect();
        let sel = self.active_selection();
        ProvidersView {
            active_provider: sel.provider_id,
            active_model: sel.model_id,
            providers,
            presets: presets(),
            runtime: self.file.runtime.clone(),
            voice: self.file.voice.clone(),
            base_dir: self.base_dir.display().to_string(),
            error: self.load_error.clone(),
        }
    }

    /// 仅供后端“获取模型列表”沿用已保存密钥使用，不返回给前端。
    pub fn api_key_for(&self, id: &str) -> Option<String> {
        let id = id.trim();
        if id.is_empty() {
            return None;
        }
        self.file
            .providers
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.api_key.clone())
            .filter(|k| !k.trim().is_empty())
    }

    pub fn select(&mut self, provider: &str, model: &str) -> Result<(), String> {
        let provider = provider.trim();
        let model = model.trim();
        let p = self
            .file
            .providers
            .iter()
            .find(|p| p.id == provider)
            .ok_or_else(|| format!("未知提供商：{}", provider))?;
        if p.models.is_empty() {
            return Err(format!("提供商「{}」没有可用模型", p.name));
        }
        let m = if model.is_empty() {
            p.models.first().unwrap()
        } else {
            p.models
                .iter()
                .find(|m| m.id == model)
                .ok_or_else(|| format!("提供商「{}」中不存在模型：{}", p.name, model))?
        };
        self.file.active = ActiveSelectionFile {
            provider: p.id.clone(),
            model: m.id.clone(),
        };
        self.persist()?;
        Ok(())
    }

    pub fn save_provider(&mut self, input: ProviderInput) -> Result<(), String> {
        let incoming_id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let existing_idx = incoming_id
            .as_deref()
            .and_then(|id| self.file.providers.iter().position(|p| p.id == id));
        let new_key = input
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let mut p = ProviderConfig {
            id: incoming_id.unwrap_or_default(),
            name: input.name,
            api_base: input.api_base,
            api_key: String::new(),
            models: input.models,
        };

        let saved_id: String;
        if let Some(idx) = existing_idx {
            if let Some(prev) = self.file.providers.get(idx) {
                p.id = prev.id.clone();
                p.api_key = prev.api_key.clone();
            }
            if input.clear_api_key.unwrap_or(false) {
                p.api_key.clear();
            }
            if let Some(k) = new_key {
                p.api_key = k;
            }
            let normalized = normalize_provider(p, true)?;
            saved_id = normalized.id.clone();
            self.file.providers[idx] = normalized;
        } else {
            if let Some(k) = new_key {
                p.api_key = k;
            }
            if p.id.is_empty() {
                let s = slugify(&p.name);
                let base = if s.is_empty() {
                    "provider".to_string()
                } else {
                    s
                };
                let mut cand = base.clone();
                let mut n = 2;
                while self.file.providers.iter().any(|x| x.id == cand) {
                    cand = format!("{}_{}", base, n);
                    n += 1;
                }
                p.id = cand;
            }
            let normalized = normalize_provider(p, true)?;
            if self.file.providers.iter().any(|x| x.id == normalized.id) {
                return Err(format!("提供商 ID 已存在：{}", normalized.id));
            }
            saved_id = normalized.id.clone();
            self.file.providers.push(normalized);
        }

        // 保持当前选择有效：若当前提供商不存在则选中刚保存的提供商；若模型被删除则退回该提供商第一个模型。
        let mut new_active: Option<ActiveSelectionFile> = None;
        if let Some(ap) = self
            .file
            .providers
            .iter()
            .find(|p| p.id == self.file.active.provider)
        {
            if !ap.models.iter().any(|m| m.id == self.file.active.model) {
                new_active = Some(ActiveSelectionFile {
                    provider: ap.id.clone(),
                    model: ap.models.first().map(|m| m.id.clone()).unwrap_or_default(),
                });
            }
        } else if let Some(p) = self.file.providers.iter().find(|p| p.id == saved_id) {
            new_active = Some(ActiveSelectionFile {
                provider: p.id.clone(),
                model: p.models.first().map(|m| m.id.clone()).unwrap_or_default(),
            });
        }
        if let Some(active) = new_active {
            self.file.active = active;
        }
        self.sanitize_voice();

        self.persist()?;
        Ok(())
    }

    pub fn delete_provider(&mut self, id: &str) -> Result<(), String> {
        let id = id.trim();
        let before = self.file.providers.len();
        self.file.providers.retain(|p| p.id != id);
        if self.file.providers.len() == before {
            return Err(format!("未找到提供商：{}", id));
        }
        if self.file.active.provider == id {
            self.file.active = self
                .file
                .providers
                .first()
                .map(|p| ActiveSelectionFile {
                    provider: p.id.clone(),
                    model: p.models.first().map(|m| m.id.clone()).unwrap_or_default(),
                })
                .unwrap_or_default();
        }
        self.sanitize_voice();
        self.persist()?;
        Ok(())
    }

    pub fn save_runtime(&mut self, runtime: RuntimeSettings) -> Result<(), String> {
        validate_runtime(&runtime)?;
        self.file.runtime = runtime;
        self.persist()?;
        Ok(())
    }

    fn persist(&mut self) -> Result<(), String> {
        let path = self.base_dir.join(PROVIDERS_FILE);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{}", e))?;
            }
        }
        if self.file_invalid && path.is_file() {
            let backup = self.base_dir.join("providers.json.bak");
            let _ = fs::copy(&path, &backup);
        }
        self.file.version = 1;
        let text = serde_json::to_string_pretty(&self.file)
            .map_err(|e| format!("序列化配置失败：{}", e))?;
        fs::write(&path, format!("{}\n", text))
            .map_err(|e| format!("写入 {} 失败：{}", PROVIDERS_FILE, e))?;
        self.file_exists = true;
        self.file_invalid = false;
        self.load_error = None;
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn preset_model(
    id: &str,
    name: &str,
    model: &str,
    coord_norm: CoordNorm,
    call_style: CallStyle,
    max_tokens: u32,
    reasoning_effort: Option<&str>,
    pass_reasoning: PassReasoning,
) -> ModelConfig {
    ModelConfig {
        id: id.to_string(),
        name: name.to_string(),
        model: model.to_string(),
        coord_norm,
        call_style,
        img_scale: 1.0,
        max_tokens,
        temperature: None,
        enable_thinking: None,
        enable_thinking_field: None,
        reasoning_effort: reasoning_effort.map(|s| s.to_string()),
        pass_reasoning,
    }
}

/// 把思考字段设为 `thinking`（`{"type": "enabled" | "disabled"}` 对象）：
/// 用于 DeepSeek / Kimi / 智谱 GLM / 豆包 Seed / UI-TARS-2 等端点。
fn with_thinking_field(m: ModelConfig) -> ModelConfig {
    ModelConfig {
        enable_thinking_field: Some("thinking".to_string()),
        ..m
    }
}

/// 常用提供商/模型预设（用于 UI 快速填充，不含真实密钥）。
/// 仅保留各厂商官方接口与可本地自建的模型；OpenRouter、OpenCode 等第三方网关不内置预设，
/// 用户可在“新增提供商”中自行填写（OpenCode 地址会自动识别并附带对应会话头）。
pub fn presets() -> Vec<ProviderPreset> {
    vec![
        ProviderPreset {
            key: "deepseek".to_string(),
            name: "DeepSeek 官方".to_string(),
            note: "DeepSeek V4.1 Flash：视觉 + 工具调用，pixel 坐标，思考 low".to_string(),
            api_base: "https://api.deepseek.com".to_string(),
            api_key: String::new(),
            models: vec![preset_model(
                "deepseek-flash",
                "DeepSeek V4.1 Flash",
                "deepseek-flash",
                CoordNorm::Pixel,
                CallStyle::Tools,
                32768,
                Some("low"),
                PassReasoning::Auto,
            )],
        },
        ProviderPreset {
            key: "openai".to_string(),
            name: "OpenAI 官方".to_string(),
            note: "GPT-6 系列：视觉 + 工具调用 + computer use，pixel 坐标".to_string(),
            api_base: "https://api.openai.com/v1".to_string(),
            api_key: String::new(),
            models: vec![
                preset_model(
                    "gpt-6.3-astra",
                    "GPT-6.3 Astra",
                    "gpt-6.3-astra",
                    CoordNorm::Pixel,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
                preset_model(
                    "gpt-6.2-sol",
                    "GPT-6.2 Sol",
                    "gpt-6.2-sol",
                    CoordNorm::Pixel,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
            ],
        },
        ProviderPreset {
            key: "anthropic".to_string(),
            name: "Anthropic Claude 官方".to_string(),
            note: "Claude 5.5 系列（官方 OpenAI 兼容层）：computer use，pixel 坐标".to_string(),
            api_base: "https://api.anthropic.com/v1".to_string(),
            api_key: String::new(),
            models: vec![
                preset_model(
                    "claude-sonnet-5-5",
                    "Claude Sonnet 5.5",
                    "claude-sonnet-5-5",
                    CoordNorm::Pixel,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
                preset_model(
                    "claude-opus-5-5",
                    "Claude Opus 5.5",
                    "claude-opus-5-5",
                    CoordNorm::Pixel,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
                preset_model(
                    "claude-haiku-5-5",
                    "Claude Haiku 5.5",
                    "claude-haiku-5-5",
                    CoordNorm::Pixel,
                    CallStyle::Tools,
                    8192,
                    None,
                    PassReasoning::Auto,
                ),
            ],
        },
        ProviderPreset {
            key: "gemini".to_string(),
            name: "Google Gemini 官方".to_string(),
            note: "Gemini 4 / 3.8（官方 OpenAI 兼容接口）：computer use，norm1000".to_string(),
            api_base: "https://generativelanguage.googleapis.com/v1beta/openai".to_string(),
            api_key: String::new(),
            models: vec![
                preset_model(
                    "gemini-4-hydrogen",
                    "Gemini 4 Hydrogen",
                    "gemini-4-hydrogen",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
                preset_model(
                    "gemini-3.8-flash",
                    "Gemini 3.8 Flash",
                    "gemini-3.8-flash",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
                preset_model(
                    "gemini-4-carbon",
                    "Gemini 4 Carbon",
                    "gemini-4-carbon",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
            ],
        },
        ProviderPreset {
            key: "qwen-dashscope".to_string(),
            name: "通义千问 Qwen（阿里云百炼）".to_string(),
            note: "Qwen3.8-Flash / Qwen3-VL：视觉 + 工具调用 + GUI，norm1000".to_string(),
            api_base: "https://dashscope.aliyuncs.com/compatible-mode/v1".to_string(),
            api_key: String::new(),
            models: vec![
                preset_model(
                    "qwen3-vl-plus",
                    "Qwen3-VL Plus",
                    "qwen3-vl-plus",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                ),
                preset_model(
                    "qwen3-vl-flash",
                    "Qwen3-VL Flash",
                    "qwen3-vl-flash",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    8192,
                    None,
                    PassReasoning::Auto,
                ),
                preset_model(
                    "qwen3.8-flash",
                    "Qwen3.8 Flash",
                    "qwen3.8-flash",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    32768,
                    None,
                    PassReasoning::Auto,
                ),
            ],
        },
        ProviderPreset {
            key: "zhipu-glmv".to_string(),
            name: "智谱 GLM-V（BigModel）".to_string(),
            note: "GLM-4.6V / GLM-5V-Turbo：视觉推理 + 原生工具调用，norm1000，thinking 对象".to_string(),
            api_base: "https://open.bigmodel.cn/api/paas/v4".to_string(),
            api_key: String::new(),
            models: vec![
                with_thinking_field(preset_model(
                    "glm-4.6v",
                    "GLM-4.6V",
                    "glm-4.6v",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                )),
                with_thinking_field(preset_model(
                    "glm-4.6v-flash",
                    "GLM-4.6V Flash（免费）",
                    "glm-4.6v-flash",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    8192,
                    None,
                    PassReasoning::Auto,
                )),
                with_thinking_field(preset_model(
                    "glm-5v-turbo",
                    "GLM-5V-Turbo",
                    "glm-5v-turbo",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    32768,
                    None,
                    PassReasoning::Auto,
                )),
            ],
        },
        ProviderPreset {
            key: "moonshot-kimi".to_string(),
            name: "月之暗面 Kimi 官方".to_string(),
            note: "Kimi K2.6 / K2.5：多模态 + 工具调用，norm1000，默认思考并自动回传 reasoning_content".to_string(),
            api_base: "https://api.moonshot.cn/v1".to_string(),
            api_key: String::new(),
            models: vec![
                with_thinking_field(preset_model(
                    "kimi-k2.6",
                    "Kimi K2.6",
                    "kimi-k2.6",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                )),
                with_thinking_field(preset_model(
                    "kimi-k2.5",
                    "Kimi K2.5",
                    "kimi-k2.5",
                    CoordNorm::Norm1000,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                )),
            ],
        },
        ProviderPreset {
            key: "doubao-seed".to_string(),
            name: "火山方舟 · 豆包 Seed".to_string(),
            note: "Doubao-Seed-2.2-Turbo / 2.1-Pro：多模态 + 工具调用 + GUI，pixel 坐标，thinking 对象".to_string(),
            api_base: "https://ark.cn-beijing.volces.com/api/v3".to_string(),
            api_key: String::new(),
            models: vec![
                with_thinking_field(preset_model(
                    "doubao-seed-2-2-turbo-261215",
                    "Doubao-Seed-2.2-Turbo",
                    "doubao-seed-2-2-turbo-261215",
                    CoordNorm::Pixel,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                )),
                with_thinking_field(preset_model(
                    "doubao-seed-2-1-pro-260915",
                    "Doubao-Seed-2.1-Pro",
                    "doubao-seed-2-1-pro-260915",
                    CoordNorm::Pixel,
                    CallStyle::Tools,
                    16384,
                    None,
                    PassReasoning::Auto,
                )),
            ],
        },
        ProviderPreset {
            key: "ui-tars-2-ark".to_string(),
            name: "UI-TARS 2（火山方舟接入点）".to_string(),
            note: "需把模型名改为方舟控制台里的 UI-TARS-2 接入点 ID（ep-...）；pixel + text 文本协议".to_string(),
            api_base: "https://ark.cn-beijing.volces.com/api/v3".to_string(),
            api_key: String::new(),
            models: vec![with_thinking_field(preset_model(
                "ui-tars-2",
                "UI-TARS 2",
                "ep-请替换为UI-TARS-2接入点ID",
                CoordNorm::Pixel,
                CallStyle::Text,
                8192,
                None,
                PassReasoning::Off,
            ))],
        },
        ProviderPreset {
            key: "ui-tars-local".to_string(),
            name: "UI-TARS 1.5（本地/自建）".to_string(),
            note: "本地 vLLM/SGLang 部署 UI-TARS-1.5-7B：pixel 绝对坐标 + text 文本协议（密钥 EMPTY）".to_string(),
            api_base: "http://127.0.0.1:8000/v1".to_string(),
            api_key: "EMPTY".to_string(),
            models: vec![preset_model(
                "ui-tars-1.5-7b",
                "UI-TARS 1.5 7B",
                "ui-tars-1.5-7b",
                CoordNorm::Pixel,
                CallStyle::Text,
                8192,
                None,
                PassReasoning::Off,
            )],
        },
        ProviderPreset {
            key: "holo2-local".to_string(),
            name: "Holo2（本地 vLLM/SGLang）".to_string(),
            note: "Hcompany/Holo2-4B|8B：norm1000 + text，动作支持 Click(x,y) / JSON 坐标（密钥 EMPTY）".to_string(),
            api_base: "http://127.0.0.1:8000/v1".to_string(),
            api_key: "EMPTY".to_string(),
            models: vec![
                preset_model(
                    "holo2-4b",
                    "Holo2 4B",
                    "Hcompany/Holo2-4B",
                    CoordNorm::Norm1000,
                    CallStyle::Text,
                    8192,
                    None,
                    PassReasoning::Off,
                ),
                preset_model(
                    "holo2-8b",
                    "Holo2 8B",
                    "Hcompany/Holo2-8B",
                    CoordNorm::Norm1000,
                    CallStyle::Text,
                    8192,
                    None,
                    PassReasoning::Off,
                ),
            ],
        },
        ProviderPreset {
            key: "ui-venus-local".to_string(),
            name: "UI-Venus-2（本地 vLLM/SGLang）".to_string(),
            note: "inclusionAI/UI-Venus-2-9B：norm1000 + text，支持 Click(box=(x,y)) / Drag(start,end)（密钥 EMPTY）".to_string(),
            api_base: "http://127.0.0.1:8000/v1".to_string(),
            api_key: "EMPTY".to_string(),
            models: vec![preset_model(
                "ui-venus-2-9b",
                "UI-Venus-2 9B",
                "inclusionAI/UI-Venus-2-9B",
                CoordNorm::Norm1000,
                CallStyle::Text,
                8192,
                None,
                PassReasoning::Off,
            )],
        },
        ProviderPreset {
            key: "gui-owl-local".to_string(),
            name: "GUI-Owl 1.5（本地 vLLM/SGLang）".to_string(),
            note: "mPLUG/GUI-Owl-1.5-32B-Instruct / 8B-Think：norm1000 + text（JSON / <tool_call> 动作，密钥 EMPTY）".to_string(),
            api_base: "http://127.0.0.1:8000/v1".to_string(),
            api_key: "EMPTY".to_string(),
            models: vec![
                preset_model(
                    "gui-owl-1.5-32b-instruct",
                    "GUI-Owl 1.5 32B Instruct",
                    "mPLUG/GUI-Owl-1.5-32B-Instruct",
                    CoordNorm::Norm1000,
                    CallStyle::Text,
                    8192,
                    None,
                    PassReasoning::Off,
                ),
                preset_model(
                    "gui-owl-1.5-8b-think",
                    "GUI-Owl 1.5 8B Think",
                    "mPLUG/GUI-Owl-1.5-8B-Think",
                    CoordNorm::Norm1000,
                    CallStyle::Text,
                    8192,
                    None,
                    PassReasoning::Off,
                ),
            ],
        },
        ProviderPreset {
            key: "mai-ui-local".to_string(),
            name: "MAI-UI（本地 vLLM/SGLang）".to_string(),
            note: "Tongyi-MAI/MAI-UI-8B：norm1000（0~999 坐标）+ text（<tool_call> JSON 动作，密钥 EMPTY）".to_string(),
            api_base: "http://127.0.0.1:8000/v1".to_string(),
            api_key: "EMPTY".to_string(),
            models: vec![preset_model(
                "mai-ui-8b",
                "MAI-UI 8B",
                "Tongyi-MAI/MAI-UI-8B",
                CoordNorm::Norm1000,
                CallStyle::Text,
                8192,
                None,
                PassReasoning::Off,
            )],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "qsai_providers_test_{}_{}",
            tag,
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn sample_models() -> Vec<ModelConfig> {
        vec![preset_model(
            "deepseek-flash",
            "DeepSeek V4.1 Flash",
            "deepseek-flash",
            CoordNorm::Pixel,
            CallStyle::Tools,
            32768,
            Some("low"),
            PassReasoning::Auto,
        )]
    }

    fn provider_input(
        id: Option<&str>,
        name: &str,
        api_base: &str,
        api_key: Option<&str>,
    ) -> ProviderInput {
        ProviderInput {
            id: id.map(str::to_string),
            name: name.to_string(),
            api_base: api_base.to_string(),
            api_key: api_key.map(str::to_string),
            clear_api_key: None,
            models: sample_models(),
        }
    }

    #[test]
    fn fresh_store_starts_empty_and_first_saved_provider_is_selected() {
        let dir = temp_dir("fresh");
        let mut store = ProviderStore::load(&dir);
        assert!(!dir.join(PROVIDERS_FILE).exists());
        let view = store.view();
        assert!(view.providers.is_empty());
        assert_eq!(view.active_provider, "");
        assert_eq!(view.active_model, "");
        assert_eq!(view.runtime, RuntimeSettings::default());
        assert_eq!(view.runtime.api_timeout, 15);
        assert_eq!(view.runtime.wait_max, 10);
        assert_eq!(view.runtime.max_steps, 25);
        assert_eq!(view.runtime.img_quality, 88);
        assert_eq!(view.runtime.history_img_mode, HistoryImgMode::Recent2);
        assert_eq!(view.runtime.history_img_max, 6);
        assert!(!view.runtime.keep_think);
        assert!(!view.presets.is_empty());
        assert!(store
            .active_config()
            .unwrap_err()
            .contains("尚未配置任何提供商"));

        store
            .save_provider(provider_input(
                None,
                "DeepSeek 官方",
                "https://api.deepseek.com/",
                Some("sk-test-secret"),
            ))
            .unwrap();
        let view = store.view();
        assert_eq!(view.active_provider, "deepseek");
        assert_eq!(view.active_model, "deepseek-flash");
        assert_eq!(view.providers.len(), 1);
        let custom = &view.providers[0];
        assert_eq!(custom.api_base, "https://api.deepseek.com");
        assert!(custom.api_key_set);
        assert!(!serde_json::to_string(&view)
            .unwrap()
            .contains("sk-test-secret"));
        assert!(dir.join(PROVIDERS_FILE).is_file());

        let cfg = store.active_config().unwrap();
        assert_eq!(cfg.api_base, "https://api.deepseek.com");
        assert_eq!(cfg.model, "deepseek-flash");
        assert_eq!(cfg.api_key, "sk-test-secret");
        assert_eq!(cfg.coord_norm, CoordNorm::Pixel);
        assert_eq!(cfg.call_style, CallStyle::Tools);
        assert_eq!(cfg.max_tokens, 32768);
        assert_eq!(cfg.reasoning_effort.as_deref(), Some("low"));
        assert!(cfg.is_deepseek);
        assert_eq!(cfg.enable_thinking_field, "thinking");
        assert_eq!(cfg.api_timeout, 15);
        assert_eq!(cfg.wait_max, 10);
        assert_eq!(cfg.max_steps, 25);
        assert_eq!(cfg.img_quality, 88);
        assert_eq!(cfg.history_img_mode, HistoryImgMode::Recent2);
        assert_eq!(cfg.history_img_max, 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_select_and_reload_multiple_providers() {
        let dir = temp_dir("multi");
        let mut store = ProviderStore::load(&dir);
        store
            .save_provider(provider_input(
                None,
                "DeepSeek 官方",
                "https://api.deepseek.com",
                Some("sk-deepseek"),
            ))
            .unwrap();

        let mut qwen = provider_input(
            None,
            "Qwen3-VL",
            "https://dashscope.aliyuncs.com/compatible-mode/v1",
            Some("sk-qwen"),
        );
        qwen.models = vec![preset_model(
            "qwen3-vl-flash",
            "Qwen3-VL Flash",
            "qwen3-vl-flash",
            CoordNorm::Norm1000,
            CallStyle::Tools,
            8192,
            None,
            PassReasoning::Auto,
        )];
        store.save_provider(qwen).unwrap();
        let view = store.view();
        assert_eq!(view.providers.len(), 2);
        // 已选中的第一个提供商保持不变
        assert_eq!(view.active_provider, "deepseek");
        assert_eq!(view.active_model, "deepseek-flash");

        store.select("qwen3-vl", "qwen3-vl-flash").unwrap();
        let cfg = store.active_config().unwrap();
        assert_eq!(
            cfg.api_base,
            "https://dashscope.aliyuncs.com/compatible-mode/v1"
        );
        assert_eq!(cfg.model, "qwen3-vl-flash");
        assert_eq!(cfg.api_key, "sk-qwen");
        assert_eq!(cfg.coord_norm, CoordNorm::Norm1000);
        assert!(!cfg.is_deepseek);
        assert_eq!(cfg.enable_thinking_field, "enable_thinking");

        // 重新加载后仍记住选择
        let store2 = ProviderStore::load(&dir);
        let sel = store2.active_selection();
        assert_eq!(sel.provider_id, "qwen3-vl");
        assert_eq!(sel.model_id, "qwen3-vl-flash");
        assert_eq!(store2.active_config().unwrap().model, "qwen3-vl-flash");
        assert!(!serde_json::to_string(&store2.view())
            .unwrap()
            .contains("sk-qwen"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_provider_keeps_key_unless_cleared_or_replaced() {
        let dir = temp_dir("edit");
        let mut store = ProviderStore::load(&dir);
        store
            .save_provider(provider_input(
                None,
                "DeepSeek 官方",
                "https://api.deepseek.com",
                Some("sk-test-secret"),
            ))
            .unwrap();

        let mut edit = provider_input(
            Some("deepseek"),
            "DeepSeek 改名",
            "https://api.deepseek.com",
            None,
        );
        edit.models[0].max_tokens = 16384;
        store.save_provider(edit).unwrap();
        let cfg = store.active_config().unwrap();
        assert_eq!(cfg.api_key, "sk-test-secret");
        assert_eq!(cfg.max_tokens, 16384);
        assert_eq!(store.active_selection().provider_name, "DeepSeek 改名");

        let mut clear = provider_input(
            Some("deepseek"),
            "DeepSeek 改名",
            "https://api.deepseek.com",
            None,
        );
        clear.clear_api_key = Some(true);
        store.save_provider(clear).unwrap();
        assert!(store
            .active_config()
            .unwrap_err()
            .contains("未配置 API 密钥"));
        let file_raw = fs::read_to_string(dir.join(PROVIDERS_FILE)).unwrap();
        assert!(!file_raw.contains("sk-test-secret"));

        let mut replaced = provider_input(
            Some("deepseek"),
            "DeepSeek 改名",
            "https://api.deepseek.com",
            Some("sk-new-key"),
        );
        replaced.clear_api_key = Some(false);
        store.save_provider(replaced).unwrap();
        assert_eq!(store.active_config().unwrap().api_key, "sk-new-key");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_settings_are_validated_persisted_and_applied() {
        let dir = temp_dir("runtime");
        let mut store = ProviderStore::load(&dir);
        store
            .save_provider(provider_input(
                None,
                "DeepSeek 官方",
                "https://api.deepseek.com",
                Some("sk-test"),
            ))
            .unwrap();

        let rt = RuntimeSettings {
            api_timeout: 22,
            wait_max: 7,
            max_steps: 9,
            img_quality: 75,
            history_img_mode: HistoryImgMode::TextOnly,
            history_img_max: 3,
            keep_think: true,
        };
        store.save_runtime(rt.clone()).unwrap();
        let cfg = store.active_config().unwrap();
        assert_eq!(cfg.api_timeout, 22);
        assert_eq!(cfg.wait_max, 7);
        assert_eq!(cfg.max_steps, 9);
        assert_eq!(cfg.img_quality, 75);
        assert_eq!(cfg.history_img_mode, HistoryImgMode::TextOnly);
        assert_eq!(cfg.history_img_max, 3);
        assert!(cfg.keep_think);

        let store2 = ProviderStore::load(&dir);
        assert_eq!(store2.view().runtime, rt);
        assert_eq!(store2.active_config().unwrap().max_steps, 9);
        let raw = fs::read_to_string(dir.join(PROVIDERS_FILE)).unwrap();
        assert!(raw.contains("\"runtime\""));
        assert!(raw.contains("\"history_img_mode\": \"text_only\""));

        let bad_timeout = RuntimeSettings {
            api_timeout: 0,
            ..rt.clone()
        };
        assert!(store.save_runtime(bad_timeout).is_err());
        let bad_quality = RuntimeSettings {
            img_quality: 0,
            ..rt.clone()
        };
        assert!(store.save_runtime(bad_quality).is_err());
        let bad_steps = RuntimeSettings { max_steps: 0, ..rt };
        assert!(store.save_runtime(bad_steps).is_err());
        // 校验失败不应改动已保存的设置
        assert_eq!(store.view().runtime.api_timeout, 22);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validation_and_delete_rules() {
        let dir = temp_dir("validate");
        let mut store = ProviderStore::load(&dir);

        let mut bad = provider_input(None, "Bad", "ftp://example.com", Some("k"));
        assert!(store.save_provider(bad.clone()).is_err());
        bad.api_base = "https://example.com/v1".to_string();
        let mut empty_models = bad.clone();
        empty_models.models.clear();
        assert!(store.save_provider(empty_models).is_err());

        let mut bad_scale = bad.clone();
        bad_scale.models[0].img_scale = 1.5;
        assert!(store.save_provider(bad_scale).is_err());

        let mut bad_effort = bad.clone();
        bad_effort.models[0].reasoning_effort = Some("turbo".to_string());
        assert!(store.save_provider(bad_effort).is_err());

        let mut bad_field = bad.clone();
        bad_field.models[0].enable_thinking_field = Some("foo".to_string());
        assert!(store.save_provider(bad_field).is_err());

        let mut bad_temp = bad.clone();
        bad_temp.models[0].temperature = Some(3.0);
        assert!(store.save_provider(bad_temp).is_err());

        store
            .save_provider(provider_input(
                None,
                "A",
                "https://a.example/v1",
                Some("ka"),
            ))
            .unwrap();
        let mut b = provider_input(None, "B", "https://b.example/v1", Some("kb"));
        b.models[0].id = "b-model".to_string();
        b.models[0].model = "b-model".to_string();
        store.save_provider(b).unwrap();
        assert_eq!(store.view().active_provider, "a");

        store.delete_provider("a").unwrap();
        assert_eq!(store.view().active_provider, "b");
        assert_eq!(store.active_selection().provider_name, "B");
        assert_eq!(store.active_config().unwrap().api_key, "kb");
        assert!(store.delete_provider("missing").is_err());

        store.delete_provider("b").unwrap();
        let view = store.view();
        assert!(view.providers.is_empty());
        assert_eq!(view.active_provider, "");
        assert!(store
            .active_config()
            .unwrap_err()
            .contains("尚未配置任何提供商"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn frontend_json_contract_matches_serde() {
        let v = serde_json::to_value(&presets()[0]).unwrap();
        assert_eq!(v["models"][0]["coord_norm"], "pixel");
        assert_eq!(v["models"][0]["call_style"], "tools");
        assert_eq!(v["models"][0]["pass_reasoning"], "auto");
        assert_eq!(v["models"][0]["reasoning_effort"], "low");
        assert_eq!(v["models"][0]["img_scale"], 1.0);
        assert!(v["models"][0].get("temperature").is_none());
        assert!(v.get("api_key_env").is_none());

        let input: ProviderInput = serde_json::from_value(serde_json::json!({
            "id": null,
            "name": "x",
            "api_base": "https://x/v1",
            "api_key": null,
            "clear_api_key": false,
            "models": [{
                "id": "",
                "name": "",
                "model": "m",
                "coord_norm": "norm1000",
                "call_style": "tools",
                "img_scale": 1,
                "max_tokens": 8192,
                "temperature": null,
                "enable_thinking": null,
                "enable_thinking_field": null,
                "reasoning_effort": "low",
                "pass_reasoning": "auto"
            }]
        }))
        .unwrap();
        assert_eq!(input.models[0].coord_norm, CoordNorm::Norm1000);
        assert_eq!(input.models[0].reasoning_effort.as_deref(), Some("low"));

        let rt = serde_json::to_value(RuntimeSettings::default()).unwrap();
        assert_eq!(rt["api_timeout"], 15);
        assert_eq!(rt["wait_max"], 10);
        assert_eq!(rt["max_steps"], 25);
        assert_eq!(rt["img_quality"], 88);
        assert_eq!(rt["history_img_mode"], "recent2");
        assert_eq!(rt["history_img_max"], 6);
        assert_eq!(rt["keep_think"], false);
        assert!(rt.get("capture_visible").is_none());

        let view = serde_json::to_value(ProvidersView {
            active_provider: "p".into(),
            active_model: "m".into(),
            providers: vec![ProviderView {
                id: "p".into(),
                name: "P".into(),
                api_base: "https://x/v1".into(),
                api_key_set: true,
                models: sample_models(),
                error: None,
            }],
            presets: presets(),
            runtime: RuntimeSettings::default(),
            voice: VoiceSettings::default(),
            base_dir: ".".into(),
            error: None,
        })
        .unwrap();
        assert!(view["providers"][0].get("api_key_env").is_none());
        assert!(view["providers"][0].get("api_key").is_none());
        assert!(view.get("runtime").is_some());
    }

    #[test]
    fn voice_settings_persist_and_resolve_runtime() {
        let dir = temp_dir("voice");
        let mut store = ProviderStore::load(&dir);
        store
            .save_provider(provider_input(
                None,
                "DeepSeek 官方",
                "https://api.deepseek.com",
                Some("sk-voice-secret"),
            ))
            .unwrap();
        let voice = VoiceSettings {
            judge_enabled: true,
            asr_provider: "deepseek".into(),
            judge_provider: "deepseek".into(),
            judge_model: "deepseek-flash".into(),
        };
        store.save_voice_settings(voice.clone()).unwrap();
        let reloaded = ProviderStore::load(&dir);
        assert_eq!(reloaded.view().voice, voice);
        let view_json = serde_json::to_string(&reloaded.view()).unwrap();
        assert!(!view_json.contains("sk-voice-secret"));
        let rt = reloaded.voice_runtime().unwrap();
        assert_eq!(rt.asr_url, "https://api.deepseek.com/v1/tools/asr");
        assert_eq!(rt.asr_key, "sk-voice-secret");
        assert_eq!(rt.judge.as_ref().unwrap().model, "deepseek-flash");
        assert_eq!(rt.judge.as_ref().unwrap().api_key, "sk-voice-secret");

        let bad = VoiceSettings {
            judge_enabled: true,
            asr_provider: "deepseek".into(),
            judge_provider: "deepseek".into(),
            judge_model: "missing-model".into(),
        };
        assert!(store.save_voice_settings(bad).is_err());

        // 语音识别仅支持 DeepSeek 官方接口：其他提供商的 API Base 不能用于 ASR
        store
            .save_provider(provider_input(
                None,
                "OpenCode Go",
                "https://opencode.ai/inference/go/v1",
                Some("sk-other"),
            ))
            .unwrap();
        let bad_asr = VoiceSettings {
            judge_enabled: true,
            asr_provider: "opencode-go".into(),
            judge_provider: "deepseek".into(),
            judge_model: "deepseek-flash".into(),
        };
        let err = store.save_voice_settings(bad_asr).unwrap_err();
        assert!(
            err.contains("DeepSeek 官方接口"),
            "unexpected error: {}",
            err
        );
        assert_eq!(store.view().voice.asr_provider, "deepseek");

        // 可关闭判定 AI：不校验判定模型，运行时 judge 为 None，转写文本直接作为指令
        let no_judge = VoiceSettings {
            judge_enabled: false,
            asr_provider: "deepseek".into(),
            judge_provider: String::new(),
            judge_model: String::new(),
        };
        store.save_voice_settings(no_judge.clone()).unwrap();
        let rt = ProviderStore::load(&dir).voice_runtime().unwrap();
        assert!(rt.judge.is_none());
        assert_eq!(rt.judge_provider_name, "");
        assert_eq!(rt.judge_model, "");
        assert!(!store.view().voice.judge_enabled);

        store.delete_provider("deepseek").unwrap();
        let after_delete = store.view().voice;
        assert_eq!(after_delete.asr_provider, "");
        assert_eq!(after_delete.judge_provider, "");
        assert_eq!(after_delete.judge_model, "");
        assert!(!after_delete.judge_enabled);
        assert!(VoiceSettings::default().judge_enabled);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn voice_settings_without_judge_enabled_default_to_enabled() {
        let dir = temp_dir("voice-default");
        fs::write(
            dir.join(PROVIDERS_FILE),
            r#"{"version":1,"voice":{"asr_provider":"deepseek","judge_provider":"deepseek","judge_model":"deepseek-flash"}}"#,
        )
        .unwrap();
        let store = ProviderStore::load(&dir);
        assert!(store.view().voice.judge_enabled);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_providers_file_falls_back_with_error_and_backup_on_save() {
        let dir = temp_dir("badfile");
        fs::write(dir.join(PROVIDERS_FILE), "{ not json").unwrap();
        let mut store = ProviderStore::load(&dir);
        let view = store.view();
        assert!(view.providers.is_empty());
        assert!(view.error.as_deref().unwrap_or("").contains("解析失败"));
        assert!(store.active_config().is_err());
        store
            .save_provider(provider_input(
                None,
                "DeepSeek 官方",
                "https://api.deepseek.com",
                Some("sk-x"),
            ))
            .unwrap();
        assert!(dir.join("providers.json.bak").is_file());
        let reloaded = ProviderStore::load(&dir);
        assert!(reloaded.view().error.is_none());
        assert_eq!(reloaded.view().providers.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn presets_include_computer_use_models_and_exclude_opencode_go() {
        let list = presets();
        let keys: Vec<&str> = list.iter().map(|p| p.key.as_str()).collect();
        assert!(!keys.contains(&"opencode-go"));
        assert!(!keys.contains(&"openrouter-ling"));
        assert!(list
            .iter()
            .all(|p| p.api_key.is_empty() || p.api_key == "EMPTY"));
        for expect in [
            "deepseek",
            "openai",
            "anthropic",
            "gemini",
            "qwen-dashscope",
            "zhipu-glmv",
            "moonshot-kimi",
            "doubao-seed",
            "ui-tars-2-ark",
            "ui-tars-local",
            "holo2-local",
            "ui-venus-local",
            "gui-owl-local",
            "mai-ui-local",
        ] {
            assert!(keys.contains(&expect), "missing preset {}", expect);
        }
        let glm = list.iter().find(|p| p.key == "zhipu-glmv").unwrap().models[0].clone();
        assert_eq!(glm.enable_thinking_field.as_deref(), Some("thinking"));
        let mai = list
            .iter()
            .find(|p| p.key == "mai-ui-local")
            .unwrap()
            .models[0]
            .clone();
        assert_eq!(mai.coord_norm, CoordNorm::Norm1000);
        assert_eq!(mai.call_style, CallStyle::Text);
        let holo = list.iter().find(|p| p.key == "holo2-local").unwrap().models[0].clone();
        assert_eq!(holo.coord_norm, CoordNorm::Norm1000);
        assert_eq!(holo.call_style, CallStyle::Text);
    }

    #[test]
    fn kimi_and_glm_detect_thinking_object_and_reasoning_passback() {
        let dir = temp_dir("thinking_detect");
        let mut store = ProviderStore::load(&dir);
        let mut kimi = provider_input(None, "Kimi", "https://api.moonshot.cn/v1", Some("sk-kimi"));
        kimi.models = vec![preset_model(
            "kimi-k2.6",
            "Kimi K2.6",
            "kimi-k2.6",
            CoordNorm::Norm1000,
            CallStyle::Tools,
            16384,
            None,
            PassReasoning::Auto,
        )];
        store.save_provider(kimi).unwrap();
        let cfg = store.active_config().unwrap();
        assert_eq!(cfg.enable_thinking_field, "thinking");
        assert!(cfg.should_pass_reasoning(true));
        assert!(!cfg.should_pass_reasoning(false));

        let mut glm = provider_input(
            None,
            "GLM",
            "https://open.bigmodel.cn/api/paas/v4",
            Some("sk-glm"),
        );
        glm.models = vec![preset_model(
            "glm-4.6v",
            "GLM-4.6V",
            "glm-4.6v",
            CoordNorm::Norm1000,
            CallStyle::Tools,
            16384,
            None,
            PassReasoning::Auto,
        )];
        store.save_provider(glm).unwrap();
        store.select("glm", "glm-4.6v").unwrap();
        let cfg = store.active_config().unwrap();
        assert_eq!(cfg.enable_thinking_field, "thinking");
        assert!(cfg.should_pass_reasoning(true));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_file_with_env_active_falls_back_to_first_gui_provider() {
        let dir = temp_dir("legacy");
        fs::write(
            dir.join(PROVIDERS_FILE),
            serde_json::json!({
                "version": 1,
                "active": {"provider": "env", "model": "env-model"},
                "providers": [{
                    "id": "deepseek",
                    "name": "DeepSeek",
                    "api_base": "https://api.deepseek.com",
                    "api_key": "sk-legacy",
                    "api_key_env": "DEEPSEEK_API_KEY",
                    "models": [{
                        "id": "deepseek-flash",
                        "name": "DeepSeek",
                        "model": "deepseek-flash",
                        "coord_norm": "pixel",
                        "call_style": "tools",
                        "img_scale": 1.0,
                        "max_tokens": 8192,
                        "pass_reasoning": "auto"
                    }]
                }]
            })
            .to_string(),
        )
        .unwrap();
        let store = ProviderStore::load(&dir);
        let view = store.view();
        assert_eq!(view.active_provider, "deepseek");
        assert_eq!(view.active_model, "deepseek-flash");
        assert_eq!(view.runtime, RuntimeSettings::default());
        let cfg = store.active_config().unwrap();
        assert_eq!(cfg.api_key, "sk-legacy");
        assert_eq!(cfg.api_timeout, 15);
        let _ = fs::remove_dir_all(&dir);
    }
}
