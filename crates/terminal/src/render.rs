//! Drawing a screen with GLES on an EGL window surface: cell backgrounds and decorations as
//! flat quads, glyphs as quads from one RGBA atlas, all in one draw call.

use std::{collections::HashMap, ffi::c_void};

use cosmic_text::CacheKey;
use glow::HasContext;
use khronos_egl as egl;
use subline_terminal_proto::{CursorShape, Screen, flags};
use wayland_client::{Proxy, protocol::wl_surface::WlSurface};
use wayland_egl::WlEglSurface;

use crate::{
    font::{self, Face, Fonts},
    palette::{Palette, Rgb},
};

const ATLAS: i32 = 2048;
const FLOATS: usize = 9;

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

#[derive(Clone, Copy)]
struct Slot {
    uv: [f32; 4],
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    color: bool,
}

/// Glyph images packed in rows into one texture; a full atlas starts over.
struct Atlas {
    texture: glow::Texture,
    slots: HashMap<CacheKey, Option<Slot>>,
    x: i32,
    y: i32,
    row: i32,
}

impl Atlas {
    fn get(&mut self, gl: &glow::Context, fonts: &mut Fonts, key: CacheKey) -> Option<Slot> {
        if let Some(slot) = self.slots.get(&key) {
            return *slot;
        }
        let slot = fonts.image(key).filter(|i| i.placement.width > 0 && i.placement.height > 0).map(|image| {
            let (w, h) = (image.placement.width as i32, image.placement.height as i32);
            let (left, top) = (image.placement.left, image.placement.top);
            let (pixels, color) = font::rgba(image);
            (w, h, left, top, pixels, color)
        });
        let slot = slot.map(|(w, h, left, top, pixels, color)| {
            if self.x + w + 1 > ATLAS {
                self.x = 0;
                self.y += self.row + 1;
                self.row = 0;
            }
            if self.y + h + 1 > ATLAS {
                self.slots.clear();
                // Safety: the atlas texture is bound just below.
                unsafe {
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
                    clear_atlas(gl);
                }
                self.x = 0;
                self.y = 0;
                self.row = 0;
            }
            // Safety: the texture is bound to this context and the rectangle lies inside it.
            unsafe {
                gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, self.x, self.y, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&pixels)));
            }
            let s = ATLAS as f32;
            let slot =
                Slot { uv: [self.x as f32 / s, self.y as f32 / s, (self.x + w) as f32 / s, (self.y + h) as f32 / s], left, top, width: w, height: h, color };
            self.x += w + 1;
            self.row = self.row.max(h);
            slot
        });
        self.slots.insert(key, slot);
        slot
    }
}

/// The atlas, all transparent: a stretched glyph samples the gap around it, which must be empty
/// or it draws a box.
///
/// # Safety
/// The atlas texture is bound on the current context.
unsafe fn clear_atlas(gl: &glow::Context) {
    let zeros = vec![0u8; (ATLAS * ATLAS * 4) as usize];
    // Safety: as the caller promises.
    unsafe {
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, ATLAS, ATLAS, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&zeros)));
    }
}

pub struct Renderer {
    program: glow::Program,
    buffer: glow::Buffer,
    screen: glow::UniformLocation,
    view: glow::UniformLocation,
    atlas: Atlas,
    vertices: Vec<f32>,
}

/// Text on a patch of colour over the screen, buffer pixels.
pub struct Label {
    pub text: String,
    pub rect: (f32, f32, f32, f32),
    pub bg: Rgb,
    pub fg: Rgb,
    pub bold: bool,
    /// The patch's opacity.
    pub alpha: f32,
}

/// Where the grid starts and how big a cell is, in buffer pixels.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// Where the first cell's corner is.
    pub origin: (f32, f32),
    /// The margin kept clear around the rows.
    pub pad: f32,
    /// The title bar's height above it all, when the window draws one.
    pub top: f32,
    pub cell: (f32, f32),
    pub scale: f32,
    /// How far down the rows are drawn: part of a line scrolled, or pulled past an end.
    pub shift: f32,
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
            clear_atlas(gl);
            for (p, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, p, v as i32);
            }
            Ok(Self { program, buffer, screen, view, atlas: Atlas { texture, slots: HashMap::new(), x: 0, y: 0, row: 0 }, vertices: Vec::new() })
        }
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget_glyphs(&mut self, gl: &glow::Context) {
        self.atlas.slots.clear();
        (self.atlas.x, self.atlas.y, self.atlas.row) = (0, 0, 0);
        // Safety: the atlas texture belongs to the current context.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas.texture));
            clear_atlas(gl);
        }
    }

    fn quad(&mut self, (x, y, w, h): (f32, f32, f32, f32), uv: [f32; 4], color: [f32; 4], mode: f32) {
        let [u0, v0, u1, v1] = uv;
        for (px, py, u, v) in [(x, y, u0, v0), (x + w, y, u1, v0), (x, y + h, u0, v1), (x + w, y, u1, v0), (x + w, y + h, u1, v1), (x, y + h, u0, v1)] {
            self.vertices.extend_from_slice(&[px, py, u, v, color[0], color[1], color[2], color[3], mode]);
        }
    }

    fn tri(&mut self, points: [(f32, f32); 3], c: Rgb) {
        for (px, py) in points {
            self.vertices.extend_from_slice(&[px, py, 0.0, 0.0, c[0], c[1], c[2], 1.0, 0.0]);
        }
    }

    fn rect(&mut self, r: (f32, f32, f32, f32), c: Rgb) {
        self.quad(r, [0.0; 4], [c[0], c[1], c[2], 1.0], 0.0);
    }

    fn glyphs(&mut self, gl: &glow::Context, fonts: &mut Fonts, text: &str, face: Face, at: (f32, f32), color: Rgb) {
        let placed = fonts.shape(text, face).to_vec();
        for p in placed {
            let Some(slot) = self.atlas.get(gl, fonts, p.key) else {
                continue;
            };
            let x = at.0 + (p.x + slot.left) as f32;
            let y = at.1 + (p.y - slot.top) as f32;
            let mode = if slot.color { 2.0 } else { 1.0 };
            self.quad((x, y, slot.width as f32, slot.height as f32), slot.uv, [color[0], color[1], color[2], 1.0], mode);
        }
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
        self.vertices.clear();
        let (cw, ch) = layout.cell;
        if let Some(screen) = screen {
            let cols = screen.cols as usize;
            // Backgrounds first: a wide glyph reaches over the next cell, whose background would
            // cover its right half.
            for (front, (i, cell)) in [false, true].into_iter().flat_map(|front| screen.cells.iter().enumerate().map(move |c| (front, c))) {
                let (col, row) = ((i % cols.max(1)) as f32, (i / cols.max(1)) as f32);
                let (x, y) = (layout.origin.0 + col * cw, layout.origin.1 + (row - screen.above as f32) * ch + layout.shift);
                // Long lines shown whole run far past the window.
                if view.0 == 1.0 && (x + 2.0 * cw < 0.0 || x > size.0 as f32) {
                    continue;
                }
                let bold = cell.flags & flags::BOLD != 0;
                let mut fg = if bold { palette.bold(cell.fg) } else { palette.rgb(cell.fg) };
                let mut bg = palette.rgb(cell.bg);
                if cell.flags & flags::INVERSE != 0 {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if cell.flags & flags::DIM != 0 {
                    fg = fg.map(|v| v * 0.66);
                }
                let at = (i / cols.max(1), i % cols.max(1));
                if selected.is_some_and(|(a, b)| a <= at && at <= b) {
                    fg = palette.background;
                    bg = palette.selection;
                } else if let Some(&(.., shown)) = found.iter().find(|(r, a, b, _)| *r == at.0 && *a <= at.1 && at.1 <= *b) {
                    fg = palette.background;
                    bg = if shown { palette.cursor } else { palette.rgb(subline_terminal_proto::Color::Indexed(3)) };
                }
                let width = if cell.flags & flags::WIDE != 0 { 2.0 } else { 1.0 };
                let cursor_here = screen.cursor.visible && cursor_on && screen.cursor.row as usize * cols + screen.cursor.col as usize == i;
                let block = cursor_here && screen.cursor.shape == CursorShape::Block && focused && preedit.is_empty();
                if block {
                    bg = palette.cursor;
                    fg = palette.background;
                }
                if !front {
                    if bg != palette.background {
                        self.rect((x, y, cw * width, ch), bg);
                    }
                    continue;
                }
                if cursor_here && !block {
                    let t = layout.scale.max(1.0) * 2.0;
                    match screen.cursor.shape {
                        CursorShape::Beam => self.rect((x, y, t, ch), palette.cursor),
                        CursorShape::Underline => self.rect((x, y + ch - t, cw, t), palette.cursor),
                        CursorShape::Block => {
                            for r in [(x, y, cw, t / 2.0), (x, y + ch - t / 2.0, cw, t / 2.0), (x, y, t / 2.0, ch), (x + cw - t / 2.0, y, t / 2.0, ch)] {
                                self.rect(r, palette.cursor);
                            }
                        }
                    }
                }
                if cell.flags & (flags::WIDE_SPACER | flags::HIDDEN) != 0 || (cell.c == ' ' && cell.extra.is_none()) {
                    continue;
                }
                if cell.extra.is_none()
                    && let Some(shapes) = crate::boxes::shapes(cell.c, (x, y, cw * width, ch))
                {
                    for s in shapes {
                        match s {
                            crate::boxes::Shape::Rect(x, y, w, h, a) => self.quad((x, y, w, h), [0.0; 4], [fg[0], fg[1], fg[2], a], 0.0),
                            crate::boxes::Shape::Tri(p) => self.tri(p, fg),
                        }
                    }
                    continue;
                }
                let mut text = String::from(cell.c);
                if let Some(extra) = &cell.extra {
                    text.push_str(extra);
                }
                let face = Face { bold, italic: cell.flags & flags::ITALIC != 0 };
                self.glyphs(gl, fonts, &text, face, (x, y), fg);
                let line = layout.scale.max(1.0).round();
                let under = cell.underline.map_or(fg, |c| palette.rgb(c));
                if cell.flags & (flags::UNDERLINE | flags::DOUBLE_UNDERLINE | flags::UNDERCURL) != 0 {
                    self.rect((x, y + ch - 2.0 * line, cw * width, line), under);
                }
                if cell.flags & flags::DOUBLE_UNDERLINE != 0 {
                    self.rect((x, y + ch - 4.0 * line, cw * width, line), under);
                }
                if cell.flags & flags::STRIKEOUT != 0 {
                    self.rect((x, y + (ch / 2.0).round(), cw * width, line), fg);
                }
            }
        }
        if let Some(screen) = screen.filter(|_| !preedit.is_empty()) {
            let mut x = layout.origin.0 + screen.cursor.col as f32 * cw;
            let y = layout.origin.1 + (screen.cursor.row as f32 - screen.above as f32) * ch + layout.shift;
            let line = layout.scale.max(1.0).round();
            for c in preedit.chars() {
                let width = unicode_width::UnicodeWidthChar::width(c).unwrap_or(1).max(1) as f32;
                self.rect((x, y, cw * width, ch), palette.background);
                self.glyphs(gl, fonts, &c.to_string(), Face { bold: false, italic: false }, (x, y), palette.foreground);
                self.rect((x, y + ch - 2.0 * line, cw * width, line), palette.cursor);
                x += cw * width;
            }
        }
        let bg = palette.background;
        // Safety: the buffer, program and texture belong to the current context.
        unsafe {
            gl.viewport(0, 0, size.0, size.1);
            // Wayland takes the buffer's colours premultiplied by its alpha.
            let a = palette.opacity;
            gl.clear_color(bg[0] * a, bg[1] * a, bg[2] * a, a);
            gl.clear(glow::COLOR_BUFFER_BIT);
            let pad = layout.pad as i32;
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(pad, pad, (size.0 - 2 * pad).max(0), (size.1 - 2 * pad - layout.top as i32).max(0));
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(Some(&self.screen), size.0 as f32, size.1 as f32);
            gl.uniform_3_f32(Some(&self.view), view.0, view.1, view.2);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas.texture));
            // Glyphs stretched while a pinch goes on are smoothed; drawn at their size, sharp.
            let filter = if view.0 != 1.0 { glow::LINEAR } else { glow::NEAREST } as i32;
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, filter);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, filter);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            let bytes = std::slice::from_raw_parts(self.vertices.as_ptr() as *const u8, self.vertices.len() * 4);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            let stride = (FLOATS * 4) as i32;
            for (i, (n, offset)) in [(2, 0), (2, 2), (4, 4), (1, 8)].into_iter().enumerate() {
                gl.enable_vertex_attrib_array(i as u32);
                gl.vertex_attrib_pointer_f32(i as u32, n, glow::FLOAT, false, stride, offset * 4);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, (self.vertices.len() / FLOATS) as i32);
            gl.disable(glow::SCISSOR_TEST);
        }
        if !labels.is_empty() {
            self.labels(gl, fonts, labels);
        }
    }

    /// Drawn over the screen as it is, not zoomed with it.
    fn labels(&mut self, gl: &glow::Context, fonts: &mut Fonts, labels: &[Label]) {
        self.vertices.clear();
        let zoomed = std::mem::replace(&mut fonts.draw, fonts.size);
        for label in labels {
            let (x, y, w, h) = label.rect;
            self.quad(label.rect, [0.0; 4], [label.bg[0], label.bg[1], label.bg[2], label.alpha], 0.0);
            let text_w = unicode_width::UnicodeWidthStr::width(label.text.as_str()) as f32 * fonts.cell_width;
            let at = (x + ((w - text_w) / 2.0).max(0.0), y + (h - fonts.cell_height) / 2.0);
            let mut col = 0.0;
            for c in label.text.chars() {
                let cx = at.0 + col * fonts.cell_width;
                if cx + fonts.cell_width > x + w {
                    break;
                }
                self.glyphs(gl, fonts, &c.to_string(), Face { bold: label.bold, italic: false }, (cx, at.1), label.fg);
                col += unicode_width::UnicodeWidthChar::width(c).unwrap_or(1) as f32;
            }
        }
        fonts.draw = zoomed;
        // Safety: the same context, program and buffer as the frame just drawn.
        unsafe {
            gl.uniform_3_f32(Some(&self.view), 1.0, 0.0, 0.0);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            let bytes = std::slice::from_raw_parts(self.vertices.as_ptr() as *const u8, self.vertices.len() * 4);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            gl.draw_arrays(glow::TRIANGLES, 0, (self.vertices.len() / FLOATS) as i32);
        }
    }
}
