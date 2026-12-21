//! `llm` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::*;
use crate::types::{AgentMessage, ContentBlock, Role};

fn tool_message(content: Vec<ContentBlock>) -> AgentMessage {
    AgentMessage {
        role: Role::Tool,
        blocks: vec![ContentBlock::ToolResult {
            tool_call_id: "call-1".into(),
            is_error: false,
            content,
        }],
        source: None,
    }
}

#[test]
fn tool_result_with_image_becomes_parts_array() {
    let message = tool_message(vec![
        ContentBlock::Text { text: "读取成功".into() },
        ContentBlock::Image { image_url: "data:image/jpeg;base64,AAAA".into() },
    ]);
    let wire = wire_message(&message).expect("tool 消息必须产生线协议条目");
    assert_eq!(wire["role"], json!("tool"));
    assert_eq!(wire["tool_call_id"], json!("call-1"));
    let parts = wire["content"].as_array().expect("含图结果 content 必须是 parts 数组");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0], json!({ "type": "text", "text": "读取成功" }));
    assert_eq!(
        parts[1],
        json!({ "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,AAAA" } })
    );
}

#[test]
fn tool_result_text_only_stays_string() {
    let message = tool_message(vec![ContentBlock::Text { text: "纯文本结果".into() }]);
    let wire = wire_message(&message).expect("tool 消息必须产生线协议条目");
    assert_eq!(
        wire,
        json!({ "role": "tool", "tool_call_id": "call-1", "content": "纯文本结果" })
    );
}

#[test]
fn classify_status_maps_provider_errors() {
    assert_eq!(classify_status(429, ""), LlmFailureCode::RateLimit);
    assert_eq!(classify_status(500, ""), LlmFailureCode::Server);
    assert_eq!(classify_status(503, ""), LlmFailureCode::Server);
    assert_eq!(classify_status(401, ""), LlmFailureCode::Auth);
    assert_eq!(classify_status(403, ""), LlmFailureCode::Auth);
    assert_eq!(classify_status(402, ""), LlmFailureCode::Quota);
    assert_eq!(classify_status(400, ""), LlmFailureCode::InvalidRequest);
    assert_eq!(classify_status(413, ""), LlmFailureCode::InvalidRequest);
    assert_eq!(classify_status(418, ""), LlmFailureCode::Http(418));
}

#[test]
fn classify_status_overflow_body_wins() {
    assert_eq!(
        classify_status(
            500,
            "{\"error\":{\"message\":\"This model's maximum context length is 65536 tokens\"}}"
        ),
        LlmFailureCode::ContextWindowExceeded
    );
    assert_eq!(
        classify_status(429, "prompt is too long"),
        LlmFailureCode::ContextWindowExceeded
    );
}

#[test]
fn parse_retry_after_accepts_delta_seconds_only() {
    assert_eq!(parse_retry_after_ms("2"), Some(2_000));
    assert_eq!(parse_retry_after_ms(" 30 "), Some(30_000));
    assert_eq!(parse_retry_after_ms("0"), None);
    assert_eq!(
        parse_retry_after_ms("Wed, 21 Oct 2015 07:28:00 GMT"),
        None,
        "HTTP-date 形态教学版不解析"
    );
    assert_eq!(parse_retry_after_ms("soon"), None);
}

#[test]
fn settle_empty_accum_yields_empty_response_failure() {
    let state = StreamState {
        body: None,
        buffer: String::new(),
        pending: VecDeque::new(),
        accum: SseAccum::default(),
        cancel: CancellationToken::new(),
        model: "fake".to_string(),
        finished: false,
    };
    let LlmStreamItem::Done(turn) = settle(&state) else {
        panic!("settle 必须产出 Done");
    };
    assert_eq!(
        turn.error.as_deref(),
        Some("供应商返回空响应（无任何内容块）")
    );
    let failure = turn.failure.expect("空响应必须携带结构化失败");
    assert_eq!(failure.code, LlmFailureCode::EmptyResponse);
}

#[test]
fn usage_reads_openai_prompt_tokens_details() {
    let value = json!({
        "prompt_tokens": 120,
        "completion_tokens": 30,
        "prompt_tokens_details": { "cached_tokens": 96, "cache_write_tokens": 0 }
    });
    assert_eq!(
        usage_from_json(Some(&value)),
        Usage {
            input_tokens: 120,
            output_tokens: 30,
            cache_read_tokens: 96,
            cache_write_tokens: 0,
        }
    );
}

#[test]
fn usage_reads_deepseek_cache_hit_tokens() {
    let value = json!({
        "prompt_tokens": 200,
        "completion_tokens": 12,
        "prompt_cache_hit_tokens": 128,
        "prompt_cache_miss_tokens": 72
    });
    let usage = usage_from_json(Some(&value));
    assert_eq!(usage.cache_read_tokens, 128, "DeepSeek 命中量须计入 cache_read");
    assert_eq!(usage.cache_write_tokens, 0, "miss 量不是缓存写，不得计入");
}

#[test]
fn usage_reads_anthropic_compat_cache_fields() {
    let value = json!({
        "prompt_tokens": 300,
        "completion_tokens": 40,
        "cache_read_input_tokens": 256,
        "cache_creation_input_tokens": 44
    });
    assert_eq!(
        usage_from_json(Some(&value)),
        Usage {
            input_tokens: 300,
            output_tokens: 40,
            cache_read_tokens: 256,
            cache_write_tokens: 44,
        }
    );
}

#[test]
fn usage_without_usage_block_is_zero() {
    assert_eq!(usage_from_json(None), Usage::default());
    assert_eq!(usage_from_json(Some(&json!({ "prompt_tokens": 5 }))).cache_write_tokens, 0);
}

fn draft(system: Option<&str>, messages: Vec<AgentMessage>) -> RequestDraft {
    RequestDraft {
        model: "test-model".to_string(),
        system: system.map(str::to_string),
        messages,
        tools: Vec::new(),
        max_tokens: 128,
        temperature: None,
        response_format: None,
        starts_request_series: false,
    }
}

fn user(text: &str) -> AgentMessage {
    AgentMessage { role: Role::User, blocks: vec![ContentBlock::Text { text: text.into() }], source: None }
}

#[test]
fn prefix_digest_ignores_newest_message() {
    let first = draft(Some("sys"), vec![user("一"), user("二")]);
    let second = draft(Some("sys"), vec![user("一"), user("三")]);
    assert_eq!(
        prefix_digest(&first, "test-model"),
        prefix_digest(&second, "test-model"),
        "最新一条消息属本轮新输入，不得进入前缀 digest"
    );
}

#[test]
fn prefix_digest_changes_with_stable_prefix() {
    let base = draft(Some("sys"), vec![user("一"), user("二")]);
    let other_system = draft(Some("sys2"), vec![user("一"), user("二")]);
    let other_model = prefix_digest(&base, "another-model");
    assert_ne!(prefix_digest(&base, "test-model"), other_model, "模型变化须换 key");
    assert_ne!(
        prefix_digest(&base, "test-model"),
        prefix_digest(&other_system, "test-model"),
        "system 变化须换 key"
    );
    let longer = draft(Some("sys"), vec![user("一"), user("二"), user("三")]);
    assert_ne!(
        prefix_digest(&base, "test-model"),
        prefix_digest(&longer, "test-model"),
        "前缀新增历史消息须换 key"
    );
}

#[test]
fn prefix_digest_absent_without_any_context() {
    assert_eq!(prefix_digest(&draft(None, Vec::new()), "test-model"), None);
}

#[test]
fn build_payload_emits_prompt_cache_key_only_when_given() {
    let request = draft(Some("sys"), vec![user("一")]);
    let with_key = build_payload(&request, "test-model", None, Some("abcdef0123456789"));
    assert_eq!(with_key["prompt_cache_key"], json!("abcdef0123456789"));
    let without_key = build_payload(&request, "test-model", None, None);
    assert!(without_key.get("prompt_cache_key").is_none(), "未启用时不得下发该字段");
}

#[test]
fn build_payload_passes_through_response_format() {
    let mut request = draft(Some("sys"), vec![user("一")]);
    // 缺省：不约束输出，payload 不含 response_format。
    let plain = build_payload(&request, "test-model", None, None);
    assert!(plain.get("response_format").is_none(), "未约束时不得下发该字段");

    // 宿主注入的 response_format 原样透传（内核不解析 schema 语义）。
    let format = json!({
        "type": "json_schema",
        "json_schema": { "name": "output", "strict": true, "schema": { "type": "object" } },
    });
    request.response_format = Some(format.clone());
    let payload = build_payload(&request, "test-model", None, None);
    assert_eq!(payload["response_format"], format);
}
