use serde::{Deserialize, Serialize};
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordNorm {
    #[serde(rename = "pixel")]
    Pixel,
    #[serde(rename = "norm1000")]
    Norm1000,
    /// 0.0~1.0 归一化坐标（MAI-UI 等模型输出的 [0,1] 坐标）。
    #[serde(rename = "norm1")]
    Norm1,
}

impl CoordNorm {
    pub fn as_str(&self) -> &'static str {
        match self {
            CoordNorm::Pixel => "pixel",
            CoordNorm::Norm1000 => "norm1000",
            CoordNorm::Norm1 => "norm1",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryImgMode {
    #[serde(rename = "full")]
    Full,
    #[serde(rename = "recent2")]
    Recent2,
    #[serde(rename = "text_only")]
    TextOnly,
}

impl HistoryImgMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            HistoryImgMode::Full => "full",
            HistoryImgMode::Recent2 => "recent2",
            HistoryImgMode::TextOnly => "text_only",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallStyle {
    #[serde(rename = "tools")]
    Tools,
    #[serde(rename = "text")]
    Text,
}

impl CallStyle {
    pub fn as_str(&self) -> &'static str {
        match self {
            CallStyle::Tools => "tools",
            CallStyle::Text => "text",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PassReasoning {
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "on")]
    On,
    #[serde(rename = "off")]
    Off,
}

impl PassReasoning {
    pub fn as_str(&self) -> &'static str {
        match self {
            PassReasoning::Auto => "auto",
            PassReasoning::On => "on",
            PassReasoning::Off => "off",
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub base_dir: PathBuf,
    pub api_base: String,
    pub model: String,
    pub api_key: String,
    pub api_timeout: u64,
    pub max_steps: u32,
    pub wait_max: u32,
    pub img_scale: f64,
    pub img_quality: u8,
    pub coord_norm: CoordNorm,
    pub history_img_mode: HistoryImgMode,
    pub keep_think: bool,
    pub is_deepseek: bool,
    pub is_opencode_go: bool,
    pub opencode_session: String,
    pub enable_thinking: Option<bool>,
    pub enable_thinking_field: String,
    pub reasoning_effort: Option<String>,
    pub pass_reasoning: PassReasoning,
    pub max_tokens: u32,
    pub temperature: Option<f64>,
    pub call_style: CallStyle,
    pub history_img_max: usize,
}

// 手动实现 Debug：绝不把 API_KEY 写进日志/错误信息。
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("base_dir", &self.base_dir)
            .field("api_base", &mask_url(&self.api_base))
            .field("model", &self.model)
            .field("api_key", &"***")
            .field("api_timeout", &self.api_timeout)
            .field("max_steps", &self.max_steps)
            .field("wait_max", &self.wait_max)
            .field("img_scale", &self.img_scale)
            .field("img_quality", &self.img_quality)
            .field("coord_norm", &self.coord_norm)
            .field("history_img_mode", &self.history_img_mode)
            .field("keep_think", &self.keep_think)
            .field("is_deepseek", &self.is_deepseek)
            .field("is_opencode_go", &self.is_opencode_go)
            .field("enable_thinking", &self.enable_thinking)
            .field("enable_thinking_field", &self.enable_thinking_field)
            .field("reasoning_effort", &self.reasoning_effort)
            .field("pass_reasoning", &self.pass_reasoning)
            .field("max_tokens", &self.max_tokens)
            .field("temperature", &self.temperature)
            .field("call_style", &self.call_style)
            .field("history_img_max", &self.history_img_max)
            .finish()
    }
}

impl Config {
    /// 内置默认配置：所有可调参数均可在图形界面“设置 → 全局运行设置”和各模型配置中修改。
    pub fn builtin_defaults(base_dir: &Path) -> Config {
        Config {
            base_dir: base_dir.to_path_buf(),
            api_base: String::new(),
            model: String::new(),
            api_key: String::new(),
            api_timeout: 15,
            max_steps: 25,
            wait_max: 10,
            img_scale: 1.0,
            img_quality: 88,
            coord_norm: CoordNorm::Pixel,
            history_img_mode: HistoryImgMode::Recent2,
            keep_think: false,
            is_deepseek: false,
            is_opencode_go: false,
            opencode_session: uuid::Uuid::new_v4().to_string(),
            enable_thinking: None,
            enable_thinking_field: "enable_thinking".to_string(),
            reasoning_effort: None,
            pass_reasoning: PassReasoning::Auto,
            max_tokens: 8192,
            temperature: None,
            call_style: CallStyle::Tools,
            history_img_max: 6,
        }
    }

    pub fn enable_thinking_display(&self) -> String {
        match self.enable_thinking {
            Some(true) => "on".to_string(),
            Some(false) => "off".to_string(),
            None => "未发送".to_string(),
        }
    }

    pub fn reasoning_effort_display(&self) -> String {
        self.reasoning_effort
            .clone()
            .unwrap_or_else(|| "未发送".to_string())
    }

    pub fn temperature_display(&self) -> String {
        match self.temperature {
            Some(t) => format!("{}", t),
            None => "模型默认".to_string(),
        }
    }

    /// 月之暗面 Kimi K2.5 / K2.6 / K3 等 thinking 模型：使用 `{"type": ...}` 思考字段，
    /// 且开启思考时多轮工具调用必须把历史 `reasoning_content` 原样回传。
    pub fn is_moonshot_thinking(&self) -> bool {
        let base = self.api_base.to_lowercase();
        let model = self.model.to_lowercase();
        base.contains("moonshot")
            || model.starts_with("kimi-k2.5")
            || model.starts_with("kimi-k2.6")
            || model.starts_with("kimi-k2-thinking")
            || model.starts_with("kimi-k3")
    }

    /// 智谱 GLM-V / GLM 思考模型：thinking 字段为 `{"type": "enabled" | "disabled"}`。
    pub fn is_zhipu_thinking(&self) -> bool {
        let base = self.api_base.to_lowercase();
        let model = self.model.to_lowercase();
        base.contains("bigmodel.cn")
            || base.contains("api.z.ai")
            || model.starts_with("glm-4.5v")
            || model.starts_with("glm-4.6v")
            || model.starts_with("glm-5v")
            || model.starts_with("glm-4.1v")
            || model.starts_with("glm-5")
            || model.starts_with("glm-4.7")
    }

    /// 是否需要把思考字段组装成 `{"type": "enabled" | "disabled"}` 对象。
    pub fn uses_thinking_object(&self) -> bool {
        self.is_deepseek || self.is_moonshot_thinking() || self.is_zhipu_thinking()
    }

    /// 是否需要把历史 reasoning_content 回传给 API（tools 模式）。
    pub fn should_pass_reasoning(&self, use_tools: bool) -> bool {
        use_tools
            && (self.pass_reasoning == PassReasoning::On
                || (self.pass_reasoning == PassReasoning::Auto
                    && (self.is_deepseek
                        || self.is_moonshot_thinking()
                        || self.is_zhipu_thinking())
                    && self.enable_thinking != Some(false)))
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ConfigSummary {
    pub ok: bool,
    pub error: Option<String>,
    pub base_dir: String,
    /// 当前选中的提供商 / 模型（由 ProviderStore 填充）。
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
    pub model: String,
    pub api_base: String,
    pub api_key_set: bool,
    pub call_style: String,
    pub coord_norm: String,
    pub img_scale: f64,
    pub img_quality: u8,
    pub api_timeout: u64,
    pub wait_max: u32,
    pub max_steps: u32,
    pub max_tokens: u32,
    pub temperature: Option<f64>,
    pub history_img_mode: String,
    pub history_img_max: usize,
    pub keep_think: bool,
    pub enable_thinking: String,
    pub enable_thinking_field: String,
    pub reasoning_effort: String,
    pub pass_reasoning: String,
    pub is_deepseek: bool,
    pub is_opencode_go: bool,
}

impl ConfigSummary {
    pub fn from_result(res: &Result<Config, String>, base_dir: &Path) -> Self {
        match res {
            Ok(c) => Self {
                ok: true,
                error: None,
                base_dir: c.base_dir.display().to_string(),
                provider_id: String::new(),
                provider_name: String::new(),
                model_id: String::new(),
                model: c.model.clone(),
                api_base: mask_url(&c.api_base),
                api_key_set: !c.api_key.is_empty(),
                call_style: c.call_style.as_str().to_string(),
                coord_norm: c.coord_norm.as_str().to_string(),
                img_scale: c.img_scale,
                img_quality: c.img_quality,
                api_timeout: c.api_timeout,
                wait_max: c.wait_max,
                max_steps: c.max_steps,
                max_tokens: c.max_tokens,
                temperature: c.temperature,
                history_img_mode: c.history_img_mode.as_str().to_string(),
                history_img_max: c.history_img_max,
                keep_think: c.keep_think,
                enable_thinking: c.enable_thinking_display(),
                enable_thinking_field: c.enable_thinking_field.clone(),
                reasoning_effort: c.reasoning_effort_display(),
                pass_reasoning: c.pass_reasoning.as_str().to_string(),
                is_deepseek: c.is_deepseek,
                is_opencode_go: c.is_opencode_go,
            },
            Err(e) => Self {
                ok: false,
                error: Some(e.clone()),
                base_dir: base_dir.display().to_string(),
                provider_id: String::new(),
                provider_name: String::new(),
                model_id: String::new(),
                model: "-".to_string(),
                api_base: "-".to_string(),
                api_key_set: false,
                call_style: "-".to_string(),
                coord_norm: "-".to_string(),
                img_scale: 1.0,
                img_quality: 0,
                api_timeout: 0,
                wait_max: 0,
                max_steps: 0,
                max_tokens: 0,
                temperature: None,
                history_img_mode: "-".to_string(),
                history_img_max: 0,
                keep_think: false,
                enable_thinking: "-".to_string(),
                enable_thinking_field: "-".to_string(),
                reasoning_effort: "-".to_string(),
                pass_reasoning: "-".to_string(),
                is_deepseek: false,
                is_opencode_go: false,
            },
        }
    }
}

/// 定位数据目录（`providers.json`、`logs/`、`photos/` 存放位置）：
/// 1. 可执行文件所在目录或当前工作目录及其祖先中存在 `providers.json` 的目录；
/// 2. 项目根目录（包含 `src-tauri/tauri.conf.json` 的目录）；
/// 3. 可执行文件所在目录（安装版即 exe 同目录），再退回当前工作目录。
///
/// 不再读取 `.env` 或任何环境变量配置；所有配置均在图形界面中完成。
pub fn find_base_dir() -> PathBuf {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            starts.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = env::current_dir() {
        if !starts.iter().any(|p| p == &cwd) {
            starts.push(cwd);
        }
    }
    for start in &starts {
        for anc in start.ancestors().take(10) {
            if anc.join("providers.json").is_file() {
                return anc.to_path_buf();
            }
        }
    }
    for start in &starts {
        for anc in start.ancestors().take(10) {
            if anc.join("src-tauri").join("tauri.conf.json").is_file() {
                return anc.to_path_buf();
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        // Linux 系统级安装（如 /usr/bin）目录不可写：回退到 XDG 配置目录。
        let exe_dir = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let writable = exe_dir.as_deref().map(dir_is_writable).unwrap_or(false);
        if !writable {
            if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
                return PathBuf::from(xdg).join("qsai-desktop-automation");
            }
            if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
                return PathBuf::from(home)
                    .join(".config")
                    .join("qsai-desktop-automation");
            }
        }
    }
    starts
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(target_os = "linux")]
fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".qsai-write-test-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// OpenCode 兼容网关判定：自定义添加的 API Base 只要包含 `opencode`（不区分大小写），
/// 就自动附加 `x-opencode-session` 会话头与专用 User-Agent。
pub fn is_opencode_go_base(api_base: &str) -> bool {
    api_base.to_lowercase().contains("opencode")
}

/// 日志用：隐藏 URL 查询串（防个别服务商把 token 拼在 URL 里被记入日志）。
pub fn mask_url(url: &str) -> String {
    match url.find('?') {
        Some(idx) => format!("{}?***", &url[..idx]),
        None => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_url_hides_query() {
        assert_eq!(
            mask_url("https://x.com/v1?token=abc"),
            "https://x.com/v1?***"
        );
        assert_eq!(mask_url("https://x.com/v1"), "https://x.com/v1");
    }

    #[test]
    fn opencode_go_detection_matches_any_address_containing_opencode() {
        assert!(is_opencode_go_base("https://opencode.ai/inference/go/v1"));
        assert!(is_opencode_go_base(
            "https://mirror.example.com/OpenCode/v1"
        ));
        assert!(!is_opencode_go_base("https://api.openai.com/v1"));
        assert!(!is_opencode_go_base("https://api.deepseek.com"));
    }

    #[test]
    fn builtin_defaults_are_gui_editable_defaults() {
        let c = Config::builtin_defaults(Path::new("."));
        assert_eq!(c.api_timeout, 15);
        assert_eq!(c.wait_max, 10);
        assert_eq!(c.max_steps, 25);
        assert_eq!(c.img_quality, 88);
        assert_eq!(c.history_img_mode, HistoryImgMode::Recent2);
        assert_eq!(c.history_img_max, 6);
        assert!(!c.keep_think);
    }

    #[test]
    fn config_debug_redacts_key() {
        let mut c = Config::builtin_defaults(Path::new("."));
        c.api_base = "https://example.com/v1".into();
        c.model = "m".into();
        c.api_key = "super-secret-key".into();
        let s = format!("{:?}", c);
        assert!(!s.contains("super-secret-key"));
    }
}
