//! Drawing a frame (scene.rs) with Direct3D 11 on a flip-model swap chain: each pane through its
//! view and clipped to its rectangle (the cells' backgrounds, its pictures each from a texture
//! of its own, then the rest), then the labels over them, each in one draw call.

use std::collections::HashMap;

use subline_terminal_core::{
    picture,
    scene::{self, ATLAS, Atlas, FLOATS, Frame},
};

use windows::{
    Win32::{
        Foundation::{HMODULE, HWND, RECT},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, Fxc::D3DCompile, ID3DBlob},
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, PCSTR, s},
};

const SHADERS: &str = r#"
cbuffer Uniforms : register(b0) { float4 screen; float4 view; };
struct In { float2 pos : POSITION; float2 uv : TEXCOORD0; float4 color : COLOR; float mode : TEXCOORD1; };
struct Out { float4 position : SV_Position; float2 uv : TEXCOORD0; float4 color : COLOR; float mode : TEXCOORD1; };
Out vs(In i) {
    float2 p = i.pos * view.x + view.yz;
    Out o;
    o.position = float4(p.x / screen.x * 2.0 - 1.0, 1.0 - p.y / screen.y * 2.0, 0.0, 1.0);
    o.uv = i.uv;
    o.color = i.color;
    o.mode = i.mode;
    return o;
}
Texture2D atlas : register(t0);
SamplerState sampled : register(s0);
float4 ps(Out i) : SV_Target {
    if (i.mode < 0.5) return i.color;
    float4 t = atlas.Sample(sampled, i.uv);
    if (i.mode < 1.5) return float4(i.color.rgb, i.color.a * t.a);
    return t;
}
"#;

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

/// The atlas texture.
struct D3dTexture<'a> {
    context: &'a ID3D11DeviceContext,
    texture: &'a ID3D11Texture2D,
}

impl scene::Texture for D3dTexture<'_> {
    fn upload(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]) {
        let area = D3D11_BOX { left: x as u32, top: y as u32, front: 0, right: (x + w) as u32, bottom: (y + h) as u32, back: 1 };
        // Safety: the box lies inside the atlas and the bytes cover it, w × 4 to a row.
        unsafe { self.context.UpdateSubresource(self.texture, 0, Some(&area), pixels.as_ptr().cast(), w as u32 * 4, 0) };
    }

    fn clear(&mut self) {
        let zeros = vec![0u8; (ATLAS * ATLAS * 4) as usize];
        // Safety: the whole texture, the bytes covering it.
        unsafe { self.context.UpdateSubresource(self.texture, 0, None, zeros.as_ptr().cast(), ATLAS as u32 * 4, 0) };
    }
}

pub struct Renderer {
    hwnd: HWND,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// None once the device was lost and not yet had again.
    swap: Option<IDXGISwapChain1>,
    /// The swap chain's buffers, pixels.
    size: (u32, u32),
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    sharp: Option<ID3D11SamplerState>,
    smooth: Option<ID3D11SamplerState>,
    uniforms: ID3D11Buffer,
    /// The vertex buffer, and how many floats it holds.
    vertices: Option<(ID3D11Buffer, usize)>,
    texture: ID3D11Texture2D,
    texture_view: Option<ID3D11ShaderResourceView>,
    atlas: Atlas,
    /// A texture for each picture held, by pane and id, of the version it was made from.
    pictures: HashMap<(u32, u32), (u32, Option<ID3D11ShaderResourceView>)>,
}

/// The longest side of a texture at every feature level the device may have.
const MAX_TEXTURE: u32 = 8192;

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob, String> {
    let mut code = None;
    let mut errors = None;
    // Safety: the source and names live through the call; the blobs come back owned.
    let made =
        unsafe { D3DCompile(SHADERS.as_ptr().cast(), SHADERS.len(), s!("subline-terminal"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors)) };
    if let Err(err) = made {
        let said = errors.map(|e| String::from_utf8_lossy(blob(&e)).into_owned()).unwrap_or_default();
        return Err(format!("the shaders: {err} {said}"));
    }
    code.ok_or_else(|| "the shaders: no code".to_owned())
}

fn blob(b: &ID3DBlob) -> &[u8] {
    // Safety: the blob's own bytes, alive while it is.
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }
}

fn lost(err: &windows::core::Error) -> bool {
    err.code() == DXGI_ERROR_DEVICE_REMOVED || err.code() == DXGI_ERROR_DEVICE_RESET
}

fn device() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let made = |kind: D3D_DRIVER_TYPE| {
        let (mut device, mut context) = (None, None);
        // Safety: out-pointers to locals.
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map(|()| device.zip(context))
    };
    // WARP when there is no GPU to draw with (a virtual machine, a remote session).
    match made(D3D_DRIVER_TYPE_HARDWARE) {
        Ok(Some(made)) => Ok(made),
        _ => made(D3D_DRIVER_TYPE_WARP)?.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL)),
    }
}

impl Renderer {
    pub fn new(hwnd: HWND, size: (u32, u32)) -> Result<Self, Box<dyn std::error::Error>> {
        let (device, context) = device()?;
        let size = (size.0.max(1), size.1.max(1));
        // Safety: COM calls on the objects just made, with descriptions that outlive them.
        unsafe {
            let dxgi: IDXGIDevice1 = device.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let described = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
                Format: FORMAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_NONE,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForHwnd(&device, hwnd, &described, None, None)?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;

            let (vs_code, ps_code) = (compile(s!("vs"), s!("vs_4_0"))?, compile(s!("ps"), s!("ps_4_0"))?);
            let (mut vs, mut ps, mut layout) = (None, None, None);
            device.CreateVertexShader(blob(&vs_code), None, Some(&mut vs))?;
            device.CreatePixelShader(blob(&ps_code), None, Some(&mut ps))?;
            let element = |name: PCSTR, index: u32, format: DXGI_FORMAT, offset: u32| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                SemanticIndex: index,
                Format: format,
                InputSlot: 0,
                AlignedByteOffset: offset,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            };
            let elements = [
                element(s!("POSITION"), 0, DXGI_FORMAT_R32G32_FLOAT, 0),
                element(s!("TEXCOORD"), 0, DXGI_FORMAT_R32G32_FLOAT, 8),
                element(s!("COLOR"), 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 16),
                element(s!("TEXCOORD"), 1, DXGI_FORMAT_R32_FLOAT, 32),
            ];
            device.CreateInputLayout(&elements, blob(&vs_code), Some(&mut layout))?;

            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_SRC_ALPHA,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            device.CreateBlendState(&blend_desc, Some(&mut blend))?;
            let raster_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                ScissorEnable: true.into(),
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut raster = None;
            device.CreateRasterizerState(&raster_desc, Some(&mut raster))?;
            let sampler = |filter: D3D11_FILTER| -> windows::core::Result<Option<ID3D11SamplerState>> {
                let described = D3D11_SAMPLER_DESC {
                    Filter: filter,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                };
                let mut made = None;
                device.CreateSamplerState(&described, Some(&mut made))?;
                Ok(made)
            };
            let (sharp, smooth) = (sampler(D3D11_FILTER_MIN_MAG_MIP_POINT)?, sampler(D3D11_FILTER_MIN_MAG_MIP_LINEAR)?);
            let uniforms_desc = D3D11_BUFFER_DESC {
                ByteWidth: 32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut uniforms = None;
            device.CreateBuffer(&uniforms_desc, None, Some(&mut uniforms))?;
            let texture_desc = D3D11_TEXTURE2D_DESC {
                Width: ATLAS as u32,
                Height: ATLAS as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let mut texture = None;
            device.CreateTexture2D(&texture_desc, None, Some(&mut texture))?;
            let texture: ID3D11Texture2D = texture.ok_or("no atlas texture")?;
            let mut texture_view = None;
            device.CreateShaderResourceView(&texture, None, Some(&mut texture_view))?;
            scene::Texture::clear(&mut D3dTexture { context: &context, texture: &texture });
            Ok(Self {
                hwnd,
                device,
                context,
                swap: Some(swap),
                size,
                vs: vs.ok_or("no vertex shader")?,
                ps: ps.ok_or("no pixel shader")?,
                layout: layout.ok_or("no input layout")?,
                blend: blend.ok_or("no blend state")?,
                raster: raster.ok_or("no rasterizer state")?,
                sharp,
                smooth,
                uniforms: uniforms.ok_or("no uniforms")?,
                vertices: None,
                texture,
                texture_view,
                atlas: Atlas::default(),
                pictures: HashMap::new(),
            })
        }
    }

    /// The swap chain's buffers follow the window's client area, `size` pixels; true when the
    /// device was lost and the window is to be drawn again on a new one.
    pub fn resize(&mut self, size: (u32, u32)) -> bool {
        let size = (size.0.max(1), size.1.max(1));
        if size == self.size {
            return false;
        }
        let Some(swap) = &self.swap else {
            self.size = size;
            return self.recover();
        };
        // Safety: no view of the buffers outlives a frame, so none is held here.
        match unsafe { swap.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)) } {
            Ok(()) => {
                self.size = size;
                false
            }
            Err(err) if lost(&err) => {
                self.size = size;
                self.recover()
            }
            Err(_) => false,
        }
    }

    /// This renderer made again for its window and size, after the device was lost (a driver
    /// updated, the GPU reset); its new atlas takes the glyphs again as they are drawn.
    fn recover(&mut self) -> bool {
        // A window has one flip-model swap chain: the old one goes first.
        self.swap = None;
        // Safety: unbinding everything, so that nothing keeps the old swap chain's buffers.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
        match Self::new(self.hwnd, self.size) {
            Ok(new) => {
                *self = new;
                true
            }
            Err(err) => {
                eprintln!("subline-terminal: the GPU was lost: {err}");
                false
            }
        }
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget_glyphs(&mut self) {
        self.atlas.forget(&mut D3dTexture { context: &self.context, texture: &self.texture });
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
            if w == 0 || h == 0 || pixels.len() < (w as usize) * (h as usize) * 4 {
                continue;
            }
            let described = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: w * 4, SysMemSlicePitch: 0 };
            let (mut texture, mut view) = (None, None);
            // Safety: the bytes cover the texture, w × 4 to a row, and are copied by the call.
            let made = unsafe {
                self.device.CreateTexture2D(&described, Some(&data as *const _), Some(&mut texture)).and_then(|()| {
                    texture.as_ref().map_or(Ok(()), |texture: &ID3D11Texture2D| self.device.CreateShaderResourceView(texture, None, Some(&mut view)))
                })
            };
            if made.is_ok() && view.is_some() {
                self.pictures.insert(key, (p.version, view));
            }
        }
    }

    /// Draws the frame `build` makes, `size` buffer pixels, and shows it at the next refresh;
    /// true when the device was lost and the frame is to be drawn again on a new one.
    pub fn draw(&mut self, size: (i32, i32), build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> Frame) -> bool {
        let frame = build(&mut self.atlas, &mut D3dTexture { context: &self.context, texture: &self.texture });
        self.keep_pictures(&frame.panes);
        let Some(swap) = self.swap.clone() else { return self.recover() };
        // Safety: the swap chain's buffer, viewed for this frame only, and a plain present.
        let drawn = unsafe { swap.GetBuffer::<ID3D11Texture2D>(0) }
            .and_then(|target| self.render(&target, size, &frame))
            .and_then(|()| unsafe { swap.Present(1, DXGI_PRESENT(0)) }.ok());
        drop(swap);
        match drawn {
            Err(err) if lost(&err) => self.recover(),
            _ => false,
        }
    }

    /// The frame `build` makes, drawn off screen: RGBA rows, `size` pixels.
    pub fn snapshot(&mut self, size: (i32, i32), build: impl FnOnce(&mut Atlas, &mut dyn scene::Texture) -> Frame) -> Option<Vec<u8>> {
        let frame = build(&mut self.atlas, &mut D3dTexture { context: &self.context, texture: &self.texture });
        self.keep_pictures(&frame.panes);
        let (w, h) = (size.0.max(1) as u32, size.1.max(1) as u32);
        let described = |usage, bind: u32, cpu: u32| D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: usage,
            BindFlags: bind,
            CPUAccessFlags: cpu,
            MiscFlags: 0,
        };
        let (mut target, mut staging) = (None, None);
        // Safety: two textures of the frame's size, the second read back once the first is
        // drawn and copied into it; the mapped rows are read within their pitch.
        unsafe {
            self.device.CreateTexture2D(&described(D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 as u32, 0), None, Some(&mut target)).ok()?;
            self.device.CreateTexture2D(&described(D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32), None, Some(&mut staging)).ok()?;
            let (target, staging) = (target?, staging?);
            self.render(&target, size, &frame).ok()?;
            self.context.CopyResource(&staging, &target);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for row in 0..h as usize {
                let start = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, w as usize * 4));
            }
            self.context.Unmap(&staging, 0);
            for p in pixels.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
            Some(pixels)
        }
    }

    fn render(&mut self, target: &ID3D11Texture2D, size: (i32, i32), frame: &Frame) -> windows::core::Result<()> {
        // The buffer holds each pane's vertices, then its pictures', and the labels last.
        let of_pane = |p: &scene::PaneFrame| p.vertices.len() + p.pictures.iter().map(|d| d.vertices.len()).sum::<usize>();
        let floats = frame.panes.iter().map(of_pane).sum::<usize>() + frame.labels.len();
        self.reserve(floats)?;
        let Some((buffer, _)) = &self.vertices else { return Ok(()) };
        // Safety: COM calls on this renderer's objects; the mapped buffers are written within
        // the sizes they were made with.
        unsafe {
            let mut view = None;
            self.device.CreateRenderTargetView(target, None, Some(&mut view))?;
            let view = view.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if floats > 0 {
                self.context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
                let mut out = mapped.pData as *mut f32;
                let panes = frame.panes.iter().flat_map(|p| std::iter::once(&p.vertices).chain(p.pictures.iter().map(|d| &d.vertices)));
                for vertices in panes.chain([&frame.labels]) {
                    std::ptr::copy_nonoverlapping(vertices.as_ptr(), out, vertices.len());
                    out = out.add(vertices.len());
                }
                self.context.Unmap(buffer, 0);
            }
            let [r, g, b, a] = frame.clear;
            self.context.ClearRenderTargetView(&view, &[r, g, b, a]);
            self.context.OMSetRenderTargets(Some(&[Some(view.clone())]), None);
            self.context.OMSetBlendState(&self.blend, None, u32::MAX);
            self.context.RSSetState(&self.raster);
            let viewport = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 };
            self.context.RSSetViewports(Some(&[viewport]));
            self.context.IASetInputLayout(&self.layout);
            self.context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            let stride = (FLOATS * 4) as u32;
            let offset = 0u32;
            self.context.IASetVertexBuffers(0, 1, Some(&Some(buffer.clone())), Some(&stride), Some(&offset));
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);
            self.context.VSSetConstantBuffers(0, Some(&[Some(self.uniforms.clone())]));
            self.context.PSSetShaderResources(0, Some(std::slice::from_ref(&self.texture_view)));
            let mut first = 0;
            for pane in &frame.panes {
                let (x, y, w, h) = pane.clip;
                let clip = RECT { left: x, top: y, right: x + w, bottom: y + h };
                let under = pane.under.min(pane.vertices.len());
                self.pass(size, pane.view, pane.smooth, clip, first, under)?;
                // A picture is stretched to its cells: always smoothed.
                let mut at = first + pane.vertices.len();
                for p in &pane.pictures {
                    if let Some((_, texture)) = self.pictures.get(&(pane.id, p.id)) {
                        self.context.PSSetShaderResources(0, Some(std::slice::from_ref(texture)));
                        self.pass(size, pane.view, true, clip, at, p.vertices.len())?;
                    }
                    at += p.vertices.len();
                }
                self.context.PSSetShaderResources(0, Some(std::slice::from_ref(&self.texture_view)));
                self.pass(size, pane.view, pane.smooth, clip, first + under, pane.vertices.len() - under)?;
                first = at;
            }
            let whole = RECT { left: 0, top: 0, right: size.0, bottom: size.1 };
            self.pass(size, (1.0, 0.0, 0.0), false, whole, first, frame.labels.len())?;
            self.context.OMSetRenderTargets(None, None);
        }
        Ok(())
    }

    /// A vertex buffer for at least `floats`.
    fn reserve(&mut self, floats: usize) -> windows::core::Result<()> {
        if self.vertices.as_ref().is_some_and(|(_, n)| *n >= floats) {
            return Ok(());
        }
        let n = floats.next_power_of_two().max(FLOATS * 6 * 1024);
        let described = D3D11_BUFFER_DESC {
            ByteWidth: (n * 4) as u32,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            ..Default::default()
        };
        let mut buffer = None;
        // Safety: a plain dynamic buffer.
        unsafe { self.device.CreateBuffer(&described, None, Some(&mut buffer))? };
        self.vertices = buffer.map(|b| (b, n));
        Ok(())
    }

    /// `count` floats from `first` of the vertex buffer, through `view`, clipped to `clip`.
    fn pass(&self, size: (i32, i32), view: (f32, f32, f32), smooth: bool, clip: RECT, first: usize, count: usize) -> windows::core::Result<()> {
        if count == 0 {
            return Ok(());
        }
        let uniforms = [size.0 as f32, size.1 as f32, 0.0, 0.0, view.0, view.1, view.2, 0.0];
        // Safety: the uniforms' buffer is 32 bytes, as written.
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.uniforms, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            std::ptr::copy_nonoverlapping(uniforms.as_ptr(), mapped.pData as *mut f32, uniforms.len());
            self.context.Unmap(&self.uniforms, 0);
            let clip = RECT {
                left: clip.left.max(0),
                top: clip.top.max(0),
                right: clip.right.max(clip.left.max(0) + 1),
                bottom: clip.bottom.max(clip.top.max(0) + 1),
            };
            self.context.RSSetScissorRects(Some(&[clip]));
            self.context.PSSetSamplers(0, Some(&[if smooth { self.smooth.clone() } else { self.sharp.clone() }]));
            self.context.Draw((count / FLOATS) as u32, (first / FLOATS) as u32);
        }
        Ok(())
    }
}
