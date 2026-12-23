use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

use crate::config::{Config, CoordNorm};

pub const POINT_KEYS: &[&str] = &[
    "point",
    "start_box",
    "start_point",
    "start",
    "position",
    "coordinate",
    "coordinates",
    "coords",
    "click_point",
    "box",
    "bbox_2d",
    "bbox",
    "location",
];

pub const KNOWN_ACTIONS: &[&str] = &[
    "click",
    "left_double",
    "right_single",
    "drag",
    "hotkey",
    "type",
    "scroll",
    "wait",
    "open_app",
    "finished",
    "call_user",
];

/// 把各家 GUI / computer-use 模型常见动作名统一成内部动作名：
/// 兼容 click / left_click / left_single / tap、double_click / left_double、
/// right_click / right_single、Type / CallUser / Finished / terminate 等写法。
pub fn canonical_action(name: &str) -> String {
    let low = name.trim().to_ascii_lowercase();
    let compact: String = low.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let canon = match compact.as_str() {
        "click" | "leftclick" | "leftsingle" | "leftmouseclick" | "tap" | "clickat"
        | "leftclickat" => "click",
        "leftdouble" | "doubleclick" | "leftdoubleclick" | "double" | "doubletap" => "left_double",
        "rightsingle" | "rightclick" | "rightmouseclick" | "right" => "right_single",
        "drag" | "dragto" | "dragdrop" => "drag",
        "hotkey" | "hotkeypress" | "key" | "keys" | "presskey" | "presskeys" | "shortcut"
        | "keycombo" | "keycombination" => "hotkey",
        "type" | "write" | "input" | "paste" | "text" | "typetext" | "inputtext" | "entertext" => {
            "type"
        }
        "scroll" | "scrollwheel" => "scroll",
        "wait" | "sleep" | "delay" => "wait",
        "openapp" | "launchapp" | "startapp" | "open" | "launch" => "open_app",
        "finished" | "finish" | "done" | "terminate" | "complete" | "taskcomplete" => "finished",
        "calluser" | "callhuman" | "askuser" | "needuser" | "requestuser" | "askhuman" => {
            "call_user"
        }
        _ => return low,
    };
    canon.to_string()
}

fn is_known_action(name: &str) -> bool {
    let canon = canonical_action(name);
    KNOWN_ACTIONS.iter().any(|a| *a == canon)
}

static THINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<think>.*?(?:</think>|\z)").unwrap());
static ACTION_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?mi)^[ \t]*Action\s*[:：][^\n]*$").unwrap());
static THOUGHT_START_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Thought\s*[:：]\s*").unwrap());
static ACTION_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Action\s*[:：]\s*([A-Za-z_]+)\s*\(").unwrap());
static ANY_CALL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([A-Za-z_]+)\s*\(").unwrap());
static KV_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)^\s*(\w+)\s*=\s*(.*)$").unwrap());
static NUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-?\d+(?:\.\d+)?").unwrap());
static NUM_FULL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-?\d+(?:\.\d+)?$").unwrap());
static THINKING_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<thinking>(.*?)</thinking>").unwrap());
static TOOL_CALL_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<tool_call>\s*(.*?)\s*</tool_call>").unwrap());

/// 剥掉 <think>...</think> 推理段（未闭合的截断思维链也一并去掉）。
pub fn strip_think(text: &str) -> String {
    THINK_RE.replace_all(text, "").trim().to_string()
}

fn starts_with_ci(bytes: &[u8], word: &[u8]) -> bool {
    bytes.len() >= word.len()
        && bytes[..word.len()]
            .iter()
            .zip(word.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// 找 `Thought: ...` 的正文起始位置。
fn find_thought_start(text: &str) -> Option<usize> {
    THOUGHT_START_RE.find(text).map(|m| m.end())
}

/// 返回 Thought 正文结束位置（下一个 `\n\s*Action\b` 之前；没有则到结尾）。
fn find_action_boundary(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let mut j = i + 1;
            while j < bytes.len() && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if starts_with_ci(&bytes[j..], b"Action") {
                let after = rest[j + 6..].chars().next();
                let is_word = after
                    .map(|c| c.is_ascii_alphanumeric() || c == '_')
                    .unwrap_or(false);
                if !is_word {
                    return i;
                }
            }
        }
        i += 1;
    }
    rest.len()
}

/// tools 模式：从伴随 tool_call 的文本内容提取思考段（剔除文本里自带的 Action 行）。
pub fn thought_from_text(text: &str) -> String {
    let t = strip_think(text);
    if t.is_empty() {
        return String::new();
    }
    if let Some(start) = find_thought_start(&t) {
        let rest = &t[start..];
        let end = find_action_boundary(rest);
        return rest[..end].trim().to_string();
    }
    ACTION_LINE_RE.replace_all(&t, "").trim().to_string()
}

/// 解析 `Action: name(...)` 行里真正的函数调用位置；返回 (动作名, '(' 之后的字节偏移)。
fn find_action_call(text: &str) -> Option<(String, usize)> {
    ACTION_CALL_RE.captures(text).map(|caps| {
        let whole = caps.get(0).unwrap();
        let name = caps.get(1).unwrap().as_str().to_string();
        (name, whole.end())
    })
}

/// 解析兜底：Action: 行不是合法调用时，从全文找真正的动作调用。
fn fallback_action_match(text: &str) -> Option<(String, usize)> {
    // 1. 整行就是一个已知动作调用（取最后一处）
    let mut last_standalone: Option<(String, usize)> = None;
    let mut line_offset = 0usize;
    for line in text.split_inclusive('\n') {
        let line_no_nl = line.trim_end_matches(['\r', '\n']);
        let bytes = line_no_nl.as_bytes();
        let mut i = 0;
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
        if i == name_start {
            line_offset += line.len();
            continue;
        }
        let name = &line_no_nl[name_start..i];
        if !is_known_action(name) {
            line_offset += line.len();
            continue;
        }
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'(' {
            line_offset += line.len();
            continue;
        }
        let args_start_in_line = i + 1;
        let rest = &bytes[args_start_in_line..];
        let mut k = 0;
        while k < rest.len() && rest[k] != b'(' && rest[k] != b')' {
            k += 1;
        }
        if k < rest.len() && rest[k] == b')' {
            let mut m = k + 1;
            while m < rest.len() && (rest[m] == b' ' || rest[m] == b'\t') {
                m += 1;
            }
            if m == rest.len() {
                last_standalone = Some((name.to_string(), line_offset + args_start_in_line));
            }
        }
        line_offset += line.len();
    }
    if let Some(hit) = last_standalone {
        return Some(hit);
    }

    // 2. 全文中已知动作名调用的最后一处
    let mut last_any: Option<(String, usize)> = None;
    for caps in ANY_CALL_RE.captures_iter(text) {
        let name = caps.get(1).unwrap().as_str();
        if is_known_action(name) {
            let whole = caps.get(0).unwrap();
            last_any = Some((name.to_string(), whole.end()));
        }
    }
    last_any
}

fn json_string_field(obj: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(Value::String(s)) = obj.get(*k) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn json_thought(v: &Value) -> Option<String> {
    match v {
        Value::Object(obj) => json_string_field(
            obj,
            &["thought", "thinking", "reasoning", "intent", "reason"],
        ),
        Value::Array(arr) => arr.iter().find_map(json_thought),
        _ => None,
    }
}

fn has_point_fields(obj: &Map<String, Value>) -> bool {
    if obj.get("x").is_some() && obj.get("y").is_some() {
        return true;
    }
    [
        "point",
        "box",
        "bbox_2d",
        "bbox",
        "coordinate",
        "coordinates",
        "coords",
        "position",
        "start_box",
        "start_point",
        "start",
    ]
    .iter()
    .any(|k| obj.get(*k).map(|v| !v.is_null()).unwrap_or(false))
}

fn bare_coord_key_allowed(k: &str) -> bool {
    matches!(
        k,
        "x" | "y"
            | "point"
            | "box"
            | "bbox_2d"
            | "bbox"
            | "coordinate"
            | "coordinates"
            | "coords"
            | "position"
            | "location"
            | "start_box"
            | "start_point"
            | "start"
            | "label"
            | "element"
            | "target"
            | "reason"
            | "intent"
            | "thought"
            | "thinking"
            | "confidence"
            | "description"
    )
}

/// 把单个 JSON 值（对象/数组/OpenAI tool_call 包装）解析成内部动作名和参数。
fn json_value_to_action(v: &Value) -> Option<(String, Map<String, Value>)> {
    match v {
        Value::Array(arr) => arr.iter().find_map(json_value_to_action),
        Value::Object(obj) => {
            // {"tool_calls":[...]} / {"calls":[...]} / {"actions":[...]}
            for key in ["tool_calls", "calls", "actions"] {
                if let Some(child) = obj.get(key) {
                    if let Some(hit) = json_value_to_action(child) {
                        return Some(hit);
                    }
                }
            }
            // {"function": {"name": "...", "arguments": ...}}
            if let Some(Value::Object(f)) = obj.get("function") {
                if let Some((name, args)) = json_value_to_action(&Value::Object(f.clone())) {
                    return Some((name, args));
                }
            }
            let action_name = json_string_field(
                obj,
                &["action", "name", "tool", "tool_name", "function", "command"],
            )?;

            let mut args: Map<String, Value> = Map::new();
            for k in ["arguments", "parameters", "args", "params", "input"] {
                if let Some(v) = obj.get(k) {
                    match v {
                        Value::Object(m) => {
                            for (kk, vv) in m {
                                args.entry(kk.clone()).or_insert(vv.clone());
                            }
                        }
                        Value::String(s) => {
                            let m = parse_tool_args(s);
                            for (kk, vv) in m {
                                args.entry(kk).or_insert(vv);
                            }
                        }
                        Value::Array(_) => {
                            let m = parse_tool_args(&v.to_string());
                            for (kk, vv) in m {
                                args.entry(kk).or_insert(vv);
                            }
                        }
                        _ => {}
                    }
                }
            }
            for (k, v) in obj {
                if matches!(
                    k.as_str(),
                    "action"
                        | "name"
                        | "tool"
                        | "tool_name"
                        | "function"
                        | "command"
                        | "arguments"
                        | "parameters"
                        | "args"
                        | "params"
                        | "input"
                        | "thought"
                        | "thinking"
                        | "reasoning"
                        | "intent"
                ) {
                    continue;
                }
                args.entry(k.clone()).or_insert_with(|| v.clone());
            }

            let canon = canonical_action(&action_name);
            if is_known_action(&canon) {
                return Some((canon, args));
            }
            // 包装型工具名（如 mobile_use / computer_use / computer / gui_use）：
            // 展开 arguments 里的 action（或 type）字段。
            if let Some(inner) = json_string_field(&args, &["action", "type"]) {
                let inner_canon = canonical_action(&inner);
                if is_known_action(&inner_canon) {
                    args.remove("action");
                    args.remove("type");
                    return Some((inner_canon, args));
                }
            }
            None
        }
        _ => None,
    }
}

/// 兜底：直接以坐标对象回复（如 Holo2 的 {"x": 485, "y": 201}），视为点击。
fn json_value_to_bare_click(v: &Value) -> Option<(String, Map<String, Value>)> {
    let Value::Object(obj) = v else {
        return None;
    };
    if obj.contains_key("action") || obj.contains_key("function") || obj.contains_key("tool_calls")
    {
        return None;
    }
    if !has_point_fields(obj) || !obj.keys().all(|k| bare_coord_key_allowed(k)) {
        return None;
    }
    let mut args = Map::new();
    for (k, val) in obj {
        if matches!(
            k.as_str(),
            "label"
                | "element"
                | "target"
                | "reason"
                | "intent"
                | "thought"
                | "thinking"
                | "confidence"
                | "description"
        ) {
            continue;
        }
        args.insert(k.clone(), val.clone());
    }
    Some(("click".to_string(), args))
}

fn json_candidate_action(v: &Value) -> Option<(String, Map<String, Value>)> {
    json_value_to_action(v).or_else(|| json_value_to_bare_click(v))
}

/// 从自由文本里找最后一个可解析的 JSON 动作对象（大括号配对，忽略字符串内括号）。
fn last_json_action_span(text: &str) -> Option<(String, Map<String, Value>)> {
    let bytes = text.as_bytes();
    let mut found: Option<(String, Map<String, Value>)> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0i32;
        let mut in_str = false;
        let mut escaped = false;
        let mut end: Option<usize> = None;
        for (j, &b) in bytes.iter().enumerate().skip(start) {
            if in_str {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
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
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(e) = end {
            if let Ok(v) = serde_json::from_str::<Value>(&text[start..=e]) {
                if let Some(hit) = json_candidate_action(&v) {
                    found = Some(hit);
                }
            }
            i = e + 1;
        } else {
            break;
        }
    }
    found
}

/// 解析 JSON / <tool_call> XML 形式动作（MAI-UI、GUI-Owl、OpenAI 风格 JSON、Holo2 等）。
/// `allow_embedded` 为 true 时还会从散文中扫描 JSON 对象（只应在找不到显式 Action/函数调用后使用）。
fn parse_json_action_text(
    text: &str,
    allow_embedded: bool,
) -> Option<(String, Map<String, Value>, Option<String>)> {
    let mut last_tag_hit: Option<(String, Map<String, Value>)> = None;
    for caps in TOOL_CALL_TAG_RE.captures_iter(text) {
        let block = caps.get(1).map(|m| m.as_str()).unwrap_or("").trim();
        let cleaned = block
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim();
        if let Ok(v) = serde_json::from_str::<Value>(cleaned) {
            if let Some(hit) = json_candidate_action(&v) {
                last_tag_hit = Some(hit);
            }
        }
    }
    if let Some((a, args)) = last_tag_hit {
        return Some((a, args, None));
    }
    // 未闭合的 <tool_call>（流式截断或模型漏写闭合标签）
    if let Some(pos) = text.to_ascii_lowercase().rfind("<tool_call>") {
        let rest = text[pos + "<tool_call>".len()..]
            .trim()
            .trim_end_matches("</tool_call>")
            .trim();
        if let Ok(v) = serde_json::from_str::<Value>(rest) {
            if let Some((a, args)) = json_candidate_action(&v) {
                return Some((a, args, None));
            }
        }
    }
    let cleaned = text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    if let Ok(v) = serde_json::from_str::<Value>(cleaned) {
        if let Some((a, args)) = json_candidate_action(&v) {
            return Some((a, args, json_thought(&v)));
        }
    }
    if allow_embedded {
        if let Some((a, args)) = last_json_action_span(text) {
            return Some((a, args, None));
        }
    }
    None
}

/// 解析 `Thought: ... / Action: name(k=v, ...)` 输出，
/// 同时兼容 JSON / <tool_call> / 各家 GUI 模型动作格式。
pub fn parse_model_output(text: &str) -> (String, Option<String>, Map<String, Value>) {
    let text = strip_think(text);
    let tag_thought = THINKING_TAG_RE
        .captures(&text)
        .map(|c| c[1].trim().to_string())
        .filter(|s| !s.is_empty());

    let thought_from_label = || -> Option<String> {
        find_thought_start(&text).map(|start| {
            let rest = &text[start..];
            let end = find_action_boundary(rest);
            rest[..end].trim().to_string()
        })
    };

    let parse_call = |name: &str, args_start: usize| -> (String, Map<String, Value>) {
        let rest = &text[args_start..];
        let mut depth = 1i32;
        let mut quote: Option<char> = None;
        let mut end: Option<usize> = None;
        for (i, ch) in rest.char_indices() {
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
            } else if ch == '"' || ch == '\'' {
                quote = Some(ch);
            } else if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
            }
        }
        let arg_str = match end {
            Some(e) => &rest[..e],
            None => rest,
        };
        (canonical_action(name), parse_args(arg_str))
    };

    // 1. 显式 `Action: name(...)`：优先解析，避免把参数里的 JSON 误当成独立动作。
    if let Some((name, args_start)) = find_action_call(&text) {
        let (act, args) = parse_call(&name, args_start);
        let thought = thought_from_label().or(tag_thought).unwrap_or_default();
        return (thought, Some(act), args);
    }

    // 2. 纯 JSON / ```json / <tool_call> XML 动作（MAI-UI、GUI-Owl、OpenAI JSON 等）。
    if let Some((json_action, args, json_thought)) = parse_json_action_text(&text, false) {
        let thought = thought_from_label()
            .or(tag_thought)
            .or(json_thought)
            .unwrap_or_else(|| {
                text.split("<tool_call>")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string()
            });
        return (thought, Some(json_action), args);
    }

    // 3. 无 Action: 前缀的独立函数调用行（Click(x,y) / Click(box=(x,y)) / hotkey(...) 等）。
    if let Some((name, args_start)) = fallback_action_match(&text) {
        let (act, args) = parse_call(&name, args_start);
        let thought = thought_from_label().or(tag_thought).unwrap_or_default();
        return (thought, Some(act), args);
    }

    // 4. 散文里夹带的 JSON 动作（如先输出一段说明，再给 {"action": ...}）。
    if let Some((json_action, args, json_thought)) = parse_json_action_text(&text, true) {
        let thought = thought_from_label()
            .or(tag_thought)
            .or(json_thought)
            .unwrap_or_default();
        return (thought, Some(json_action), args);
    }

    let thought = thought_from_label().or(tag_thought).unwrap_or_default();
    (thought, None, Map::new())
}

fn push_pos(args: &mut Map<String, Value>, val: String) {
    match args.get_mut("_pos") {
        Some(Value::Array(a)) => a.push(Value::String(val)),
        _ => {
            args.insert("_pos".to_string(), Value::Array(vec![Value::String(val)]));
        }
    }
}

/// 解析动作参数串：key='v', key2="v2"（引号/括号内逗号不切分）。
pub fn parse_args(s: &str) -> Map<String, Value> {
    let mut parts: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut quote: Option<char> = None;
    let mut depth: i32 = 0;
    for ch in s.chars() {
        if let Some(q) = quote {
            buf.push(ch);
            if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            buf.push(ch);
        } else if matches!(ch, '(' | '[' | '{') {
            depth += 1;
            buf.push(ch);
        } else if matches!(ch, ')' | ']' | '}') {
            depth = (depth - 1).max(0);
            buf.push(ch);
        } else if ch == ',' && depth == 0 {
            parts.push(std::mem::take(&mut buf));
        } else {
            buf.push(ch);
        }
    }
    if !buf.trim().is_empty() {
        parts.push(buf);
    }

    let mut args: Map<String, Value> = Map::new();
    for p in parts {
        let Some(caps) = KV_RE.captures(&p) else {
            if !p.trim().is_empty() {
                push_pos(&mut args, p.trim().to_string());
            }
            continue;
        };
        let k = caps.get(1).unwrap().as_str().to_lowercase();
        let mut v = caps.get(2).unwrap().as_str().trim().to_string();
        let chars: Vec<char> = v.chars().collect();
        if chars.len() >= 2
            && chars.first() == chars.last()
            && matches!(chars.first(), Some('"') | Some('\''))
        {
            v = chars[1..chars.len() - 1].iter().collect();
        }
        args.insert(k, Value::String(v));
    }
    args
}

fn value_to_pyish_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// tool_call.arguments（JSON 字符串）→ 参数 Map。
/// 兼容 arguments 被二次编码成 JSON 字符串的情况，例如：
/// `"{\"content\": \"你好\"}"` → `{"content": "你好"}`。
pub fn parse_tool_args(raw: &str) -> Map<String, Value> {
    let mut current = raw.trim().to_string();
    if current.is_empty() {
        return Map::new();
    }
    for _ in 0..4 {
        let v = match serde_json::from_str::<Value>(&current) {
            Ok(v) => v,
            Err(_) => break,
        };
        match v {
            Value::Object(m) => return m,
            Value::Array(arr) => {
                let mut m = Map::new();
                m.insert(
                    "_pos".to_string(),
                    Value::Array(
                        arr.iter()
                            .map(value_to_pyish_string)
                            .map(Value::String)
                            .collect(),
                    ),
                );
                return m;
            }
            Value::String(inner) => {
                let next = inner.trim().to_string();
                if next.is_empty() {
                    return Map::new();
                }
                if next == current {
                    break;
                }
                current = next;
            }
            other => {
                let mut m = Map::new();
                m.insert(
                    "_pos".to_string(),
                    Value::Array(vec![Value::String(value_to_pyish_string(&other))]),
                );
                return m;
            }
        }
    }
    let parsed = parse_args(&current);
    if parsed.is_empty() {
        let mut m = Map::new();
        m.insert(
            "_pos".to_string(),
            Value::Array(vec![Value::String(current)]),
        );
        m
    } else {
        parsed
    }
}

/// 回传历史时的 tool_call.arguments：保证是合法的 JSON 对象字符串。
/// 已经是标准 JSON 对象的保持原样；被二次编码成字符串的还原为对象。
pub fn normalize_tool_arguments(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "{}".to_string();
    }
    if let Ok(Value::Object(_)) = serde_json::from_str::<Value>(trimmed) {
        return trimmed.to_string();
    }
    Value::Object(parse_tool_args(trimmed)).to_string()
}

/// 端点拒绝 tools 参数的典型特征（不能把任意 400/422 都当成不兼容）。
pub fn looks_like_tools_error(err: &str) -> bool {
    let low = err.to_lowercase();
    low.contains("tool") || low.contains("function calling") || low.contains("function_call")
}

/// 数值或纯数字字符串 → float；其余 None。
pub fn value_num(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(_) => None,
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim();
            if NUM_FULL_RE.is_match(t) {
                t.parse::<f64>().ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

/// 从坐标参数提取 (x, y)。兼容对象/数组/字符串/4 数字框（取中心）。
pub fn parse_point(v: &Value) -> Option<(f64, f64)> {
    if v.is_null() {
        return None;
    }
    let s = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let nums: Vec<f64> = NUM_RE
        .find_iter(&s)
        .filter_map(|m| m.as_str().parse::<f64>().ok())
        .collect();
    if nums.len() >= 4 {
        return Some(((nums[0] + nums[2]) / 2.0, (nums[1] + nums[3]) / 2.0));
    }
    if nums.len() >= 2 {
        return Some((nums[0], nums[1]));
    }
    None
}

/// 从动作参数中提取坐标——兼容各模型输出形状的统一适配层。
pub fn extract_point(
    args: &Map<String, Value>,
    keys: &[&str],
    use_pos: bool,
) -> Option<(f64, f64)> {
    for k in keys {
        if let Some(v) = args.get(*k) {
            if let Some(pt) = parse_point(v) {
                return Some(pt);
            }
        }
    }
    if let (Some(x), Some(y)) = (args.get("x"), args.get("y")) {
        if !x.is_null() && !y.is_null() {
            let combined = format!("{},{}", value_to_pyish_string(x), value_to_pyish_string(y));
            if let Some(pt) = parse_point(&Value::String(combined)) {
                return Some(pt);
            }
        }
    }
    // 压平错位：坐标键退化成单个数字时，另一半在顶层 y/x 上
    for k in keys {
        let Some(v) = args.get(*k).and_then(value_num) else {
            continue;
        };
        if let Some(other_y) = args.get("y").and_then(value_num) {
            return Some((v, other_y));
        }
        if let Some(other_x) = args.get("x").and_then(value_num) {
            return Some((other_x, v));
        }
    }
    if use_pos {
        if let Some(Value::Array(pos)) = args.get("_pos") {
            let joined = pos
                .iter()
                .map(value_to_pyish_string)
                .collect::<Vec<_>>()
                .join(" ");
            let nums: Vec<f64> = NUM_RE
                .find_iter(&joined)
                .filter_map(|m| m.as_str().parse::<f64>().ok())
                .collect();
            if nums.len() >= 2 {
                return Some((nums[0], nums[1]));
            }
        }
    }
    None
}

/// 模型输出坐标 → 屏幕坐标。
/// `screen_w/screen_h` 为桌面物理像素，`model_w/model_h` 为模型实际收到的截图尺寸。
/// `pixel` 模式按实际发送图的尺寸精确还原（含缩放后取整的误差），不再假设坐标一定基于 `img_scale` 的理论值；
/// `norm1000/norm1` 按相对比例换算，与截图缩放无关。
pub fn to_screen(
    pt: (f64, f64),
    screen_w: f64,
    screen_h: f64,
    model_w: f64,
    model_h: f64,
    cfg: &Config,
) -> (f64, f64) {
    let (x, y) = pt;
    match cfg.coord_norm {
        CoordNorm::Norm1000 => (x * screen_w / 1000.0, y * screen_h / 1000.0),
        CoordNorm::Norm1 => (x * screen_w, y * screen_h),
        CoordNorm::Pixel => (
            x * screen_w / model_w.max(1.0),
            y * screen_h / model_h.max(1.0),
        ),
    }
}

/// 支持 '打开XX并输入YYY' 的便捷写法：YYY 作为 type 的兜底内容。
pub fn parse_instruction(cmd: &str) -> (String, Option<String>) {
    for sep in ["并输入", "并键入"] {
        if let Some((a, b)) = cmd.split_once(sep) {
            return (a.trim().to_string(), Some(b.trim().to_string()));
        }
    }
    (cmd.trim().to_string(), None)
}

/// 打开应用动作的应用名提取（兼容 name/app/... 和平铺/裸参数）。
pub fn extract_app_name(args: &Map<String, Value>) -> Option<String> {
    for key in ["name", "app", "application", "target", "content", "value"] {
        if let Some(Value::String(s)) = args.get(key) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    match args.get("_pos") {
        Some(Value::Array(arr)) => arr
            .first()
            .map(|v| value_to_pyish_string(v).trim().to_string())
            .filter(|s| !s.is_empty()),
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

/// 应用名归一化：去引号 / 取文件名 / 去 .exe / 转小写。
pub fn normalize_name(s: &str) -> String {
    let trimmed = s.trim().trim_matches(|c| c == '"' || c == '\'');
    let replaced = trimmed.replace('\\', "/");
    let base = replaced.rsplit('/').next().unwrap_or(&replaced);
    let mut t = base.trim().to_string();
    if t.to_lowercase().ends_with(".exe") {
        t.truncate(t.len() - 4);
    }
    t.trim().to_lowercase()
}

/// 用 Python 风格的紧凑 JSON 打印参数（日志可读）。
pub fn format_args(args: &Map<String, Value>) -> String {
    Value::Object(args.clone()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CallStyle, HistoryImgMode, PassReasoning};
    use std::path::PathBuf;

    fn test_cfg() -> Config {
        Config {
            base_dir: PathBuf::from("."),
            api_base: "http://localhost/v1".into(),
            model: "m".into(),
            api_key: "k".into(),
            api_timeout: 15,
            max_steps: 15,
            wait_max: 5,
            img_scale: 1.0,
            img_quality: 90,
            coord_norm: CoordNorm::Pixel,
            history_img_mode: HistoryImgMode::Full,
            keep_think: false,
            is_deepseek: false,
            is_opencode_go: false,
            opencode_session: "s".into(),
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
    fn strip_think_removes_closed_and_unclosed() {
        assert_eq!(strip_think("<think>abc</think>hello"), "hello");
        assert_eq!(strip_think("<think>abc"), "");
        assert_eq!(strip_think("  hi "), "hi");
    }

    #[test]
    fn parse_text_protocol() {
        let text = "Thought: 我要点击桌面\nAction: right_single(point={'x': 480, 'y': 280})";
        let (thought, act, args) = parse_model_output(text);
        assert_eq!(thought, "我要点击桌面");
        assert_eq!(act.as_deref(), Some("right_single"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((480.0, 280.0)));
    }

    #[test]
    fn parse_fallback_standalone_action() {
        let text = "Action: 按下Enter键。\nhotkey(key='enter')";
        let (_thought, act, args) = parse_model_output(text);
        assert_eq!(act.as_deref(), Some("hotkey"));
        assert_eq!(args.get("key").and_then(|v| v.as_str()), Some("enter"));
    }

    #[test]
    fn parse_tool_args_variants() {
        let m = parse_tool_args(r#"{"point": {"x": 10, "y": 20}}"#);
        assert_eq!(extract_point(&m, POINT_KEYS, true), Some((10.0, 20.0)));

        let m = parse_tool_args("[100, 200]");
        assert_eq!(extract_point(&m, POINT_KEYS, true), Some((100.0, 200.0)));

        let m = parse_tool_args("point='(3,4)', key=esc");
        assert_eq!(extract_point(&m, POINT_KEYS, true), Some((3.0, 4.0)));
        assert_eq!(m.get("key").and_then(|v| v.as_str()), Some("esc"));
    }

    #[test]
    fn parse_tool_args_double_encoded_json() {
        // 模型/网关把 arguments 又包了一层 JSON 字符串
        let m = parse_tool_args(r#""{\"content\": \"你好\"}""#);
        assert_eq!(m.get("content").and_then(|v| v.as_str()), Some("你好"));
        assert!(m.get("_pos").is_none());
        assert_eq!(
            normalize_tool_arguments(r#""{\"content\": \"你好\"}""#),
            r#"{"content":"你好"}"#
        );
        assert_eq!(
            normalize_tool_arguments(r#"{"point": {"x": 1, "y": 2}}"#),
            r#"{"point": {"x": 1, "y": 2}}"#
        );

        let m = parse_tool_args(r#""\"{\\\"point\\\":{\\\"x\\\":10,\\\"y\\\":20}}\"""#);
        assert_eq!(
            m.get("point")
                .and_then(|v| v.get("x"))
                .and_then(|v| v.as_f64()),
            Some(10.0)
        );

        let m = parse_tool_args(r#""content='你好'""#);
        assert_eq!(m.get("content").and_then(|v| v.as_str()), Some("你好"));
    }

    #[test]
    fn extract_point_flattened_and_box() {
        let m = parse_tool_args(r#"{"point": 174, "y": "981"}"#);
        assert_eq!(extract_point(&m, POINT_KEYS, true), Some((174.0, 981.0)));

        let m = parse_tool_args(r#"{"point": [100, 200, 300, 400]}"#);
        assert_eq!(extract_point(&m, POINT_KEYS, true), Some((200.0, 300.0)));

        let m = parse_tool_args(r#"{"x": "12.5", "y": 30}"#);
        assert_eq!(extract_point(&m, POINT_KEYS, true), Some((12.5, 30.0)));
    }

    #[test]
    fn coordinate_conversion_pixel_and_norm() {
        let mut cfg = test_cfg();
        assert_eq!(
            to_screen((1920.0, 1080.0), 1920.0, 1080.0, 1920.0, 1080.0, &cfg),
            (1920.0, 1080.0)
        );
        cfg.img_scale = 0.5;
        assert_eq!(
            to_screen((480.0, 280.0), 1920.0, 1080.0, 960.0, 540.0, &cfg),
            (960.0, 560.0)
        );
        // 缩放后取整的尺寸与理论比例略有差异时，以实际发送图尺寸为准。
        cfg.img_scale = 0.33;
        let (gx, gy) = to_screen((633.0, 356.0), 1920.0, 1080.0, 633.0, 356.0, &cfg);
        assert!((gx - 1920.0).abs() < 1e-9);
        assert!((gy - 1080.0).abs() < 1e-9);
        cfg.coord_norm = CoordNorm::Norm1000;
        assert_eq!(
            to_screen((500.0, 500.0), 1920.0, 1080.0, 633.0, 356.0, &cfg),
            (960.0, 540.0)
        );
    }

    #[test]
    fn instruction_shortcut() {
        let (task, text) = parse_instruction("打开记事本并输入 hello");
        assert_eq!(task, "打开记事本");
        assert_eq!(text.as_deref(), Some("hello"));
        let (task2, text2) = parse_instruction("打开计算器");
        assert_eq!(task2, "打开计算器");
        assert!(text2.is_none());
    }

    #[test]
    fn tools_error_detection() {
        assert!(looks_like_tools_error("HTTP 400: tools is not supported"));
        assert!(!looks_like_tools_error("MissingSessionID"));
        assert!(!looks_like_tools_error(
            "HTTP 400: Request is missing x-opencode-session"
        ));
    }

    #[test]
    fn parse_qwen_and_holo2_text_formats() {
        // Qwen3-VL / Holo2 风格：start_box + <|box_start|> 归一处坐标
        let (_, act, args) =
            parse_model_output("Action: click(start_box='<|box_start|>(500,250)<|box_end|>')");
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((500.0, 250.0)));

        // Holo2: Click(x, y) 与 Click(box=(x, y))
        let (_, act, args) = parse_model_output("Click(485, 201)");
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((485.0, 201.0)));
        let (_, act, args) = parse_model_output("Click(box=(485, 201))");
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((485.0, 201.0)));

        // UI-Venus-2 风格：Click(box=(x,y))、Drag(start=..., end=...)、Type(text=...)、CallUser
        let (_, act, args) = parse_model_output("Click(box=(120, 340))");
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((120.0, 340.0)));
        let (_, act, args) = parse_model_output("Drag(start=(10, 20), end=(30, 40))");
        assert_eq!(act.as_deref(), Some("drag"));
        assert_eq!(extract_point(&args, &["start"], false), Some((10.0, 20.0)));
        assert_eq!(extract_point(&args, &["end"], false), Some((30.0, 40.0)));
        let (_, act, args) = parse_model_output("Type(text='hello')");
        assert_eq!(act.as_deref(), Some("type"));
        assert_eq!(args.get("text").and_then(|v| v.as_str()), Some("hello"));
        let (_, act, _) = parse_model_output("CallUser(\"need help\")");
        assert_eq!(act.as_deref(), Some("call_user"));
    }

    #[test]
    fn explicit_action_wins_over_json_inside_args() {
        let (_, act, args) = parse_model_output(
            "Thought: 右键菜单
Action: right_single(point={\"x\": 480, \"y\": 280})",
        );
        assert_eq!(act.as_deref(), Some("right_single"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((480.0, 280.0)));
    }

    #[test]
    fn parse_json_and_tool_call_actions() {
        // MAI-UI / GUI-Owl: <thinking> + <tool_call> JSON（包装型工具名展开 action）
        let text = "<thinking>点搜索按钮</thinking>
<tool_call>
{\"name\": \"mobile_use\", \"arguments\": {\"action\": \"click\", \"coordinate\": [500, 250]}}
</tool_call>";
        let (thought, act, args) = parse_model_output(text);
        assert_eq!(thought, "点搜索按钮");
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((500.0, 250.0)));

        // OpenAI 风格 JSON：{"action":"left_click","coordinate":[...]}
        let (_, act, args) =
            parse_model_output(r#"{"action":"left_click","coordinate":[0.25,0.75]}"#);
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((0.25, 0.75)));

        // GUI-Owl / computer_use 包装 + type(text=...)
        let (_, act, args) = parse_model_output(
            r#"<tool_call>{"name":"computer_use","arguments":{"action":"type","text":"你好","coordinate":[10,20]}}</tool_call>"#,
        );
        assert_eq!(act.as_deref(), Some("type"));
        assert_eq!(args.get("text").and_then(|v| v.as_str()), Some("你好"));

        // 原生坐标 JSON（Holo2）
        let (_, act, args) = parse_model_output(r#"{"x":485,"y":201}"#);
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((485.0, 201.0)));

        // 散文中夹带说明与 JSON 动作
        let (_, act, args) = parse_model_output(
            "先点击确定按钮。
{\"action\": \"click\", \"point\": [12, 34]}",
        );
        assert_eq!(act.as_deref(), Some("click"));
        assert_eq!(extract_point(&args, POINT_KEYS, true), Some((12.0, 34.0)));
    }

    #[test]
    fn coordinate_conversion_norm1() {
        let mut cfg = test_cfg();
        cfg.coord_norm = CoordNorm::Norm1;
        assert_eq!(
            to_screen((0.5, 0.25), 1920.0, 1080.0, 960.0, 540.0, &cfg),
            (960.0, 270.0)
        );
        assert_eq!(cfg.coord_norm.as_str(), "norm1");
    }

    #[test]
    fn normalize_app_name() {
        assert_eq!(
            normalize_name("\"C:\\Program Files\\WeChat\\WeChat.exe\""),
            "wechat"
        );
        assert_eq!(normalize_name("记事本"), "记事本");
        assert_eq!(normalize_name("notepad.exe"), "notepad");
    }
}
