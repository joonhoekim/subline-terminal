//! Drawing a frame (scene.rs) with Metal on the view's CAMetalLayer: each pane through its view
//! and clipped to its rectangle (the cells' backgrounds, its pictures each from a texture of
//! its own, then the rest), then the labels over them, each in one draw call. A frame's vertices
//! are in one buffer, which is used again once the GPU has done with the frame.

use std::{
    collections::HashMap,
    ptr::NonNull,
    sync::{Arc, Mutex},
};

use block2::RcBlock;
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable,
    MTLLibrary, MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder, MTLRenderPassDescriptor,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResourceOptions, MTLScissorRect, MTLSize, MTLStorageMode, MTLStoreAction, MTLTexture,
    MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use subline_terminal_core::{
    picture,
    scene::{self, ATLAS, Atlas, FLOATS, Frame},
};

const SHADERS: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Vertex { packed_float2 pos; packed_float2 uv; packed_float4 color; float mode; };
struct Out { float4 position [[position]]; float2 uv; float4 color; float mode; };
struct Uniforms { float2 screen; float3 view; float smooth; };
vertex Out vs(const device Vertex* v [[buffer(0)]], constant Uniforms& u [[buffer(1)]], uint id [[vertex_id]]) {
    Vertex x = v[id];
    float2 p = float2(x.pos) * u.view.x + u.view.yz;
    Out o;
    o.position = float4(p.x / u.screen.x * 2.0 - 1.0, 1.0 - p.y / u.screen.y * 2.0, 0.0, 1.0);
    o.uv = float2(x.uv);
    o.color = float4(x.color);
    o.mode = x.mode;
    return o;
}
fragment float4 fs(Out i [[stage_in]], texture2d<float> atlas [[texture(0)]], constant Uniforms& u [[buffer(1)]]) {
    constexpr sampler smooth(filter::linear);
    constexpr sampler sharp(filter::nearest);
    if (i.mode < 0.5) return i.color;
    float4 t = u.smooth > 0.5 ? atlas.sample(smooth, i.uv) : atlas.sample(sharp, i.uv);
    if (i.mode < 1.5) return float4(i.color.rgb, i.color.a * t.a);
    return t;
}
"#;

/// The shaders' uniforms, laid out as Metal's `Uniforms`: a float3 takes 16 bytes, aligned to
/// 16, and the whole is a multiple of 16.
#[repr(C)]
struct Uniforms {
    screen: [f32; 2],
    _after_screen: [f32; 2],
    view: [f32; 4],
    smooth: f32,
    _after_smooth: [f32; 3],
}

type Texture = Retained<ProtocolObject<dyn MTLTexture>>;

/// The atlas texture.
struct MetalTexture<'a>(&'a ProtocolObject<dyn MTLTexture>);

fn region(x: usize, y: usize, w: usize, h: usize) -> MTLRegion {
    MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } }
}

impl scene::Texture for MetalTexture<'_> {
    fn upload(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]) {
        // Safety: the rectangle lies inside the atlas and the bytes cover it, w × 4 to a row.
        unsafe {
            self.0.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                region(x as usize, y as usize, w as usize, h as usize),
                0,
                NonNull::new_unchecked(pixels.as_ptr() as *mut _),
                w as usize * 4,
            );
        }
    }

    fn clear(&mut self) {
        let zeros = vec![0u8; (ATLAS * ATLAS * 4) as usize];
        // Safety: the whole texture, the bytes covering it.
        unsafe {
            self.0.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                region(0, 0, ATLAS as usize, ATLAS as usize),
                0,
                NonNull::new_unchecked(zeros.as_ptr() as *mut _),
                ATLAS as usize * 4,
            );
        }
    }
}

pub struct Renderer {
    pub device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    texture: Texture,
    atlas: Atlas,
    /// A texture for each picture held, by pane and id, of the version it was made from.
    pictures: HashMap<(u32, u32), (u32, Texture)>,
    spare: Arc<Spare>,
}

type Buffer = Retained<ProtocolObject<dyn MTLBuffer>>;

/// Vertex buffers no frame on the GPU reads any more, given back from Metal's own thread.
#[derive(Default)]
struct Spare(Mutex<Vec<Buffer>>);

// Safety: a Metal buffer may be kept and released on any thread; here it only waits to be taken.
unsafe impl Send for Spare {}
unsafe impl Sync for Spare {}

/// How many buffers wait to be used again: a frame drawn, one shown and one to spare.
const SPARE: usize = 3;

/// A frame's vertices, pass after pass in one buffer.
struct Vertices {
    buffer: Buffer,
    /// Bytes written.
    used: usize,
}

/// The longest side of a texture on every GPU macOS 13 runs on.
const MAX_TEXTURE: u32 = 16384;

impl Renderer {
    pub fn new() -> Result<Self, String> {
        let device = MTLCreateSystemDefaultDevice().ok_or("no Metal device")?;
        let queue = device.newCommandQueue().ok_or("no command queue")?;
        let library = device.newLibraryWithSource_options_error(&NSString::from_str(SHADERS), None).map_err(|e| e.to_string())?;
        let descriptor = MTLRenderPipelineDescriptor::new();
        descriptor.setVertexFunction(library.newFunctionWithName(&NSString::from_str("vs")).as_deref());
        descriptor.setFragmentFunction(library.newFunctionWithName(&NSString::from_str("fs")).as_deref());
        // Safety: colour attachment 0 always exists.
        let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        color.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        color.setBlendingEnabled(true);
        color.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha);
        color.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        color.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        color.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        let pipeline = device.newRenderPipelineStateWithDescriptor_error(&descriptor).map_err(|e| e.to_string())?;
        // Safety: a plain 2D texture's descriptor.
        let described = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::RGBA8Unorm, ATLAS as usize, ATLAS as usize, false)
        };
        let texture = device.newTextureWithDescriptor(&described).ok_or("no atlas texture")?;
        scene::Texture::clear(&mut MetalTexture(&texture));
        Ok(Self { device, queue, pipeline, texture, atlas: Atlas::default(), pictures: HashMap::new(), spare: Arc::default() })
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget_glyphs(&mut self) {
        self.atlas.forget(&mut MetalTexture(&self.texture));
    }

    /// The pictures there are textures of: id and version.
    pub fn pictures(&self) -> Vec<(u32, u32)> {
        let mut pictures: Vec<_> = self.pictures.iter().map(|((_, id), (version, _))| (*id, *version)).collect();
        pictures.sort_unstable();
        pictures
    }

    /// A texture for each of the frame's pictures, new ones and new versions made (smaller when
    /// no texture is so big), those of pictures gone dropped.
    fn keep_pictures(&mut self, panes: &[scene::PaneFrame]) {
        let pictures = || panes.iter().flat_map(|pane| pane.pictures.iter().map(move |p| ((pane.id, p.id), p)));
        self.pictures.retain(|key, _| pictures().any(|(k, _)| k == *key));
        for (key, p) in pictures() {
            if self.pictures.get(&key).is_some_and(|(version, _)| *version == p.version) {
                continue;
            }
            let small = picture::fitted(&p.rgba, p.width, p.height, MAX_TEXTURE);
            let (pixels, w, h) = small.as_ref().map_or((p.rgba.as_slice(), p.width, p.height), |(pixels, w, h)| (pixels.as_slice(), *w, *h));
            let (w, h) = (w as usize, h as usize);
            if w == 0 || h == 0 || pixels.len() < w * h * 4 {
                continue;
            }
            // Safety: a plain 2D texture's descriptor.
            let described = unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::RGBA8Unorm, w, h, false) };
            let Some(texture) = self.device.newTextureWithDescriptor(&described) else { continue };
            // Safety: the whole texture, the bytes covering it, w × 4 to a row.
            unsafe {
                texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region(0, 0, w, h), 0, NonNull::new_unchecked(pixels.as_ptr() as *mut _), w * 4);
            }
            self.pictures.insert(key, (p.version, texture));
        }
    }

    /// Draws the frame `build` makes onto the layer's next drawable, `size` pixels.
    pub fn draw(&mut self, layer: &CAMetalLayer, size: (i32, i32), build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> Frame) {
        let frame = build(&mut self.atlas, &mut MetalTexture(&self.texture));
        self.keep_pictures(&frame.panes);
        let Some(drawable) = layer.nextDrawable() else { return };
        let pass = MTLRenderPassDescriptor::new();
        // Safety: colour attachment 0 always exists.
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(&drawable.texture()));
        color.setLoadAction(MTLLoadAction::Clear);
        let [r, g, b, a] = frame.clear.map(f64::from);
        color.setClearColor(MTLClearColor { red: r, green: g, blue: b, alpha: a });
        color.setStoreAction(MTLStoreAction::Store);
        let Some(buffer) = self.queue.commandBuffer() else { return };
        let Some(encoder) = buffer.renderCommandEncoderWithDescriptor(&pass) else { return };
        self.encode(&buffer, &encoder, &frame, size);
        let drawable: Retained<ProtocolObject<dyn MTLDrawable>> = ProtocolObject::from_retained(drawable);
        buffer.presentDrawable(&drawable);
        buffer.commit();
    }

    /// The frame `build` makes, drawn off screen: RGBA rows, `size` pixels.
    pub fn snapshot(&mut self, size: (i32, i32), build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> Frame) -> Option<Vec<u8>> {
        let frame = build(&mut self.atlas, &mut MetalTexture(&self.texture));
        self.keep_pictures(&frame.panes);
        let (w, h) = (size.0.max(1) as usize, size.1.max(1) as usize);
        // Safety: a plain 2D texture's descriptor.
        let described = unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::BGRA8Unorm, w, h, false) };
        described.setUsage(MTLTextureUsage::RenderTarget);
        described.setStorageMode(MTLStorageMode::Shared);
        let target = self.device.newTextureWithDescriptor(&described)?;
        let pass = MTLRenderPassDescriptor::new();
        // Safety: colour attachment 0 always exists.
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(&target));
        color.setLoadAction(MTLLoadAction::Clear);
        let [r, g, b, a] = frame.clear.map(f64::from);
        color.setClearColor(MTLClearColor { red: r, green: g, blue: b, alpha: a });
        color.setStoreAction(MTLStoreAction::Store);
        let buffer = self.queue.commandBuffer()?;
        let encoder = buffer.renderCommandEncoderWithDescriptor(&pass)?;
        self.encode(&buffer, &encoder, &frame, size);
        buffer.commit();
        buffer.waitUntilCompleted();
        let mut pixels = vec![0u8; w * h * 4];
        // Safety: the bytes cover the whole texture, read once the GPU is done with it.
        unsafe { target.getBytes_bytesPerRow_fromRegion_mipmapLevel(NonNull::new_unchecked(pixels.as_mut_ptr() as *mut _), w * 4, region(0, 0, w, h), 0) };
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        Some(pixels)
    }

    /// Each pane clipped to its rectangle, then the labels over the whole target, `size` pixels.
    fn encode(&self, command: &ProtocolObject<dyn MTLCommandBuffer>, encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, frame: &Frame, size: (i32, i32)) {
        let floats =
            frame.labels.len() + frame.panes.iter().map(|p| p.vertices.len() + p.pictures.iter().map(|d| d.vertices.len()).sum::<usize>()).sum::<usize>();
        let Some(mut vertices) = self.vertices(floats * size_of::<f32>()) else {
            encoder.endEncoding();
            return;
        };
        encoder.setRenderPipelineState(&self.pipeline);
        // Safety: texture 0 is the atlas the fragment shader samples.
        unsafe { encoder.setFragmentTexture_atIndex(Some(&self.texture), 0) };
        let (w, h) = (size.0.max(1), size.1.max(1));
        for pane in &frame.panes {
            // Metal takes no scissor reaching past the target.
            let (x, y) = (pane.clip.0.clamp(0, w - 1), pane.clip.1.clamp(0, h - 1));
            let (cw, ch) = ((pane.clip.0 + pane.clip.2).min(w) - x, (pane.clip.1 + pane.clip.3).min(h) - y);
            encoder.setScissorRect(MTLScissorRect { x: x as usize, y: y as usize, width: cw.max(1) as usize, height: ch.max(1) as usize });
            let (under, over) = pane.vertices.split_at(pane.under.min(pane.vertices.len()));
            vertices.pass(encoder, under, size, pane.view, pane.smooth);
            // A picture is stretched to its cells: always smoothed.
            for p in pane.pictures.iter().filter(|p| !p.vertices.is_empty()) {
                if let Some((_, texture)) = self.pictures.get(&(pane.id, p.id)) {
                    // Safety: texture 0 is what the fragment shader samples.
                    unsafe { encoder.setFragmentTexture_atIndex(Some(texture), 0) };
                    vertices.pass(encoder, &p.vertices, size, pane.view, true);
                }
            }
            // Safety: as above, the atlas again.
            unsafe { encoder.setFragmentTexture_atIndex(Some(&self.texture), 0) };
            vertices.pass(encoder, over, size, pane.view, pane.smooth);
        }
        encoder.setScissorRect(MTLScissorRect { x: 0, y: 0, width: w as usize, height: h as usize });
        vertices.pass(encoder, &frame.labels, size, (1.0, 0.0, 0.0), false);
        encoder.endEncoding();

        let (spare, buffer) = (self.spare.clone(), vertices.buffer);
        let done = RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            let mut spare = spare.0.lock().unwrap_or_else(|e| e.into_inner());
            if spare.len() < SPARE {
                spare.push(buffer.clone());
            }
        });
        // Safety: the block is copied by Metal and called once, when the GPU has drawn the frame.
        unsafe { command.addCompletedHandler(RcBlock::as_ptr(&done)) };
    }

    /// A buffer of `bytes` or more for a frame's vertices: a spare one that is long enough, or a
    /// new one with room to grow into.
    fn vertices(&self, bytes: usize) -> Option<Vertices> {
        let spare = {
            let mut spare = self.spare.0.lock().unwrap_or_else(|e| e.into_inner());
            spare.iter().position(|b| b.length() >= bytes).map(|i| spare.swap_remove(i)).or_else(|| {
                // Too short for this frame: it would never be taken again.
                spare.pop();
                None
            })
        };
        let buffer = match spare {
            Some(buffer) => buffer,
            None => self.device.newBufferWithLength_options(bytes.max(1 << 16).next_power_of_two(), MTLResourceOptions::StorageModeShared)?,
        };
        Some(Vertices { buffer, used: 0 })
    }
}

impl Vertices {
    /// Draws `vertices` from where they are copied to in the buffer.
    fn pass(&mut self, encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, vertices: &[f32], size: (i32, i32), view: (f32, f32, f32), smooth: bool) {
        let bytes = size_of_val(vertices);
        if bytes == 0 || self.used + bytes > self.buffer.length() {
            return;
        }
        let uniforms = Uniforms {
            screen: [size.0 as f32, size.1 as f32],
            _after_screen: [0.0; 2],
            view: [view.0, view.1, view.2, 0.0],
            smooth: if smooth { 1.0 } else { 0.0 },
            _after_smooth: [0.0; 3],
        };
        // Safety: the buffer has `bytes` free past `used`, and no frame on the GPU reads it. Buffer
        // 0 is the vertices and 1 the uniforms, as the shaders take them; the count matches what
        // was copied.
        unsafe {
            std::ptr::copy_nonoverlapping(vertices.as_ptr().cast::<u8>(), self.buffer.contents().as_ptr().cast::<u8>().add(self.used), bytes);
            encoder.setVertexBuffer_offset_atIndex(Some(&self.buffer), self.used, 0);
            let uniforms = NonNull::new_unchecked(&uniforms as *const Uniforms as *mut _);
            encoder.setVertexBytes_length_atIndex(uniforms, size_of::<Uniforms>(), 1);
            encoder.setFragmentBytes_length_atIndex(uniforms, size_of::<Uniforms>(), 1);
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, vertices.len() / FLOATS);
        }
        self.used += bytes;
    }
}
