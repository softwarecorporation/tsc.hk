use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, MutationObserver, MutationObserverInit,
};

/// Map the real DOM to semantic glyph cells. The DOM
/// remains the owner of selection, accessibility, hit testing and layout.
pub struct TextLayer {
    pub canvas: HtmlCanvasElement,
    pub atlas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    atlas_context: CanvasRenderingContext2d,
    glyphs: RefCell<Vec<char>>,
    pub dirty: Rc<Cell<bool>>,
    observer: MutationObserver,
    mutation: Closure<dyn FnMut()>,
    changed: Closure<dyn FnMut()>,
}

impl TextLayer {
    pub fn new(redraw: Rc<dyn Fn()>) -> Result<Self, JsValue> {
        let document = web_sys::window().unwrap().document().unwrap();
        let canvas = document
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        let context = canvas
            .get_context("2d")?
            .ok_or(JsValue::NULL)?
            .dyn_into::<CanvasRenderingContext2d>()?;
        let atlas = document
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        let atlas_context = atlas
            .get_context("2d")?
            .ok_or(JsValue::NULL)?
            .dyn_into::<CanvasRenderingContext2d>()?;
        let mut glyphs: Vec<char> = ".,:;-=+*#%".chars().collect();
        for character in ' '..='~' {
            if !glyphs.contains(&character) {
                glyphs.push(character);
            }
        }
        let dirty = Rc::new(Cell::new(true));
        let flag = dirty.clone();
        let repaint = redraw.clone();
        let mutation = Closure::<dyn FnMut()>::new(move || {
            flag.set(true);
            repaint();
        });
        let observer = MutationObserver::new(mutation.as_ref().unchecked_ref())?;
        let options = MutationObserverInit::new();
        options.set_child_list(true);
        options.set_character_data(true);
        options.set_attributes(true);
        options.set_subtree(true);
        observer.observe_with_options(&document.body().unwrap(), &options)?;
        let flag = dirty.clone();
        let changed = Closure::<dyn FnMut()>::new(move || {
            flag.set(true);
            redraw();
        });
        for event in [
            "scroll",
            "pointerover",
            "pointerout",
            "focusin",
            "focusout",
            "resize",
            "selectionchange",
        ] {
            document.add_event_listener_with_callback_and_bool(
                event,
                changed.as_ref().unchecked_ref(),
                true,
            )?;
        }
        web_sys::window()
            .unwrap()
            .add_event_listener_with_callback("resize", changed.as_ref().unchecked_ref())?;
        // Font metrics can change after the first WebGL frame.
        let fonts = js_sys::Reflect::get(document.as_ref(), &"fonts".into())?
            .dyn_into::<web_sys::EventTarget>()?;
        fonts.add_event_listener_with_callback("loadingdone", changed.as_ref().unchecked_ref())?;
        let layer = Self {
            canvas,
            atlas,
            context,
            atlas_context,
            glyphs: RefCell::new(glyphs),
            dirty,
            observer,
            mutation,
            changed,
        };
        layer.paint_atlas()?;
        Ok(layer)
    }

    fn paint_atlas(&self) -> Result<(), JsValue> {
        let glyphs = self.glyphs.borrow();
        self.atlas.set_width(16 * 24);
        self.atlas.set_height(glyphs.len().div_ceil(16) as u32 * 40);
        let context = &self.atlas_context;
        context.set_font("40px monospace");
        context.set_text_align("center");
        context.set_text_baseline("middle");
        context.set_fill_style_str("white");
        for (index, character) in glyphs.iter().enumerate() {
            if *character != ' ' {
                let x = (index % 16) as f64 * 24.0;
                let y = (index / 16) as f64 * 40.0;
                context.save();
                context.begin_path();
                context.rect(x, y, 24.0, 40.0);
                context.clip();
                let result = context.fill_text_with_max_width(
                    &character.to_string(),
                    x + 12.0,
                    y + 20.0,
                    24.0,
                );
                context.restore();
                result?;
            }
        }
        Ok(())
    }

    pub fn cell_height(&self) -> f64 {
        let window = web_sys::window().unwrap();
        let root = window.document().unwrap().document_element().unwrap();
        window
            .get_computed_style(&root)
            .ok()
            .flatten()
            .and_then(|style| style.get_property_value("font-size").ok())
            .and_then(|size| size.trim_end_matches("px").parse().ok())
            .unwrap_or(14.0)
    }

    pub fn paint(&self, width: u32, height: u32, dpr: f64) -> Result<bool, JsValue> {
        let cell_y = self.cell_height();
        let cell_x = cell_y * 0.62;
        let css_width = width as f64 / dpr;
        let css_height = height as f64 / dpr;
        let columns = (css_width / cell_x).ceil() as u32;
        let rows = (css_height / cell_y).ceil() as u32;
        let resized = self.canvas.width() != columns || self.canvas.height() != rows;
        if !resized && !self.dirty.replace(false) {
            return Ok(false);
        }
        self.dirty.set(false);
        self.canvas.set_width(columns);
        self.canvas.set_height(rows);
        let context = &self.context;
        let window = web_sys::window().unwrap();
        let document = window.document().unwrap();
        let mut nodes = Vec::new();
        for selector in [
            ".masthead",
            ".project-index",
            ".description",
            ".scene-controls",
        ] {
            let Some(root) = document.query_selector(selector)? else {
                continue;
            };
            if root.get_bounding_client_rect().width() == 0.0 {
                continue;
            }
            let walker = document.create_tree_walker_with_what_to_show(&root, 4)?;
            while let Some(node) = walker.next_node()? {
                let Some(parent) = node.parent_element() else {
                    continue;
                };
                if parent
                    .closest(".sr-only, [aria-hidden=true]:not(.index-mark), input, textarea")?
                    .is_some()
                {
                    continue;
                }
                let Some(text) = node.text_content() else {
                    continue;
                };
                let Some(style) = window.get_computed_style(&parent)? else {
                    continue;
                };
                if style.get_property_value("visibility")? == "hidden"
                    || style.get_property_value("visibility")? == "collapse"
                    || style.get_property_value("display")? == "none"
                    || style.get_property_value("opacity")? == "0"
                {
                    continue;
                }
                let clip = parent
                    .closest("#answer, [data-own-scroll=true]")?
                    .filter(|element| {
                        window
                            .get_computed_style(element)
                            .ok()
                            .flatten()
                            .is_some_and(|style| {
                                ["overflow-x", "overflow-y"].iter().any(|axis| {
                                    style.get_property_value(axis).is_ok_and(|value| {
                                        matches!(value.as_str(), "auto" | "scroll")
                                    })
                                })
                            })
                    })
                    .map(|element| element.get_bounding_client_rect());
                nodes.push((node, text, clip));
            }
        }
        let mut glyphs = self.glyphs.borrow_mut();
        for (node, text, clip) in &nodes {
            let range = document.create_range()?;
            let mut offset = 0;
            for character in text.chars() {
                range.set_start(node, offset)?;
                offset += character.len_utf16() as u32;
                range.set_end(node, offset)?;
                let rect = range.get_bounding_client_rect();
                if rect.width() <= 0.0
                    || rect.height() <= 0.0
                    || rect.right() <= 0.0
                    || rect.bottom() <= 0.0
                    || rect.left() >= css_width
                    || rect.top() >= css_height
                    || clip.as_ref().is_some_and(|clip| {
                        rect.right() <= clip.left()
                            || rect.left() >= clip.right()
                            || rect.bottom() <= clip.top()
                            || rect.top() >= clip.bottom()
                    })
                {
                    continue;
                }
                let x = (rect.x() / cell_x).round();
                let y = (rect.y() / cell_y).round();
                if x < 0.0 || y < 0.0 || x >= columns as f64 || y >= rows as f64 {
                    continue;
                }
                let index = match glyphs.iter().position(|glyph| *glyph == character) {
                    Some(index) => index,
                    None => {
                        if glyphs.len() > u16::MAX as usize {
                            return Err(JsValue::from_str(
                                "Semantic glyph map exceeds 65536 glyphs",
                            ));
                        }
                        glyphs.push(character);
                        glyphs.len() - 1
                    }
                };
                context.set_fill_style_str(&format!("rgb({}, {}, 0)", index & 255, index >> 8));
                context.fill_rect(x, y, 1.0, 1.0);
            }
        }
        drop(glyphs);
        self.paint_atlas()?;
        Ok(true)
    }
}

impl Drop for TextLayer {
    fn drop(&mut self) {
        self.observer.disconnect();
        let document = web_sys::window().unwrap().document().unwrap();
        for event in [
            "scroll",
            "pointerover",
            "pointerout",
            "focusin",
            "focusout",
            "resize",
            "selectionchange",
        ] {
            document
                .remove_event_listener_with_callback_and_bool(
                    event,
                    self.changed.as_ref().unchecked_ref(),
                    true,
                )
                .ok();
        }
        web_sys::window()
            .unwrap()
            .remove_event_listener_with_callback("resize", self.changed.as_ref().unchecked_ref())
            .ok();
        if let Ok(fonts) = js_sys::Reflect::get(document.as_ref(), &"fonts".into())
            .and_then(|fonts| fonts.dyn_into::<web_sys::EventTarget>())
        {
            fonts
                .remove_event_listener_with_callback(
                    "loadingdone",
                    self.changed.as_ref().unchecked_ref(),
                )
                .ok();
        }
        let _ = &self.mutation;
        document
            .document_element()
            .unwrap()
            .remove_attribute("data-text-composed")
            .ok();
    }
}
