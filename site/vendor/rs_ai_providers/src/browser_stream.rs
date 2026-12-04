//! Local (non-Send) streaming transport and lossless continuation assembly.
use super::*;
use futures::{Stream, StreamExt};
use rs_ai_core::{FinishReason, StreamEvent};
use serde_json::{json, Value};
use std::{collections::BTreeMap, pin::Pin};

/// Browser-fetch stream. Consume on a local executor; dropping it cancels transport.
pub type LocalStream<'a> = Pin<Box<dyn Stream<Item = AiResult<StreamEvent>> + 'a>>;
type Bytes = Pin<Box<dyn Stream<Item = AiResult<Vec<u8>>>>>;

impl Anthropic {
    /// Incrementally stream text; expose tools only after a complete provider response.
    pub async fn stream(
        &self,
        prompt: Prompt,
        options: GenerateOptions,
    ) -> AiResult<LocalStream<'_>> {
        let mut body = self.request(prompt, options)?;
        body["stream"] = true.into();
        let bytes = transport(
            &format!("{}/v1/messages", self.base_url.trim_end_matches('/')),
            &[
                ("anthropic-version", "2023-06-01"),
                ("anthropic-dangerous-direct-browser-access", "true"),
                ("x-api-key", self.api_key.expose_secret()),
            ],
            &body,
            "anthropic",
        )
        .await?;
        Ok(events(bytes, Kind::Anthropic, move |v| self.result(v)))
    }
}
impl OpenAiCompatible {
    /// Incrementally stream chat completions, retaining signed reasoning for continuations.
    pub async fn stream(
        &self,
        prompt: Prompt,
        options: GenerateOptions,
    ) -> AiResult<LocalStream<'_>> {
        let mut body = self.request(prompt, options)?;
        body["stream"] = true.into();
        body["stream_options"] = json!({"include_usage":true});
        let auth = format!("Bearer {}", self.api_key.expose_secret());
        let bytes = transport(
            &format!("{}/chat/completions", self.base_url.trim_end_matches('/')),
            &[("authorization", &auth)],
            &body,
            "openai_compatible",
        )
        .await?;
        Ok(events(bytes, Kind::Chat, move |v| self.result(v)))
    }
}
impl OpenAi {
    /// Incrementally stream Responses; preserve the completed output's original item order.
    pub async fn stream(
        &self,
        prompt: Prompt,
        options: GenerateOptions,
    ) -> AiResult<LocalStream<'_>> {
        let mut body = self.request(prompt, options)?;
        body["stream"] = true.into();
        let auth = format!("Bearer {}", self.api_key.expose_secret());
        let bytes = transport(
            &format!("{}/responses", self.base_url.trim_end_matches('/')),
            &[("authorization", &auth)],
            &body,
            "openai",
        )
        .await?;
        Ok(events(bytes, Kind::Responses, move |v| self.result(v)))
    }
}

fn error(message: impl Into<String>) -> AiError {
    AiError::StreamError {
        message: message.into(),
    }
}

// Buffer bytes, not lossy-decoded transport chunks: a UTF-8 scalar may cross any read.
#[derive(Default)]
struct Sse {
    pending: Vec<u8>,
    data: Vec<String>,
    skip_lf: bool,
}
impl Sse {
    fn feed(&mut self, bytes: &[u8], eof: bool) -> AiResult<Vec<String>> {
        let mut events = Vec::new();
        for &b in bytes {
            if self.skip_lf && b == b'\n' {
                self.skip_lf = false;
                continue;
            }
            self.skip_lf = b == b'\r';
            if b == b'\r' || b == b'\n' {
                self.line(&mut events)?;
            } else {
                self.pending.push(b);
            }
        }
        if eof {
            if !self.pending.is_empty() {
                self.line(&mut events)?;
            }
            if !self.data.is_empty() {
                events.push(std::mem::take(&mut self.data).join("\n"));
            }
        }
        Ok(events)
    }
    fn line(&mut self, events: &mut Vec<String>) -> AiResult<()> {
        let line = String::from_utf8(std::mem::take(&mut self.pending))
            .map_err(|e| error(e.to_string()))?;
        if line.is_empty() {
            if !self.data.is_empty() {
                events.push(std::mem::take(&mut self.data).join("\n"));
            }
        } else if let Some(data) = line.strip_prefix("data:") {
            self.data
                .push(data.strip_prefix(' ').unwrap_or(data).into());
        }
        Ok(())
    }
}
#[derive(Clone, Copy)]
enum Kind {
    Anthropic,
    Chat,
    Responses,
}
struct Assembly {
    kind: Kind,
    response: Value,
    blocks: BTreeMap<u64, Value>,
    args: BTreeMap<u64, String>,
    closed: std::collections::BTreeSet<u64>,
    finish: Option<String>,
    terminal: bool,
}
impl Assembly {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            response: json!({}),
            blocks: BTreeMap::new(),
            args: BTreeMap::new(),
            closed: Default::default(),
            finish: None,
            terminal: false,
        }
    }
    fn accept(&mut self, data: &str) -> AiResult<Vec<StreamEvent>> {
        if self.terminal {
            return Ok(vec![]);
        }
        if data == "[DONE]" {
            if !matches!(self.kind, Kind::Chat) || self.finish.is_none() {
                return Err(error("Premature DONE"));
            }
            self.terminal = true;
            return Ok(vec![]);
        }
        let v: Value = serde_json::from_str(data).map_err(|e| error(e.to_string()))?;
        if !v["error"].is_null() || matches!(v["type"].as_str(), Some("error" | "response.failed"))
        {
            return Err(error(format!("Provider stream error: {v}")));
        }
        let mut out = vec![];
        match self.kind {
            Kind::Responses => match v["type"].as_str() {
                Some("response.created") => {
                    if let Some(id) = v["response"]["id"].as_str() {
                        out.push(StreamEvent::MessageStart {
                            message_id: id.into(),
                        });
                    }
                }
                Some("response.output_text.delta") => text(&mut out, &v["delta"], false),
                Some("response.reasoning_summary_text.delta" | "response.reasoning_text.delta") => {
                    text(&mut out, &v["delta"], true)
                }
                Some("response.completed" | "response.incomplete") => {
                    self.response = v["response"].clone();
                    self.terminal = true;
                    if self.response["status"] == "completed"
                        && self.response["output"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|i| {
                                i["type"] == "function_call"
                                    && i["status"].as_str().is_some_and(|s| s != "completed")
                            })
                    {
                        return Err(error("Uncompleted Responses function call"));
                    }
                    if self.response["status"] != "completed" {
                        // Incomplete outputs may contain valid-looking but unexecutable function calls.
                        if let Some(items) = self.response["output"].as_array_mut() {
                            items.retain(|i| i["type"] != "function_call");
                        }
                    }
                }
                _ => {}
            },
            Kind::Anthropic => {
                let i = v["index"].as_u64().unwrap_or(0);
                match v["type"].as_str() {
                    Some("message_start") => {
                        self.response = v["message"].clone();
                        if let Some(id) = self.response["id"].as_str() {
                            out.push(StreamEvent::MessageStart {
                                message_id: id.into(),
                            });
                        }
                    }
                    Some("content_block_start") => {
                        self.blocks.insert(i, v["content_block"].clone());
                    }
                    Some("content_block_delta") => {
                        let block = self
                            .blocks
                            .get_mut(&i)
                            .ok_or_else(|| error("Delta without block"))?;
                        let d = &v["delta"];
                        match d["type"].as_str() {
                            Some("text_delta") => {
                                append(block, "text", &d["text"]);
                                text(&mut out, &d["text"], false);
                            }
                            Some("thinking_delta") => {
                                append(block, "thinking", &d["thinking"]);
                                text(&mut out, &d["thinking"], true);
                            }
                            Some("signature_delta") => append(block, "signature", &d["signature"]),
                            Some("input_json_delta") => self.args.entry(i).or_default().push_str(
                                d["partial_json"]
                                    .as_str()
                                    .ok_or_else(|| error("Invalid argument delta"))?,
                            ),
                            _ => {}
                        }
                    }
                    Some("content_block_stop") => {
                        self.closed.insert(i);
                    }
                    Some("message_delta") => {
                        self.response["stop_reason"] = v["delta"]["stop_reason"].clone();
                        if let Some(usage) = v["usage"].as_object() {
                            for (k, val) in usage {
                                self.response["usage"][k] = val.clone();
                            }
                        }
                    }
                    Some("message_stop") => {
                        if self.response["stop_reason"].is_null()
                            || self.blocks.keys().any(|i| !self.closed.contains(i))
                        {
                            return Err(error("Incomplete Anthropic response"));
                        }
                        for (i, args) in &self.args {
                            self.blocks
                                .get_mut(i)
                                .ok_or_else(|| error("Missing tool block"))?["input"] =
                                serde_json::from_str(args).map_err(|e| error(e.to_string()))?;
                        }
                        // Only tool_use is executable; length/refusal stops must not release tools.
                        if self.response["stop_reason"] != "tool_use" {
                            self.blocks.retain(|_, b| b["type"] != "tool_use");
                        }
                        self.response["content"] =
                            self.blocks.values().cloned().collect::<Vec<_>>().into();
                        self.terminal = true;
                    }
                    _ => {}
                }
            }
            Kind::Chat => {
                if self.response["id"].is_null() {
                    if let Some(id) = v["id"].as_str() {
                        out.push(StreamEvent::MessageStart {
                            message_id: id.into(),
                        });
                    }
                }
                for key in ["id", "model", "created"] {
                    if !v[key].is_null() {
                        self.response[key] = v[key].clone();
                    }
                }
                if !v["usage"].is_null() {
                    self.response["usage"] = v["usage"].clone();
                }
                for c in v["choices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|c| c["index"] == 0)
                {
                    let d = &c["delta"];
                    text(&mut out, &d["content"], false);
                    let reasoning = if d["reasoning_content"].is_string() {
                        &d["reasoning_content"]
                    } else {
                        &d["reasoning"]
                    };
                    text(&mut out, reasoning, true);
                    if self.response["choices"].is_null() {
                        self.response["choices"] = json!([{"index":0,"message":{"role":"assistant","content":""},"finish_reason":null}]);
                    }
                    let m = &mut self.response["choices"][0]["message"];
                    for key in ["content", "reasoning", "reasoning_content"] {
                        if d[key].is_string() {
                            append(m, key, &d[key]);
                        }
                    }
                    if let Some(details) = d["reasoning_details"].as_array() {
                        if m["reasoning_details"].is_null() {
                            m["reasoning_details"] = json!([]);
                        }
                        let saved = m["reasoning_details"].as_array_mut().unwrap();
                        for detail in details {
                            let existing = detail["index"].as_u64().and_then(|index| {
                                saved
                                    .iter_mut()
                                    .find(|s| s["index"].as_u64() == Some(index))
                            });
                            if let Some(existing) = existing {
                                for (k, value) in detail
                                    .as_object()
                                    .ok_or_else(|| error("Invalid reasoning detail"))?
                                {
                                    if matches!(k.as_str(), "text" | "data" | "signature") {
                                        append(existing, k, value);
                                    } else {
                                        existing[k] = value.clone();
                                    }
                                }
                            } else {
                                saved.push(detail.clone());
                            }
                        }
                    }
                    for call in d["tool_calls"].as_array().into_iter().flatten() {
                        let index = call["index"]
                            .as_u64()
                            .ok_or_else(|| error("Missing tool index"))?;
                        let b = self.blocks.entry(index).or_insert_with(|| json!({"type":"function","id":"","function":{"name":"","arguments":""}}));
                        if call["id"].is_string() {
                            append(b, "id", &call["id"]);
                        }
                        for key in ["name", "arguments"] {
                            if call["function"][key].is_string() {
                                append(&mut b["function"], key, &call["function"][key]);
                            }
                        }
                    }
                    if let Some(finish) = c["finish_reason"].as_str() {
                        self.finish = Some(finish.into());
                    }
                }
            }
        }
        Ok(out)
    }
    fn completed(mut self) -> AiResult<Value> {
        if !self.terminal {
            return Err(error("Truncated SSE response (missing terminal marker)"));
        }
        if matches!(self.kind, Kind::Chat) {
            let finish = self
                .finish
                .as_deref()
                .ok_or_else(|| error("Missing finish reason"))?;
            self.response["choices"][0]["finish_reason"] = finish.into();
            if finish == "tool_calls" || finish == "function_call" {
                self.response["choices"][0]["message"]["tool_calls"] =
                    self.blocks.into_values().collect::<Vec<_>>().into();
            }
        }
        Ok(self.response)
    }
}
fn append(v: &mut Value, key: &str, delta: &Value) {
    let mut s = v[key].as_str().unwrap_or("").to_owned();
    s.push_str(delta.as_str().unwrap_or(""));
    v[key] = s.into();
}
fn text(out: &mut Vec<StreamEvent>, delta: &Value, thinking: bool) {
    if let Some(delta) = delta.as_str().filter(|s| !s.is_empty()) {
        out.push(if thinking {
            StreamEvent::ThinkingDelta {
                delta: delta.into(),
            }
        } else {
            StreamEvent::TextDelta {
                delta: delta.into(),
            }
        });
    }
}

fn events<'a>(
    bytes: Bytes,
    kind: Kind,
    complete: impl FnOnce(Value) -> AiResult<GenerateResult> + 'a,
) -> LocalStream<'a> {
    let state = (
        Some(bytes),
        Sse::default(),
        Some(Assembly::new(kind)),
        Some(complete),
        std::collections::VecDeque::new(),
    );
    Box::pin(futures::stream::unfold(
        state,
        |(mut bytes, mut sse, mut assembly, mut complete, mut queue)| async move {
            loop {
                if let Some(event) = queue.pop_front() {
                    return Some((event, (bytes, sse, assembly, complete, queue)));
                }
                let source = bytes.as_mut()?;
                let chunk = source.next().await;
                let eof = chunk.is_none();
                let parsed = match chunk {
                    Some(Ok(b)) => sse.feed(&b, false),
                    Some(Err(e)) => Err(e),
                    None => sse.feed(&[], true),
                };
                let result = (|| -> AiResult<()> {
                    for data in parsed? {
                        queue.extend(
                            assembly
                                .as_mut()
                                .unwrap()
                                .accept(&data)?
                                .into_iter()
                                .map(Ok),
                        );
                    }
                    if assembly.as_ref().unwrap().terminal || eof {
                        let response = assembly.take().unwrap().completed()?;
                        let filtered = response["status"] == "incomplete"
                            && response["incomplete_details"]["reason"] == "content_filter";
                        let stop = match response["stop_reason"].as_str() {
                            Some("stop_sequence") => Some(FinishReason::Stop),
                            Some("refusal") => Some(FinishReason::ContentFilter),
                            Some("model_context_window_exceeded") => Some(FinishReason::Length),
                            _ => None,
                        };
                        let mut result = complete.take().unwrap()(response)?;
                        if let Some(stop) = stop {
                            result.finish_reason = stop;
                        }
                        if filtered {
                            result.finish_reason = FinishReason::ContentFilter;
                        }
                        if matches!(
                            result.finish_reason,
                            FinishReason::Error | FinishReason::Unknown
                        ) {
                            return Err(error("Unsuccessful provider response"));
                        }
                        if result.tool_calls.iter().any(|c| {
                            c.id.is_empty() || c.name.is_empty() || !c.arguments.is_object()
                        }) {
                            return Err(error("Invalid completed tool call"));
                        }
                        // Conversion must succeed for every call before any is made observable.
                        for call in result.tool_calls {
                            queue.push_back(Ok(StreamEvent::ToolCallStart {
                                call_id: call.id.clone(),
                                tool_name: call.name,
                            }));
                            queue.push_back(Ok(StreamEvent::ToolCallEnd {
                                call_id: call.id,
                                arguments: call.arguments,
                            }));
                        }
                        queue.push_back(Ok(StreamEvent::MessageEnd {
                            finish_reason: result.finish_reason,
                            usage: Some(result.usage),
                        }));
                        bytes = None;
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    bytes = None;
                    queue.retain(|e| {
                        matches!(
                            e,
                            Ok(StreamEvent::TextDelta { .. } | StreamEvent::ThinkingDelta { .. })
                        )
                    });
                    queue.push_back(Err(e));
                }
            }
        },
    ))
}

#[cfg(not(target_arch = "wasm32"))]
async fn transport(
    url: &str,
    headers: &[(&str, &str)],
    body: &Value,
    provider: &str,
) -> AiResult<Bytes> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| error(e.to_string()))?;
    let mut request = client
        .post(url)
        .header("accept", "text/event-stream")
        .json(body);
    for (k, v) in headers {
        request = request.header(*k, *v);
    }
    let response = request.send().await.map_err(|e| error(e.to_string()))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(http_error(
            status,
            response.text().await.unwrap_or_default(),
            provider,
        ));
    }
    Ok(Box::pin(response.bytes_stream().map(|r| {
        r.map(|b| b.to_vec()).map_err(|e| error(e.to_string()))
    })))
}
fn http_error(status: u16, body: String, provider: &str) -> AiError {
    let message = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or(body);
    match status {
        401 => AiError::AuthError { message },
        429 => AiError::RateLimit { retry_after: None },
        408 | 504 => AiError::Timeout,
        _ => AiError::ProviderError {
            provider: provider.into(),
            status: Some(status),
            message,
        },
    }
}

#[cfg(target_arch = "wasm32")]
async fn transport(
    url: &str,
    headers: &[(&str, &str)],
    body: &Value,
    provider: &str,
) -> AiResult<Bytes> {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    struct Abort(web_sys::AbortController);
    impl Drop for Abort {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let js_error = |_| error("Browser streaming fetch failed");
    let abort = Abort(web_sys::AbortController::new().map_err(js_error)?);
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_body(&JsValue::from_str(&body.to_string()));
    init.set_credentials(web_sys::RequestCredentials::Omit);
    init.set_redirect(web_sys::RequestRedirect::Error);
    init.set_signal(Some(&abort.0.signal()));
    let h = web_sys::Headers::new().map_err(js_error)?;
    h.set("content-type", "application/json")
        .map_err(js_error)?;
    h.set("accept", "text/event-stream").map_err(js_error)?;
    for (k, v) in headers {
        h.set(k, v).map_err(js_error)?;
    }
    init.set_headers(&h);
    let request = web_sys::Request::new_with_str_and_init(url, &init).map_err(js_error)?;
    let global = js_sys::global();
    let fetch: js_sys::Function = js_sys::Reflect::get(&global, &"fetch".into())
        .map_err(js_error)?
        .dyn_into()
        .map_err(js_error)?;
    let promise: js_sys::Promise = fetch
        .call1(&global, &request)
        .map_err(js_error)?
        .dyn_into()
        .map_err(js_error)?;
    let response: web_sys::Response = JsFuture::from(promise)
        .await
        .map_err(js_error)?
        .dyn_into()
        .map_err(js_error)?;
    let status = response.status();
    if !(200..300).contains(&status) {
        let body = JsFuture::from(response.text().map_err(js_error)?)
            .await
            .map_err(js_error)?
            .as_string()
            .unwrap_or_default();
        return Err(http_error(status, body, provider));
    }
    let reader: web_sys::ReadableStreamDefaultReader = response
        .body()
        .ok_or_else(|| error("Missing response body"))?
        .get_reader()
        .dyn_into()
        .map_err(|_| error("Invalid response reader"))?;
    Ok(Box::pin(futures::stream::unfold(
        (reader, abort, false),
        |(reader, abort, done)| async move {
            if done {
                return None;
            }
            let result = JsFuture::from(reader.read()).await;
            match result {
                Ok(v)
                    if js_sys::Reflect::get(&v, &"done".into())
                        .ok()
                        .and_then(|v| v.as_bool())
                        == Some(true) =>
                {
                    None
                }
                Ok(v) => {
                    let bytes = js_sys::Reflect::get(&v, &"value".into())
                        .map(|v| js_sys::Uint8Array::new(&v).to_vec())
                        .map_err(|_| error("Invalid browser stream chunk"));
                    Some((bytes, (reader, abort, false)))
                }
                Err(_) => Some((
                    Err(error("Browser response read failed")),
                    (reader, abort, true),
                )),
            }
        },
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_all_byte_splits_crlf_multiline_and_eof() {
        let input = ": comment\r\nevent: test\r\ndata: hé🦀\r\ndata: second\r\n\r\ndata: final";
        for split in 0..=input.len() {
            let mut parser = Sse::default();
            let mut out = parser.feed(&input.as_bytes()[..split], false).unwrap();
            out.extend(parser.feed(&input.as_bytes()[split..], true).unwrap());
            assert_eq!(out, ["hé🦀\nsecond", "final"], "split {split}");
        }
        let mut parser = Sse::default();
        let mut out = vec![];
        for b in input.bytes() {
            out.extend(parser.feed(&[b], false).unwrap());
        }
        out.extend(parser.feed(&[], true).unwrap());
        assert_eq!(out, ["hé🦀\nsecond", "final"]);
        assert!(Sse::default().feed(b"data: \xff\n\n", false).is_err());
    }

    #[tokio::test]
    async fn every_protocol_requires_terminal_and_reports_errors_without_tools() {
        for kind in [Kind::Anthropic, Kind::Chat, Kind::Responses] {
            for data in [
                "",
                "data: {\"type\":\"error\",\"error\":{\"message\":\"failed\"}}\n\n",
            ] {
                let bytes: Bytes =
                    Box::pin(futures::stream::iter(vec![Ok(data.as_bytes().to_vec())]));
                let out: Vec<_> = events(bytes, kind, |_| {
                    panic!("must not convert incomplete response")
                })
                .collect()
                .await;
                assert_eq!(out.len(), 1);
                assert!(out[0].is_err());
            }
        }
    }

    #[tokio::test]
    async fn anthropic_stop_reasons_do_not_release_unfinished_tools() {
        for (stop, expected) in [
            ("end_turn", FinishReason::Stop),
            ("stop_sequence", FinishReason::Stop),
            ("max_tokens", FinishReason::Length),
            ("model_context_window_exceeded", FinishReason::Length),
            ("refusal", FinishReason::ContentFilter),
        ] {
            let wire = [
                json!({"type":"message_start","message":{"id":"m","model":"m","usage":{"input_tokens":2,"output_tokens":0}}}),
                json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"a","name":"compute","input":{}}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":{"output_tokens":7}}),
                json!({"type":"message_stop"}),
            ].into_iter().map(|v| format!("data: {v}\n\n")).collect::<String>();
            let bytes: Bytes = Box::pin(futures::stream::iter(vec![Ok(wire.into_bytes())]));
            let client = Anthropic::new("k", "m");
            let out: Vec<_> = events(bytes, Kind::Anthropic, |v| client.result(v))
                .collect()
                .await;
            assert!(!out.iter().any(|e| matches!(
                e,
                Ok(StreamEvent::ToolCallStart { .. } | StreamEvent::ToolCallEnd { .. })
            )));
            assert!(
                matches!(out.last(), Some(Ok(StreamEvent::MessageEnd {finish_reason,..})) if *finish_reason == expected)
            );
        }
    }

    #[tokio::test]
    async fn length_and_filter_stops_never_release_tools() {
        for (kind,data,expected) in [
            (Kind::Chat, "data: {\"id\":\"m\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"compute\",\"arguments\":\"{}\"}}]},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]", FinishReason::Length),
            (Kind::Responses, "data: {\"type\":\"response.incomplete\",\"response\":{\"status\":\"incomplete\",\"incomplete_details\":{\"reason\":\"content_filter\"},\"output\":[{\"type\":\"function_call\",\"call_id\":\"a\",\"name\":\"compute\",\"arguments\":\"{}\"}]}}", FinishReason::ContentFilter),
        ] {
            let chat=OpenAiCompatible::new("unused","k","m");
            let responses=OpenAi::new("k","m");
            let bytes: Bytes=Box::pin(futures::stream::iter(vec![Ok(data.as_bytes().to_vec())]));
            let out:Vec<_>=events(bytes,kind,|v| match kind { Kind::Chat=>chat.result(v), _=>responses.result(v) }).collect().await;
            assert!(!out.iter().any(|e| matches!(e,Ok(StreamEvent::ToolCallStart{..}|StreamEvent::ToolCallEnd{..}))));
            assert!(matches!(out.last(),Some(Ok(StreamEvent::MessageEnd {finish_reason,..})) if *finish_reason==expected));
        }
    }
}
