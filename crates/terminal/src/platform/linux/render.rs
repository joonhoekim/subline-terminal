//! Drawing a frame (core's `scene`) with GLES on an EGL window surface: a draw call for each pane's
//! screen (two, and one for each picture between them, when it shows pictures), each clipped
//! to its pane, and one for the labels over them.

use std::ffi::c_void;

use glow::HasContext;
use khronos_egl as egl;
use subline_terminal_core::scene::{self, ATLAS, Atlas, FLOATS, PictureCache, Tex};
use wayland_client::{Proxy, protocol::wl_surface::WlSurface};
use wayland_egl::WlEglSurface;

/// A scissor: x, y from the bottom, width and height, buffer pixels.
type Clip = (i32, i32, i32, i32);

/// The picked element's frame and a light wash over it. `rect` is in the page's pixels, `page`
/// their number, and the page is drawn `width` by `height` under the bar.
fn outline(vertices: &mut Vec<f32>, [x, y, w, h]: [f32; 4], page: (f32, f32), (bar, width, height): (f32, f32, f32)) {
    let (sx, sy) = (width / page.0.max(1.), height / page.1.max(1.));
    let (x0, y0) = ((x * sx).clamp(0., width), bar + (y * sy).clamp(0., height));
    let (x1, y1) = (((x + w) * sx).clamp(0., width), bar + ((y + h) * sy).clamp(0., height));
    let mut quad = |x0: f32, y0: f32, x1: f32, y1: f32, alpha: f32| {
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)] {
            vertices.extend([x, y, 0., 0., 0.18, 0.52, 1., alpha, 0.]);
        }
    };
    quad(x0, y0, x1, y1, 0.16);
    let line = 2f32.min((x1 - x0) / 2.).min((y1 - y0) / 2.);
    for (a, b, c, d) in [(x0, y0, x1, y0 + line), (x0, y1 - line, x1, y1), (x0, y0, x0 + line, y1), (x1 - line, y0, x1, y1)] {
        quad(a, b, c, d, 1.);
    }
}

const VERTEX: &str = r#"#version 100
attribute vec2 pos;
attribute vec2 uv;
attribute vec4 color;
attribute float mode;
uniform vec2 screen;
uniform vec3 view;
varying vec2 v_uv;
varying vec4 v_color;
varying float v_mode;
void main() {
    v_uv = uv;
    v_color = color;
    v_mode = mode;
    vec2 p = pos * view.x + view.yz;
    gl_Position = vec4(p.x / screen.x * 2.0 - 1.0, 1.0 - p.y / screen.y * 2.0, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"#version 100
precision mediump float;
uniform sampler2D atlas;
varying vec2 v_uv;
varying vec4 v_color;
varying float v_mode;
void main() {
    if (v_mode < 0.5) {
        gl_FragColor = v_color;
    } else if (v_mode < 1.5) {
        gl_FragColor = vec4(v_color.rgb, v_color.a * texture2D(atlas, v_uv).a);
    } else {
        gl_FragColor = texture2D(atlas, v_uv);
    }
}
"#;

pub struct Gpu {
    egl: egl::DynamicInstance<egl::EGL1_4>,
    display: egl::Display,
    context: egl::Context,
    surface: egl::Surface,
    window: WlEglSurface,
    pub gl: glow::Context,
}

impl Gpu {
    pub fn new(display: *mut c_void, wl_surface: &WlSurface, width: i32, height: i32) -> Result<Self, String> {
        // Safety: libEGL is loaded once and kept for the life of the window.
        let egl = unsafe { egl::DynamicInstance::<egl::EGL1_4>::load_required() }.map_err(|e| format!("libEGL: {e}"))?;
        // Safety: the pointer is the live wl_display of this connection.
        let display = unsafe { egl.get_display(display as egl::NativeDisplayType) }.ok_or("no EGL display")?;
        egl.initialize(display).map_err(|e| format!("eglInitialize: {e}"))?;
        egl.bind_api(egl::OPENGL_ES_API).map_err(|e| e.to_string())?;
        let attributes = [
            egl::RED_SIZE,
            8,
            egl::GREEN_SIZE,
            8,
            egl::BLUE_SIZE,
            8,
            egl::ALPHA_SIZE,
            8,
            egl::SURFACE_TYPE,
            egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES2_BIT,
            egl::NONE,
        ];
        let config = egl.choose_first_config(display, &attributes).map_err(|e| e.to_string())?.ok_or("no EGL config")?;
        let context = egl.create_context(display, config, None, &[egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE]).map_err(|e| format!("eglCreateContext: {e}"))?;
        let window = WlEglSurface::new(wl_surface.id(), width.max(1), height.max(1)).map_err(|e| e.to_string())?;
        // Safety: the native window lives in `window`, which this struct keeps.
        let surface = unsafe { egl.create_window_surface(display, config, window.ptr() as egl::NativeWindowType, None) }
            .map_err(|e| format!("eglCreateWindowSurface: {e}"))?;
        egl.make_current(display, Some(surface), Some(surface), Some(context)).map_err(|e| e.to_string())?;
        let _ = egl.swap_interval(display, 0);
        // Safety: the context is current on this thread.
        let gl = unsafe { glow::Context::from_loader_function(|name| egl.get_proc_address(name).map_or(std::ptr::null(), |p| p as *const c_void)) };
        Ok(Self { egl, display, context, surface, window, gl })
    }

    pub fn resize(&self, width: i32, height: i32) {
        self.window.resize(width.max(1), height.max(1), 0, 0);
    }

    pub fn swap(&self) {
        let _ = self.egl.swap_buffers(self.display, self.surface);
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_surface(self.display, self.surface);
        let _ = self.egl.destroy_context(self.display, self.context);
    }
}

/// The atlas texture on the current context.
struct GlTexture<'a> {
    gl: &'a glow::Context,
    texture: glow::Texture,
}

impl scene::Texture for GlTexture<'_> {
    fn upload(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]) {
        // Safety: the texture belongs to the current context and the rectangle lies inside it.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            self.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            self.gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, x, y, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(pixels)));
        }
    }

    fn clear(&mut self) {
        let zeros = vec![0u8; (ATLAS * ATLAS * 4) as usize];
        // Safety: the texture belongs to the current context.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            self.gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                ATLAS,
                ATLAS,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&zeros)),
            );
        }
    }
}

pub struct Renderer {
    program: glow::Program,
    buffer: glow::Buffer,
    screen: glow::UniformLocation,
    view: glow::UniformLocation,
    texture: glow::Texture,
    atlas: Atlas,
    pictures: PictureCache<glow::Texture>,
    web: Option<glow::Texture>,
    max_texture: u32,
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        // Safety: plain GL object setup on the current context.
        unsafe {
            let program = gl.create_program()?;
            for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
            }
            for (i, name) in ["pos", "uv", "color", "mode"].iter().enumerate() {
                gl.bind_attrib_location(program, i as u32, name);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let screen = gl.get_uniform_location(program, "screen").ok_or("no screen uniform")?;
            let view = gl.get_uniform_location(program, "view").ok_or("no view uniform")?;
            let buffer = gl.create_buffer()?;
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            scene::Texture::clear(&mut GlTexture { gl, texture });
            for (p, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, p, v as i32);
            }
            let max_texture = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(64) as u32;
            Ok(Self { program, buffer, screen, view, texture, atlas: Atlas::default(), pictures: PictureCache::default(), web: None, max_texture })
        }
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget_glyphs(&mut self, gl: &glow::Context) {
        self.atlas.forget(&mut GlTexture { gl, texture: self.texture });
    }

    /// The pictures there are textures of: id and version.
    pub fn pictures(&self) -> Vec<(u32, u32)> {
        self.pictures.held()
    }

    /// A texture for each of the frame's pictures, those no longer wanted deleted.
    fn keep_pictures(&mut self, gl: &glow::Context, frame: &scene::Frame) {
        // Safety: the textures belong to the current context, and the pixels cover the width
        // and height given.
        let unwanted = self.pictures.sync(frame, self.max_texture, |pixels, w, h| unsafe {
            let texture = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                w as i32,
                h as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(pixels)),
            );
            // GLES 2 draws a texture whose sides are not powers of two only clamped.
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            Some(texture)
        });
        for texture in unwanted {
            // Safety: a texture of the current context that nothing draws from any more.
            unsafe { gl.delete_texture(texture) };
        }
    }

    /// Draws the frame `build` makes, `size` buffer pixels, putting glyphs into the atlas.
    pub fn draw(&mut self, gl: &glow::Context, size: (i32, i32), build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> scene::Frame) {
        let frame = build(&mut self.atlas, &mut GlTexture { gl, texture: self.texture });
        self.keep_pictures(gl, &frame);
        self.begin(gl, size, (size.0 as u32, size.1 as u32), Some(frame.clear));
        // Safety: the buffer, program and textures belong to the current context.
        unsafe {
            for pass in frame.passes() {
                let texture = match pass.texture {
                    Tex::Atlas => self.texture,
                    Tex::Picture(key) => match self.pictures.get(key) {
                        Some(texture) => *texture,
                        None => continue,
                    },
                };
                match pass.clip {
                    Some((x, y, w, h)) => {
                        gl.enable(glow::SCISSOR_TEST);
                        // GL counts the scissor's y up from the bottom.
                        gl.scissor(x, size.1 - y - h, w, h);
                    }
                    None => gl.disable(glow::SCISSOR_TEST),
                }
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                self.pass(gl, pass.vertices, pass.view, pass.smooth);
            }
            gl.disable(glow::SCISSOR_TEST);
        }
    }

    fn begin(&self, gl: &glow::Context, size: (i32, i32), logical: (u32, u32), clear: Option<[f32; 4]>) {
        // Safety: the buffer, program and texture belong to the current context.
        unsafe {
            gl.viewport(0, 0, size.0, size.1);
            if let Some([r, g, b, a]) = clear {
                gl.clear_color(r, g, b, a);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(Some(&self.screen), logical.0 as f32, logical.1 as f32);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            let stride = (FLOATS * 4) as i32;
            for (i, (n, offset)) in [(2, 0), (2, 2), (4, 4), (1, 8)].into_iter().enumerate() {
                gl.enable_vertex_attrib_array(i as u32);
                gl.vertex_attrib_pointer_f32(i as u32, n, glow::FLOAT, false, stride, offset * 4);
            }
        }
    }

    pub fn close_web(&mut self, gl: &glow::Context) {
        if let Some(texture) = self.web.take() {
            // Safety: no pass uses this texture after the sheet closes.
            unsafe { gl.delete_texture(texture) };
        }
    }

    /// Clip in buffer pixels and draw the document in logical coordinates.
    pub fn draw_web(&mut self, gl: &glow::Context, size: (i32, i32), logical: (u32, u32), sheet: &mut super::sheet::Sheet) -> Clip {
        let [left, y, width, height, top, bottom] = sheet.area.map(|v| v as f32);
        let sx = size.0 as f32 / logical.0.max(1) as f32;
        let sy = size.1 as f32 / logical.1.max(1) as f32;
        let clip = ((left * sx).round() as i32, size.1 - (bottom * sy).round() as i32, (width * sx).round() as i32, ((bottom - top) * sy).round() as i32);
        // Safety: the scissor applies only to this pass on the current context.
        unsafe {
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(clip.0, clip.1, clip.2, clip.3);
        }
        self.begin(gl, size, logical, Some([0.11, 0.13, 0.17, 1.]));
        let bar = super::sheet::BAR as f32;
        let mut vertices = Vec::new();
        let mut vertex = |x: f32, y: f32, u: f32, v: f32, mode: f32| vertices.extend([x, y, u, v, 0.9, 0.94, 1., 1., mode]);
        let mut line = |(x, y): (f32, f32), (a, b): (f32, f32)| {
            let length = (a - x).hypot(b - y);
            let (dx, dy) = ((b - y) / length, (x - a) / length);
            for (u, v, k) in [(x, y, 1.), (x, y, -1.), (a, b, 1.), (a, b, 1.), (x, y, -1.), (a, b, -1.)] {
                vertex(u + dx * k, v + dy * k, 0., 0., 0.);
            }
        };
        let c = bar * 0.5;
        let right = width - c;
        let grip = sheet.grip() as f32;
        let (speaks, picking) = (sheet.picking.speaks(), sheet.picking.on());
        if sheet.inline.is_some() && !picking {
            line((right - 7., c + 4.), (right + 7., c + 4.));
        } else {
            line((right - 6., c - 6.), (right + 6., c + 6.));
            line((right - 6., c + 6.), (right + 6., c - 6.));
        }
        if grip > 0. {
            let mid = width * 0.5;
            line((mid - 19., height - grip * 0.5), (mid + 19., height - grip * 0.5));
            if sheet.loaded && !sheet.loading && !speaks {
                line((mid - 19., c), (mid + 19., c));
            }
        }
        if sheet.inline.is_some() && !picking {
            let (corner, tip) = if sheet.expanded { (2., 8.) } else { (8., 2.) };
            for (dx, dy) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
                let (x, y) = (right - bar + dx * corner, c + dy * corner);
                line((x, y), (right - bar + dx * tip, y));
                line((x, y), (x, c + dy * tip));
            }
        }
        if sheet.picking.offered() && sheet.loaded && !sheet.picking.reviewing() {
            let x = right - bar * if picking { 1. } else { sheet.pick_slot() as f32 };
            for (dx, dy) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                line((x + dx * 3., c + dy * 3.), (x + dx * 8., c + dy * 8.));
            }
            if picking {
                line((x - 8., c + 11.), (x + 8., c + 11.));
            }
        }
        if (sheet.loading && !speaks) || !sheet.loaded {
            let y = if sheet.loaded { c } else { (height + bar) * 0.5 };
            let step = (sheet.started.elapsed().as_millis() / 500) % 3;
            for i in 0..3 {
                let x = width * 0.5 + (i as f32 - 1.) * 11.;
                let r = if i == step { 3. } else { 1.5 };
                for offset in [-1., 0., 1.] {
                    line((x - r, y + offset), (x + r, y + offset));
                }
            }
        }
        if sheet.live && !speaks {
            let point = |i: i32| {
                let t = i as f32 * std::f32::consts::PI / 16.;
                (c + t.cos() * 7., c + t.sin() * 7.)
            };
            for i in 0..28 {
                line(point(i), point(i + 1));
            }
            let (x, y) = point(28);
            line((x, y - 5.), (x, y + 1.));
            line((x + 1., y), (x - 5., y));
        }
        if sheet.frame.as_ref().is_some_and(|frame| frame.dimensions() != sheet.size) {
            sheet.frame = None;
        }
        if sheet.frame.is_some() {
            sheet.drawn = (width as f64, (height - bar - grip) as f64);
        }
        if sheet.loaded {
            let (w, h) = (sheet.drawn.0 as f32, sheet.drawn.1 as f32);
            let (u_max, v_max) = ((width / w.max(1.)).min(1.), ((height - bar - grip) / h.max(1.)).min(1.));
            for (u, v) in [(0., 0.), (1., 0.), (0., 1.), (1., 0.), (1., 1.), (0., 1.)] {
                let (u, v) = (u * u_max, v * v_max);
                vertex(w * u, bar + h * v, u, v, 2.);
            }
        }
        if let Some([x, y, w, h]) = sheet.picking.outline() {
            outline(&mut vertices, [x, y, w, h].map(|v| v as f32), (sheet.size.0 as f32, sheet.size.1 as f32), (bar, width, height - bar - grip));
        }
        // Safety: the texture is on the current context and the image supplies all its RGBA pixels.
        unsafe {
            if let Some(frame) = sheet.frame.take() {
                if self.web.is_none() {
                    self.web = gl.create_texture().ok();
                }
                let Some(texture) = self.web else {
                    gl.disable(glow::SCISSOR_TEST);
                    return clip;
                };
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA as i32,
                    frame.width() as i32,
                    frame.height() as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(frame.as_raw())),
                );
            }
            gl.bind_texture(glow::TEXTURE_2D, Some(self.web.unwrap_or(self.texture)));
            self.pass(gl, &vertices, (1., left, y), self.web.is_some());
            gl.disable(glow::SCISSOR_TEST);
        }
        clip
    }

    /// Draws a frame of words alone over what is there, inside `clip`.
    pub fn draw_over(&mut self, gl: &glow::Context, size: (i32, i32), clip: Clip, build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> scene::Frame) {
        let frame = build(&mut self.atlas, &mut GlTexture { gl, texture: self.texture });
        self.begin(gl, size, (size.0 as u32, size.1 as u32), None);
        // Safety: the buffer, program and texture belong to the current context.
        unsafe {
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(clip.0, clip.1, clip.2, clip.3);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            for pass in frame.passes() {
                self.pass(gl, pass.vertices, pass.view, pass.smooth);
            }
            gl.disable(glow::SCISSOR_TEST);
        }
    }

    /// # Safety
    /// The program, buffer and texture are bound on the current context.
    unsafe fn pass(&self, gl: &glow::Context, vertices: &[f32], view: (f32, f32, f32), smooth: bool) {
        // Safety: as the caller promises.
        unsafe {
            gl.uniform_3_f32(Some(&self.view), view.0, view.1, view.2);
            let filter = if smooth { glow::LINEAR } else { glow::NEAREST } as i32;
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, filter);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, filter);
            let bytes = std::slice::from_raw_parts(vertices.as_ptr() as *const u8, vertices.len() * 4);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            gl.draw_arrays(glow::TRIANGLES, 0, (vertices.len() / FLOATS) as i32);
        }
    }
}
