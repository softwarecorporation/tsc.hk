//! Portable HTTP generation and incremental SSE streaming using normal wire conversions.
//!
//! These concrete APIs do not implement `LanguageModel`: browser fetch futures are
//! not `Send`. Browser requests are subject to CORS and expose credentials to the
//! user; use a trusted proxy when credentials must remain secret. Fetch rejects
//! redirects and omits ambient credentials. Explicit API-key headers are still sent.

use rs_ai_core::{AiError, AiResult, GenerateOptions, GenerateResult, Prompt};
use secrecy::{ExposeSecret, SecretString};
use std::{collections::HashMap, sync::Mutex};

#[path = "browser_stream.rs"]
mod browser_stream;
pub use browser_stream::LocalStream;

/// Anthropic Messages API client. Only API-key authentication is supported.
/// Reuse the client across tool calls to preserve signed thinking blocks.
pub struct Anthropic {
    api_key: SecretString,
    base_url: String,
    model: String,
    continuations: Mutex<HashMap<String, serde_json::Value>>,
}

impl Anthropic {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            api_key: SecretString::from(api_key.into()),
            base_url: "https://api.anthropic.com".into(),
            model: model.into(),
            continuations: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub async fn generate(
        &self,
        prompt: Prompt,
        options: GenerateOptions,
    ) -> AiResult<GenerateResult> {
        let body = self.request(prompt, options)?;
        let url = format!("{}/v1/messages", self.base_url.trim_end_matches('/'));
        let headers = [
            ("anthropic-version", "2023-06-01"),
            ("anthropic-dangerous-direct-browser-access", "true"),
            ("x-api-key", self.api_key.expose_secret()),
        ];
        self.result(send(&url, &headers, &body, "anthropic").await?)
    }

    fn request(&self, prompt: Prompt, options: GenerateOptions) -> AiResult<serde_json::Value> {
        let request =
            crate::claude::convert::build_request(&self.model, prompt, &options, false, None)?;
        let mut body =
            serde_json::to_value(request).map_err(|e| AiError::Serialization(e.to_string()))?;
        {
            let continuations = self
                .continuations
                .lock()
                .map_err(|e| AiError::Serialization(e.to_string()))?;
            for message in body["messages"].as_array_mut().into_iter().flatten() {
                if message["role"] == "assistant" {
                    let saved = message["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|block| block["type"] == "tool_use")
                        .find_map(|block| {
                            block["id"].as_str().and_then(|id| continuations.get(id))
                        });
                    if let Some(content) = saved {
                        message["content"] = content.clone();
                    }
                }
            }
        }
        Ok(body)
    }

    fn result(&self, response: serde_json::Value) -> AiResult<GenerateResult> {
        let decoded: crate::claude::api_types::MessagesResponse =
            serde_json::from_value(response.clone())
                .map_err(|e| AiError::Serialization(e.to_string()))?;
        if let Some(id) = response["content"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|block| block["type"] == "tool_use")
            .and_then(|block| block["id"].as_str())
        {
            self.continuations
                .lock()
                .map_err(|e| AiError::Serialization(e.to_string()))?
                .insert(id.into(), response["content"].clone());
        }
        Ok(crate::claude::convert::convert_response(decoded))
    }
}

/// OpenAI-compatible chat-completions API client; base URL includes `/v1` if required.
pub struct OpenAiCompatible {
    api_key: SecretString,
    base_url: String,
    model: String,
    continuations: Mutex<HashMap<String, serde_json::Value>>,
}

impl OpenAiCompatible {
    pub fn new(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            api_key: SecretString::from(api_key.into()),
            base_url: base_url.into(),
            model: model.into(),
            continuations: Mutex::new(HashMap::new()),
        }
    }

    pub async fn generate(
        &self,
        prompt: Prompt,
        options: GenerateOptions,
    ) -> AiResult<GenerateResult> {
        let body = self.request(prompt, options)?;
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let auth = format!("Bearer {}", self.api_key.expose_secret());
        self.result(
            send(
                &url,
                &[("authorization", &auth)],
                &body,
                "openai_compatible",
            )
            .await?,
        )
    }

    fn request(&self, prompt: Prompt, options: GenerateOptions) -> AiResult<serde_json::Value> {
        let request = crate::openai_compatible::convert::options_to_request(
            &self.model,
            "openai_compatible",
            &prompt,
            &options,
            false,
        )?;
        let mut body =
            serde_json::to_value(request).map_err(|e| AiError::Serialization(e.to_string()))?;
        {
            let continuations = self
                .continuations
                .lock()
                .map_err(|e| AiError::Serialization(e.to_string()))?;
            for message in body["messages"].as_array_mut().into_iter().flatten() {
                if message["role"] == "assistant" {
                    let saved = message["tool_calls"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find_map(|call| call["id"].as_str().and_then(|id| continuations.get(id)));
                    if let Some(saved) = saved {
                        *message = saved.clone();
                    }
                }
            }
        }
        Ok(body)
    }

    fn result(&self, response: serde_json::Value) -> AiResult<GenerateResult> {
        let decoded = serde_json::from_value(response.clone())
            .map_err(|e| AiError::Serialization(e.to_string()))?;
        let result =
            crate::openai_compatible::convert::response_to_result(decoded, "openai_compatible")?;
        if let Some(call) = result.tool_calls.first() {
            self.continuations
                .lock()
                .map_err(|e| AiError::Serialization(e.to_string()))?
                .insert(call.id.clone(), response["choices"][0]["message"].clone());
        }
        Ok(result)
    }
}

/// OpenAI's public Responses API, including function calls on current GPT models.
pub struct OpenAi {
    api_key: SecretString,
    base_url: String,
    model: String,
    continuations: Mutex<HashMap<String, serde_json::Value>>,
}

impl OpenAi {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            api_key: SecretString::from(api_key.into()),
            base_url: "https://api.openai.com/v1".into(),
            model: model.into(),
            continuations: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub async fn generate(
        &self,
        prompt: Prompt,
        options: GenerateOptions,
    ) -> AiResult<GenerateResult> {
        let body = self.request(prompt, options)?;
        let auth = format!("Bearer {}", self.api_key.expose_secret());
        self.result(
            send(
                &format!("{}/responses", self.base_url.trim_end_matches('/')),
                &[("authorization", &auth)],
                &body,
                "openai",
            )
            .await?,
        )
    }

    fn request(&self, prompt: Prompt, options: GenerateOptions) -> AiResult<serde_json::Value> {
        let chat = crate::openai_compatible::convert::options_to_request(
            &self.model,
            "openai",
            &prompt,
            &options,
            false,
        )?;
        let chat = serde_json::to_value(chat).map_err(|e| AiError::Serialization(e.to_string()))?;
        let mut input = Vec::new();
        let continuations = self
            .continuations
            .lock()
            .map_err(|e| AiError::Serialization(e.to_string()))?;
        for message in chat["messages"].as_array().into_iter().flatten() {
            if message["role"] == "assistant" {
                let saved = message["tool_calls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find_map(|call| call["id"].as_str().and_then(|id| continuations.get(id)));
                if let Some(items) = saved.and_then(|value| value.as_array()) {
                    input.extend(items.iter().cloned());
                    continue;
                }
            }
            if message["role"] == "tool" {
                input.push(serde_json::json!({"type":"function_call_output", "call_id":message["tool_call_id"], "output":message["content"]}));
                continue;
            }
            if !message["content"].is_null() {
                let mut content = message["content"].clone();
                if let Some(parts) = content.as_array_mut() {
                    for part in parts {
                        match part["type"].as_str() {
                            Some("text") => {
                                part["type"] =
                                    serde_json::json!(if message["role"] == "assistant" {
                                        "output_text"
                                    } else {
                                        "input_text"
                                    })
                            }
                            Some("image_url") => {
                                *part = serde_json::json!({"type":"input_image", "image_url":part["image_url"]["url"], "detail":part["image_url"]["detail"].as_str().unwrap_or("auto")})
                            }
                            _ => {
                                return Err(AiError::Serialization(
                                    "Unsupported Responses input content".into(),
                                ))
                            }
                        }
                    }
                }
                input.push(serde_json::json!({"role":message["role"],"content":content}));
            }
            for call in message["tool_calls"].as_array().into_iter().flatten() {
                input.push(serde_json::json!({"type":"function_call", "call_id":call["id"], "name":call["function"]["name"], "arguments":call["function"]["arguments"]}));
            }
        }
        drop(continuations);
        let mut body = serde_json::json!({"model":self.model,"input":input,"store":false});
        for name in ["temperature", "top_p"] {
            if !chat[name].is_null() {
                body[name] = chat[name].clone();
            }
        }
        if let Some(limit) = options.max_tokens {
            body["max_output_tokens"] = limit.into();
        }
        if let Some(tools) = chat["tools"].as_array() {
            body["tools"] = tools
                .iter()
                .map(|t| {
                    let mut tool = t["function"].clone();
                    tool["type"] = "function".into();
                    tool["strict"] = false.into();
                    tool
                })
                .collect::<Vec<_>>()
                .into();
        }
        if !chat["tool_choice"].is_null() {
            body["tool_choice"] = if chat["tool_choice"].is_string() {
                chat["tool_choice"].clone()
            } else {
                serde_json::json!({"type":"function","name":chat["tool_choice"]["function"]["name"]})
            };
        }
        if !chat["response_format"].is_null() {
            let mut format = chat["response_format"]["json_schema"].clone();
            format["type"] = "json_schema".into();
            body["text"] = serde_json::json!({"format":format});
        }
        if !options.stop_sequences.is_empty()
            || options.frequency_penalty.is_some()
            || options.presence_penalty.is_some()
            || options.seed.is_some()
        {
            return Err(AiError::Serialization(
                "Responses does not support stop, penalties, or seed".into(),
            ));
        }
        Ok(body)
    }

    fn result(&self, response: serde_json::Value) -> AiResult<GenerateResult> {
        let mut result = GenerateResult::default();
        let output = response["output"]
            .as_array()
            .ok_or_else(|| AiError::Serialization("Missing Responses output".into()))?;
        let mut text = String::new();
        for item in output {
            match item["type"].as_str() {
                Some("function_call") => {
                    let field = |name: &str| {
                        item[name].as_str().ok_or_else(|| {
                            AiError::Serialization(format!("Missing function call {name}"))
                        })
                    };
                    result.tool_calls.push(rs_ai_core::ToolCallRequest {
                        id: field("call_id")?.into(),
                        name: field("name")?.into(),
                        arguments: serde_json::from_str(field("arguments")?)
                            .map_err(|e| AiError::Serialization(e.to_string()))?,
                    });
                }
                Some("message") => {
                    for part in item["content"].as_array().into_iter().flatten() {
                        if part["type"] == "output_text" {
                            text.push_str(part["text"].as_str().ok_or_else(|| {
                                AiError::Serialization("Missing output text".into())
                            })?);
                        } else if part["type"] == "refusal" {
                            result.finish_reason = rs_ai_core::FinishReason::ContentFilter;
                        }
                    }
                }
                _ => {}
            }
        }
        if !text.is_empty() {
            result.text = Some(text);
        }
        result.finish_reason = match response["status"].as_str() {
            Some("completed")
                if result.finish_reason == rs_ai_core::FinishReason::ContentFilter =>
            {
                rs_ai_core::FinishReason::ContentFilter
            }
            Some("completed") if !result.tool_calls.is_empty() => {
                rs_ai_core::FinishReason::ToolCall
            }
            Some("completed") => rs_ai_core::FinishReason::Stop,
            Some("incomplete") => rs_ai_core::FinishReason::Length,
            _ => rs_ai_core::FinishReason::Error,
        };
        result.usage = rs_ai_core::Usage {
            prompt_tokens: response["usage"]["input_tokens"].as_u64(),
            completion_tokens: response["usage"]["output_tokens"].as_u64(),
            total_tokens: response["usage"]["total_tokens"].as_u64(),
        };
        result.metadata.provider = "openai".into();
        result.metadata.model = self.model.clone();
        if let Some(call) = result.tool_calls.first() {
            self.continuations
                .lock()
                .map_err(|e| AiError::Serialization(e.to_string()))?
                .insert(call.id.clone(), response["output"].clone());
        }
        Ok(result)
    }
}

async fn send<T: serde::de::DeserializeOwned>(
    url: &str,
    headers: &[(&str, &str)],
    body: &impl serde::Serialize,
    provider: &str,
) -> AiResult<T> {
    let body = serde_json::to_string(body).map_err(|e| AiError::Serialization(e.to_string()))?;
    let (status, body) = post(url, headers, &body).await?;
    if !(200..300).contains(&status) {
        let message = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| value["error"]["message"].as_str().map(str::to_owned))
            .unwrap_or(body);
        return Err(match status {
            401 => AiError::AuthError { message },
            429 => AiError::RateLimit { retry_after: None },
            408 | 504 => AiError::Timeout,
            _ => AiError::ProviderError {
                provider: provider.into(),
                status: Some(status),
                message,
            },
        });
    }
    serde_json::from_str(&body).map_err(|e| AiError::Serialization(e.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
async fn post(url: &str, headers: &[(&str, &str)], body: &str) -> AiResult<(u16, String)> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| AiError::Transport {
            message: e.to_string(),
            source: Some(Box::new(e)),
        })?;
    let mut request = client
        .post(url)
        .header("content-type", "application/json")
        .body(body.to_owned());
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = request.send().await.map_err(|e| AiError::Transport {
        message: e.to_string(),
        source: Some(Box::new(e)),
    })?;
    let status = response.status().as_u16();
    let body = response.text().await.map_err(|e| AiError::Transport {
        message: e.to_string(),
        source: Some(Box::new(e)),
    })?;
    Ok((status, body))
}

#[cfg(target_arch = "wasm32")]
async fn post(url: &str, headers: &[(&str, &str)], body: &str) -> AiResult<(u16, String)> {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, Request, RequestCredentials, RequestInit, RequestRedirect, Response};

    fn transport(_: JsValue) -> AiError {
        AiError::Transport {
            message: "Browser fetch failed".into(),
            source: None,
        }
    }
    let request_headers = Headers::new().map_err(transport)?;
    request_headers
        .set("content-type", "application/json")
        .map_err(transport)?;
    for (name, value) in headers {
        request_headers.set(name, value).map_err(transport)?;
    }
    let init = RequestInit::new();
    init.set_method("POST");
    init.set_headers(&request_headers);
    init.set_body(&JsValue::from_str(body));
    init.set_credentials(RequestCredentials::Omit);
    init.set_redirect(RequestRedirect::Manual);
    let request = Request::new_with_str_and_init(url, &init).map_err(transport)?;
    let global = js_sys::global();
    let fetch: js_sys::Function = js_sys::Reflect::get(&global, &JsValue::from_str("fetch"))
        .map_err(transport)?
        .dyn_into()
        .map_err(transport)?;
    let promise: js_sys::Promise = fetch
        .call1(&global, &request)
        .map_err(transport)?
        .dyn_into()
        .map_err(transport)?;
    let response: Response = JsFuture::from(promise)
        .await
        .map_err(transport)?
        .dyn_into()
        .map_err(transport)?;
    let status = response.status();
    let body = JsFuture::from(response.text().map_err(transport)?)
        .await
        .map_err(transport)?
        .as_string()
        .ok_or_else(|| AiError::Transport {
            message: "Browser response was not text".into(),
            source: None,
        })?;
    Ok((status, body))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn server(response: &'static str, status: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
            response.len()
        );
        let handle = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut data = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let n = socket.read(&mut buffer).unwrap();
                assert!(n > 0);
                data.extend_from_slice(&buffer[..n]);
                if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&data[..end]);
                    let length: usize = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse().unwrap())
                        })
                        .unwrap();
                    if data.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            socket.write_all(reply.as_bytes()).unwrap();
            String::from_utf8(data).unwrap()
        });
        (url, handle)
    }

    #[tokio::test]
    async fn anthropic_http_generation() {
        let (url, request) = server(
            r#"{"id":"id","model":"claude-test","content":[{"type":"text","text":"hello"}],"stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":1}}"#,
            "200 OK",
        );
        let result = Anthropic::new("test-key", "claude-test")
            .with_base_url(url)
            .generate(Prompt::Text("hi".into()), GenerateOptions::default())
            .await
            .unwrap();
        assert_eq!(result.text.as_deref(), Some("hello"));
        let request = request.join().unwrap();
        assert!(request.starts_with("POST /v1/messages "));
        assert!(request.to_lowercase().contains("x-api-key: test-key"));
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["model"], "claude-test");
        assert_eq!(body["messages"][0]["content"], "hi");
    }

    #[tokio::test]
    async fn openai_http_generation_and_errors() {
        let (url, request) = server(
            r#"{"id":"id","model":"model","choices":[{"index":0,"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}]}"#,
            "200 OK",
        );
        let result = OpenAiCompatible::new(format!("{url}/v1"), "test-key", "model")
            .generate(Prompt::Text("hi".into()), GenerateOptions::default())
            .await
            .unwrap();
        assert_eq!(result.text.as_deref(), Some("hello"));
        let request = request.join().unwrap();
        assert!(request.starts_with("POST /v1/chat/completions "));
        assert!(request
            .to_lowercase()
            .contains("authorization: bearer test-key"));
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["messages"][0]["content"], "hi");
        let (url, request) = server(r#"{"error":{"message":"bad key"}}"#, "401 Unauthorized");
        let err = OpenAiCompatible::new(url, "bad", "model")
            .generate(Prompt::Text("hi".into()), GenerateOptions::default())
            .await
            .unwrap_err();
        assert!(matches!(err, AiError::AuthError { message } if message == "bad key"));
        request.join().unwrap();
    }

    #[tokio::test]
    async fn anthropic_multi_tool_continuation_is_one_user_message() {
        use rs_ai_core::{ContentPart, Message};
        let (url, request) = server(
            r#"{"id":"id","model":"claude-test","content":[{"type":"thinking","thinking":"","signature":"signed-thought"},{"type":"redacted_thinking","data":"opaque-data"},{"type":"tool_use","id":"a","name":"one","input":{}},{"type":"tool_use","id":"b","name":"two","input":{}}],"stop_reason":"tool_use","usage":{"input_tokens":2,"output_tokens":1}}"#,
            "200 OK",
        );
        let client = Anthropic::new("test-key", "claude-test").with_base_url(url);
        let first = client
            .generate(Prompt::Text("hi".into()), GenerateOptions::default())
            .await
            .unwrap();
        request.join().unwrap();
        assert_eq!(first.tool_calls.len(), 2);
        let mut assistant = Message::assistant("");
        assistant.content = first
            .tool_calls
            .into_iter()
            .map(|call| ContentPart::ToolCall { call })
            .collect();
        let prompt = Prompt::Messages(vec![
            Message::user("hi"),
            assistant,
            Message::tool_result("a", "first"),
            Message::tool_result("b", "second"),
        ]);
        let (url, request) = server(
            r#"{"id":"id2","model":"claude-test","content":[{"type":"text","text":"done"}],"stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":1}}"#,
            "200 OK",
        );
        let result = client
            .with_base_url(url)
            .generate(prompt, GenerateOptions::default())
            .await
            .unwrap();
        assert_eq!(result.text.as_deref(), Some("done"));
        let request = request.join().unwrap();
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3);
        assert_eq!(
            messages[1]["content"],
            serde_json::json!([
                {"type":"thinking","thinking":"","signature":"signed-thought"},
                {"type":"redacted_thinking","data":"opaque-data"},
                {"type":"tool_use","id":"a","name":"one","input":{}},
                {"type":"tool_use","id":"b","name":"two","input":{}}
            ])
        );
        assert_eq!(messages[2]["role"], "user");
        assert_eq!(messages[2]["content"].as_array().unwrap().len(), 2);
        assert_eq!(messages[2]["content"][0]["tool_use_id"], "a");
        assert_eq!(messages[2]["content"][1]["tool_use_id"], "b");
    }

    #[tokio::test]
    async fn responses_preserves_tool_call_ids_and_continuation() {
        use rs_ai_core::{ContentPart, Message, ToolDefinition};
        let (url, request) = server(
            r#"{"status":"completed","output":[{"type":"reasoning","id":"rs_a","summary":[],"encrypted_content":"opaque-reasoning"},{"type":"function_call","id":"fc_a","call_id":"call_a","name":"compute","arguments":"{\"x\":19}"},{"type":"function_call","id":"fc_b","call_id":"call_b","name":"compute","arguments":"{\"x\":23}"}],"usage":{"input_tokens":13,"output_tokens":7,"total_tokens":20}}"#,
            "200 OK",
        );
        let client = OpenAi::new("test-key", "gpt-6.1-sol").with_base_url(format!("{url}/v1"));
        let result = client
            .generate(Prompt::Text("compute".into()), GenerateOptions {
                max_tokens: Some(4096),
                tools: Some(vec![ToolDefinition { name:"compute".into(), description:"Compute".into(), parameters:serde_json::json!({"type":"object","properties":{"x":{"type":"integer"}},"required":["x"]}), examples:None }]),
                ..Default::default()
            }).await.unwrap();
        assert_eq!(result.finish_reason, rs_ai_core::FinishReason::ToolCall);
        assert_eq!(result.tool_calls[0].id, "call_a");
        assert_eq!(result.tool_calls[1].arguments["x"], 23);
        assert_eq!(result.usage.total_tokens, Some(20));
        let request = request.join().unwrap();
        assert!(request.starts_with("POST /v1/responses "));
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["max_output_tokens"], 4096);
        assert!(body.get("max_tokens").is_none());
        assert_eq!(body["tools"][0]["name"], "compute");
        assert_eq!(body["tools"][0]["strict"], false);
        assert_eq!(body["store"], false);
        let mut assistant = Message::assistant("");
        assistant.content = result
            .tool_calls
            .into_iter()
            .map(|call| ContentPart::ToolCall { call })
            .collect();
        let (url, request) = server(
            r#"{"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"437"}]}]}"#,
            "200 OK",
        );
        let result = client
            .with_base_url(url)
            .generate(
                Prompt::Messages(vec![
                    Message::user("compute"),
                    assistant,
                    Message::tool_result("call_a", "19"),
                    Message::tool_result("call_b", "23"),
                ]),
                GenerateOptions::default(),
            )
            .await
            .unwrap();
        assert_eq!(result.text.as_deref(), Some("437"));
        let request = request.join().unwrap();
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            body["input"][1],
            serde_json::json!({"type":"reasoning","id":"rs_a","summary":[],"encrypted_content":"opaque-reasoning"})
        );
        assert_eq!(body["input"][2]["type"], "function_call");
        let calls: Vec<_> = body["input"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["type"] == "function_call")
            .collect();
        let outputs: Vec<_> = body["input"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["type"] == "function_call_output")
            .collect();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["call_id"], "call_a");
        assert_eq!(outputs[1]["call_id"], "call_b");
        assert_eq!(outputs[1]["output"], "23");
        let (url, request) = server(r#"{"error":{"message":"bad key"}}"#, "401 Unauthorized");
        assert!(matches!(
            OpenAi::new("bad", "gpt-6.1-sol")
                .with_base_url(url)
                .generate(Prompt::Text("hi".into()), GenerateOptions::default())
                .await
                .unwrap_err(),
            AiError::AuthError { .. }
        ));
        request.join().unwrap();
    }

    #[tokio::test]
    async fn compatible_preserves_signed_reasoning_on_tool_continuation() {
        use rs_ai_core::{ContentPart, Message};
        let (url, request) = server(
            r#"{"id":"id","model":"m","choices":[{"index":0,"message":{"role":"assistant","content":null,"reasoning_details":[{"type":"reasoning.encrypted","data":"signed-data","index":0}],"tool_calls":[{"id":"call-a","type":"function","function":{"name":"compute","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#,
            "200 OK",
        );
        let mut client = OpenAiCompatible::new(url, "key", "m");
        let first = client
            .generate(Prompt::Text("compute".into()), GenerateOptions::default())
            .await
            .unwrap();
        request.join().unwrap();
        let mut assistant = Message::assistant("");
        assistant.content = first
            .tool_calls
            .into_iter()
            .map(|call| ContentPart::ToolCall { call })
            .collect();
        let (url, request) = server(
            r#"{"id":"id2","model":"m","choices":[{"index":0,"message":{"role":"assistant","content":"19"},"finish_reason":"stop"}]}"#,
            "200 OK",
        );
        client.base_url = url;
        let result = client
            .generate(
                Prompt::Messages(vec![
                    Message::user("compute"),
                    assistant,
                    Message::tool_result("call-a", "19"),
                ]),
                GenerateOptions::default(),
            )
            .await
            .unwrap();
        assert_eq!(result.text.as_deref(), Some("19"));
        let request = request.join().unwrap();
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            body["messages"][1]["reasoning_details"],
            serde_json::json!([{"type":"reasoning.encrypted","data":"signed-data","index":0}])
        );
        assert_eq!(body["messages"][1]["tool_calls"][0]["id"], "call-a");
        assert_eq!(body["messages"][2]["tool_call_id"], "call-a");
    }

    #[tokio::test]
    async fn redirects_are_not_followed() {
        let (url, request) = server(
            "redirect",
            "307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/elsewhere",
        );
        let error = OpenAiCompatible::new(url, "secret", "model")
            .generate(Prompt::Text("hi".into()), GenerateOptions::default())
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            AiError::ProviderError {
                status: Some(307),
                ..
            }
        ));
        request.join().unwrap();
    }
}
