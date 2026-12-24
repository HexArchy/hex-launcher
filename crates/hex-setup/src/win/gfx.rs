//! Draws a `Scene`: Direct3D 11 for the room and the mark, Direct2D on top for words and buttons. The same code draws into a window
//! and, for pictures and tests, into memory with the software device (WARP).

use crate::mesh;
use crate::scene::{Align, Ink, Mark, Prim, Rect, Scene, H, W};
use windows::core::{w, Interface, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{DXGI_STATUS_OCCLUDED, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{
    D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice1, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{GetSysColor, COLOR_BTNFACE, COLOR_WINDOW, COLOR_WINDOWTEXT, SYS_COLOR_INDEX};

const HDR: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const OUT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const DEPTH: DXGI_FORMAT = DXGI_FORMAT_D32_FLOAT;
/// Distance of the eye from the mark, in halves of the window's height.
const EYE: f32 = 7.2;
const MOTES: u32 = 90 + 46;

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
    };
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Frame {
    res: [f32; 2],
    time: f32,
    aspect: f32,
    centre: [f32; 2],
    ring: f32,
    energy: f32,
    pulse: f32,
    pulse_r: f32,
    flood: f32,
    travel: f32,
    tint: [f32; 4],
    gather: f32,
    dust: f32,
    frame: f32,
    fade: f32,
    sweep: f32,
    seed_light: f32,
    words: [f32; 2],
    view: [f32; 16],
    piece_m: [[f32; 16]; 5],
    piece_p: [[f32; 4]; 5],
    colour: [[f32; 4]; 5],
}

/// Everything whose size follows the window.
struct Targets {
    size: (u32, u32),
    space_rt: ID3D11RenderTargetView,
    space: ID3D11ShaderResourceView,
    ms: ID3D11Texture2D,
    ms_rt: ID3D11RenderTargetView,
    depth: ID3D11DepthStencilView,
    flat: ID3D11Texture2D,
    flat_srv: ID3D11ShaderResourceView,
    /// The room is soft, so it is drawn smaller and stretched.
    space_size: (u32, u32),
}

struct Final {
    texture: ID3D11Texture2D,
    rt: ID3D11RenderTargetView,
    d2d: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
}

pub struct Gfx {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    /// Drawn by the processor: the window keeps the picture simpler.
    pub software: bool,
    swap: Option<IDXGISwapChain1>,
    full_vs: ID3D11VertexShader,
    space_ps: ID3D11PixelShader,
    copy_ps: ID3D11PixelShader,
    mote_vs: ID3D11VertexShader,
    mote_ps: ID3D11PixelShader,
    mark_vs: ID3D11VertexShader,
    mark_ps: ID3D11PixelShader,
    final_ps: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    mesh: ID3D11Buffer,
    mesh_len: u32,
    frame: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    opaque: ID3D11BlendState,
    solid: ID3D11RasterizerState,
    test: ID3D11DepthStencilState,
    no_test: ID3D11DepthStencilState,
    samples: u32,
    targets: Option<Targets>,
    end: Option<Final>,
    d2d: ID2D1Factory,
    text: Text,
    count: u32,
}

struct Text {
    factory: IDWriteFactory,
    family: HSTRING,
    icons: HSTRING,
    /// Chinese and Japanese draw the same character differently; the font Windows takes for it follows this.
    locale: &'static str,
    formats: std::collections::HashMap<(u32, u16, bool, bool), IDWriteTextFormat>,
}

impl Text {
    fn new() -> Result<Self> {
        // SAFETY: plain factory calls; every pointer is a live local.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            factory.GetSystemFontCollection(&mut fonts, false)?;
            let have = |name: PCWSTR| {
                let (mut i, mut yes) = (0, windows::core::BOOL(0));
                fonts.as_ref().is_some_and(|f: &IDWriteFontCollection| f.FindFamilyName(name, &mut i, &mut yes).is_ok()) && yes.as_bool()
            };
            // Windows 11 has the first of each, Windows 10 the second
            let family = if have(w!("Segoe UI Variable Display")) { "Segoe UI Variable Display" } else { "Segoe UI" };
            let icons = if have(w!("Segoe Fluent Icons")) { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" };
            Ok(Text { factory, family: family.into(), icons: icons.into(), locale: "", formats: Default::default() })
        }
    }

    fn speak(&mut self, locale: &'static str) {
        if self.locale != locale {
            self.locale = locale;
            self.formats.clear();
        }
    }

    fn format(&mut self, size: f32, weight: u16, centre: bool, icon: bool) -> Result<IDWriteTextFormat> {
        let key = ((size * 64.0) as u32, weight, centre, icon);
        if let Some(f) = self.formats.get(&key) {
            return Ok(f.clone());
        }
        // SAFETY: the names are live HSTRINGs.
        let f = unsafe {
            let f = self.factory.CreateTextFormat(
                if icon { &self.icons } else { &self.family },
                None,
                DWRITE_FONT_WEIGHT(weight as i32),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &HSTRING::from(self.locale),
            )?;
            f.SetTextAlignment(if centre || icon { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            if !icon {
                f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.42, size * 1.09)?;
            }
            f
        };
        if self.formats.len() > 64 {
            self.formats.clear();
        }
        self.formats.insert(key, f.clone());
        Ok(f)
    }
}

fn device(kind: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut d, mut c) = (None, None);
    // SAFETY: out pointers are live locals; no module handle is passed for a built-in driver type.
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0]),
            D3D11_SDK_VERSION,
            Some(&mut d),
            None,
            Some(&mut c),
        )?;
    }
    Ok((d.unwrap(), c.unwrap()))
}

impl Gfx {
    pub fn in_memory() -> Result<Self> {
        Self::with(device(D3D_DRIVER_TYPE_WARP)?, true, None)
    }

    pub fn for_window(hwnd: HWND, software: bool) -> Result<Self> {
        let (d, soft) = match if software { Err(windows::core::Error::empty()) } else { device(D3D_DRIVER_TYPE_HARDWARE) } {
            Ok(d) => (d, false),
            Err(_) => (device(D3D_DRIVER_TYPE_WARP)?, true),
        };
        // SAFETY: COM calls on live objects; the description is a local.
        let swap = unsafe {
            let dxgi: IDXGIDevice1 = d.0.cast()?;
            let _ = dxgi.SetMaximumFrameLatency(1);
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Format: OUT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            factory.CreateSwapChainForHwnd(&d.0, hwnd, &desc, None, None)?
        };
        Self::with(d, soft, Some(swap))
    }

    fn with((device, ctx): (ID3D11Device, ID3D11DeviceContext), software: bool, swap: Option<IDXGISwapChain1>) -> Result<Self> {
        // SAFETY: every description and byte slice is a live local or static; out pointers are live locals.
        unsafe {
            let vs = |b: &[u8]| {
                let mut s = None;
                device.CreateVertexShader(b, None, Some(&mut s)).map(|()| s.unwrap())
            };
            let ps = |b: &[u8]| {
                let mut s = None;
                device.CreatePixelShader(b, None, Some(&mut s)).map(|()| s.unwrap())
            };
            let el = |name, format, offset| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: format,
                AlignedByteOffset: offset,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                ..Default::default()
            };
            let mut layout = None;
            device.CreateInputLayout(
                &[
                    el(windows::core::s!("POSITION"), DXGI_FORMAT_R32G32B32_FLOAT, 0),
                    el(windows::core::s!("NORMAL"), DXGI_FORMAT_R32G32B32_FLOAT, 12),
                    el(windows::core::s!("TEXCOORD"), DXGI_FORMAT_R32_FLOAT, 24),
                ],
                shader!("mark_vs"),
                Some(&mut layout),
            )?;
            let verts = mesh::build();
            let mut mesh_buf = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: std::mem::size_of_val(verts.as_slice()) as u32,
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                    ..Default::default()
                },
                Some(&D3D11_SUBRESOURCE_DATA { pSysMem: verts.as_ptr().cast(), ..Default::default() }),
                Some(&mut mesh_buf),
            )?;
            let mut frame = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: std::mem::size_of::<Frame>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut frame),
            )?;
            let mut sampler = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            let mk_blend = |on: bool| {
                let mut b = None;
                let mut d = D3D11_BLEND_DESC::default();
                d.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: on.into(),
                    SrcBlend: D3D11_BLEND_ONE,
                    DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOp: D3D11_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D11_BLEND_ONE,
                    DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOpAlpha: D3D11_BLEND_OP_ADD,
                    RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
                };
                device.CreateBlendState(&d, Some(&mut b)).map(|()| b.unwrap())
            };
            let mut solid = None;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_BACK,
                    FrontCounterClockwise: true.into(),
                    DepthClipEnable: true.into(),
                    MultisampleEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut solid),
            )?;
            let depth = |on: bool| {
                let mut s = None;
                device
                    .CreateDepthStencilState(
                        &D3D11_DEPTH_STENCIL_DESC {
                            DepthEnable: on.into(),
                            DepthWriteMask: if on { D3D11_DEPTH_WRITE_MASK_ALL } else { D3D11_DEPTH_WRITE_MASK_ZERO },
                            DepthFunc: D3D11_COMPARISON_LESS_EQUAL,
                            ..Default::default()
                        },
                        Some(&mut s),
                    )
                    .map(|()| s.unwrap())
            };
            let samples = [8u32, 4, 2]
                .into_iter()
                .filter(|&n| !(software && swap.is_some() && n > 4))
                .find(|&n| device.CheckMultisampleQualityLevels(HDR, n).is_ok_and(|q| q > 0))
                .unwrap_or(1);
            Ok(Gfx {
                full_vs: vs(shader!("full_vs"))?,
                space_ps: ps(shader!("space_ps"))?,
                copy_ps: ps(shader!("copy_ps"))?,
                mote_vs: vs(shader!("mote_vs"))?,
                mote_ps: ps(shader!("mote_ps"))?,
                mark_vs: vs(shader!("mark_vs"))?,
                mark_ps: ps(shader!("mark_ps"))?,
                final_ps: ps(shader!("final_ps"))?,
                layout: layout.unwrap(),
                mesh: mesh_buf.unwrap(),
                mesh_len: verts.len() as u32,
                frame: frame.unwrap(),
                sampler: sampler.unwrap(),
                blend: mk_blend(true)?,
                opaque: mk_blend(false)?,
                solid: solid.unwrap(),
                test: depth(true)?,
                no_test: depth(false)?,
                samples,
                targets: None,
                end: None,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                text: Text::new()?,
                count: 0,
                device,
                ctx,
                software,
                swap,
            })
        }
    }

    fn texture(&self, size: (u32, u32), format: DXGI_FORMAT, samples: u32, bind: D3D11_BIND_FLAG) -> Result<ID3D11Texture2D> {
        let mut t = None;
        let d = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind.0 as u32,
            ..Default::default()
        };
        // SAFETY: description and out pointer are live locals.
        unsafe { self.device.CreateTexture2D(&d, None, Some(&mut t))? };
        Ok(t.unwrap())
    }

    fn rtv(&self, t: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        let mut v = None;
        // SAFETY: live texture, live out pointer.
        unsafe { self.device.CreateRenderTargetView(t, None, Some(&mut v))? };
        Ok(v.unwrap())
    }

    fn srv(&self, t: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView> {
        let mut v = None;
        // SAFETY: live texture, live out pointer.
        unsafe { self.device.CreateShaderResourceView(t, None, Some(&mut v))? };
        Ok(v.unwrap())
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        let size = (size.0.max(16), size.1.max(16));
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return Ok(());
        }
        self.targets = None;
        self.end = None;
        // SAFETY: all views of the back buffer are released above, so the swap chain may be resized.
        unsafe {
            self.ctx.OMSetRenderTargets(None, None);
            self.ctx.Flush();
            let texture = match &self.swap {
                Some(s) => {
                    s.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, Default::default())?;
                    s.GetBuffer(0)?
                }
                None => self.texture(size, OUT, 1, D3D11_BIND_RENDER_TARGET)?,
            };
            let surface: IDXGISurface = texture.cast()?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: OUT, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let d2d = self.d2d.CreateDxgiSurfaceRenderTarget(&surface, &props)?;
            d2d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = d2d.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            self.end = Some(Final { rt: self.rtv(&texture)?, texture, d2d, brush });
            let div = if self.software && self.swap.is_some() { 4 } else { 2 };
            let space_size = (size.0.div_ceil(div), size.1.div_ceil(div));
            let both = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
            let space = self.texture(space_size, HDR, 1, both)?;
            let ms = self.texture(size, HDR, self.samples, D3D11_BIND_RENDER_TARGET)?;
            let flat = self.texture(size, HDR, 1, both)?;
            let depth_t = self.texture(size, DEPTH, self.samples, D3D11_BIND_DEPTH_STENCIL)?;
            let mut depth = None;
            self.device.CreateDepthStencilView(&depth_t, None, Some(&mut depth))?;
            self.targets = Some(Targets {
                size,
                space_rt: self.rtv(&space)?,
                space: self.srv(&space)?,
                ms_rt: self.rtv(&ms)?,
                ms,
                depth: depth.unwrap(),
                flat_srv: self.srv(&flat)?,
                flat,
                space_size,
            });
        }
        Ok(())
    }

    /// Draws the scene. `still`: the grain does not move either.
    pub fn draw(&mut self, s: &Scene, still: bool) -> Result<()> {
        let Some(t) = &self.targets else { return Ok(()) };
        let end = self.end.as_ref().unwrap();
        let size = (t.size.0 as f32, t.size.1 as f32);
        let k = (size.0 / W).min(size.1 / H);
        if !s.contrast {
            self.count = if still { 0 } else { (self.count + 1) % 64 };
            let f = frame(s, size, k, self.count as f32);
            // SAFETY: all resources are owned by self and live; the constant buffer is exactly `Frame`.
            unsafe {
                let c = &self.ctx;
                c.UpdateSubresource(&self.frame, 0, None, (&raw const f).cast(), 0, 0);
                let cb = [Some(self.frame.clone())];
                c.VSSetConstantBuffers(0, Some(&cb));
                c.PSSetConstantBuffers(0, Some(&cb));
                c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                c.RSSetState(&self.solid);
                c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                let port = |w: u32, h: u32| D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() };
                let full = |ps: &ID3D11PixelShader| {
                    c.OMSetBlendState(&self.opaque, None, u32::MAX);
                    c.OMSetDepthStencilState(&self.no_test, 0);
                    c.IASetInputLayout(None);
                    c.VSSetShader(&self.full_vs, None);
                    c.PSSetShader(ps, None);
                    c.Draw(3, 0);
                };
                c.RSSetState(None);
                // the room
                c.PSSetShaderResources(0, Some(&[None]));
                c.OMSetRenderTargets(Some(&[Some(t.space_rt.clone())]), None);
                c.RSSetViewports(Some(&[port(t.space_size.0, t.space_size.1)]));
                full(&self.space_ps);
                // room, dust and mark together
                c.PSSetShaderResources(0, Some(&[None]));
                c.OMSetRenderTargets(Some(&[Some(t.ms_rt.clone())]), &t.depth);
                c.RSSetViewports(Some(&[port(t.size.0, t.size.1)]));
                c.ClearDepthStencilView(&t.depth, D3D11_CLEAR_DEPTH.0, 1.0, 0);
                c.PSSetShaderResources(0, Some(&[Some(t.space.clone())]));
                full(&self.copy_ps);
                c.OMSetBlendState(&self.blend, None, u32::MAX);
                if s.room.dust > 0.0 || s.room.gather > 0.0 {
                    c.VSSetShader(&self.mote_vs, None);
                    c.PSSetShader(&self.mote_ps, None);
                    c.DrawInstanced(6, MOTES, 0, 0);
                }
                if s.mark.alpha > 0.001 {
                    c.RSSetState(&self.solid);
                    c.OMSetDepthStencilState(&self.test, 0);
                    c.IASetInputLayout(&self.layout);
                    c.IASetVertexBuffers(0, 1, Some(&Some(self.mesh.clone())), Some(&(std::mem::size_of::<mesh::Vertex>() as u32)), Some(&0));
                    c.VSSetShader(&self.mark_vs, None);
                    c.PSSetShader(&self.mark_ps, None);
                    c.Draw(self.mesh_len, 0);
                    c.RSSetState(None);
                }
                if self.samples > 1 {
                    c.ResolveSubresource(&t.flat, 0, &t.ms, 0, HDR);
                } else {
                    c.CopyResource(&t.flat, &t.ms);
                }
                c.OMSetRenderTargets(Some(&[Some(end.rt.clone())]), None);
                c.PSSetShaderResources(0, Some(&[Some(t.flat_srv.clone())]));
                full(&self.final_ps);
                c.PSSetShaderResources(0, Some(&[None]));
                c.OMSetRenderTargets(None, None);
            }
        }
        let (texts, end) = (&mut self.text, self.end.as_ref().unwrap());
        texts.speak(s.locale);
        let origin = ((size.0 - W * k) / 2.0, (size.1 - H * k) / 2.0);
        // SAFETY: Direct2D calls between BeginDraw and EndDraw on live objects.
        unsafe {
            end.d2d.BeginDraw();
            if s.contrast {
                end.d2d.Clear(Some(&system_colour(COLOR_WINDOW, 1.0)));
                flat_mark(&self.d2d, end, &s.mark, k, origin)?;
            }
            for p in &s.prims {
                prim(texts, end, p, s.contrast, k, origin)?;
            }
            end.d2d.EndDraw(None, None)?;
        }
        Ok(())
    }

    /// Shows what was drawn, at the pace of the monitor. An error means the device is gone and `Gfx` has to be made anew. False: nobody can see the window.
    pub fn present(&self) -> Result<bool> {
        match &self.swap {
            // SAFETY: live swap chain.
            Some(s) => unsafe {
                {
                    let r = s.Present(1, DXGI_PRESENT(0));
                    r.ok().map(|()| r != DXGI_STATUS_OCCLUDED)
                }
            },
            None => Ok(true),
        }
    }

    /// The picture as RGBA, 8 bits.
    pub fn pixels(&self) -> Result<(u32, u32, Vec<u8>)> {
        let end = self.end.as_ref().unwrap();
        // SAFETY: the mapped memory is read inside its row pitch and unmapped afterwards.
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            end.texture.GetDesc(&mut d);
            (d.Usage, d.BindFlags, d.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
            let mut t = None;
            self.device.CreateTexture2D(&d, None, Some(&mut t))?;
            let t = t.unwrap();
            self.ctx.CopyResource(&t, &end.texture);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut out = Vec::with_capacity((d.Width * d.Height * 4) as usize);
            for y in 0..d.Height as usize {
                let row = std::slice::from_raw_parts(m.pData.cast::<u8>().add(y * m.RowPitch as usize), d.Width as usize * 4);
                out.extend(row.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], 255]));
            }
            self.ctx.Unmap(&t, 0);
            Ok((d.Width, d.Height, out))
        }
    }
}

fn system_colour(i: SYS_COLOR_INDEX, a: f32) -> D2D1_COLOR_F {
    // SAFETY: no pointers.
    let c = unsafe { GetSysColor(i) };
    let part = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(0), g: part(8), b: part(16), a }
}

fn ink(i: Ink, alpha: f32, contrast: bool) -> D2D1_COLOR_F {
    if contrast {
        // plates and text are either there or not: nothing is half visible
        return system_colour(if i == Ink::Light { COLOR_WINDOWTEXT } else { COLOR_WINDOW }, alpha);
    }
    match i {
        Ink::Light => D2D1_COLOR_F { r: 0.965, g: 0.975, b: 1.0, a: alpha },
        Ink::Dark => D2D1_COLOR_F { r: 0.035, g: 0.042, b: 0.06, a: alpha },
    }
}

fn rect(at: &Rect, k: f32, o: (f32, f32)) -> D2D_RECT_F {
    D2D_RECT_F { left: at.x * k + o.0, top: at.y * k + o.1, right: (at.x + at.w) * k + o.0, bottom: (at.y + at.h) * k + o.1 }
}

/// SAFETY: call between BeginDraw and EndDraw.
unsafe fn prim(texts: &mut Text, end: &Final, p: &Prim, contrast: bool, k: f32, o: (f32, f32)) -> Result<()> {
    match p {
        Prim::Plate { at, radius, ink: i, alpha, line } => {
            if *alpha < 0.004 {
                return Ok(());
            }
            let r = D2D1_ROUNDED_RECT { rect: rect(at, k, o), radiusX: radius * k, radiusY: radius * k };
            // SAFETY: see above; brush and target belong together.
            unsafe {
                if contrast && *line == 0.0 && *alpha < 0.5 {
                    // a faint plate becomes an outline
                    end.brush.SetColor(&system_colour(COLOR_WINDOWTEXT, 1.0));
                    end.d2d.DrawRoundedRectangle(&r, &end.brush, k, None);
                    return Ok(());
                }
                end.brush.SetColor(&ink(*i, *alpha, contrast));
                if *line > 0.0 {
                    end.d2d.DrawRoundedRectangle(&r, &end.brush, line * k, None);
                } else {
                    end.d2d.FillRoundedRectangle(&r, &end.brush);
                }
            }
        }
        Prim::Text { at, size, weight, ink: i, alpha, align, text } => {
            if *alpha < 0.004 || text.is_empty() {
                return Ok(());
            }
            let f = texts.format(size * k, *weight, *align == Align::Centre, false)?;
            let w: Vec<u16> = text.encode_utf16().collect();
            // SAFETY: see above; the layout and the text are live locals.
            unsafe {
                let l = texts.factory.CreateTextLayout(&w, &f, at.w * k, at.h * k)?;
                // big letters stand a little closer
                if *size >= 40.0 && !matches!(texts.locale, "zh-CN" | "ja" | "ko") {
                    if let Ok(l1) = l.cast::<IDWriteTextLayout1>() {
                        let _ = l1.SetCharacterSpacing(0.0, -0.012 * size * k, 0.0, DWRITE_TEXT_RANGE { startPosition: 0, length: w.len() as u32 });
                    }
                }
                // one line in a taller box stands in its middle
                if at.h > size * 1.6 && !text.contains('\n') && *size < 40.0 && at.h < 80.0 {
                    l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                }
                end.brush.SetColor(&ink(*i, if contrast && *alpha > 0.45 { 1.0 } else { *alpha }, contrast));
                end.d2d.DrawTextLayout(windows_numerics::Vector2 { X: at.x * k + o.0, Y: at.y * k + o.1 }, &l, &end.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            }
        }
        Prim::Sign { at, size, ink: i, alpha, code } => {
            if *alpha < 0.004 {
                return Ok(());
            }
            let f = texts.format(size * k, 400, true, true)?;
            // SAFETY: see above.
            unsafe {
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                end.brush.SetColor(&ink(*i, if contrast { 1.0 } else { *alpha }, contrast));
                let mut b = [0u16; 2];
                end.d2d.DrawText(code.encode_utf16(&mut b), &f, &rect(at, k, o), &end.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
        }
    }
    Ok(())
}

/// The mark in the colours of the system, for high contrast.
/// SAFETY: call between BeginDraw and EndDraw.
unsafe fn flat_mark(d2d: &ID2D1Factory, end: &Final, m: &Mark, k: f32, o: (f32, f32)) -> Result<()> {
    for i in 0..5 {
        let pts: Vec<_> =
            mesh::outline(i).iter().map(|p| windows_numerics::Vector2 { X: (m.x + p[0] * m.r) * k + o.0, Y: (m.y - p[1] * m.r) * k + o.1 }).collect();
        // SAFETY: geometry objects are live locals.
        unsafe {
            let g = d2d.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
            s.AddLines(&pts[1..]);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            end.brush.SetColor(&system_colour(if m.lit[i] > 0.5 { COLOR_WINDOWTEXT } else { COLOR_BTNFACE }, m.alpha));
            end.d2d.FillGeometry(&g, &end.brush, None);
            end.brush.SetColor(&system_colour(COLOR_WINDOWTEXT, m.alpha));
            end.d2d.DrawGeometry(&g, &end.brush, 1.5 * k, None);
        }
    }
    Ok(())
}

// ---- matrices, column by column as the shaders read them

type M = [f32; 16];

fn mul(a: &M, b: &M) -> M {
    let mut m = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            m[c * 4 + r] = (0..4).map(|i| a[i * 4 + r] * b[c * 4 + i]).sum();
        }
    }
    m
}

fn shift(x: f32, y: f32, z: f32) -> M {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
}

fn scale(s: f32) -> M {
    [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn turn(axis: [f32; 3], a: f32) -> M {
    let l = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let [x, y, z] = axis.map(|v| v / l);
    let (s, c) = a.sin_cos();
    let d = 1.0 - c;
    [
        x * x * d + c,
        y * x * d + z * s,
        z * x * d - y * s,
        0.0,
        x * y * d - z * s,
        y * y * d + c,
        z * y * d + x * s,
        0.0,
        x * z * d + y * s,
        y * z * d - x * s,
        z * z * d + c,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

fn linear(c: u8) -> f32 {
    (c as f32 / 255.0).powf(2.2)
}

fn frame(s: &Scene, size: (f32, f32), k: f32, count: f32) -> Frame {
    let half = size.1 / 2.0;
    let m = &s.mark;
    let aspect = size.0 / size.1;
    let centre = [(m.x - W / 2.0) * k / half, (H / 2.0 - m.y) * k / half];
    let ring = m.r * k / half;
    let (near, far) = (0.6, 16.0);
    let q = far / (far - near);
    let view = [EYE / aspect, 0.0, 0.0, 0.0, 0.0, EYE, 0.0, 0.0, 0.0, 0.0, -q, -1.0, 0.0, 0.0, q * EYE - q * near, EYE];
    let whole = mul(
        &shift(centre[0], centre[1], 0.0),
        &mul(&scale(ring), &mul(&turn([1.0, 0.0, 0.0], m.pitch), &mul(&turn([0.0, 1.0, 0.0], m.yaw), &turn([0.0, 0.0, 1.0], m.roll)))),
    );
    let colours = mesh::COLOURS.map(|c| [linear(c[0]), linear(c[1]), linear(c[2]), 1.0]);
    // where the pieces come from: far apart, at different depths, turned
    const FROM: [([f32; 3], [f32; 3], f32); 5] = [
        ([0.5, 2.1, 1.6], [1.0, 0.3, 0.2], 2.3),
        ([2.5, 0.7, -3.4], [0.2, 1.0, 0.4], -2.6),
        ([1.5, -1.7, 2.4], [0.7, -0.6, 0.3], 2.0),
        ([-1.6, -1.6, -2.6], [0.9, 0.5, -0.4], -2.2),
        ([-2.5, 0.5, 2.0], [-0.3, 1.0, 0.2], 2.7),
    ];
    let mut f = Frame { view, colour: colours, ..Default::default() };
    let mut tint = [0.0f32; 4];
    for i in 0..5 {
        let away = 1.0 - m.home[i];
        let (at, axis, a) = FROM[i];
        let d = mesh::direction(i);
        // opening: outwards, a little towards the viewer, each piece tips over its own edge
        let o = m.open;
        let place = shift(at[0] * away + d[0] * o * 0.85, at[1] * away + d[1] * o * 0.85, at[2] * away + o * 0.35);
        f.piece_m[i] = mul(&whole, &mul(&place, &mul(&turn(axis, a * away), &turn([-d[1], d[0], 0.0], o * 0.9))));
        f.piece_p[i] = [m.lit[i], m.alpha * crate::anim::smooth(m.home[i] * 2.2), m.flash[i], 0.0];
        for c in 0..3 {
            tint[c] += colours[i][c] * m.lit[i] / 5.0;
        }
        tint[3] += m.lit[i] / 5.0;
    }
    tint[3] *= m.alpha;
    let r = &s.room;
    Frame {
        res: [size.0, size.1],
        time: r.time,
        aspect,
        centre,
        ring,
        energy: r.energy,
        pulse: r.pulse,
        pulse_r: r.pulse_r,
        flood: r.flood,
        travel: r.travel,
        tint,
        gather: r.gather,
        dust: r.dust,
        frame: count,
        fade: r.fade,
        sweep: r.sweep,
        seed_light: r.spark,
        words: r.words,
        ..f
    }
}

/// Size of the client area of a window.
pub fn client(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    // SAFETY: `r` is a live local.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut r);
    }
    ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Why;
    use crate::preview::Pretend;
    use crate::show::{Look, Screen, Show};
    use crate::text::Lang;

    /// Measured with the real fonts: a title that wraps loses its last words, a line that wraps runs into the buttons.
    #[test]
    fn every_title_and_line_of_every_language_fits_beside_the_mark() {
        const SCREENS: [Screen; 8] =
            [Screen::Ready, Screen::Running, Screen::Leave, Screen::Denied, Screen::NoSpace, Screen::NoNetwork, Screen::Damaged, Screen::Failed];
        let mut texts = Text::new().unwrap();
        let mut bad = vec![];
        for lang in Lang::ALL {
            texts.speak(lang.code());
            for installed in [None, Some("0.4.10"), Some("0.5.0"), Some("0.16.10")] {
                for (screen, why) in SCREENS.into_iter().flat_map(|s| [Why::Code(1603), Why::Locked, Why::Full, Why::WebView].map(|w| (s, w))) {
                    let host = Pretend { installed: installed.map(Into::into), ..Default::default() };
                    let mut s = Show::new(Box::new(host), "0.5.0", Look { lang, calm: true, contrast: false, preview: false });
                    s.jump(screen, Some(why));
                    for _ in 0..8 {
                        s.step(0.25);
                    }
                    for p in s.scene().prims {
                        let Prim::Text { at, size, weight, text, align: Align::Left, .. } = p else { continue };
                        let f = texts.format(size, weight, false, false).unwrap();
                        let w: Vec<u16> = text.encode_utf16().collect();
                        // SAFETY: the layout, the metrics and the text are live locals.
                        let lines = unsafe {
                            let l = texts.factory.CreateTextLayout(&w, &f, at.w, at.h).unwrap();
                            let mut m = DWRITE_TEXT_METRICS::default();
                            l.GetMetrics(&mut m).unwrap();
                            m.lineCount as usize
                        };
                        if lines != text.split('\n').count() {
                            bad.push(format!("{lang:?} {screen:?} {size}: {text}"));
                        }
                    }
                }
            }
        }
        bad.dedup();
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
