use crate::{Fonts, Laid, Look, Rect, Rgba, UiError, float};
use glyphon::{
    Cache, Color, ColorMode, Resolution, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport,
};
use loom_render::wgpu::{self, util::DeviceExt};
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
    layout: wgpu::BindGroupLayout,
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

fn bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("hud"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hud"),
        source: wgpu::ShaderSource::Wgsl(QUAD_WGSL.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("hud"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hud"),
        layout: Some(&layout),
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
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (layout, screen, sampler): (&wgpu::BindGroupLayout, &wgpu::Buffer, &wgpu::Sampler),
    (pixels, size): (&[u8], (u32, u32)),
) -> wgpu::BindGroup {
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("hud skin"),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        pixels,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hud"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: screen.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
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
        let layout = bind_layout(gpu);
        let screen = gpu.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hud screen"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = gpu.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("hud skin"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let group = skin_group(
            gpu,
            queue,
            (&layout, &screen, &sampler),
            (&[255; 4], (1, 1)),
        );
        let cache = Cache::new(gpu);
        let mode = text_color_mode(format);
        Self {
            output,
            pipeline: pipeline(gpu, &layout, format),
            group,
            layout,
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
        let expected = usize::try_from(w)
            .ok()
            .and_then(|w| usize::try_from(h).ok().and_then(|h| w.checked_mul(h)))
            .and_then(|n| n.checked_mul(4));
        if expected != Some(pixels.len()) {
            return Err(UiError::Skin(format!(
                "skin size {w}x{h} needs {} bytes, got {}",
                expected.map_or_else(|| "overflow".to_owned(), |n| n.to_string()),
                pixels.len()
            )));
        }
        let premultiplied: Vec<u8> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&rgba| Rgba(rgba).premultiplied_srgb())
            .collect();
        let parts = (&self.layout, &self.screen, &self.sampler);
        self.group = skin_group(device.wgpu(), device.queue(), parts, (&premultiplied, size));
        Ok(())
    }

    /// Uploads `laid`'s boxes and text for the next `record`.
    pub fn prepare(
        &mut self,
        device: &Device,
        fonts: &mut Fonts,
        laid: &Laid,
    ) -> Result<(), UiError> {
        self.prepare_with(device, fonts, laid, |at, text, atlas, viewport, fonts| {
            let areas = laid
                .texts
                .iter()
                .filter(|t| t.layer == at)
                .map(|t| text_area(t, laid));
            text.prepare(
                device.wgpu(),
                device.queue(),
                &mut fonts.system,
                atlas,
                viewport,
                areas,
                &mut fonts.glyphs,
            )
            .map_err(|e| UiError::Text(e.to_string()))
        })
    }

    fn reset_layers(&mut self, gpu: &wgpu::Device, count: usize) {
        self.drawn = 0;
        for layer in &mut self.layers {
            layer.quads = 0..0;
        }
        while self.layers.len() < count {
            let text = TextRenderer::new(
                &mut self.atlas,
                gpu,
                wgpu::MultisampleState::default(),
                None,
            );
            self.layers.push(Layer { quads: 0..0, text });
        }
    }

    fn upload_quads(&mut self, gpu: &wgpu::Device, queue: &wgpu::Queue, quads: &[Quad]) {
        if quads.is_empty() {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(quads);
        let needed = wgpu::BufferAddress::try_from(bytes.len()).unwrap_or(u64::MAX);
        if self.quads.as_ref().is_none_or(|buf| buf.size() < needed) {
            let max = gpu.limits().max_buffer_size;
            let prev = self.quads.as_ref().map_or(0, wgpu::Buffer::size);
            let size = needed.max(prev.saturating_mul(2).min(max));
            self.quads = Some(gpu.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hud quads"),
                size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buf) = &self.quads {
            queue.write_buffer(buf, 0, bytes);
        }
    }

    fn prepare_with(
        &mut self,
        device: &Device,
        fonts: &mut Fonts,
        laid: &Laid,
        mut text_step: impl FnMut(
            u32,
            &mut TextRenderer,
            &mut TextAtlas,
            &Viewport,
            &mut Fonts,
        ) -> Result<(), UiError>,
    ) -> Result<(), UiError> {
        let (gpu, queue) = (device.wgpu(), device.queue());
        let (w, h) = laid.screen.size;
        let srgb = if device.format(self.output).is_srgb() {
            1.0
        } else {
            0.0
        };
        queue.write_buffer(
            &self.screen,
            0,
            bytemuck::cast_slice(&[float(w), float(h), srgb, 0.0]),
        );
        self.viewport.update(
            queue,
            Resolution {
                width: w,
                height: h,
            },
        );
        if !has_content(laid) {
            self.reset_layers(gpu, 0);
            self.atlas.trim();
            return Ok(());
        }
        let count = laid.layers();
        let count_usize = usize::try_from(count).unwrap_or(0);
        self.reset_layers(gpu, count_usize);
        let mut quads = Vec::new();
        let mut ranges = Vec::with_capacity(count_usize);
        for at in 0..count {
            let range = layer_quads(laid, at, &mut quads);
            if let Some(layer) = self
                .layers
                .get_mut(usize::try_from(at).unwrap_or(usize::MAX))
            {
                text_step(at, &mut layer.text, &mut self.atlas, &self.viewport, fonts)?;
            }
            ranges.push(range);
        }
        self.upload_quads(gpu, queue, &quads);
        for (layer, range) in self.layers.iter_mut().zip(ranges) {
            layer.quads = range;
        }
        self.drawn = count_usize;
        self.atlas.trim();
        Ok(())
    }
}

fn has_content(laid: &Laid) -> bool {
    laid.boxes.iter().any(|b| b.look.is_some())
        || laid
            .texts
            .iter()
            .any(|t| t.buffer.layout_runs().any(|run| !run.glyphs.is_empty()))
}

fn layer_quads(laid: &Laid, at: u32, quads: &mut Vec<Quad>) -> std::ops::Range<u32> {
    let scale = laid.screen.scale();
    let first = u32::try_from(quads.len()).unwrap_or(u32::MAX);
    quads.extend(
        laid.boxes
            .iter()
            .filter(|b| b.layer == at)
            .filter_map(|b| b.look.map(|look| Quad::new(b.rect, &look, scale))),
    );
    first..u32::try_from(quads.len()).unwrap_or(u32::MAX)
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
