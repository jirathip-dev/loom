use std::sync::OnceLock;

/// A texture in one device's table, drawn into by one module and read by others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target(usize);

/// What a target is: its label in the pass log, its format and its size.
#[derive(Clone, Copy, Debug)]
pub struct TargetSpec {
    pub label: &'static str,
    pub format: wgpu::TextureFormat,
    pub extent: Extent,
}

/// A target's size: the screen's or a part of it, made again on a resize, or its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Screen,
    Halved(u32),
    Fixed {
        width: u32,
        height: u32,
        layers: u32,
    },
}

struct Entry {
    spec: TargetSpec,
    made: OnceLock<(wgpu::Texture, wgpu::TextureView)>,
}

/// The targets, each made on its first use, so one no pass touches takes no memory.
pub struct Table {
    device: wgpu::Device,
    size: (u32, u32),
    entries: Vec<Entry>,
}

pub fn extent((width, height): (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    }
}

fn make(
    device: &wgpu::Device,
    size: (u32, u32),
    spec: TargetSpec,
) -> (wgpu::Texture, wgpu::TextureView) {
    let size = match spec.extent {
        Extent::Screen => extent(size),
        Extent::Halved(times) => extent((
            size.0.checked_shr(times).unwrap_or(0),
            size.1.checked_shr(times).unwrap_or(0),
        )),
        Extent::Fixed {
            width,
            height,
            layers,
        } => wgpu::Extent3d {
            depth_or_array_layers: layers.max(1),
            ..extent((width, height))
        },
    };
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC;
    if !spec.format.is_depth_stencil_format() {
        usage |= wgpu::TextureUsages::COPY_DST;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(spec.label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: spec.format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

impl Table {
    pub fn new(device: wgpu::Device, size: (u32, u32)) -> Self {
        Self {
            device,
            size,
            entries: Vec::new(),
        }
    }

    pub fn add(&mut self, spec: TargetSpec) -> Target {
        self.entries.push(Entry {
            spec,
            made: OnceLock::new(),
        });
        Target(self.entries.len() - 1)
    }

    pub fn resize(&mut self, size: (u32, u32)) {
        self.size = size;
        for entry in &mut self.entries {
            if !matches!(entry.spec.extent, Extent::Fixed { .. }) {
                entry.made = OnceLock::new();
            }
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "a Target is made only by this table, which never shrinks"
    )]
    fn entry(&self, target: Target) -> &Entry {
        &self.entries[target.0]
    }

    fn made(&self, target: Target) -> &(wgpu::Texture, wgpu::TextureView) {
        let entry = self.entry(target);
        entry
            .made
            .get_or_init(|| make(&self.device, self.size, entry.spec))
    }

    pub fn spec(&self, target: Target) -> TargetSpec {
        self.entry(target).spec
    }

    pub fn texture(&self, target: Target) -> &wgpu::Texture {
        &self.made(target).0
    }

    pub fn view(&self, target: Target) -> &wgpu::TextureView {
        &self.made(target).1
    }

    pub fn layer(&self, target: Target, layer: u32) -> wgpu::TextureView {
        self.texture(target)
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..wgpu::TextureViewDescriptor::default()
            })
    }
}
