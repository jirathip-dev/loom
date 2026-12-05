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
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

#[derive(Default)]
pub struct Table {
    entries: Vec<Entry>,
}

pub fn extent((width, height): (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    }
}

fn make(device: &wgpu::Device, size: (u32, u32), spec: TargetSpec) -> Entry {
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
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(spec.label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: spec.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Entry {
        spec,
        texture,
        view,
    }
}

impl Table {
    pub fn add(&mut self, device: &wgpu::Device, size: (u32, u32), spec: TargetSpec) -> Target {
        self.entries.push(make(device, size, spec));
        Target(self.entries.len() - 1)
    }

    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        for entry in &mut self.entries {
            if !matches!(entry.spec.extent, Extent::Fixed { .. }) {
                *entry = make(device, size, entry.spec);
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

    pub fn spec(&self, target: Target) -> TargetSpec {
        self.entry(target).spec
    }

    pub fn texture(&self, target: Target) -> &wgpu::Texture {
        &self.entry(target).texture
    }

    pub fn view(&self, target: Target) -> &wgpu::TextureView {
        &self.entry(target).view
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
