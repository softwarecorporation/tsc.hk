use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::{spawn_local, JsFuture};

const FULL: &str = "software corporation (hong kong)";
const SHORT: &str = "tsc.hk";
const SUFFIX: &str = " — copied!";
const GLYPHS: &[char] = &[
    '─', '│', '┌', '┐', '└', '┘', '├', '┤', '┬', '┴', '┼', '╭', '╮', '╯', '╰', '╱', '╲', '╳', '○',
    '●', '■', '□', '▲', '△', '▶', '▼', '◆', '◇', '◘', '◙', '◦', '★', '☆', '♠', '♣', '♥', '♦',
];

fn scatter_rank(index: usize, total: usize) -> f64 {
    if total == 0 {
        return 0.0;
    }
    (((index * 7) % total) as f64 + 1.0) / total as f64
}

// The original heading transition: change length while scattering, then resolve.
fn transition_frame(
    from: &str,
    target: &str,
    step: usize,
    total_steps: usize,
    glyph_for_index: impl Fn(usize) -> char,
) -> String {
    if total_steps == 0 || step >= total_steps {
        return target.to_string();
    }
    if step == 0 {
        return from.to_string();
    }
    let from_chars: Vec<char> = from.chars().collect();
    let target_chars: Vec<char> = target.chars().collect();
    let from_len = from_chars.len();
    let target_len = target_chars.len();
    let progress = step as f64 / total_steps as f64;
    let len_float = from_len as f64 + (target_len as f64 - from_len as f64) * progress;
    let visible_len = if from_len >= target_len {
        len_float.round() as usize
    } else {
        len_float.ceil() as usize
    }
    .clamp(from_len.min(target_len), from_len.max(target_len));
    let glyph_mix = (progress / 0.5).min(1.0);
    let resolve_mix = if progress <= 0.48 {
        0.0
    } else {
        ((progress - 0.48) / 0.52).min(1.0)
    };
    let mut out = String::new();
    for i in 0..visible_len {
        if i < target_len && scatter_rank(i, target_len) <= resolve_mix {
            out.push(target_chars[i]);
        } else if progress < 0.55 && i < from_len && scatter_rank(i, visible_len) > glyph_mix {
            out.push(from_chars[i]);
        } else {
            out.push(glyph_for_index(i + step));
        }
    }
    out
}

fn rand_glyph() -> char {
    GLYPHS[(js_sys::Math::random() * GLYPHS.len() as f64) as usize % GLYPHS.len()]
}

enum Animation {
    Heading {
        from: String,
        target: &'static str,
        step: usize,
        total: usize,
    },
    Suffix {
        chars: Vec<char>,
        step: usize,
    },
    Hold {
        ticks: usize,
    },
}

struct Title {
    el: web_sys::Element,
    status: web_sys::Element,
    window: web_sys::Window,
    reduced: Option<web_sys::MediaQueryList>,
    hovering: bool,
    focused: bool,
    copying: bool,
    generation: u32,
    animation: Option<Animation>,
    timer: Option<(i32, Closure<dyn FnMut()>)>,
}

impl Title {
    fn reduced_motion(&self) -> bool {
        self.reduced.as_ref().is_some_and(|query| query.matches())
    }

    fn stop(&mut self) {
        if let Some((id, _callback)) = self.timer.take() {
            self.window.clear_interval_with_handle(id);
        }
        self.animation = None;
        self.el.remove_attribute("data-animating").ok();
    }

    fn heading(&mut self, target: &'static str) {
        let from = self.el.text_content().unwrap_or_default();
        if self.reduced_motion() || from == target {
            self.el.set_text_content(Some(target));
            self.animation = None;
            return;
        }
        let total = from
            .chars()
            .count()
            .max(target.chars().count())
            .saturating_mul(2)
            .max(1);
        self.animation = Some(Animation::Heading {
            from,
            target,
            step: 0,
            total,
        });
    }

    fn tick(&mut self) {
        if !self.el.is_connected() {
            self.stop();
            return;
        }
        let reduced = self.reduced_motion();
        match self.animation.take() {
            Some(Animation::Heading {
                from,
                target,
                step,
                total,
            }) => {
                let step = if reduced { total } else { step + 1 };
                self.el.set_text_content(Some(&transition_frame(
                    &from,
                    target,
                    step,
                    total,
                    |_| rand_glyph(),
                )));
                if step < total {
                    self.animation = Some(Animation::Heading {
                        from,
                        target,
                        step,
                        total,
                    });
                }
            }
            Some(Animation::Suffix { mut chars, step }) => {
                let suffix: Vec<char> = SUFFIX.chars().collect();
                let len = suffix.len();
                if reduced || step + 1 >= len * 2 {
                    self.el.set_text_content(Some(&format!("{SHORT}{SUFFIX}")));
                    self.animation = Some(Animation::Hold { ticks: 64 });
                } else {
                    if step < len {
                        for ch in &mut chars[step..] {
                            *ch = rand_glyph();
                        }
                    } else {
                        chars[step - len] = suffix[step - len];
                    }
                    self.el.set_text_content(Some(&format!(
                        "{SHORT}{}",
                        chars.iter().collect::<String>()
                    )));
                    self.animation = Some(Animation::Suffix {
                        chars,
                        step: step + 1,
                    });
                }
            }
            Some(Animation::Hold { ticks }) => {
                if ticks > 0 {
                    self.animation = Some(Animation::Hold { ticks: ticks - 1 });
                } else {
                    self.copying = false;
                    self.heading(FULL);
                }
            }
            None => {}
        }
        if self.animation.is_none() {
            self.stop();
        }
    }
}

fn run_timer(state: &Rc<RefCell<Title>>, speed: i32) {
    let weak = Rc::downgrade(state);
    let callback = Closure::<dyn FnMut()>::new(move || {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().tick();
        }
    });
    let mut title = state.borrow_mut();
    if title.animation.is_none() {
        return;
    }
    match title
        .window
        .set_interval_with_callback_and_timeout_and_arguments_0(
            callback.as_ref().unchecked_ref(),
            speed,
        ) {
        Ok(id) => {
            title.el.set_attribute("data-animating", "true").ok();
            title.timer = Some((id, callback));
        }
        Err(_) => {
            title.stop();
            title.copying = false;
            title.el.set_text_content(Some(FULL));
        }
    }
}

fn interaction(state: &Rc<RefCell<Title>>, event: &str) {
    let mut title = state.borrow_mut();
    match event {
        "mouseenter" => {
            let hover = title
                .window
                .match_media("(hover: hover)")
                .ok()
                .flatten()
                .is_some_and(|m| m.matches());
            if !hover {
                return;
            }
            title.hovering = true;
        }
        "mouseleave" => title.hovering = false,
        "focus" => title.focused = title.el.matches(":focus-visible").unwrap_or(true),
        "blur" => title.focused = false,
        _ => return,
    }
    if title.copying {
        return;
    }
    title.stop();
    let target = if title.hovering || title.focused {
        SHORT
    } else {
        FULL
    };
    title.heading(target);
    drop(title);
    run_timer(state, 20);
}

fn copy(state: &Rc<RefCell<Title>>) {
    let mut title = state.borrow_mut();
    title.stop();
    title.copying = true;
    title.generation = title.generation.wrapping_add(1);
    let generation = title.generation;
    title.status.set_text_content(None);
    let clipboard = js_sys::Reflect::get(
        title.window.navigator().as_ref(),
        &JsValue::from_str("clipboard"),
    )
    .ok()
    .and_then(|value| value.dyn_into::<web_sys::Clipboard>().ok());
    // Begin the write inside the native activation, before the async task yields.
    let promise = clipboard.map(|clipboard| clipboard.write_text(SHORT));
    drop(title);
    let state = state.clone();
    spawn_local(async move {
        let success = match promise {
            Some(promise) => JsFuture::from(promise).await.is_ok(),
            None => false,
        };
        let mut title = state.borrow_mut();
        if title.generation != generation || !title.el.is_connected() {
            return;
        }
        title.status.set_text_content(Some(if success {
            "Copied tsc.hk to clipboard."
        } else {
            "Unable to copy tsc.hk to clipboard."
        }));
        if success && !title.reduced_motion() {
            title.el.set_text_content(Some(SHORT));
            title.animation = Some(Animation::Suffix {
                chars: vec![' '; SUFFIX.chars().count()],
                step: 0,
            });
        } else {
            title.el.set_text_content(Some(if success {
                "tsc.hk — copied!"
            } else {
                "tsc.hk — copy failed"
            }));
            title.animation = Some(Animation::Hold { ticks: 64 });
        }
        drop(title);
        run_timer(&state, 25);
    });
}

/// Bind once to the persistent header button. Native button activation covers
/// Enter, Space and touch; no document/link handlers or navigation interception.
pub fn bind(doc: &web_sys::Document) {
    let Some(el) = doc.get_element_by_id("tsc-heading") else {
        return;
    };
    if el.tag_name() != "BUTTON" || el.has_attribute("data-title-bound") {
        return;
    }
    let Some(window) = doc.default_view() else {
        return;
    };
    let Ok(status) = doc.create_element("span") else {
        return;
    };
    status.set_attribute("role", "status").ok();
    status.set_attribute("aria-live", "polite").ok();
    status.set_attribute("aria-atomic", "true").ok();
    status.set_attribute("class", "sr-only").ok();
    let Some(parent) = el.parent_node() else {
        return;
    };
    if parent.append_child(&status).is_err() {
        return;
    }
    el.set_attribute("data-title-bound", "true").ok();
    el.set_attribute("type", "button").ok();
    el.set_attribute(
        "aria-label",
        "software corporation (hong kong) — copy tsc.hk",
    )
    .ok();
    el.set_text_content(Some(FULL));
    let reduced = window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten();
    let state = Rc::new(RefCell::new(Title {
        el: el.clone(),
        status,
        window,
        reduced,
        hovering: false,
        focused: false,
        copying: false,
        generation: 0,
        animation: None,
        timer: None,
    }));
    for event in ["mouseenter", "mouseleave", "focus", "blur"] {
        let state = state.clone();
        let callback = Closure::<dyn FnMut()>::new(move || interaction(&state, event));
        if el
            .add_event_listener_with_callback(event, callback.as_ref().unchecked_ref())
            .is_ok()
        {
            callback.forget();
        }
    }
    let callback = Closure::<dyn FnMut()>::new(move || copy(&state));
    if el
        .add_event_listener_with_callback("click", callback.as_ref().unchecked_ref())
        .is_ok()
    {
        callback.forget();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_transition_contracts_through_glyphs_before_resolving() {
        let frame = transition_frame(FULL, SHORT, 8, 24, |_| '◇');
        assert!(frame.chars().count() < FULL.chars().count());
        assert!(frame.chars().count() > SHORT.chars().count());
        assert!(frame.contains('◇'));
        assert_eq!(transition_frame(FULL, SHORT, 0, 24, |_| '◇'), FULL);
        assert_eq!(transition_frame(FULL, SHORT, 24, 24, |_| '◇'), SHORT);
    }

    #[test]
    fn original_transition_expands_back_to_full_unicode_title() {
        let frame = transition_frame(SHORT, FULL, 8, 24, |_| '◇');
        assert!(frame.chars().count() > SHORT.chars().count());
        assert!(frame.chars().count() < FULL.chars().count());
        assert_eq!(transition_frame(SHORT, FULL, 24, 24, |_| '◇'), FULL);
        assert_eq!(transition_frame("◇", FULL, 1, 0, |_| '◇'), FULL);
    }
}
