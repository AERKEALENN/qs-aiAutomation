use crate::config::{Config, CoordNorm};
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE, USER_AGENT};
use reqwest::Client;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Default)]
pub struct Usage {
    pub prompt: Option<u64>,
    pub completion: Option<u64>,
    pub total: Option<u64>,
    pub cached: Option<u64>,
    pub reasoning: Option<u64>,
}

fn get_u64(v: &Value, key: &str) -> Option<u64> {
    let x = v.get(key)?;
    x.as_u64()
        .or_else(|| x.as_f64().map(|f| f as u64))
        .or_else(|| x.as_str().and_then(|s| s.parse::<u64>().ok()))
}

impl Usage {
    pub fn from_value(v: &Value) -> Self {
        let prompt = get_u64(v, "prompt_tokens");
        let completion = get_u64(v, "completion_tokens");
        let total = get_u64(v, "total_tokens");
        let mut cached = v
            .get("prompt_tokens_details")
            .and_then(|d| get_u64(d, "cached_tokens"));
        if cached.is_none() {
            cached = get_u64(v, "prompt_cache_hit_tokens");
        }
        let cached = cached.filter(|n| *n > 0);
        let reasoning = v
            .get("completion_tokens_details")
            .and_then(|d| get_u64(d, "reasoning_tokens"))
            .filter(|n| *n > 0);
        Usage {
            prompt,
            completion,
            total,
            cached,
            reasoning,
        }
    }

    pub fn to_log_string(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for (k, v) in [
            ("prompt", self.prompt),
            ("completion", self.completion),
            ("total", self.total),
            ("cached", self.cached),
            ("reasoning", self.reasoning),
        ] {
            if let Some(n) = v {
                parts.push(format!("'{}': {}", k, n));
            }
        }
        if parts.is_empty() {
            "端点未返回用量".to_string()
        } else {
            format!("{{{}}}", parts.join(", "))
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, Debug)]
pub struct ModelReply {
    pub content: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<Usage>,
    pub cost_secs: f64,
    pub first_token_secs: Option<f64>,
}

#[derive(Clone, Debug)]
pub enum ApiError {
    Cancelled,
    Other(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Cancelled => write!(f, "操作已取消"),
            ApiError::Other(e) => write!(f, "{}", e),
        }
    }
}

/// 构建 HTTP 客户端：无总超时（首 token 超时由 call_model 精确控制），
/// max_retries=0 的语义（不自动重试）。
pub fn build_http_client(cfg: &Config) -> Result<Client, String> {
    let mut headers = HeaderMap::new();
    let ua = if cfg.is_opencode_go {
        "QSai-Desktop-Automation/1.0"
    } else {
        "QSai-Desktop-Automation/2.0"
    };
    headers.insert(USER_AGENT, HeaderValue::from_static(ua));
    if cfg.is_opencode_go {
        headers.insert(
            HeaderName::from_static("x-opencode-session"),
            HeaderValue::from_str(&cfg.opencode_session)
                .map_err(|_| "OPENCODE_SESSION 含有非法字符".to_string())?,
        );
    }
    Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(cfg.api_timeout.max(1)))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败：{}", e))
}

fn point_schema(coord_spec: &str) -> Value {
    json!({
        "type": "object",
        "properties": {
            "x": {"type": "number"},
            "y": {"type": "number"}
        },
        "required": ["x", "y"],
        "description": coord_spec
    })
}

fn tool_def(name: &str, desc: &str, props: Value, required: Vec<&str>) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": desc,
            "parameters": {
                "type": "object",
                "properties": props,
                "required": required
            }
        }
    })
}

/// 动作空间 → OpenAI tools JSON Schema（CALL_STYLE=tools 时随请求发送）。
/// `model_w/model_h` 为当前发给模型的截图实际尺寸：pixel 模式下写进工具描述，
/// 让模型按真实像素网格报坐标，而不是猜测截图分辨率（缩放不为 1 时尤其重要）。
pub fn build_tools(cfg: &Config, model_w: u32, model_h: u32) -> Vec<Value> {
    let coord_spec = match cfg.coord_norm {
        CoordNorm::Norm1000 => {
            "Coordinates are normalized to the 0~999 range relative to the screenshot (0 = left/top edge, 999 = right/bottom edge)."
                .to_string()
        }
        CoordNorm::Norm1 => {
            "Coordinates are normalized to the 0.0~1.0 range relative to the screenshot (0.0 = left/top edge, 1.0 = right/bottom edge)."
                .to_string()
        }
        CoordNorm::Pixel => format!(
            "Coordinates are absolute pixels on the received screenshot. The current screenshot is exactly {}x{} pixels (width x height); use this {}x{} pixel grid. Earlier history screenshots may be smaller thumbnails.",
            model_w.max(1),
            model_h.max(1),
            model_w.max(1),
            model_h.max(1)
        ),
    };
    let coord_spec = coord_spec.as_str();
    let wait_desc = format!(
        "Wait for the UI to load. Defaults to {}s; pass wait_sec for shorter.",
        cfg.wait_max
    );
    vec![
        tool_def(
            "click",
            "Left-click the target point.",
            json!({"point": point_schema(coord_spec)}),
            vec!["point"],
        ),
        tool_def(
            "left_double",
            "Double-click the target point.",
            json!({"point": point_schema(coord_spec)}),
            vec!["point"],
        ),
        tool_def(
            "right_single",
            "Right-click the target point.",
            json!({"point": point_schema(coord_spec)}),
            vec!["point"],
        ),
        tool_def(
            "drag",
            "Drag from start_point to end_point.",
            json!({
                "start_point": point_schema(coord_spec),
                "end_point": point_schema(coord_spec)
            }),
            vec!["start_point", "end_point"],
        ),
        tool_def(
            "hotkey",
            "Press a key combination, e.g. 'ctrl a'.",
            json!({"key": {"type": "string"}}),
            vec!["key"],
        ),
        tool_def(
            "type",
            "Paste text at the current focus (supports Chinese; newlines in content are preserved).",
            json!({"content": {"type": "string"}}),
            vec!["content"],
        ),
        tool_def(
            "open_app",
            "Launch an app by name or path, or switch to it if it is already running (e.g. 'notepad', '微信', 'C:/.../x.exe').",
            json!({"name": {"type": "string"}}),
            vec!["name"],
        ),
        tool_def(
            "scroll",
            "Scroll the wheel. 1 notch ≈ 3 lines.",
            json!({
                "point": point_schema(coord_spec),
                "direction": {"type": "string", "enum": ["down", "up"]},
                "magnitude": {"type": "integer", "minimum": 1, "maximum": 20}
            }),
            vec![],
        ),
        tool_def(
            "wait",
            &wait_desc,
            json!({"wait_sec": {"type": "integer", "minimum": 1, "maximum": cfg.wait_max}}),
            vec![],
        ),
        tool_def(
            "finished",
            "Task complete. Summarize briefly in the message content.",
            json!({}),
            vec![],
        ),
        tool_def(
            "call_user",
            "Stuck; need human help. Explain in the message content.",
            json!({}),
            vec![],
        ),
    ]
}

/// OpenAI 新一代推理模型（GPT-5 / GPT-6 / o 系列）在 Chat Completions 上拒绝旧的
/// `max_tokens` 字段，必须改用 `max_completion_tokens`（否则 HTTP 400 unsupported_parameter）。
fn uses_max_completion_tokens(cfg: &Config) -> bool {
    let base = cfg.api_base.to_lowercase();
    let model = cfg.model.to_lowercase();
    base.contains("api.openai.com")
        || base.contains("openai.azure.com")
        || model.starts_with("gpt-5")
        || model.starts_with("gpt-6")
        || model.starts_with("o1")
        || model.starts_with("o3")
        || model.starts_with("o4")
}

/// 组装 OpenAI 兼容请求体（流式）。
pub fn build_request_body(
    cfg: &Config,
    messages: &[Value],
    tools: Option<&[Value]>,
    include_stream_options: bool,
) -> Value {
    let mut body = Map::new();
    body.insert("model".to_string(), json!(cfg.model));
    body.insert("messages".to_string(), Value::Array(messages.to_vec()));
    let max_tokens_key = if uses_max_completion_tokens(cfg) {
        "max_completion_tokens"
    } else {
        "max_tokens"
    };
    body.insert(max_tokens_key.to_string(), json!(cfg.max_tokens));
    body.insert("stream".to_string(), json!(true));
    if include_stream_options {
        body.insert("stream_options".to_string(), json!({"include_usage": true}));
    }
    if let Some(t) = cfg.temperature {
        body.insert("temperature".to_string(), json!(t));
    }
    if let Some(tl) = tools {
        body.insert("tools".to_string(), Value::Array(tl.to_vec()));
        body.insert("tool_choice".to_string(), json!("auto"));
    }
    if let Some(on) = cfg.enable_thinking {
        if cfg.enable_thinking_field == "thinking" {
            body.insert(
                "thinking".to_string(),
                json!({"type": if on { "enabled" } else { "disabled" }}),
            );
        } else {
            body.insert(cfg.enable_thinking_field.clone(), json!(on));
        }
    }
    if let Some(eff) = &cfg.reasoning_effort {
        body.insert("reasoning_effort".to_string(), json!(eff));
    }
    Value::Object(body)
}

fn timeout_err(cfg: &Config) -> String {
    format!("首 token 超时（{}s 内未收到模型输出）", cfg.api_timeout)
}

fn snippet(text: &str, max_chars: usize) -> String {
    if text.chars().count() > max_chars {
        let mut s: String = text.chars().take(max_chars).collect();
        s.push('…');
        s
    } else {
        text.to_string()
    }
}

async fn send_request(
    client: &Client,
    cfg: &Config,
    url: &str,
    body: &Value,
    cancel: &CancellationToken,
    deadline: Instant,
) -> Result<reqwest::Response, ApiError> {
    let mut req = client.post(url).bearer_auth(&cfg.api_key).json(body);
    if cfg.is_opencode_go {
        req = req.header("x-opencode-session", &cfg.opencode_session);
    }
    let send_fut = req.send();
    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(ApiError::Cancelled),
        r = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), send_fut) => match r {
            Err(_) => return Err(ApiError::Other(timeout_err(cfg))),
            Ok(Err(e)) => return Err(ApiError::Other(format!("请求失败：{}", e))),
            Ok(Ok(resp)) => resp,
        }
    };
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let text = tokio::select! {
            _ = cancel.cancelled() => return Err(ApiError::Cancelled),
            r = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), resp.text()) => match r {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => format!("(读取错误响应失败: {})", e),
                Err(_) => String::new(),
            }
        };
        return Err(ApiError::Other(format!(
            "HTTP {}：{}",
            status,
            snippet(text.trim(), 2000)
        )));
    }
    Ok(resp)
}

fn reply_from_non_stream(
    v: &Value,
    cost: f64,
    first_token_secs: Option<f64>,
) -> Result<ModelReply, ApiError> {
    if let Some(err) = v.get("error") {
        if !err.is_null() {
            return Err(ApiError::Other(format!("API 返回错误：{}", err)));
        }
    }
    let choices = v.get("choices").and_then(|c| c.as_array()).ok_or_else(|| {
        ApiError::Other(format!(
            "响应缺少 choices：{}",
            snippet(&v.to_string(), 300)
        ))
    })?;
    let message = choices
        .first()
        .and_then(|c| c.get("message"))
        .ok_or_else(|| {
            ApiError::Other(format!(
                "响应缺少 message：{}",
                snippet(&v.to_string(), 300)
            ))
        })?;
    let content = message
        .get("content")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let reasoning = message
        .get("reasoning_content")
        .and_then(|x| x.as_str())
        .or_else(|| message.get("reasoning").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let mut tool_calls: Vec<ToolCall> = Vec::new();
    if let Some(arr) = message.get("tool_calls").and_then(|x| x.as_array()) {
        for tc in arr {
            let id = tc
                .get("id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let fnv = tc.get("function");
            let name = fnv
                .and_then(|f| f.get("name"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let arguments = match fnv.and_then(|f| f.get("arguments")) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => other.to_string(),
            };
            tool_calls.push(ToolCall {
                id,
                name,
                arguments,
            });
        }
    }
    let usage = v
        .get("usage")
        .filter(|u| !u.is_null())
        .map(Usage::from_value);
    Ok(ModelReply {
        content,
        reasoning,
        tool_calls,
        usage,
        cost_secs: cost,
        first_token_secs,
    })
}

#[derive(Default)]
struct TcAccum {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Default)]
struct StreamAccum {
    content: String,
    reasoning: String,
    tc_parts: BTreeMap<usize, TcAccum>,
    usage: Option<Usage>,
    first_token_secs: Option<f64>,
    first_token_seen: bool,
}

impl StreamAccum {
    /// 处理一行 SSE；返回 Ok(true) 表示收到 [DONE]。
    /// `on_delta(kind, text)` 在收到正文字或思维链增量时回调（kind = "content" | "reasoning"）。
    fn feed_line(
        &mut self,
        line: &str,
        t0: Instant,
        on_delta: &mut (dyn FnMut(&str, &str) + Send),
    ) -> Result<bool, String> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(':') {
            return Ok(false);
        }
        let Some(data) = trimmed.strip_prefix("data:") else {
            return Ok(false);
        };
        let data = data.trim();
        if data == "[DONE]" {
            return Ok(true);
        }
        if data.is_empty() {
            return Ok(false);
        }
        let v: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Ok(false),
        };
        if let Some(err) = v.get("error") {
            if !err.is_null() {
                return Err(format!("API 流式错误：{}", err));
            }
        }
        if let Some(u) = v.get("usage") {
            if !u.is_null() {
                self.usage = Some(Usage::from_value(u));
            }
        }
        if let Some(choices) = v.get("choices").and_then(|c| c.as_array()) {
            for ch in choices {
                let Some(delta) = ch.get("delta") else {
                    continue;
                };
                let mut got = false;
                // 同一 chunk 同时带有思维链与正文时，先发思维链再发正文，保持展示顺序自然。
                if let Some(rc) = delta.get("reasoning_content").and_then(|x| x.as_str()) {
                    if !rc.is_empty() {
                        self.reasoning.push_str(rc);
                        on_delta("reasoning", rc);
                        got = true;
                    }
                }
                if let Some(c) = delta.get("content").and_then(|x| x.as_str()) {
                    if !c.is_empty() {
                        self.content.push_str(c);
                        on_delta("content", c);
                        got = true;
                    }
                }
                if let Some(tcs) = delta.get("tool_calls").and_then(|x| x.as_array()) {
                    for tc in tcs {
                        got = true;
                        let idx = tc.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                        let ent = self.tc_parts.entry(idx).or_default();
                        if let Some(id) = tc.get("id").and_then(|x| x.as_str()) {
                            if !id.is_empty() {
                                ent.id = id.to_string();
                            }
                        }
                        if let Some(fnv) = tc.get("function") {
                            if let Some(nm) = fnv.get("name").and_then(|x| x.as_str()) {
                                if !nm.is_empty() {
                                    // 标准流 name 只在首块出现；兼容个别网关每块重复完整 name，
                                    // 同时支持 name 被分片拼接的情况。
                                    if ent.name.is_empty() || nm.starts_with(&ent.name) {
                                        ent.name = nm.to_string();
                                    } else if !ent.name.ends_with(nm) {
                                        ent.name.push_str(nm);
                                    }
                                }
                            }
                            if let Some(arg) = fnv.get("arguments") {
                                if let Some(s) = arg.as_str() {
                                    if !s.is_empty() {
                                        ent.arguments.push_str(s);
                                    }
                                } else if !arg.is_null() {
                                    ent.arguments.push_str(&arg.to_string());
                                }
                            }
                        }
                    }
                }
                if got && !self.first_token_seen {
                    self.first_token_seen = true;
                    self.first_token_secs = Some(t0.elapsed().as_secs_f64());
                }
            }
        }
        Ok(false)
    }

    fn finish(self, cost: f64) -> ModelReply {
        let tool_calls = self
            .tc_parts
            .into_values()
            .map(|ent| ToolCall {
                id: ent.id,
                name: ent.name,
                arguments: ent.arguments,
            })
            .collect();
        ModelReply {
            content: self.content,
            reasoning: self.reasoning,
            tool_calls,
            usage: self.usage,
            cost_secs: cost,
            first_token_secs: self.first_token_secs,
        }
    }
}

/// 调用模型（流式）。API_TIMEOUT 只限制首 token 等待时间：
/// 超过该时间未收到第一个 token 即超时；收到首 token 后继续接收直至完成。
pub async fn call_model(
    client: &Client,
    cfg: &Config,
    messages: &[Value],
    tools: Option<&[Value]>,
    cancel: &CancellationToken,
) -> Result<ModelReply, ApiError> {
    let mut noop = |_: &str, _: &str| {};
    call_model_streaming(client, cfg, messages, tools, cancel, &mut noop).await
}

/// 与 call_model 相同，但把流式正文/思维链增量实时回调给调用方（用于执行面板实时展示）。
pub async fn call_model_streaming(
    client: &Client,
    cfg: &Config,
    messages: &[Value],
    tools: Option<&[Value]>,
    cancel: &CancellationToken,
    on_delta: &mut (dyn FnMut(&str, &str) + Send),
) -> Result<ModelReply, ApiError> {
    let url = format!("{}/chat/completions", cfg.api_base.trim_end_matches('/'));
    let t0 = Instant::now();
    let deadline = t0 + Duration::from_secs(cfg.api_timeout);
    let mut body = build_request_body(cfg, messages, tools, true);

    let resp = match send_request(client, cfg, &url, &body, cancel, deadline).await {
        Err(ApiError::Other(e)) if e.to_lowercase().contains("stream_options") => {
            // 个别 OpenAI 兼容网关不认 stream_options：去掉后重试一次（仍保持流式）
            if let Some(obj) = body.as_object_mut() {
                obj.remove("stream_options");
            }
            send_request(client, cfg, &url, &body, cancel, deadline).await?
        }
        other => other?,
    };

    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    if ct.contains("application/json") {
        // 非流式回退（兼容不支持流式返回的端点）
        let text = tokio::select! {
            _ = cancel.cancelled() => return Err(ApiError::Cancelled),
            r = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), resp.text()) => match r {
                Err(_) => return Err(ApiError::Other(timeout_err(cfg))),
                Ok(Err(e)) => return Err(ApiError::Other(format!("读取响应失败：{}", e))),
                Ok(Ok(t)) => t,
            }
        };
        let cost = t0.elapsed().as_secs_f64();
        let v: Value = serde_json::from_str(&text).map_err(|e| {
            ApiError::Other(format!(
                "响应 JSON 解析失败：{}（原文：{}）",
                e,
                snippet(&text, 300)
            ))
        })?;
        return reply_from_non_stream(&v, cost, Some(cost));
    }

    // SSE 流式读取
    let mut stream = resp.bytes_stream();
    let mut accum = StreamAccum::default();
    let mut buf: Vec<u8> = Vec::new();
    let mut first_deadline = Some(deadline);

    'outer: loop {
        let next_res = tokio::select! {
            _ = cancel.cancelled() => return Err(ApiError::Cancelled),
            r = async {
                match first_deadline {
                    Some(dl) => match tokio::time::timeout_at(tokio::time::Instant::from_std(dl), stream.next()).await {
                        Ok(v) => Ok(v),
                        Err(_) => Err(()),
                    },
                    None => Ok(stream.next().await),
                }
            } => r,
        };
        match next_res {
            Err(()) => return Err(ApiError::Other(timeout_err(cfg))),
            Ok(None) => {
                // 流结束：处理没有换行结尾的残留行
                if !buf.is_empty() {
                    let line = String::from_utf8_lossy(&buf).to_string();
                    accum
                        .feed_line(&line, t0, on_delta)
                        .map_err(ApiError::Other)?;
                }
                break 'outer;
            }
            Ok(Some(Err(e))) => {
                return Err(ApiError::Other(format!("流式读取失败：{}", e)));
            }
            Ok(Some(Ok(bytes))) => {
                buf.extend_from_slice(&bytes);
                while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                    let line =
                        String::from_utf8_lossy(&line_bytes[..line_bytes.len().saturating_sub(1)]);
                    let done = accum
                        .feed_line(&line, t0, on_delta)
                        .map_err(ApiError::Other)?;
                    if accum.first_token_seen && first_deadline.is_some() {
                        first_deadline = None;
                    }
                    if done {
                        break 'outer;
                    }
                }
                if accum.first_token_seen && first_deadline.is_some() {
                    first_deadline = None;
                }
            }
        }
    }
    let cost = t0.elapsed().as_secs_f64();
    Ok(accum.finish(cost))
}

// ── 获取 OpenAI 兼容端点的可用模型列表（GET {api_base}/models） ──

fn push_model_id(out: &mut Vec<String>, seen: &mut std::collections::HashSet<String>, v: &Value) {
    if let Some(s) = v.as_str() {
        let id = s.trim();
        if !id.is_empty() && seen.insert(id.to_string()) {
            out.push(id.to_string());
        }
        return;
    }
    if let Some(obj) = v.as_object() {
        for key in ["id", "model", "name"] {
            if let Some(s) = obj.get(key).and_then(|x| x.as_str()) {
                let id = s.trim();
                if !id.is_empty() && seen.insert(id.to_string()) {
                    out.push(id.to_string());
                    return;
                }
            }
        }
    }
}

/// 解析常见的 `/models` 返回结构：`{data:[{id}]}`、`{models:[...]}`、顶层数组，以及本地网关的 `{data:{...}}`。
pub fn parse_models_payload(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut collect = |arr: &[Value]| {
        for item in arr {
            push_model_id(&mut out, &mut seen, item);
        }
    };
    match v {
        Value::Array(arr) => collect(arr),
        Value::Object(obj) => {
            if let Some(arr) = obj.get("data").and_then(|x| x.as_array()) {
                collect(arr);
            } else if let Some(arr) = obj.get("models").and_then(|x| x.as_array()) {
                collect(arr);
            } else if let Some(arr) = obj
                .get("data")
                .and_then(|d| d.get("models"))
                .and_then(|x| x.as_array())
            {
                collect(arr);
            } else if let Some(map) = obj.get("data").and_then(|x| x.as_object()) {
                // 兼容 { "data": { "model-a": {...}, "model-b": {...} } }
                for (id, item) in map {
                    if id == "models" {
                        continue;
                    }
                    if seen.insert(id.clone()) {
                        out.push(id.clone());
                    }
                    let _ = item;
                }
            } else if let Some(arr) = obj.get("result").and_then(|x| x.as_array()) {
                collect(arr);
            }
        }
        _ => {}
    }
    out
}

pub async fn fetch_models(
    api_base: &str,
    api_key: &str,
    is_opencode_go: bool,
) -> Result<Vec<String>, String> {
    let base = api_base.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("请先填写 API Base".to_string());
    }
    let low = base.to_lowercase();
    if !(low.starts_with("http://") || low.starts_with("https://")) {
        return Err("API Base 必须以 http:// 或 https:// 开头".to_string());
    }
    if api_key.trim().is_empty() {
        return Err("请先填写 API 密钥（编辑已有提供商时可留空沿用已保存密钥）".to_string());
    }
    let mut headers = HeaderMap::new();
    let ua = if is_opencode_go {
        "QSai-Desktop-Automation/1.0"
    } else {
        "QSai-Desktop-Automation/2.0"
    };
    headers.insert(USER_AGENT, HeaderValue::from_static(ua));
    if is_opencode_go {
        headers.insert(
            HeaderName::from_static("x-opencode-session"),
            HeaderValue::from_str(&uuid::Uuid::new_v4().to_string())
                .map_err(|_| "生成会话 ID 失败".to_string())?,
        );
    }
    let client = Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败：{}", e))?;
    let url = format!("{}/models", base);
    let resp = client
        .get(&url)
        .bearer_auth(api_key.trim())
        .send()
        .await
        .map_err(|e| format!("获取模型列表失败：{}", e))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("读取模型列表响应失败：{}", e))?;
    if !status.is_success() {
        return Err(format!(
            "获取模型列表失败：HTTP {}：{}",
            status.as_u16(),
            snippet(text.trim(), 600)
        ));
    }
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        format!(
            "模型列表不是有效 JSON：{}（原文：{}）",
            e,
            snippet(&text, 300)
        )
    })?;
    let models = parse_models_payload(&value);
    if models.is_empty() {
        let detail = value
            .get("error")
            .filter(|e| !e.is_null())
            .map(|e| format!("：{}", snippet(&e.to_string(), 400)))
            .unwrap_or_default();
        return Err(format!("接口未返回任何可用模型{}", detail));
    }
    Ok(models)
}

// ── DeepSeek 语音转文字（ASR，非流式，16-bit PCM WAV） ──

/// 从 OpenAI 兼容的 API Base 推导 DeepSeek 官方 ASR 接口地址：
/// `https://api.deepseek.com` 或 `.../v1` 都得到 `.../v1/tools/asr`。
pub fn deepseek_asr_url(api_base: &str) -> String {
    let base = api_base.trim().trim_end_matches('/');
    let base = base.strip_suffix("/v1").unwrap_or(base);
    format!("{}/v1/tools/asr", base)
}

/// 调用 DeepSeek 语音转文字接口：`multipart/form-data` 的 `file` 字段上传 WAV，
/// 返回识别文本。语言由接口自动检测；请求可被取消（关闭语音模式/退出时中止）。
pub async fn transcribe_deepseek(
    client: &Client,
    url: &str,
    api_key: &str,
    wav: Vec<u8>,
    cancel: &CancellationToken,
) -> Result<String, ApiError> {
    if api_key.trim().is_empty() {
        return Err(ApiError::Other("DeepSeek ASR 未配置 API 密钥".to_string()));
    }
    if wav.is_empty() {
        return Err(ApiError::Other("录音数据为空".to_string()));
    }
    let part = reqwest::multipart::Part::bytes(wav)
        .file_name("speech.wav")
        .mime_str("audio/wav")
        .map_err(|e| ApiError::Other(format!("构建音频表单失败：{}", e)))?;
    let form = reqwest::multipart::Form::new().part("file", part);
    let req = client.post(url).bearer_auth(api_key.trim()).multipart(form);
    if cancel.is_cancelled() {
        return Err(ApiError::Cancelled);
    }
    let send = req.send();
    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(ApiError::Cancelled),
        r = send => r.map_err(|e| ApiError::Other(format!("语音识别请求失败：{}", e)))?,
    };
    let status = resp.status();
    let text = tokio::select! {
        _ = cancel.cancelled() => return Err(ApiError::Cancelled),
        r = resp.text() => r.map_err(|e| ApiError::Other(format!("读取语音识别响应失败：{}", e)))?,
    };
    if !status.is_success() {
        return Err(ApiError::Other(format!(
            "DeepSeek ASR HTTP {}：{}",
            status.as_u16(),
            snippet(text.trim(), 800)
        )));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| {
        ApiError::Other(format!(
            "语音识别响应不是有效 JSON：{}（原文：{}）",
            e,
            snippet(&text, 300)
        ))
    })?;
    let text = v
        .get("text")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CallStyle, HistoryImgMode, PassReasoning};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn test_cfg(api_base: &str, timeout: u64) -> Config {
        Config {
            base_dir: PathBuf::from("."),
            api_base: api_base.to_string(),
            model: "test-model".into(),
            api_key: "test-key".into(),
            api_timeout: timeout,
            max_steps: 15,
            wait_max: 5,
            img_scale: 1.0,
            img_quality: 90,
            coord_norm: CoordNorm::Pixel,
            history_img_mode: HistoryImgMode::Full,
            keep_think: false,
            is_deepseek: false,
            is_opencode_go: false,
            opencode_session: "session-test".into(),
            enable_thinking: None,
            enable_thinking_field: "enable_thinking".into(),
            reasoning_effort: None,
            pass_reasoning: PassReasoning::Auto,
            max_tokens: 8192,
            temperature: None,
            call_style: CallStyle::Tools,
            history_img_max: 6,
        }
    }

    #[test]
    fn deepseek_asr_url_normalizes_base() {
        assert_eq!(
            deepseek_asr_url("https://api.deepseek.com"),
            "https://api.deepseek.com/v1/tools/asr"
        );
        assert_eq!(
            deepseek_asr_url("https://api.deepseek.com/"),
            "https://api.deepseek.com/v1/tools/asr"
        );
        assert_eq!(
            deepseek_asr_url("https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/tools/asr"
        );
        assert_eq!(
            deepseek_asr_url("http://127.0.0.1:8080/v1/"),
            "http://127.0.0.1:8080/v1/tools/asr"
        );
    }

    #[tokio::test]
    async fn deepseek_asr_roundtrip_uploads_multipart_wav() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (headers, body) = read_http_request(&mut sock).await;
            let h = headers.to_lowercase();
            assert!(h.contains("authorization: bearer sk-asr-test"));
            assert!(h.contains("multipart/form-data"));
            assert!(h.contains("post /v1/tools/asr "));
            let body_str = String::from_utf8_lossy(&body);
            assert!(body_str.contains("name=\"file\""));
            assert!(body_str.contains("speech.wav"));
            assert!(body_str.contains("RIFF"));
            let resp = r#"{"request_id":"r1","text":"打开记事本","duration_ms":1200}"#;
            let out = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp.len(),
                resp
            );
            sock.write_all(out.as_bytes()).await.unwrap();
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let cancel = CancellationToken::new();
        let url = format!("http://{}/v1/tools/asr", addr);
        let text = transcribe_deepseek(
            &client,
            &url,
            "sk-asr-test",
            b"RIFF-dummy".to_vec(),
            &cancel,
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(text, "打开记事本");
    }

    #[test]
    fn request_body_deepseek_options() {
        let mut cfg = test_cfg("https://api.deepseek.com", 15);
        cfg.is_deepseek = true;
        cfg.enable_thinking = Some(true);
        cfg.enable_thinking_field = "thinking".into();
        cfg.reasoning_effort = Some("low".into());
        cfg.temperature = Some(0.0);
        let tools = build_tools(&cfg, 1536, 864);
        assert_eq!(
            tools[0]["function"]["parameters"]["properties"]["point"]["description"]
                .as_str()
                .unwrap()
                .contains("1536x864"),
            true
        );
        let body = build_request_body(
            &cfg,
            &[json!({"role": "user", "content": "hi"})],
            Some(&tools),
            true,
        );
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["stream_options"], json!({"include_usage": true}));
        assert_eq!(body["thinking"], json!({"type": "enabled"}));
        assert_eq!(body["reasoning_effort"], json!("low"));
        assert_eq!(body["temperature"], json!(0.0));
        assert_eq!(body["tools"].as_array().unwrap().len(), 11);
        assert_eq!(body["tool_choice"], json!("auto"));
    }

    #[test]
    fn request_body_openai_reasoning_models_use_max_completion_tokens() {
        let mut cfg = test_cfg("https://api.openai.com/v1", 15);
        cfg.model = "gpt-6.3-astra".into();
        cfg.max_tokens = 16384;
        let body = build_request_body(
            &cfg,
            &[json!({"role": "user", "content": "hi"})],
            None,
            true,
        );
        assert_eq!(body["max_completion_tokens"], json!(16384));
        assert!(body.get("max_tokens").is_none());

        // 非 OpenAI 端点（如本地 vLLM / DashScope）保持标准 max_tokens。
        let mut other = test_cfg("http://127.0.0.1:8000/v1", 15);
        other.model = "ui-tars-1.5-7b".into();
        let body = build_request_body(
            &other,
            &[json!({"role": "user", "content": "hi"})],
            None,
            true,
        );
        assert_eq!(body["max_tokens"], json!(8192));
        assert!(body.get("max_completion_tokens").is_none());
    }

    #[test]
    fn stream_accum_dedupes_repeated_tool_name() {
        let t0 = Instant::now();
        let mut a = StreamAccum::default();
        let lines = [
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"click","arguments":"{\"point\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"click","arguments":"{\"x\":1,\"y\":2}}"}}]}}]}"#,
            "data: [DONE]",
        ];
        let mut noop = |_: &str, _: &str| {};
        for line in lines {
            let _ = a.feed_line(line, t0, &mut noop).unwrap();
        }
        let reply = a.finish(0.1);
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].name, "click");
        assert_eq!(reply.tool_calls[0].arguments, r#"{"point":{"x":1,"y":2}}"#);
    }

    #[test]
    fn stream_accum_reassembles_deltas() {
        let t0 = Instant::now();
        let mut a = StreamAccum::default();
        let lines = [
            r#"data: {"choices":[{"delta":{"reasoning_content":"思"}}]}"#,
            r#"data: {"choices":[{"delta":{"reasoning_content":"考","content":"点"}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"click","arguments":"{\"point\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"x\":1,\"y\":2}}"}}]}}]}"#,
            r#"data: {"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15,"prompt_tokens_details":{"cached_tokens":3},"completion_tokens_details":{"reasoning_tokens":2}}}"#,
            "data: [DONE]",
        ];
        let mut deltas: Vec<(String, String)> = Vec::new();
        let mut collect = |kind: &str, text: &str| {
            deltas.push((kind.to_string(), text.to_string()));
        };
        for line in lines {
            let _ = a.feed_line(line, t0, &mut collect).unwrap();
        }
        assert_eq!(
            deltas,
            vec![
                ("reasoning".to_string(), "思".to_string()),
                ("reasoning".to_string(), "考".to_string()),
                ("content".to_string(), "点".to_string()),
            ]
        );
        assert!(a.first_token_seen);
        let reply = a.finish(0.5);
        assert_eq!(reply.content, "点");
        assert_eq!(reply.reasoning, "思考");
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].name, "click");
        assert_eq!(reply.tool_calls[0].arguments, r#"{"point":{"x":1,"y":2}}"#);
        let u = reply.usage.unwrap();
        assert_eq!(u.total, Some(15));
        assert_eq!(u.cached, Some(3));
        assert_eq!(u.reasoning, Some(2));
    }

    async fn read_http_request(stream: &mut tokio::net::TcpStream) -> (String, Vec<u8>) {
        let mut data: Vec<u8> = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end;
        loop {
            let n = stream.read(&mut tmp).await.unwrap_or(0);
            if n == 0 {
                return (String::from_utf8_lossy(&data).to_string(), Vec::new());
            }
            data.extend_from_slice(&tmp[..n]);
            if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = pos + 4;
                break;
            }
        }
        let headers = String::from_utf8_lossy(&data[..header_end]).to_string();
        let mut content_len = 0usize;
        for line in headers.lines() {
            let low = line.to_lowercase();
            if let Some(rest) = low.strip_prefix("content-length:") {
                content_len = rest.trim().parse().unwrap_or(0);
            }
        }
        while data.len() < header_end + content_len {
            let n = stream.read(&mut tmp).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            data.extend_from_slice(&tmp[..n]);
        }
        (headers, data[header_end..].to_vec())
    }

    #[tokio::test]
    async fn streaming_roundtrip_through_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (_headers, body) = read_http_request(&mut sock).await;
            let body_str = String::from_utf8_lossy(&body);
            assert!(body_str.contains("\"stream\":true"));
            assert!(body_str.contains("stream_options"));
            sock.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
            let chunks = [
                "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"OK\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"click\",\"arguments\":\"{\\\"point\\\":{\\\"x\\\":5,\\\"y\\\":6}}\"}}]}}]}\n\n",
                "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":3,\"total_tokens\":10}}\n\n",
                "data: [DONE]\n\n",
            ];
            for c in chunks {
                sock.write_all(c.as_bytes()).await.unwrap();
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        });
        let cfg = test_cfg(&format!("http://{}", addr), 5);
        let client = Client::builder().no_proxy().build().unwrap();
        let cancel = CancellationToken::new();
        let reply = call_model(
            &client,
            &cfg,
            &[json!({"role": "user", "content": "hi"})],
            None,
            &cancel,
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(reply.content, "OK");
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].name, "click");
        assert_eq!(reply.tool_calls[0].arguments, r#"{"point":{"x":5,"y":6}}"#);
        assert_eq!(reply.usage.unwrap().total, Some(10));
        assert!(reply.first_token_secs.is_some());
    }

    #[tokio::test]
    async fn first_token_timeout_triggers_before_stream_finishes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let _ = read_http_request(&mut sock).await;
            // 先回响应头，再拖延首个 token
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
                )
                .await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let cfg = test_cfg(&format!("http://{}", addr), 1);
        let client = Client::builder().no_proxy().build().unwrap();
        let cancel = CancellationToken::new();
        let t0 = Instant::now();
        let err = call_model(
            &client,
            &cfg,
            &[json!({"role": "user", "content": "hi"})],
            None,
            &cancel,
        )
        .await
        .unwrap_err();
        let elapsed = t0.elapsed().as_secs_f64();
        server.abort();
        assert!(err.to_string().contains("首 token 超时"), "err={}", err);
        assert!(elapsed >= 0.8 && elapsed < 2.5, "elapsed={}", elapsed);
    }

    #[tokio::test]
    async fn stream_options_retry_without_param() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts2 = attempts.clone();
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let (_headers, body) = read_http_request(&mut sock).await;
                let body_str = String::from_utf8_lossy(&body);
                let n = attempts2.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    assert!(body_str.contains("stream_options"));
                    let payload = r#"{"error":{"message":"Unknown parameter: stream_options"}}"#;
                    let resp = format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        payload.len(),
                        payload
                    );
                    sock.write_all(resp.as_bytes()).await.unwrap();
                } else {
                    assert!(!body_str.contains("stream_options"));
                    assert!(body_str.contains("\"stream\":true"));
                    sock.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
                    )
                    .await
                    .unwrap();
                    sock.write_all(
                        b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n",
                    )
                    .await
                    .unwrap();
                }
            }
        });
        let cfg = test_cfg(&format!("http://{}", addr), 5);
        let client = Client::builder().no_proxy().build().unwrap();
        let cancel = CancellationToken::new();
        let reply = call_model(
            &client,
            &cfg,
            &[json!({"role": "user", "content": "hi"})],
            None,
            &cancel,
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        assert_eq!(reply.content, "ok");
    }

    #[tokio::test]
    async fn cancellation_stops_inflight_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let _ = read_http_request(&mut sock).await;
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
                )
                .await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let cfg = test_cfg(&format!("http://{}", addr), 15);
        let client = Client::builder().no_proxy().build().unwrap();
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            c2.cancel();
        });
        let t0 = Instant::now();
        let err = call_model(
            &client,
            &cfg,
            &[json!({"role": "user", "content": "hi"})],
            None,
            &cancel,
        )
        .await
        .unwrap_err();
        server.abort();
        assert!(matches!(err, ApiError::Cancelled));
        assert!(t0.elapsed().as_secs_f64() < 1.0);
    }

    #[test]
    fn models_payload_parses_common_shapes_and_dedupes() {
        let openai = json!({"object": "list", "data": [
            {"id": "deepseek-flash", "object": "model"},
            {"id": "qwen3-vl-flash"},
            {"id": "deepseek-flash"},
            {"id": ""}
        ]});
        assert_eq!(
            parse_models_payload(&openai),
            vec!["deepseek-flash", "qwen3-vl-flash"]
        );
        let map_shape = json!({"data": ["a", {"model": "b"}, {"name": "c"}, {"id": "a"}]});
        assert_eq!(parse_models_payload(&map_shape), vec!["a", "b", "c"]);
        let nested = json!({"data": {"models": [{"id": "x"}, {"id": "y"}]}});
        assert_eq!(parse_models_payload(&nested), vec!["x", "y"]);
        assert!(parse_models_payload(&json!({"object": "list", "data": []})).is_empty());
    }

    #[tokio::test]
    async fn fetch_models_roundtrip_and_error_messages() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (headers, _) = read_http_request(&mut sock).await;
            assert!(headers
                .to_lowercase()
                .contains("authorization: bearer sk-fetch-test"));
            assert!(headers.starts_with("GET /v1/models "));
            let payload = r#"{"object":"list","data":[{"id":"vision-a"},{"id":"vision-b"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        let models = fetch_models(&format!("http://{}/v1/", addr), "sk-fetch-test", false)
            .await
            .unwrap();
        server.await.unwrap();
        assert_eq!(models, vec!["vision-a", "vision-b"]);

        // 错误信息不应包含密钥
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let _ = read_http_request(&mut sock).await;
            let payload = r#"{"error":{"message":"invalid api key"}}"#;
            let resp = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });
        let err = fetch_models(
            &format!("http://{}/v1", addr),
            "sk-secret-should-not-leak",
            false,
        )
        .await
        .unwrap_err();
        server.await.unwrap();
        assert!(err.contains("HTTP 401"), "err={}", err);
        assert!(
            !err.contains("sk-secret-should-not-leak"),
            "err must not leak key"
        );
    }

    #[tokio::test]
    #[ignore]
    async fn real_gateway_smoke() {
        let base_dir = crate::config::find_base_dir();
        let store = crate::providers::ProviderStore::load(&base_dir);
        let cfg = match store.active_config() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("skip: {}", e);
                return;
            }
        };
        let client = build_http_client(&cfg).unwrap();
        let cancel = CancellationToken::new();
        let reply = call_model(
            &client,
            &cfg,
            &[json!({"role": "user", "content": "只回复两个字母：OK"})],
            None,
            &cancel,
        )
        .await
        .expect("gateway call failed");
        println!(
            "model={} content={:?} reasoning_len={} first_token={:?} cost={:.2}s usage={}",
            cfg.model,
            reply.content,
            reply.reasoning.len(),
            reply.first_token_secs,
            reply.cost_secs,
            reply
                .usage
                .as_ref()
                .map(|u| u.to_log_string())
                .unwrap_or_else(|| "none".into())
        );
        assert!(!reply.content.trim().is_empty());
    }
}
