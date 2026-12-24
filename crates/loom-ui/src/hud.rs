use crate::{Fonts, Laid, Look, Rect, Rgba, UiError, float};
use glyphon::{
    Cache, Color, ColorMode, Resolution, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport,
};
use loom_render::recipe::{buffer, group, sampler, uniform, upload_2d, wgsl};
use loom_render::wgpu::{self, BindingResource, BufferUsages};
use loom_render::{Attach, Device, Frame, Module, Target};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Quad {
    rect: [f32; 4],
    fill: [f32; 4],
    border: [f32; 4],
    shadow: [f32; 4],
    stitch: [f32; 4],
    shape: [f32; 4],
    extra: [f32; 4],
    uv: [f32; 4],
    slice: [f32; 4],
}

const QUAD: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
    5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4,
];

/// The quad shader's WGSL: one SDF rounded rectangle with shadow, border, seam and a nine-slice skin.
pub const QUAD_WGSL: &str = include_str!("quad.wgsl");

impl Quad {
    fn new(rect: Rect, look: &Look, scale: f32) -> Self {
        let s = scale;
        let stitch = look.stitch;
        let (skin, slice) = look.skin.map_or(([0.0, 0.0, 1.0, 1.0], [0.0; 4]), |skin| {
            (
                skin.uv,
                [skin.inset * s, skin.margin[0], skin.margin[1], 1.0],
            )
        });
        Self {
            rect: [rect.x * s, rect.y * s, rect.w * s, rect.h * s],
            fill: look.fill.linear(),
            border: look.border.linear(),
            shadow: look.shadow.colour.linear(),
            stitch: stitch.map_or(Rgba::CLEAR, |st| st.colour).linear(),
            shape: [
                look.radius * s,
                look.border_width * s,
                look.shadow.blur * s,
                stitch.map_or(0.0, |st| st.inset) * s,
            ],
            extra: [
                look.shadow.offset[0] * s,
                look.shadow.offset[1] * s,
                stitch.map_or(0.0, |st| st.dash) * s,
                stitch.map_or(0.0, |st| st.width) * s,
            ],
            uv: skin,
            slice,
        }
    }
}

#[cfg(test)]
mod tests;

struct Layer {
    quads: std::ops::Range<u32>,
    text: TextRenderer,
}

/// The HUD's pass, `hud`, into the output after `Tone`: each layer's boxes, then its text.
pub struct Hud {
    output: Target,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    screen: wgpu::Buffer,
    sampler: wgpu::Sampler,
    quads: Option<wgpu::Buffer>,
    layers: Vec<Layer>,
    atlas: TextAtlas,
    viewport: Viewport,
    drawn: usize,
    render_error: Option<UiError>,
}

fn pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgsl("hud", &[QUAD_WGSL]));
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hud"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: wgpu::BufferAddress::try_from(size_of::<Quad>()).unwrap_or(0),
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &QUAD,
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn skin_group(
    device: &Device,
    pipeline: &wgpu::RenderPipeline,
    (screen, sampler): (&wgpu::Buffer, &wgpu::Sampler),
    skin: (&[u8], (u32, u32)),
) -> wgpu::BindGroup {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let view = upload_2d(device.wgpu(), device.queue(), "hud skin", format, skin);
    let reads = [
        screen.as_entire_binding(),
        BindingResource::TextureView(&view),
        BindingResource::Sampler(sampler),
    ];
    group(device.wgpu(), &pipeline.get_bind_group_layout(0), &reads)
}

fn text_color_mode(format: wgpu::TextureFormat) -> ColorMode {
    if format.is_srgb() {
        ColorMode::Accurate
    } else {
        ColorMode::Web
    }
}

impl Hud {
    /// The HUD's pass on `device`, drawing into its output.
    #[must_use]
    pub fn new(device: &Device) -> Self {
        Self::for_target(device, device.output())
    }

    pub(crate) fn for_target(device: &Device, output: Target) -> Self {
        let (gpu, queue) = (device.wgpu(), device.queue());
        let format = device.format(output);
        let pipeline = pipeline(gpu, format);
        let screen = uniform::<[f32; 4]>(gpu, "hud screen");
        let sampler = sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let white: (&[u8], _) = (&[255; 4], (1, 1));
        let cache = Cache::new(gpu);
        let mode = text_color_mode(format);
        Self {
            output,
            group: skin_group(device, &pipeline, (&screen, &sampler), white),
            pipeline,
            screen,
            sampler,
            quads: None,
            layers: Vec::new(),
            atlas: TextAtlas::with_color_mode(gpu, queue, &cache, format, mode),
            viewport: Viewport::new(gpu, &cache),
            drawn: 0,
            render_error: None,
        }
    }

    /// The first text render error from the last `record`, if a layer's glyphs could not draw.
    #[must_use]
    pub fn render_error(&self) -> Option<&UiError> {
        self.render_error.as_ref()
    }

    /// Sets the skin a `Look`'s nine-slice reads: straight sRGB RGBA bytes, `size` pixels. The default is one white pixel.
    pub fn skin(
        &mut self,
        device: &Device,
        pixels: &[u8],
        size: (u32, u32),
    ) -> Result<(), UiError> {
        let (w, h) = size;
        if w == 0 || h == 0 {
            return Err(UiError::Skin(format!("skin size {w}x{h} must be non-zero")));
        }
        let max = device.wgpu().limits().max_texture_dimension_2d;
        if w > max || h > max {
            return Err(UiError::Skin(format!(
                "skin size {w}x{h} exceeds max texture size {max}"
            )));
        }
        let expected = u64::from(w) * u64::from(h) * 4;
        if usize::try_from(expected) != Ok(pixels.len()) {
            return Err(UiError::Skin(format!(
                "skin size {w}x{h} needs {expected} bytes, got {}",
                pixels.len()
            )));
        }
        let premultiplied: Vec<u8> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&rgba| Rgba(rgba).premultiplied_srgb())
            .collect();
        let parts = (&self.screen, &self.sampler);
        self.group = skin_group(device, &self.pipeline, parts, (&premultiplied, size));
        Ok(())
    }

    /// Uploads `laid`'s boxes and text for the next `record`.
    pub fn prepare(
        &mut self,
        device: &Device,
        fonts: &mut Fonts,
        laid: &Laid,
    ) -> Result<(), UiError> {
        self.drawn = 0;
        let (gpu, queue) = (device.wgpu(), device.queue());
        let (width, height) = laid.screen.size;
        let srgb = device.format(self.output).is_srgb();
        let srgb = if srgb { 1.0 } else { 0.0 };
        let screen = [float(width), float(height), srgb, 0.0];
        queue.write_buffer(&self.screen, 0, bytemuck::bytes_of(&screen));
        self.viewport.update(queue, Resolution { width, height });
        if !has_content(laid) {
            self.atlas.trim();
            return Ok(());
        }
        let scale = laid.screen.scale();
        let mut quads = Vec::new();
        let mut texts = laid.texts.as_slice();
        let mut drawn = 0;
        for boxes in laid.boxes.chunk_by(|a, b| a.layer == b.layer) {
            let at = boxes.first().map_or(0, |placed| placed.layer);
            let (own, above) = texts.split_at(texts.partition_point(|text| text.layer <= at));
            texts = above;
            if self.layers.len() == drawn {
                let samples = wgpu::MultisampleState::default();
                let text = TextRenderer::new(&mut self.atlas, gpu, samples, None);
                self.layers.push(Layer { quads: 0..0, text });
            }
            let Some(layer) = self.layers.get_mut(drawn) else {
                break;
            };
            let looks = boxes.iter().filter_map(|b| Some((b.rect, b.look?)));
            let first = count(&quads);
            quads.extend(looks.map(|(rect, look)| Quad::new(rect, &look, scale)));
            layer.quads = first..count(&quads);
            layer
                .text
                .prepare(
                    gpu,
                    queue,
                    &mut fonts.system,
                    &mut self.atlas,
                    &self.viewport,
                    own.iter().map(|text| text_area(text, laid)),
                    &mut fonts.glyphs,
                )
                .map_err(|e| UiError::Text(e.to_string()))?;
            drawn += 1;
        }
        self.upload_quads(gpu, queue, &quads);
        self.drawn = drawn;
        self.atlas.trim();
        Ok(())
    }

    fn upload_quads(&mut self, gpu: &wgpu::Device, queue: &wgpu::Queue, quads: &[Quad]) {
        if quads.is_empty() {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(quads);
        let needed = wgpu::BufferAddress::try_from(bytes.len()).unwrap_or(u64::MAX);
        let had = self.quads.as_ref().map_or(0, wgpu::Buffer::size);
        let kept = self.quads.take().filter(|_| had >= needed);
        let quads = kept.unwrap_or_else(|| {
            let doubled = had.saturating_mul(2).min(gpu.limits().max_buffer_size);
            let usage = BufferUsages::VERTEX | BufferUsages::COPY_DST;
            buffer(gpu, "hud quads", needed.max(doubled), usage)
        });
        queue.write_buffer(&quads, 0, bytes);
        self.quads = Some(quads);
    }
}

fn count(quads: &[Quad]) -> u32 {
    u32::try_from(quads.len()).unwrap_or(u32::MAX)
}

fn has_content(laid: &Laid) -> bool {
    laid.boxes.iter().any(|b| b.look.is_some())
        || laid
            .texts
            .iter()
            .any(|t| t.buffer.layout_runs().any(|run| !run.glyphs.is_empty()))
}

fn text_area<'a>(text: &'a crate::layout::Shaped, laid: &Laid) -> TextArea<'a> {
    let scale = laid.screen.scale();
    let [r, g, b, a] = text.colour.0;
    TextArea {
        buffer: &text.buffer,
        left: text.rect.x * scale,
        top: text.rect.y * scale,
        scale: 1.0,
        bounds: TextBounds {
            left: 0,
            top: 0,
            right: i32::try_from(laid.screen.size.0).unwrap_or(i32::MAX),
            bottom: i32::try_from(laid.screen.size.1).unwrap_or(i32::MAX),
        },
        default_color: Color::rgba(r, g, b, a),
        custom_glyphs: &[],
    }
}

impl Module for Hud {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.render_error = None;
        let layers = self.layers.get(..self.drawn).unwrap_or_default();
        if layers.is_empty() {
            return;
        }
        let mut pass = frame.pass("hud", Some(Attach::keep(self.output)), None);
        for layer in layers {
            if let (Some(quads), false) = (&self.quads, layer.quads.is_empty()) {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.group, &[]);
                pass.set_vertex_buffer(0, quads.slice(..));
                pass.draw(0..4, layer.quads.clone());
            }
            if let Err(err) = layer.text.render(&self.atlas, &self.viewport, &mut pass) {
                self.render_error
                    .get_or_insert_with(|| UiError::Text(err.to_string()));
            }
        }
    }
}
