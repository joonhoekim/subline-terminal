//! Drawing a frame (scene.rs) with GLES on an EGL window surface, in one draw call for the
//! screen and one for the labels over it.

use std::ffi::c_void;

use glow::HasContext;
use khronos_egl as egl;
use subline_terminal_proto::Screen;
use wayland_client::{Proxy, protocol::wl_surface::WlSurface};
use wayland_egl::WlEglSurface;

pub use crate::scene::{Label, Layout};
use crate::{
    font::Fonts,
    palette::Palette,
    scene::{self, ATLAS, Atlas, Content, FLOATS},
};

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
            Ok(Self { program, buffer, screen, view, texture, atlas: Atlas::default() })
        }
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget_glyphs(&mut self, gl: &glow::Context) {
        self.atlas.forget(&mut GlTexture { gl, texture: self.texture });
    }

    pub fn draw(
        &mut self,
        gl: &glow::Context,
        fonts: &mut Fonts,
        palette: &Palette,
        screen: Option<&Screen>,
        size: (i32, i32),
        layout: Layout,
        focused: bool,
        cursor_on: bool,
        preedit: &str,
        selected: Option<((usize, usize), (usize, usize))>,
        found: &[(usize, usize, usize, bool)],
        view: (f32, f32, f32),
        labels: &[Label],
    ) {
        let content = Content { screen, size, layout, focused, cursor_on, preedit, selected, found, view, labels };
        let frame = scene::build(&mut self.atlas, &mut GlTexture { gl, texture: self.texture }, fonts, palette, &content);
        // Safety: the buffer, program and texture belong to the current context.
        unsafe {
            gl.viewport(0, 0, size.0, size.1);
            let [r, g, b, a] = frame.clear;
            gl.clear_color(r, g, b, a);
            gl.clear(glow::COLOR_BUFFER_BIT);
            // GL counts the scissor's y up from the bottom.
            let (x, y, w, h) = frame.clip;
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(x, size.1 - y - h, w, h);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(Some(&self.screen), size.0 as f32, size.1 as f32);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            let stride = (FLOATS * 4) as i32;
            for (i, (n, offset)) in [(2, 0), (2, 2), (4, 4), (1, 8)].into_iter().enumerate() {
                gl.enable_vertex_attrib_array(i as u32);
                gl.vertex_attrib_pointer_f32(i as u32, n, glow::FLOAT, false, stride, offset * 4);
            }
            self.pass(gl, &frame.screen, frame.view, frame.smooth);
            gl.disable(glow::SCISSOR_TEST);
            if !frame.labels.is_empty() {
                self.pass(gl, &frame.labels, (1.0, 0.0, 0.0), false);
            }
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
