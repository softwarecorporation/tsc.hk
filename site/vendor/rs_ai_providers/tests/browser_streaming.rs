#![cfg(all(feature = "browser", not(target_arch = "wasm32")))]
use futures::{FutureExt, StreamExt};
use rs_ai_core::{
    ContentPart, FinishReason, GenerateOptions, Message, Prompt, StreamEvent, ToolCallRequest,
};
use rs_ai_providers::browser::{Anthropic, LocalStream, OpenAi, OpenAiCompatible};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    thread,
    time::Duration,
};

fn read_request(socket: &mut TcpStream) -> Value {
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut data = Vec::new();
    loop {
        let mut b = [0; 4096];
        let n = socket.read(&mut b).unwrap();
        assert!(n > 0);
        data.extend_from_slice(&b[..n]);
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&data[..end]);
            let length: usize = headers
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse().unwrap())
                })
                .unwrap();
            if data.len() >= end + 4 + length {
                return serde_json::from_slice(&data[end + 4..end + 4 + length]).unwrap();
            }
        }
    }
}
fn sse(v: Value) -> String {
    format!("data: {v}\r\n\r\n")
}

// The server cannot send the end of the response until the test observes a delta.
fn delayed(first: String, last: String) -> (String, mpsc::Sender<()>, thread::JoinHandle<Value>) {
    staged(first, last, false)
}
fn staged(
    first: String,
    last: String,
    again: bool,
) -> (String, mpsc::Sender<()>, thread::JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let body = read_request(&mut s);
        s.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
        // Byte-sized writes deliberately split JSON, UTF-8 and CRLF boundaries.
        for b in first.bytes() {
            s.write_all(&[b]).unwrap();
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        for b in last.bytes() {
            s.write_all(&[b]).unwrap();
        }
        drop(s);
        if again {
            let (mut s, _) = listener.accept().unwrap();
            let next = read_request(&mut s);
            let reply = if next.get("input").is_some() {
                json!({"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"19"}]}]})
            } else if next["messages"][1]["content"].is_array() {
                json!({"id":"m","model":"m","content":[{"type":"text","text":"19"}],"stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":1}})
            } else {
                json!({"id":"m","model":"m","choices":[{"index":0,"message":{"role":"assistant","content":"19"},"finish_reason":"stop"}]})
            }.to_string();
            write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
            return json!({"first":body,"next":next});
        }
        body
    });
    (url, tx, handle)
}
async fn delta(stream: &mut LocalStream<'_>) {
    loop {
        let e = tokio::time::timeout(Duration::from_secs(3), stream.next())
            .await
            .expect("text must arrive while server is blocked")
            .unwrap()
            .unwrap();
        if let StreamEvent::TextDelta { delta } = e {
            assert_eq!(delta, "hé🦀");
            break;
        }
        assert!(!matches!(
            e,
            StreamEvent::ToolCallEnd { .. } | StreamEvent::MessageEnd { .. }
        ));
    }
}
async fn calls(mut stream: LocalStream<'_>) -> Vec<ToolCallRequest> {
    let mut calls = vec![];
    let mut start = None;
    let mut end = false;
    while let Some(e) = stream.next().await {
        match e.unwrap() {
            StreamEvent::ToolCallStart { call_id, tool_name } => start = Some((call_id, tool_name)),
            StreamEvent::ToolCallEnd { call_id, arguments } => {
                let (id, name) = start.take().unwrap();
                assert_eq!(call_id, id);
                assert_eq!(arguments, json!({"x":19}));
                calls.push(ToolCallRequest {
                    id,
                    name,
                    arguments,
                });
            }
            StreamEvent::MessageEnd {
                finish_reason,
                usage,
            } => {
                assert_eq!(finish_reason, FinishReason::ToolCall);
                assert_eq!(usage.unwrap().completion_tokens, Some(7));
                end = true;
            }
            _ => {}
        }
    }
    assert!(end);
    assert_eq!(calls.len(), 1);
    calls
}
fn continuation(calls: Vec<ToolCallRequest>) -> Prompt {
    let mut a = Message::assistant("");
    a.content = calls
        .into_iter()
        .map(|call| ContentPart::ToolCall { call })
        .collect();
    Prompt::Messages(vec![
        Message::user("compute"),
        a,
        Message::tool_result("a", "19"),
    ])
}

#[tokio::test]
async fn anthropic_incremental_signed_continuation() {
    let first = sse(
        json!({"type":"message_start","message":{"id":"m","model":"m","content":[],"usage":{"input_tokens":2,"output_tokens":0}}}),
    ) + &sse(
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
    ) + &sse(
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hé🦀"}}),
    );
    let signed = json!({"type":"thinking","thinking":"thought","signature":"sig-part"});
    let redacted = json!({"type":"redacted_thinking","data":"opaque"});
    let last = sse(json!({"type":"content_block_stop","index":0}))
        + &sse(
            json!({"type":"content_block_start","index":1,"content_block":{"type":"thinking","thinking":"thought","signature":""}}),
        )
        + &sse(
            json!({"type":"content_block_delta","index":1,"delta":{"type":"signature_delta","signature":"sig-"}}),
        )
        + &sse(
            json!({"type":"content_block_delta","index":1,"delta":{"type":"signature_delta","signature":"part"}}),
        )
        + &sse(json!({"type":"content_block_stop","index":1}))
        + &sse(json!({"type":"content_block_start","index":2,"content_block":redacted}))
        + &sse(json!({"type":"content_block_stop","index":2}))
        + &sse(
            json!({"type":"content_block_start","index":3,"content_block":{"type":"tool_use","id":"a","name":"compute","input":{}}}),
        )
        + &sse(
            json!({"type":"content_block_delta","index":3,"delta":{"type":"input_json_delta","partial_json":"{\"x\":"}}),
        )
        + &sse(
            json!({"type":"content_block_delta","index":3,"delta":{"type":"input_json_delta","partial_json":"19}"}}),
        )
        + &sse(json!({"type":"content_block_stop","index":3}))
        + &sse(
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":7}}),
        )
        + &sse(json!({"type":"message_stop"}));
    let (url, tx, server) = staged(first, last, true);
    let client = Anthropic::new("k", "m").with_base_url(url);
    let mut stream = client
        .stream(Prompt::Text("compute".into()), GenerateOptions::default())
        .await
        .unwrap();
    delta(&mut stream).await;
    tx.send(()).unwrap();
    let prompt = continuation(calls(stream).await);
    let result = client
        .generate(prompt, GenerateOptions::default())
        .await
        .unwrap();
    assert_eq!(result.text.as_deref(), Some("19"));
    let body = server.join().unwrap();
    assert_eq!(body["first"]["stream"], true);
    assert_eq!(body["next"]["messages"][1]["content"][1], signed);
    assert_eq!(body["next"]["messages"][1]["content"][2], redacted);
}

#[tokio::test]
async fn chat_incremental_fragmented_tools_and_reasoning() {
    let first =
        sse(json!({"id":"m","model":"m","choices":[{"index":0,"delta":{"content":"hé🦀"}}]}));
    let detail = json!({"type":"reasoning.encrypted","index":0,"data":"signed-data"});
    let last = sse(
        json!({"choices":[{"index":0,"delta":{"reasoning_details":[{"type":"reasoning.encrypted","index":0,"data":"signed-"}],"tool_calls":[{"index":0,"id":"a","function":{"name":"compute","arguments":"{\"x\":"}}]}}]}),
    ) + &sse(
        json!({"choices":[{"index":0,"delta":{"reasoning_details":[{"type":"reasoning.encrypted","index":0,"data":"data"}],"tool_calls":[{"index":0,"function":{"arguments":"19}"}}]},"finish_reason":"tool_calls"}]}),
    ) + &sse(
        json!({"choices":[],"usage":{"prompt_tokens":2,"completion_tokens":7,"total_tokens":9}}),
    ) + "data: [DONE]\r\n\r\n";
    let (url, tx, server) = staged(first, last, true);
    let client = OpenAiCompatible::new(url, "k", "m");
    let mut stream = client
        .stream(Prompt::Text("compute".into()), GenerateOptions::default())
        .await
        .unwrap();
    delta(&mut stream).await;
    tx.send(()).unwrap();
    let prompt = continuation(calls(stream).await);
    let result = client
        .generate(prompt, GenerateOptions::default())
        .await
        .unwrap();
    assert_eq!(result.text.as_deref(), Some("19"));
    let body = server.join().unwrap();
    assert_eq!(body["first"]["stream"], true);
    assert_eq!(
        body["next"]["messages"][1]["reasoning_details"],
        json!([detail])
    );
    assert_eq!(body["next"]["messages"][2]["tool_call_id"], "a");
}

#[tokio::test]
async fn responses_incremental_order_and_continuation() {
    let output = json!([
        {"type":"reasoning","id":"r","summary":[],"encrypted_content":"opaque"},
        {"type":"function_call","call_id":"a","name":"compute","arguments":"{\"x\":19}"}
    ]);
    let first = sse(json!({"type":"response.output_text.delta","delta":"hé🦀"}));
    let last = sse(json!({"type":"response.function_call_arguments.delta","delta":"{\"x\":"}))
        + &sse(json!({"type":"response.function_call_arguments.delta","delta":"19}"}))
        + &sse(
            json!({"type":"response.completed","response":{"status":"completed","output":output,"usage":{"input_tokens":2,"output_tokens":7,"total_tokens":9}}}),
        );
    let (url, tx, server) = staged(first, last, true);
    let client = OpenAi::new("k", "m").with_base_url(url);
    let mut stream = client
        .stream(Prompt::Text("compute".into()), GenerateOptions::default())
        .await
        .unwrap();
    delta(&mut stream).await;
    tx.send(()).unwrap();
    let prompt = continuation(calls(stream).await);
    let result = client
        .generate(prompt, GenerateOptions::default())
        .await
        .unwrap();
    assert_eq!(result.text.as_deref(), Some("19"));
    let body = server.join().unwrap();
    assert_eq!(body["first"]["stream"], true);
    assert_eq!(body["next"]["input"][1], output[0]);
    assert_eq!(body["next"]["input"][2], output[1]);
    assert_eq!(body["next"]["input"][3]["type"], "function_call_output");
}

#[tokio::test]
async fn truncation_provider_errors_and_malformed_tools_never_release_calls() {
    let partial = sse(
        json!({"id":"m","model":"m","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"compute","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}),
    );
    for last in [String::new(), sse(json!({"error":{"message":"failed"}}))] {
        let (url, tx, server) = delayed(partial.clone(), last);
        tx.send(()).unwrap();
        let client = OpenAiCompatible::new(url, "k", "m");
        let mut stream = client
            .stream(Prompt::Text("hi".into()), GenerateOptions::default())
            .await
            .unwrap();
        let mut failed = false;
        while let Some(e) = stream.next().await {
            match e {
                Err(_) => failed = true,
                Ok(e) => assert!(!matches!(
                    e,
                    StreamEvent::ToolCallStart { .. }
                        | StreamEvent::ToolCallEnd { .. }
                        | StreamEvent::MessageEnd { .. }
                )),
            }
        }
        assert!(failed);
        server.join().unwrap();
    }
    let malformed = partial.replace("{}", "not-json") + "data: [DONE]\n\n";
    let (url, tx, server) = delayed(malformed, String::new());
    tx.send(()).unwrap();
    let client = OpenAiCompatible::new(url, "k", "m");
    let result: Vec<_> = client
        .stream(Prompt::Text("hi".into()), GenerateOptions::default())
        .await
        .unwrap()
        .collect()
        .await;
    assert!(result.iter().any(Result::is_err));
    assert!(!result
        .iter()
        .any(|e| matches!(e, Ok(StreamEvent::ToolCallEnd { .. }))));
    server.join().unwrap();
}

#[tokio::test]
async fn dropping_stream_or_pending_fetch_closes_connection() {
    for pending in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (seen_tx, seen_rx) = tokio::sync::oneshot::channel();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            read_request(&mut s);
            if !pending {
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").unwrap();
            }
            seen_tx.send(()).unwrap();
            let mut b = [0; 1];
            match s.read(&mut b) {
                Ok(0) => {}
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {}
                other => panic!("transport not closed: {other:?}"),
            }
        });
        let client = OpenAiCompatible::new(url, "k", "m");
        if pending {
            let future = client.stream(Prompt::Text("hi".into()), GenerateOptions::default());
            tokio::pin!(future);
            tokio::select! { _=seen_rx=>{}, _=&mut future=>panic!("headers have not been sent") }
            // Drop the pinned future's owning scope before joining the server.
        } else {
            let mut stream = client
                .stream(Prompt::Text("hi".into()), GenerateOptions::default())
                .await
                .unwrap();
            seen_rx.await.unwrap();
            assert!(stream.next().now_or_never().is_none());
            drop(stream);
        }
        tokio::task::spawn_blocking(move || server.join().unwrap())
            .await
            .unwrap();
    }
}
