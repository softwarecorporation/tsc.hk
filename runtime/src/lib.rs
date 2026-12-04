use std::{cell::Cell, rc::Rc};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

mod background;
mod text;
mod title;
use background::Background;

fn document() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}

#[wasm_bindgen(start)]
pub fn start() {
    let doc = document();
    if doc.get_element_by_id("scene-title").is_none() {
        return;
    }
    bind_background(&doc);
    title::bind(&doc);
    bind_navigation(&doc);
    bind_question(&doc);
    let hash = Closure::<dyn FnMut()>::new(sync_catalog);
    web_sys::window()
        .unwrap()
        .add_event_listener_with_callback("hashchange", hash.as_ref().unchecked_ref())
        .ok();
    hash.forget();
    sync_catalog();
    doc.document_element()
        .unwrap()
        .set_attribute("data-runtime", "ready")
        .ok();
}

fn bind_background(doc: &web_sys::Document) {
    let Some(canvas) = doc.get_element_by_id("background") else {
        return;
    };
    let Some(button) = doc.get_element_by_id("motion") else {
        return;
    };
    match canvas
        .clone()
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .map_err(JsValue::from)
        .and_then(Background::new)
    {
        Ok(background) => {
            let reduced = web_sys::window()
                .unwrap()
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
                .is_some_and(|m| m.matches());
            let paused = Rc::new(Cell::new(reduced));
            if reduced {
                background.pause();
            }
            set_motion_label(&button, reduced);
            canvas.set_attribute("data-background", "ready").ok();
            let button_copy = button.clone();
            let callback = Closure::<dyn FnMut()>::new(move || {
                let value = !paused.get();
                paused.set(value);
                if value {
                    background.pause();
                } else {
                    background.resume();
                }
                set_motion_label(&button_copy, value);
            });
            button
                .add_event_listener_with_callback("click", callback.as_ref().unchecked_ref())
                .ok();
            callback.forget();
        }
        Err(_) => {
            canvas.set_attribute("data-background", "fallback").ok();
            button.set_attribute("disabled", "true").ok();
            button.set_attribute("aria-label", "Static background").ok();
        }
    }
}

fn set_motion_label(button: &web_sys::Element, paused: bool) {
    button
        .set_attribute("aria-pressed", if paused { "true" } else { "false" })
        .ok();
    button
        .set_attribute(
            "aria-label",
            if paused {
                "Resume background motion"
            } else {
                "Pause background motion"
            },
        )
        .ok();
    button.set_text_content(Some(if paused { "▷" } else { "Ⅱ" }));
}

fn navigate(path: String, push: bool, generation: Rc<Cell<u32>>) {
    let doc = document();
    let ticket = generation.get().wrapping_add(1);
    generation.set(ticket);
    if doc.body().unwrap().get_attribute("data-path").as_deref() == Some(&path) {
        if push
            && web_sys::window()
                .unwrap()
                .location()
                .hash()
                .unwrap_or_default()
                == "#catalog"
        {
            web_sys::window()
                .unwrap()
                .history()
                .unwrap()
                .push_state_with_url(&JsValue::NULL, "", Some(&path))
                .ok();
        }
        sync_catalog();
        return;
    }
    spawn_local(async move {
        let result = async {
            let response = JsFuture::from(web_sys::window().unwrap().fetch_with_str(&path))
                .await?
                .dyn_into::<web_sys::Response>()?;
            if !response.ok() {
                return Err(JsValue::from_str("Navigation failed"));
            }
            let html = JsFuture::from(response.text()?)
                .await?
                .as_string()
                .unwrap_or_default();
            let parsed = web_sys::DomParser::new()?
                .parse_from_string(&html, web_sys::SupportedType::TextHtml)?;
            if generation.get() != ticket {
                return Ok(());
            }
            let doc = document();
            for selector in ["#scene-title", ".description", ".scene-controls"] {
                let next = parsed.query_selector(selector)?.ok_or(JsValue::NULL)?;
                let old = doc.query_selector(selector)?.unwrap();
                old.parent_node().unwrap().replace_child(&next, &old)?;
            }
            let links = doc.query_selector_all(".project-index a[aria-current]")?;
            for i in 0..links.length() {
                let link = links.item(i).unwrap().unchecked_into::<web_sys::Element>();
                let selector = format!(
                    ".project-index a[href='{}']",
                    link.get_attribute("href").unwrap()
                );
                let next = parsed.query_selector(&selector)?.unwrap();
                link.set_attribute("aria-current", &next.get_attribute("aria-current").unwrap())?;
            }
            doc.set_title(&parsed.title());
            for name in ["data-scene", "data-path"] {
                doc.body().unwrap().set_attribute(
                    name,
                    &parsed
                        .body()
                        .unwrap()
                        .get_attribute(name)
                        .unwrap_or_default(),
                )?;
            }
            for selector in [
                "link[rel=canonical]",
                "meta[name=description]",
                "meta[property='og:title']",
                "meta[property='og:description']",
                "meta[property='og:url']",
            ] {
                if let (Some(old), Some(new)) = (
                    doc.query_selector(selector)?,
                    parsed.query_selector(selector)?,
                ) {
                    old.parent_node().unwrap().replace_child(&new, &old)?;
                }
            }
            let contact = doc.get_element_by_id("contact-link").unwrap();
            let next_contact = parsed.get_element_by_id("contact-link").unwrap();
            contact.set_attribute("href", &next_contact.get_attribute("href").unwrap())?;
            contact.set_text_content(next_contact.text_content().as_deref());
            if push {
                web_sys::window().unwrap().history()?.push_state_with_url(
                    &JsValue::NULL,
                    "",
                    Some(&path),
                )?;
            }
            sync_catalog();
            if let Some(active) = doc.query_selector(".project-index [aria-current=page]")? {
                if let Some(list) = doc.query_selector(".project-index")? {
                    let active = active.unchecked_into::<web_sys::HtmlElement>();
                    list.set_scroll_left(
                        active.offset_left() - (list.client_width() - active.offset_width()) / 2,
                    );
                }
            }
            Ok::<(), JsValue>(())
        }
        .await;
        if result.is_err() && generation.get() == ticket {
            web_sys::window().unwrap().location().set_href(&path).ok();
        }
    });
}

fn event_element(event: &web_sys::Event) -> Option<web_sys::Element> {
    event.target()?.dyn_into::<web_sys::Element>().ok()
}

fn sync_catalog() {
    let doc = document();
    let open = web_sys::window()
        .unwrap()
        .location()
        .hash()
        .unwrap_or_default()
        == "#catalog";
    doc.get_element_by_id("catalog")
        .unwrap()
        .set_attribute("data-open", if open { "true" } else { "false" })
        .ok();
    for selector in ["#main", ".masthead"] {
        let element = doc.query_selector(selector).unwrap().unwrap();
        if open {
            element.set_attribute("inert", "").ok();
        } else {
            element.remove_attribute("inert").ok();
        }
    }
}

fn step(next: bool, generation: Rc<Cell<u32>>) {
    let doc = document();
    if web_sys::window()
        .unwrap()
        .location()
        .hash()
        .unwrap_or_default()
        == "#catalog"
    {
        return;
    }
    let label = if next {
        "Next project"
    } else {
        "Previous project"
    };
    if let Ok(Some(link)) = doc.query_selector(&format!(".scene-controls a[aria-label='{label}']"))
    {
        if let Some(path) = link.get_attribute("href") {
            navigate(path, true, generation);
        }
    }
}

fn bind_navigation(doc: &web_sys::Document) {
    let generation = Rc::new(Cell::new(0u32));
    let click_generation = generation.clone();
    let click =
        Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |event: web_sys::MouseEvent| {
            if event.button() != 0
                || event.meta_key()
                || event.ctrl_key()
                || event.shift_key()
                || event.alt_key()
            {
                return;
            }
            let Some(target) = event_element(&event) else {
                return;
            };
            let Some(link) = target.closest("a").ok().flatten() else {
                return;
            };
            let Some(path) = link.get_attribute("href") else {
                return;
            };
            if path == "/"
                || path.starts_with("/projects/")
                || path == "/about/"
                || path == "/contact/"
            {
                event.prevent_default();
                navigate(path, true, click_generation.clone());
            }
        });
    doc.add_event_listener_with_callback("click", click.as_ref().unchecked_ref())
        .ok();
    click.forget();
    let hover_generation = generation.clone();
    let hover = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if !web_sys::window()
            .unwrap()
            .match_media("(pointer: fine)")
            .ok()
            .flatten()
            .is_some_and(|m| m.matches())
        {
            return;
        }
        let Some(target) = event_element(&event) else {
            return;
        };
        let Some(link) = target.closest(".index-row, .index-home").ok().flatten() else {
            return;
        };
        if let Some(path) = link.get_attribute("href") {
            navigate(path, true, hover_generation.clone());
        }
    });
    doc.add_event_listener_with_callback("pointerover", hover.as_ref().unchecked_ref())
        .ok();
    hover.forget();
    let pop_generation = generation.clone();
    let pop = Closure::<dyn FnMut()>::new(move || {
        navigate(
            web_sys::window().unwrap().location().pathname().unwrap(),
            false,
            pop_generation.clone(),
        );
    });
    web_sys::window()
        .unwrap()
        .add_event_listener_with_callback("popstate", pop.as_ref().unchecked_ref())
        .ok();
    pop.forget();
    let key_generation = generation.clone();
    let callback =
        Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
            if event.alt_key() || event.ctrl_key() || event.meta_key() {
                return;
            }
            let doc = document();
            if event.key() == "Escape"
                && web_sys::window()
                    .unwrap()
                    .location()
                    .hash()
                    .unwrap_or_default()
                    == "#catalog"
            {
                web_sys::window().unwrap().location().set_hash("main").ok();
                return;
            }
            if doc.active_element().is_some_and(|e| {
                matches!(e.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                    || e.get_attribute("contenteditable").is_some()
            }) {
                return;
            }
            let forward = match event.key().as_str() {
                "ArrowDown" | "PageDown" | "j" => true,
                "ArrowUp" | "PageUp" | "k" => false,
                " " => !event.shift_key(),
                "Home" | "End" | "Escape" => {
                    let path = match event.key().as_str() {
                        "Home" => "/",
                        "End" => "/contact/",
                        _ if doc.body().unwrap().get_attribute("data-scene").as_deref()
                            == Some("contact") =>
                        {
                            "/about/"
                        }
                        _ => return,
                    };
                    event.prevent_default();
                    navigate(path.into(), true, key_generation.clone());
                    return;
                }
                _ => return,
            };
            event.prevent_default();
            step(forward, key_generation.clone());
        });
    doc.add_event_listener_with_callback("keydown", callback.as_ref().unchecked_ref())
        .ok();
    callback.forget();
    let wheel_generation = generation.clone();
    let (mut total, mut last, mut accepted, mut previous) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let wheel =
        Closure::<dyn FnMut(web_sys::WheelEvent)>::new(move |event: web_sys::WheelEvent| {
            if event_element(&event)
                .and_then(|e| e.closest("[data-own-scroll]").ok().flatten())
                .is_some()
            {
                return;
            }
            let now = js_sys::Date::now();
            let delta = event.delta_y();
            if now - last > 260.0 || (delta.abs() >= 8.0 && delta.abs() > previous * 1.6) {
                total = 0.0;
            }
            last = now;
            previous = delta.abs();
            total += delta;
            if total.abs() >= 50.0 && now - accepted >= 260.0 {
                let next = total > 0.0;
                total = 0.0;
                accepted = now;
                step(next, wheel_generation.clone());
            }
        });
    doc.add_event_listener_with_callback("wheel", wheel.as_ref().unchecked_ref())
        .ok();
    wheel.forget();
    let origin = Rc::new(Cell::new(None::<(i32, i32)>));
    let touch_origin = origin.clone();
    let touch_start =
        Closure::<dyn FnMut(web_sys::TouchEvent)>::new(move |event: web_sys::TouchEvent| {
            touch_origin.set(None);
            if event_element(&event)
                .and_then(|e| {
                    e.closest("input, textarea, a, button, [data-own-scroll]")
                        .ok()
                        .flatten()
                })
                .is_some()
            {
                return;
            }
            if let Some(touch) = event.touches().item(0) {
                touch_origin.set(Some((touch.client_x(), touch.client_y())));
            }
        });
    doc.add_event_listener_with_callback("touchstart", touch_start.as_ref().unchecked_ref())
        .ok();
    touch_start.forget();
    let touch_move =
        Closure::<dyn FnMut(web_sys::TouchEvent)>::new(move |event: web_sys::TouchEvent| {
            let Some((x, y)) = origin.get() else { return };
            let Some(touch) = event.touches().item(0) else {
                return;
            };
            let (dx, dy) = (x - touch.client_x(), y - touch.client_y());
            let delta = if dx.abs() > dy.abs() { dx } else { dy };
            if delta.abs() >= 44 {
                origin.set(None);
                step(delta > 0, generation.clone());
            }
        });
    doc.add_event_listener_with_callback("touchmove", touch_move.as_ref().unchecked_ref())
        .ok();
    touch_move.forget();
}

fn bind_question(doc: &web_sys::Document) {
    let busy = Rc::new(Cell::new(false));
    let callback = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if event_element(&event).is_none_or(|element| element.id() != "ask-form") {
            return;
        }
        event.prevent_default();
        let doc = document();
        let input = doc
            .get_element_by_id("question")
            .unwrap()
            .unchecked_into::<web_sys::HtmlInputElement>();
        let answer = doc.get_element_by_id("answer").unwrap();
        let send = doc.get_element_by_id("send").unwrap();
        let question = input.value().trim().to_string();
        if busy.get() || question.is_empty() {
            return;
        }
        busy.set(true);
        send.set_attribute("disabled", "true").ok();
        answer.remove_attribute("data-error").ok();
        answer.set_text_content(Some("Reading the project records…"));
        let (answer, send, busy) = (answer.clone(), send.clone(), busy.clone());
        spawn_local(async move {
            match ask(&question).await {
                Ok(text) => {
                    answer.set_text_content(Some(&text));
                }
                Err(message) => {
                    answer.set_attribute("data-error", "true").ok();
                    answer.set_text_content(Some(&message));
                }
            }
            busy.set(false);
            send.remove_attribute("disabled").ok();
        });
    });
    doc.add_event_listener_with_callback("submit", callback.as_ref().unchecked_ref())
        .ok();
    callback.forget();
}

async fn ask(question: &str) -> Result<String, String> {
    let body = js_sys::Object::new();
    js_sys::Reflect::set(&body, &"question".into(), &question.into())
        .map_err(|_| "Could not prepare the question.")?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_body(
        &js_sys::JSON::stringify(&body)
            .map_err(|_| "Could not prepare the question.")?
            .into(),
    );
    let request = web_sys::Request::new_with_str_and_init("/api/ask", &init)
        .map_err(|_| "Could not prepare the question.")?;
    request
        .headers()
        .set("Content-Type", "application/json")
        .map_err(|_| "Could not prepare the question.")?;
    let response = JsFuture::from(web_sys::window().unwrap().fetch_with_request(&request))
        .await
        .map_err(|_| "Connection interrupted. Please try again.")?
        .dyn_into::<web_sys::Response>()
        .map_err(|_| "Could not read the response.")?;
    let json = JsFuture::from(
        response
            .json()
            .map_err(|_| "Could not read the response.")?,
    )
    .await
    .map_err(|_| "Could not read the response.")?;
    let field = if response.ok() { "answer" } else { "error" };
    let text = js_sys::Reflect::get(&json, &field.into())
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_else(|| {
            "The assistant is unavailable. Please try again or email hello@tsc.hk.".into()
        });
    if response.ok() {
        Ok(text)
    } else {
        Err(text)
    }
}
