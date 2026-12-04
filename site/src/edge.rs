use std::{sync::Arc, time::Duration};

use axum::{body::Body, http::Response};
use futures::{
    future::{select, Either},
    pin_mut,
};
use tokio::sync::Semaphore;
use tower::ServiceExt;
use worker::{event, Context, Env, HttpRequest};

use crate::{app, moonshine, AppState, Provider};

thread_local! {
    // Workers isolates are single-threaded; share capacity across requests, not globally across PoPs.
    static REQUESTS: Arc<Semaphore> = Arc::new(Semaphore::new(2));
}

pub(crate) async fn complete_with_timeout(
    provider: &Provider,
    prompt: String,
) -> Result<Result<String, ()>, ()> {
    worker::send::SendFuture::new(async move {
        let Provider::Claude { key, model } = provider;
        let provider = rs_ai_providers::browser::Anthropic::new(key, model);
        let completion = provider.generate(
            rs_ai_core::Prompt::Text(prompt),
            rs_ai_core::GenerateOptions::default(),
        );
        let timeout = worker::Delay::from(Duration::from_secs(30));
        pin_mut!(completion, timeout);
        match select(completion, timeout).await {
            Either::Left((answer, _)) => Ok(answer
                .map(|answer| answer.text.unwrap_or_default())
                .map_err(|error| {
                    let category = match &error {
                        rs_ai_core::AiError::AuthError { .. } => "authentication",
                        rs_ai_core::AiError::Transport { .. } => "transport",
                        rs_ai_core::AiError::Serialization(_) => "serialization",
                        rs_ai_core::AiError::ProviderError { status, .. } => {
                            worker::console_error!("AI provider HTTP status: {:?}", status);
                            "provider"
                        }
                        _ => "other",
                    };
                    worker::console_error!("AI failure category: {}", category);
                })),
            Either::Right(_) => Err(()),
        }
    })
    .await
}

#[event(fetch)]
async fn fetch(req: HttpRequest, env: Env, _ctx: Context) -> worker::Result<Response<Body>> {
    let provider = env
        .secret("ANTHROPIC_API_KEY")
        .ok()
        .map(|key| Provider::Claude {
            key: key.to_string(),
            model: env
                .var("ANTHROPIC_MODEL")
                .map(|model| model.to_string())
                .unwrap_or_else(|_| "claude-haiku-5-5".into()),
        });
    let state = AppState {
        provider,
        requests: REQUESTS.with(Arc::clone),
    };
    let handler = moonshine::create_request_handler(app(state), env.assets("ASSETS")?);
    Ok(handler.oneshot(req).await?)
}
