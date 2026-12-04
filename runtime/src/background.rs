use crate::text::TextLayer;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    Event, HtmlCanvasElement, ResizeObserver, WebGlBuffer, WebGlProgram,
    WebGlRenderingContext as Gl, WebGlShader, WebGlTexture, WebGlUniformLocation,
};

const VERTEX: &str = include_str!("../../public/background/vertex.glsl");
const FRAGMENT: &str = include_str!("../../public/background/fragment.glsl");
// Substitute semantic characters before the field samples its shared atlas.
const CELL_GLYPH: &str = r#"
    vec4 semantic = texture2D(u_text, (floor(lattice * grid) + 0.5) / ceil(grid));
    if (semantic.a > 0.5) {
      index = floor(semantic.r * 255.0 + 0.5) + floor(semantic.g * 255.0 + 0.5) * 256.0;
      color = mix(color, vec3(0.96, 0.95, 0.90), 0.85);
    }
    vec2 cell = fract(lattice * grid);
    vec2 tile = vec2(mod(index, 16.0), floor(index / 16.0));
    float ink = texture2D(u_glyphs, (tile + cell) / vec2(16.0, u_atlas_rows)).a;
"#;
const PALETTE: [[u8; 3]; 5] = [
    [0x18, 0x33, 0x42],
    [0x49, 0x78, 0x89],
    [0xb4, 0xbc, 0xa0],
    [0xdc, 0xa5, 0x6c],
    [0x60, 0x2d, 0x40],
];

fn error(message: &str) -> JsValue {
    JsValue::from_str(message)
}

struct Resources {
    gl: Gl,
    program: WebGlProgram,
    buffer: Option<WebGlBuffer>,
    texture: Option<WebGlTexture>,
    text_texture: Option<WebGlTexture>,
    text_uploaded: Cell<bool>,
    text: Option<WebGlUniformLocation>,
    resolution: Option<WebGlUniformLocation>,
    time: Option<WebGlUniformLocation>,
    ascii: Option<WebGlUniformLocation>,
    glyphs: Option<WebGlUniformLocation>,
    atlas_rows: Option<WebGlUniformLocation>,
    colors: [Option<WebGlUniformLocation>; 5],
}

impl Resources {
    fn new(gl: &Gl) -> Result<Self, JsValue> {
        let program = gl
            .create_program()
            .ok_or_else(|| error("No WebGL program"))?;
        let mut result = Self {
            gl: gl.clone(),
            program,
            buffer: None,
            texture: None,
            text_texture: None,
            text_uploaded: Cell::new(false),
            text: None,
            resolution: None,
            time: None,
            ascii: None,
            glyphs: None,
            atlas_rows: None,
            colors: Default::default(),
        };
        let fragment = FRAGMENT
            .replace(
                "uniform sampler2D u_glyphs;",
                "uniform sampler2D u_glyphs;\nuniform sampler2D u_text;\nuniform float u_atlas_rows;",
            )
            .replace(
                "clamp(u_resolution.y / 14.0, 28.0, 80.0)",
                "max(u_resolution.y / 14.0, 1.0)",
            )
            .replace(
                "vec2 uv = mix(v_uv, (floor(v_uv * grid) + 0.5) / grid, u_ascii);",
                "vec2 lattice = vec2(v_uv.x, 1.0 - v_uv.y);\n  vec2 snapped = (floor(lattice * grid) + 0.5) / grid;\n  vec2 uv = vec2(snapped.x, 1.0 - snapped.y);",
            )
            .replace(
                "vec2 cell = fract(v_uv * grid);\n    float ink = texture2D(u_glyphs, vec2((index + cell.x) / 10.0, 1.0 - cell.y)).a;",
                CELL_GLYPH,
            );
        for (kind, source) in [
            (Gl::VERTEX_SHADER, VERTEX),
            (Gl::FRAGMENT_SHADER, fragment.as_str()),
        ] {
            let shader = compile(gl, kind, source)?;
            gl.attach_shader(&result.program, &shader);
            gl.delete_shader(Some(&shader));
        }
        gl.link_program(&result.program);
        if !gl
            .get_program_parameter(&result.program, Gl::LINK_STATUS)
            .as_bool()
            .unwrap_or(false)
        {
            return Err(error(
                &gl.get_program_info_log(&result.program).unwrap_or_default(),
            ));
        }
        gl.use_program(Some(&result.program));
        result.buffer = Some(gl.create_buffer().ok_or_else(|| error("No WebGL buffer"))?);
        gl.bind_buffer(Gl::ARRAY_BUFFER, result.buffer.as_ref());
        let vertices = js_sys::Float32Array::from(
            &[
                -1.0f32, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0,
            ][..],
        );
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &vertices, Gl::STATIC_DRAW);
        let position = gl.get_attrib_location(&result.program, "a_position");
        if position < 0 {
            return Err(error("Missing WebGL position attribute"));
        }
        gl.enable_vertex_attrib_array(position as u32);
        gl.vertex_attrib_pointer_with_i32(position as u32, 2, Gl::FLOAT, false, 0, 0);
        result.resolution = gl.get_uniform_location(&result.program, "u_resolution");
        result.time = gl.get_uniform_location(&result.program, "u_time");
        result.ascii = gl.get_uniform_location(&result.program, "u_ascii");
        result.glyphs = gl.get_uniform_location(&result.program, "u_glyphs");
        result.text = gl.get_uniform_location(&result.program, "u_text");
        result.atlas_rows = gl.get_uniform_location(&result.program, "u_atlas_rows");
        result.colors = ["A", "B", "C", "D", "E"]
            .map(|suffix| gl.get_uniform_location(&result.program, &format!("u_color{suffix}")));

        result.texture = Some(
            gl.create_texture()
                .ok_or_else(|| error("No glyph texture"))?,
        );
        gl.bind_texture(Gl::TEXTURE_2D, result.texture.as_ref());
        for parameter in [Gl::TEXTURE_MIN_FILTER, Gl::TEXTURE_MAG_FILTER] {
            gl.tex_parameteri(Gl::TEXTURE_2D, parameter, Gl::LINEAR as i32);
        }
        for parameter in [Gl::TEXTURE_WRAP_S, Gl::TEXTURE_WRAP_T] {
            gl.tex_parameteri(Gl::TEXTURE_2D, parameter, Gl::CLAMP_TO_EDGE as i32);
        }
        result.text_texture = Some(
            gl.create_texture()
                .ok_or_else(|| error("No semantic text texture"))?,
        );
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, result.text_texture.as_ref());
        for parameter in [Gl::TEXTURE_MIN_FILTER, Gl::TEXTURE_MAG_FILTER] {
            gl.tex_parameteri(Gl::TEXTURE_2D, parameter, Gl::NEAREST as i32);
        }
        for parameter in [Gl::TEXTURE_WRAP_S, Gl::TEXTURE_WRAP_T] {
            gl.tex_parameteri(Gl::TEXTURE_2D, parameter, Gl::CLAMP_TO_EDGE as i32);
        }
        gl.active_texture(Gl::TEXTURE0);
        if gl.is_context_lost() || gl.get_error() != Gl::NO_ERROR {
            return Err(error("WebGL background initialization failed"));
        }
        Ok(result)
    }
}

impl Drop for Resources {
    fn drop(&mut self) {
        self.gl.delete_texture(self.texture.as_ref());
        self.gl.delete_texture(self.text_texture.as_ref());
        self.gl.delete_buffer(self.buffer.as_ref());
        self.gl.delete_program(Some(&self.program));
    }
}

fn compile(gl: &Gl, kind: u32, source: &str) -> Result<WebGlShader, JsValue> {
    let shader = gl
        .create_shader(kind)
        .ok_or_else(|| error("No WebGL shader"))?;
    gl.shader_source(&shader, source);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        let message = gl.get_shader_info_log(&shader).unwrap_or_default();
        gl.delete_shader(Some(&shader));
        Err(error(&message))
    }
}

struct State {
    canvas: HtmlCanvasElement,
    gl: Gl,
    resources: Option<Resources>,
    frame: Option<i32>,
    callback: Option<Closure<dyn FnMut(f64)>>,
    last: f64,
    paused: bool,
    lost: bool,
    reduced: bool,
    text: Option<TextLayer>,
    timestamp: Cell<f64>,
}

impl State {
    fn cancel(&mut self) {
        if let Some(frame) = self.frame.take() {
            web_sys::window()
                .unwrap()
                .cancel_animation_frame(frame)
                .ok();
        }
    }

    fn schedule(&mut self) {
        if self.paused
            || self.lost
            || self.frame.is_some()
            || self.resources.is_none()
            || web_sys::window().unwrap().document().unwrap().hidden()
        {
            return;
        }
        self.last = f64::NEG_INFINITY;
        self.request_frame();
    }

    fn request_frame(&mut self) {
        if let Some(callback) = &self.callback {
            self.frame = web_sys::window()
                .unwrap()
                .request_animation_frame(callback.as_ref().unchecked_ref())
                .ok();
        }
    }

    fn draw(&self, timestamp: f64) {
        let Some(resources) = &self.resources else {
            return;
        };
        let dpr = web_sys::window().unwrap().device_pixel_ratio().min(2.0);
        let width = (self.canvas.client_width() as f64 * dpr).round().max(1.0) as u32;
        let height = (self.canvas.client_height() as f64 * dpr).round().max(1.0) as u32;
        if self.canvas.width() != width || self.canvas.height() != height {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }
        let gl = &self.gl;
        gl.viewport(0, 0, width as i32, height as i32);
        gl.use_program(Some(&resources.program));
        let cell = self.text.as_ref().map_or(14.0, TextLayer::cell_height);
        gl.uniform2f(
            resources.resolution.as_ref(),
            (width as f64 / dpr * 14.0 / cell) as f32,
            (height as f64 / dpr * 14.0 / cell) as f32,
        );
        if !self.paused {
            self.timestamp.set(timestamp);
        }
        gl.uniform1f(
            resources.time.as_ref(),
            if self.reduced {
                0.0
            } else {
                (self.timestamp.get() / 1000.0) as f32
            },
        );
        gl.uniform1f(resources.ascii.as_ref(), 1.0);
        gl.uniform1i(resources.glyphs.as_ref(), 0);
        if let Some(text) = &self.text {
            match text.paint(width, height, dpr) {
                Ok(changed) => {
                    gl.active_texture(Gl::TEXTURE1);
                    gl.bind_texture(Gl::TEXTURE_2D, resources.text_texture.as_ref());
                    if changed || !resources.text_uploaded.get() {
                        let uploaded = gl.tex_image_2d_with_u32_and_u32_and_canvas(
                            Gl::TEXTURE_2D,
                            0,
                            Gl::RGBA as i32,
                            Gl::RGBA,
                            Gl::UNSIGNED_BYTE,
                            &text.canvas,
                        );
                        gl.active_texture(Gl::TEXTURE0);
                        gl.bind_texture(Gl::TEXTURE_2D, resources.texture.as_ref());
                        let atlas_uploaded = gl.tex_image_2d_with_u32_and_u32_and_canvas(
                            Gl::TEXTURE_2D,
                            0,
                            Gl::RGBA as i32,
                            Gl::RGBA,
                            Gl::UNSIGNED_BYTE,
                            &text.atlas,
                        );
                        resources.text_uploaded.set(
                            uploaded.is_ok()
                                && atlas_uploaded.is_ok()
                                && gl.get_error() == Gl::NO_ERROR,
                        );
                    }
                    gl.uniform1i(resources.text.as_ref(), 1);
                    gl.uniform1f(
                        resources.atlas_rows.as_ref(),
                        (text.atlas.height() / 40) as f32,
                    );
                    let root = web_sys::window()
                        .unwrap()
                        .document()
                        .unwrap()
                        .document_element()
                        .unwrap();
                    if resources.text_uploaded.get() {
                        root.set_attribute("data-text-composed", "true").ok();
                    } else {
                        root.remove_attribute("data-text-composed").ok();
                    }
                    gl.active_texture(Gl::TEXTURE0);
                    gl.bind_texture(Gl::TEXTURE_2D, resources.texture.as_ref());
                }
                Err(_) => {
                    web_sys::window()
                        .unwrap()
                        .document()
                        .unwrap()
                        .document_element()
                        .unwrap()
                        .remove_attribute("data-text-composed")
                        .ok();
                }
            }
        }
        for (location, color) in resources.colors.iter().zip(PALETTE) {
            gl.uniform3f(
                location.as_ref(),
                color[0] as f32 / 255.0,
                color[1] as f32 / 255.0,
                color[2] as f32 / 255.0,
            );
        }
        gl.draw_arrays(Gl::TRIANGLES, 0, 6);
    }

    fn tick(&mut self, timestamp: f64) {
        self.frame = None;
        if self.lost || web_sys::window().unwrap().document().unwrap().hidden() {
            return;
        }
        if self.paused || self.reduced {
            self.draw(self.timestamp.get());
            return;
        }
        if timestamp - self.last >= 1000.0 / 24.0 {
            self.last = timestamp;
            self.draw(timestamp);
        }
        if !self.reduced {
            self.request_frame();
        }
    }
}

pub struct Background {
    state: Rc<RefCell<State>>,
    observer: Option<ResizeObserver>,
    resize: Closure<dyn FnMut()>,
    visibility: Closure<dyn FnMut()>,
    lost: Closure<dyn FnMut(Event)>,
    restored: Closure<dyn FnMut()>,
}

impl Background {
    pub fn new(canvas: HtmlCanvasElement) -> Result<Self, JsValue> {
        let options = js_sys::Object::new();
        js_sys::Reflect::set(&options, &"alpha".into(), &false.into())?;
        js_sys::Reflect::set(&options, &"antialias".into(), &false.into())?;
        let gl = canvas
            .get_context_with_context_options("webgl", &options)?
            .ok_or_else(|| error("WebGL unavailable; using CSS fallback"))?
            .dyn_into::<Gl>()?;
        let resources = Resources::new(&gl)?;
        let window = web_sys::window().unwrap();
        let reduced = window
            .match_media("(prefers-reduced-motion: reduce)")?
            .is_some_and(|query| query.matches());
        let state = Rc::new(RefCell::new(State {
            canvas,
            gl,
            resources: Some(resources),
            frame: None,
            callback: None,
            last: f64::NEG_INFINITY,
            paused: false,
            lost: false,
            reduced,
            text: None,
            timestamp: Cell::new(0.0),
        }));
        let weak = Rc::downgrade(&state);
        state.borrow_mut().callback = Some(Closure::<dyn FnMut(f64)>::new(move |timestamp| {
            if let Some(state) = weak.upgrade() {
                state.borrow_mut().tick(timestamp);
            }
        }));
        let weak = Rc::downgrade(&state);
        let redraw = Rc::new(move || {
            if let Some(state) = weak.upgrade() {
                let mut state = state.borrow_mut();
                if !state.lost && state.frame.is_none() {
                    state.request_frame();
                }
            }
        });
        state.borrow_mut().text = Some(TextLayer::new(redraw)?);
        let weak = Rc::downgrade(&state);
        let resize = Closure::<dyn FnMut()>::new(move || {
            if let Some(state) = weak.upgrade() {
                let mut state = state.borrow_mut();
                if !state.lost {
                    if let Some(text) = &state.text {
                        text.dirty.set(true);
                    }
                    state.draw(state.timestamp.get());
                }
                state.schedule();
            }
        });
        let weak = Rc::downgrade(&state);
        let visibility = Closure::<dyn FnMut()>::new(move || {
            if let Some(state) = weak.upgrade() {
                let mut state = state.borrow_mut();
                if web_sys::window().unwrap().document().unwrap().hidden() {
                    state.cancel();
                } else {
                    state.draw(state.timestamp.get());
                    state.schedule();
                }
            }
        });
        let weak = Rc::downgrade(&state);
        let lost = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            event.prevent_default();
            if let Some(state) = weak.upgrade() {
                let mut state = state.borrow_mut();
                state.lost = true;
                state.cancel();
                state.resources = None;
                web_sys::window()
                    .unwrap()
                    .document()
                    .unwrap()
                    .document_element()
                    .unwrap()
                    .remove_attribute("data-text-composed")
                    .ok();
                state
                    .canvas
                    .set_attribute("data-background", "fallback")
                    .ok();
            }
        });
        let weak = Rc::downgrade(&state);
        let restored = Closure::<dyn FnMut()>::new(move || {
            if let Some(state) = weak.upgrade() {
                let mut state = state.borrow_mut();
                match Resources::new(&state.gl) {
                    Ok(resources) => {
                        state.resources = Some(resources);
                        state.lost = false;
                        state.canvas.set_attribute("data-background", "ready").ok();
                        state.draw(web_sys::window().unwrap().performance().unwrap().now());
                        state.schedule();
                    }
                    Err(_) => {
                        state
                            .canvas
                            .set_attribute("data-background", "fallback")
                            .ok();
                    }
                }
            }
        });
        let mut background = Self {
            state,
            observer: None,
            resize,
            visibility,
            lost,
            restored,
        };
        background.observer = Some(ResizeObserver::new(
            background.resize.as_ref().unchecked_ref(),
        )?);
        {
            let state = background.state.borrow();
            background.observer.as_ref().unwrap().observe(&state.canvas);
            window
                .document()
                .unwrap()
                .add_event_listener_with_callback(
                    "visibilitychange",
                    background.visibility.as_ref().unchecked_ref(),
                )?;
            state.canvas.add_event_listener_with_callback(
                "webglcontextlost",
                background.lost.as_ref().unchecked_ref(),
            )?;
            state.canvas.add_event_listener_with_callback(
                "webglcontextrestored",
                background.restored.as_ref().unchecked_ref(),
            )?;
            // Paint before the caller pauses reduced motion, so its initial frame is not blank.
            state.draw(window.performance().unwrap().now());
        }
        background.state.borrow_mut().schedule();
        Ok(background)
    }

    pub fn pause(&self) {
        let mut state = self.state.borrow_mut();
        state.paused = true;
        state.cancel();
    }

    pub fn resume(&self) {
        let mut state = self.state.borrow_mut();
        state.paused = false;
        state.schedule();
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        let mut state = self.state.borrow_mut();
        state.cancel();
        if let Some(observer) = &self.observer {
            observer.disconnect();
        }
        web_sys::window()
            .unwrap()
            .document()
            .unwrap()
            .remove_event_listener_with_callback(
                "visibilitychange",
                self.visibility.as_ref().unchecked_ref(),
            )
            .ok();
        state
            .canvas
            .remove_event_listener_with_callback(
                "webglcontextlost",
                self.lost.as_ref().unchecked_ref(),
            )
            .ok();
        state
            .canvas
            .remove_event_listener_with_callback(
                "webglcontextrestored",
                self.restored.as_ref().unchecked_ref(),
            )
            .ok();
    }
}
