//! Drawing a frame (scene.rs) with Metal on the view's CAMetalLayer: the screen through the view
//! and clipped to the margin, then the labels over it, each in one draw call.

use std::ptr::NonNull;

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable, MTLLibrary,
    MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLRenderPipelineState, MTLResourceOptions, MTLScissorRect, MTLSize, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

use crate::scene::{self, ATLAS, Atlas, FLOATS, Frame};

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
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    atlas: Atlas,
}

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
        Ok(Self { device, queue, pipeline, texture, atlas: Atlas::default() })
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget_glyphs(&mut self) {
        self.atlas.forget(&mut MetalTexture(&self.texture));
    }

    /// Draws the frame `build` makes onto the layer's next drawable, `size` pixels.
    pub fn draw(&mut self, layer: &CAMetalLayer, size: (i32, i32), build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> Frame) {
        let frame = build(&mut self.atlas, &mut MetalTexture(&self.texture));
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
        encoder.setRenderPipelineState(&self.pipeline);
        // Safety: texture 0 is the atlas the fragment shader samples.
        unsafe { encoder.setFragmentTexture_atIndex(Some(&self.texture), 0) };
        let (x, y, w, h) = frame.clip;
        let clip = MTLScissorRect { x: x.max(0) as usize, y: y.max(0) as usize, width: w.max(1) as usize, height: h.max(1) as usize };
        encoder.setScissorRect(clip);
        self.pass(&encoder, &frame.screen, size, frame.view, frame.smooth);
        encoder.setScissorRect(MTLScissorRect { x: 0, y: 0, width: size.0.max(1) as usize, height: size.1.max(1) as usize });
        self.pass(&encoder, &frame.labels, size, (1.0, 0.0, 0.0), false);
        encoder.endEncoding();
        let drawable: Retained<ProtocolObject<dyn MTLDrawable>> = ProtocolObject::from_retained(drawable);
        buffer.presentDrawable(&drawable);
        buffer.commit();
    }

    /// The frame `build` makes, drawn off screen: RGBA rows, `size` pixels.
    pub fn snapshot(&mut self, size: (i32, i32), build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> Frame) -> Option<Vec<u8>> {
        let frame = build(&mut self.atlas, &mut MetalTexture(&self.texture));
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
        encoder.setRenderPipelineState(&self.pipeline);
        // Safety: texture 0 is the atlas the fragment shader samples.
        unsafe { encoder.setFragmentTexture_atIndex(Some(&self.texture), 0) };
        let (x, y, cw, ch) = frame.clip;
        encoder.setScissorRect(MTLScissorRect { x: x.max(0) as usize, y: y.max(0) as usize, width: cw.max(1) as usize, height: ch.max(1) as usize });
        self.pass(&encoder, &frame.screen, size, frame.view, frame.smooth);
        encoder.setScissorRect(MTLScissorRect { x: 0, y: 0, width: w, height: h });
        self.pass(&encoder, &frame.labels, size, (1.0, 0.0, 0.0), false);
        encoder.endEncoding();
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

    fn pass(&self, encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, vertices: &[f32], size: (i32, i32), view: (f32, f32, f32), smooth: bool) {
        if vertices.is_empty() {
            return;
        }
        let uniforms = Uniforms {
            screen: [size.0 as f32, size.1 as f32],
            _after_screen: [0.0; 2],
            view: [view.0, view.1, view.2, 0.0],
            smooth: if smooth { 1.0 } else { 0.0 },
            _after_smooth: [0.0; 3],
        };
        // Safety: the vertices are copied into a buffer of their length.
        let Some(buffer) = (unsafe {
            self.device.newBufferWithBytes_length_options(
                NonNull::new_unchecked(vertices.as_ptr() as *mut _),
                vertices.len() * 4,
                MTLResourceOptions::StorageModeShared,
            )
        }) else {
            return;
        };
        // Safety: buffer 0 is the vertices and 1 the uniforms, as the shaders take them; the count
        // matches the buffer.
        unsafe {
            encoder.setVertexBuffer_offset_atIndex(Some(&buffer), 0, 0);
            let bytes = NonNull::new_unchecked(&uniforms as *const Uniforms as *mut _);
            encoder.setVertexBytes_length_atIndex(bytes, size_of::<Uniforms>(), 1);
            encoder.setFragmentBytes_length_atIndex(bytes, size_of::<Uniforms>(), 1);
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, vertices.len() / FLOATS);
        }
    }
}
