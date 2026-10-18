//! Drawing cells with Metal (docs/plan.md S3): the terminal's own font code (font.rs) on
//! macOS's fonts, glyphs packed into one RGBA atlas, cells as quads in one draw call on a
//! CAMetalLayer, redrawn as the window is resized or moved to a display of another scale.

use std::{cell::RefCell, collections::HashMap, ptr::NonNull, time::Instant};

use cosmic_text::CacheKey;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSResponder, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use objc2_metal::{
    MTLBlendFactor, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable, MTLLibrary,
    MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLRenderPipelineState, MTLResourceOptions, MTLSize, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

use crate::{
    font::{self, Face, Fonts},
    log,
};

const ATLAS: usize = 2048;
const FLOATS: usize = 9;

const SHADERS: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Vertex { packed_float2 pos; packed_float2 uv; packed_float4 color; float mode; };
struct Out { float4 position [[position]]; float2 uv; float4 color; float mode; };
vertex Out vs(const device Vertex* v [[buffer(0)]], constant float2& screen [[buffer(1)]], uint id [[vertex_id]]) {
    Vertex x = v[id];
    Out o;
    o.position = float4(x.pos[0] / screen.x * 2.0 - 1.0, 1.0 - x.pos[1] / screen.y * 2.0, 0.0, 1.0);
    o.uv = float2(x.uv);
    o.color = float4(x.color);
    o.mode = x.mode;
    return o;
}
fragment float4 fs(Out i [[stage_in]], texture2d<float> atlas [[texture(0)]]) {
    constexpr sampler s(filter::linear);
    if (i.mode < 0.5) return i.color;
    float4 t = atlas.sample(s, i.uv);
    if (i.mode < 1.5) return float4(i.color.rgb, i.color.a * t.a);
    return t;
}
"#;

const SAMPLE: &[&str] = &[
    "S3: Metal, the terminal's font.rs. Cmd+= / Cmd+- size, Cmd+Q quits.",
    "",
    "The quick brown fox jumps over the lazy dog 0123456789",
    "!@#$%^&*()[]{}<>|\\/~`'\";:,.?-_=+",
    "한글: 안녕하세요, 다람쥐 헌 쳇바퀴에 타고파 — 가나다라마바사",
    "日本語: いろはにほへと 漢字 カタカナ",
    "emoji: 😀 👍🏽 🇰🇷 ❤️ 🦀 ✨",
    "box: ┌──┬──┐ │▒▒│██│ └──┴──┘ ▏▎▍▌▋▊▉█",
    "bold and italic are not drawn here",
];

#[derive(Clone, Copy)]
struct Slot {
    uv: [f32; 4],
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    color: bool,
}

struct Gpu {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    atlas: Retained<ProtocolObject<dyn MTLTexture>>,
    slots: HashMap<CacheKey, Option<Slot>>,
    at: (usize, usize, usize),
}

impl Gpu {
    fn new() -> Self {
        let device = MTLCreateSystemDefaultDevice().expect("a Metal device");
        let queue = device.newCommandQueue().expect("a command queue");
        let library = device.newLibraryWithSource_options_error(&NSString::from_str(SHADERS), None).expect("the shaders compile");
        let descriptor = MTLRenderPipelineDescriptor::new();
        descriptor.setVertexFunction(library.newFunctionWithName(&NSString::from_str("vs")).as_deref());
        descriptor.setFragmentFunction(library.newFunctionWithName(&NSString::from_str("fs")).as_deref());
        // Safety: index 0 always exists.
        let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        color.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        color.setBlendingEnabled(true);
        color.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha);
        color.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        color.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        color.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        let pipeline = device.newRenderPipelineStateWithDescriptor_error(&descriptor).expect("the pipeline");
        // Safety: a plain 2D texture descriptor.
        let texture =
            unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::RGBA8Unorm, ATLAS, ATLAS, false) };
        let atlas = device.newTextureWithDescriptor(&texture).expect("the atlas");
        let clear = vec![0u8; ATLAS * ATLAS * 4];
        // Safety: the region is the whole texture and the bytes cover it.
        unsafe {
            atlas.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region(0, 0, ATLAS, ATLAS), 0, NonNull::new_unchecked(clear.as_ptr() as *mut _), ATLAS * 4);
        }
        Self { device, queue, pipeline, atlas, slots: HashMap::new(), at: (0, 0, 0) }
    }

    fn slot(&mut self, fonts: &mut Fonts, key: CacheKey) -> Option<Slot> {
        if let Some(slot) = self.slots.get(&key) {
            return *slot;
        }
        let image = fonts.image(key).filter(|i| i.placement.width > 0 && i.placement.height > 0);
        let slot = image.map(|image| {
            let (w, h) = (image.placement.width as usize, image.placement.height as usize);
            let (pixels, color) = font::rgba(image);
            let (mut x, mut y, mut row) = self.at;
            if x + w + 1 > ATLAS {
                (x, y, row) = (0, y + row + 1, 0);
            }
            // Safety: the rectangle lies inside the atlas and the bytes cover it.
            unsafe {
                self.atlas.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region(x, y, w, h), 0, NonNull::new_unchecked(pixels.as_ptr() as *mut _), w * 4);
            }
            let s = ATLAS as f32;
            let slot = Slot {
                uv: [x as f32 / s, y as f32 / s, (x + w) as f32 / s, (y + h) as f32 / s],
                left: image.placement.left,
                top: image.placement.top,
                width: w as i32,
                height: h as i32,
                color,
            };
            self.at = (x + w + 1, y, row.max(h));
            slot
        });
        self.slots.insert(key, slot);
        slot
    }
}

fn region(x: usize, y: usize, w: usize, h: usize) -> MTLRegion {
    MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } }
}

fn quad(v: &mut Vec<f32>, (x, y, w, h): (f32, f32, f32, f32), uv: [f32; 4], c: [f32; 4], mode: f32) {
    let corners = [(x, y, uv[0], uv[1]), (x + w, y, uv[2], uv[1]), (x, y + h, uv[0], uv[3]), (x + w, y + h, uv[2], uv[3])];
    for i in [0, 1, 2, 2, 1, 3] {
        let (px, py, u, t) = corners[i];
        v.extend_from_slice(&[px, py, u, t, c[0], c[1], c[2], c[3], mode]);
    }
}

struct State {
    gpu: Gpu,
    fonts: Fonts,
    points: f32,
    frames: u32,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements; the view does not implement Drop.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "SpikeMetalView"]
    #[ivars = RefCell<State>]
    struct View;

    unsafe impl NSObjectProtocol for View {}

    impl View {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method_id(makeBackingLayer))]
        fn make_backing_layer(&self) -> Retained<CAMetalLayer> {
            let layer = CAMetalLayer::new();
            layer.setDevice(Some(&self.ivars().borrow().gpu.device));
            layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            layer
        }

        #[unsafe(method(wantsUpdateLayer))]
        fn wants_update_layer(&self) -> bool {
            true
        }

        #[unsafe(method(updateLayer))]
        fn update_layer(&self) {
            self.render("update");
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // Safety: NSView's own setFrameSize:.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.render("resize");
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            let scale = self.window().map_or(1.0, |w| w.backingScaleFactor());
            log(format!("backing scale {scale}"));
            let points = self.ivars().borrow().points;
            self.set_points(points);
            self.render("scale");
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let bare = event.charactersIgnoringModifiers().map(|s| s.to_string()).unwrap_or_default();
            if !event.modifierFlags().contains(NSEventModifierFlags::Command) {
                return;
            }
            let points = self.ivars().borrow().points;
            match bare.as_str() {
                "q" => NSApplication::sharedApplication(self.mtm()).terminate(None),
                "=" | "+" => self.set_points(points + 1.0),
                "-" => self.set_points((points - 1.0).max(6.0)),
                _ => return,
            }
            self.render("size");
        }
    }
);

impl View {
    fn new(mtm: MainThreadMarker, frame: NSRect, gpu: Gpu, fonts: Fonts, points: f32) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(State { gpu, fonts, points, frames: 0 }));
        // Safety: NSView's designated initialiser.
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setWantsLayer(true);
        view
    }

    fn scale(&self) -> f64 {
        self.window().map_or(1.0, |w| w.backingScaleFactor())
    }

    /// The text size in points, set on the fonts in pixels at the backing scale.
    fn set_points(&self, points: f32) {
        let scale = self.scale() as f32;
        let mut state = self.ivars().borrow_mut();
        state.points = points;
        let started = Instant::now();
        state.fonts.set_size(points * scale);
        state.gpu.slots.clear();
        state.gpu.at = (0, 0, 0);
        log(format!(
            "size {points} pt at scale {scale}: cell {}×{} px ({:.1} ms)",
            state.fonts.cell_width,
            state.fonts.cell_height,
            started.elapsed().as_secs_f64() * 1000.0
        ));
    }

    /// The same frame drawn off screen into a PNG at `path`, to look at without a screenshot.
    fn snapshot(&self, path: &str) {
        let scale = self.scale();
        let bounds = self.bounds();
        let (w, h) = ((bounds.size.width * scale).round() as usize, (bounds.size.height * scale).round() as usize);
        let mut state = self.ivars().borrow_mut();
        let state = &mut *state;
        let v = vertices(state, scale as f32);
        // Safety: a plain 2D texture descriptor.
        let descriptor = unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::BGRA8Unorm, w, h, false) };
        descriptor.setUsage(MTLTextureUsage::RenderTarget);
        descriptor.setStorageMode(MTLStorageMode::Shared);
        let Some(target) = state.gpu.device.newTextureWithDescriptor(&descriptor) else { return };
        let Some(buffer) = encode(&state.gpu, &v, &target, (w as f64, h as f64)) else { return };
        buffer.commit();
        buffer.waitUntilCompleted();
        let mut pixels = vec![0u8; w * h * 4];
        // Safety: the bytes cover the whole texture, read after the GPU finished with it.
        unsafe { target.getBytes_bytesPerRow_fromRegion_mipmapLevel(NonNull::new_unchecked(pixels.as_mut_ptr() as *mut _), w * 4, region(0, 0, w, h), 0) };
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        let file = std::io::BufWriter::new(std::fs::File::create(path).expect("the PNG file"));
        let mut png = png::Encoder::new(file, w as u32, h as u32);
        png.set_color(png::ColorType::Rgba);
        png.write_header().and_then(|mut out| out.write_image_data(&pixels)).expect("the PNG written");
        log(format!("snapshot {w}×{h} in {path}"));
    }

    fn layer_of(&self) -> Option<Retained<CAMetalLayer>> {
        self.layer().and_then(|l| l.downcast::<CAMetalLayer>().ok())
    }

    fn render(&self, why: &str) {
        let Some(layer) = self.layer_of() else { return };
        let started = Instant::now();
        let scale = self.scale();
        let bounds = self.bounds();
        let (w, h) = ((bounds.size.width * scale).round(), (bounds.size.height * scale).round());
        if w < 1.0 || h < 1.0 {
            return;
        }
        layer.setContentsScale(scale);
        layer.setDrawableSize(objc2_core_foundation::CGSize::new(w, h));

        let mut state = self.ivars().borrow_mut();
        let state = &mut *state;
        let v = vertices(state, scale as f32);
        let Some(drawable) = layer.nextDrawable() else { return };
        let Some(buffer) = encode(&state.gpu, &v, &drawable.texture(), (w, h)) else { return };
        let drawable: Retained<ProtocolObject<dyn MTLDrawable>> = ProtocolObject::from_retained(drawable);
        buffer.presentDrawable(&drawable);
        buffer.commit();
        state.frames += 1;
        if state.frames <= 3 || why != "resize" || state.frames % 30 == 0 {
            log(format!("frame {} ({why}) {w}×{h} px, {} quads, {:.2} ms", state.frames, v.len() / FLOATS / 6, started.elapsed().as_secs_f64() * 1000.0));
        }
    }
}

/// The sample's cells as quads, at the backing `scale`.
fn vertices(state: &mut State, scale: f32) -> Vec<f32> {
    let (cw, ch) = (state.fonts.cell_width, state.fonts.cell_height);
    let mut v = Vec::with_capacity(4096 * FLOATS);
    let pad = 12.0 * scale;
    for (row, line) in SAMPLE.iter().enumerate() {
        let y = pad + row as f32 * ch;
        let mut col = 0usize;
        for cluster in clusters(line) {
            let width = unicode_width::UnicodeWidthStr::width(cluster.as_str()).max(1);
            let x = pad + col as f32 * cw;
            if row == 0 {
                quad(&mut v, (x, y, cw * width as f32, ch), [0.0; 4], [0.16, 0.18, 0.24, 1.0], 0.0);
            }
            let placed = state.fonts.shape(&cluster, Face { bold: false, italic: false }).to_vec();
            for p in placed {
                let Some(slot) = state.gpu.slot(&mut state.fonts, p.key) else { continue };
                let gx = x + (p.x + slot.left) as f32;
                let gy = y + (p.y - slot.top) as f32;
                let mode = if slot.color { 2.0 } else { 1.0 };
                quad(&mut v, (gx, gy, slot.width as f32, slot.height as f32), slot.uv, [0.85, 0.87, 0.9, 1.0], mode);
            }
            col += width;
        }
    }
    let cursor = (pad, pad + SAMPLE.len() as f32 * ch);
    quad(&mut v, (cursor.0, cursor.1, cw, ch), [0.0; 4], [0.95, 0.55, 0.3, 1.0], 0.0);

    v
}

/// The quads drawn into `target`, `size` pixels, ready to commit.
fn encode(gpu: &Gpu, v: &[f32], target: &ProtocolObject<dyn MTLTexture>, (w, h): (f64, f64)) -> Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>> {
    let pass = MTLRenderPassDescriptor::new();
    // Safety: index 0 always exists.
    let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
    color.setTexture(Some(target));
    color.setLoadAction(MTLLoadAction::Clear);
    color.setClearColor(MTLClearColor { red: 0.1, green: 0.11, blue: 0.14, alpha: 1.0 });
    color.setStoreAction(MTLStoreAction::Store);
    let buffer = gpu.queue.commandBuffer()?;
    let encoder = buffer.renderCommandEncoderWithDescriptor(&pass)?;
    encoder.setRenderPipelineState(&gpu.pipeline);
    let bytes = v.len() * 4;
    // Safety: the vertices are copied into a new buffer of their length.
    let vertices = unsafe {
        gpu.device.newBufferWithBytes_length_options(NonNull::new_unchecked(v.as_ptr() as *mut _), bytes.max(4), MTLResourceOptions::StorageModeShared)
    };
    let screen = [w as f32, h as f32];
    // Safety: buffer 0 is the vertices, 1 the screen size, texture 0 the atlas, as the shaders
    // take them; the vertex count matches the buffer.
    unsafe {
        encoder.setVertexBuffer_offset_atIndex(vertices.as_deref(), 0, 0);
        encoder.setVertexBytes_length_atIndex(NonNull::new_unchecked(screen.as_ptr() as *mut _), 8, 1);
        encoder.setFragmentTexture_atIndex(Some(&gpu.atlas), 0);
        encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, v.len() / FLOATS);
    }
    encoder.endEncoding();
    Some(buffer)
}

/// Each character with the marks and joiners after it, as a terminal puts one in a cell.
fn clusters(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut join = false;
    for c in line.chars() {
        let attach = join
            || unicode_width::UnicodeWidthChar::width(c) == Some(0)
            || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
            || (('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
                && out.last().is_some_and(|l| l.chars().count() == 1 && l.chars().all(|p| ('\u{1F1E6}'..='\u{1F1FF}').contains(&p))));
        join = c == '\u{200D}';
        match out.last_mut() {
            Some(last) if attach => last.push(c),
            _ => out.push(c.to_string()),
        }
    }
    out
}

pub fn main(points: f32) {
    let mtm = MainThreadMarker::new().expect("on the main thread");
    let started = Instant::now();
    let fonts = Fonts::new(None, points, 1.2);
    log(format!("fonts loaded in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0));
    let started = Instant::now();
    let gpu = Gpu::new();
    log(format!("Metal ready in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0));

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let frame = NSRect::new(NSPoint::new(240.0, 240.0), NSSize::new(860.0, 420.0));
    // Safety: a new window, kept alive by us.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // Safety: we keep the window alive ourselves.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("macos-spike: drawing"));
    let view = View::new(mtm, frame, gpu, fonts, points);
    window.setContentView(Some(&view));
    window.makeFirstResponder(Some(&view));
    view.set_points(points);
    if std::env::var_os("SPIKE_BEHIND").is_some() {
        window.orderBack(None);
    } else {
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
    view.render("first");
    if let Some(path) = std::env::var_os("SPIKE_PNG") {
        view.snapshot(&path.to_string_lossy());
        app.terminate(None);
    }
    app.run();
}
