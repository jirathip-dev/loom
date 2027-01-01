use crate::coat::{float, whole};
use crate::recipe::{HDR, extent};
use std::sync::OnceLock;
use wgpu::TextureFormat;

/// A texture in one device's table, drawn into by one module and read by others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target(usize);

/// What a target is: its label in the pass log, its format and its size.
#[derive(Clone, Copy, Debug)]
pub struct TargetSpec {
    pub label: &'static str,
    pub format: TextureFormat,
    pub extent: Extent,
}

impl TargetSpec {
    /// A target of the size the scene is drawn at.
    #[must_use]
    pub fn screen(label: &'static str, format: TextureFormat) -> Self {
        Self {
            label,
            format,
            extent: Extent::Screen,
        }
    }

    /// The screen's size, each side halved `times` times.
    #[must_use]
    pub fn halved(label: &'static str, format: TextureFormat, times: u32) -> Self {
        Self {
            extent: Extent::Halved(times),
            ..Self::screen(label, format)
        }
    }

    pub(super) fn shown(label: &'static str, format: TextureFormat) -> Self {
        Self {
            extent: Extent::Shown,
            ..Self::screen(label, format)
        }
    }

    /// A size of its own, that a resize leaves alone.
    #[must_use]
    pub fn fixed(
        label: &'static str,
        format: TextureFormat,
        (width, height): (u32, u32),
        layers: u32,
    ) -> Self {
        Self {
            extent: Extent::Fixed {
                width,
                height,
                layers,
            },
            ..Self::screen(label, format)
        }
    }

    /// One texel of zeros, for a pass to read in place of a target it was given none of.
    #[must_use]
    pub fn blank() -> Self {
        Self::fixed("blank", HDR, (1, 1), 1)
    }
}

/// A target's size: the scene's as drawn or a part of it, the output's, both made again on a resize, or its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Screen,
    Halved(u32),
    Shown,
    Fixed {
        width: u32,
        height: u32,
        layers: u32,
    },
}

struct Entry {
    spec: TargetSpec,
    made: OnceLock<(wgpu::Texture, wgpu::TextureView)>,
    written: u64,
    keeps: bool,
}

pub(super) struct Table {
    device: wgpu::Device,
    pub(super) shown: (u32, u32),
    pub(super) scale: f32,
    entries: Vec<Entry>,
    submitted: u64,
}

fn size_of(spec: TargetSpec, (shown, size): ((u32, u32), (u32, u32))) -> wgpu::Extent3d {
    match spec.extent {
        Extent::Shown => extent(shown),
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
    }
}

fn make(
    device: &wgpu::Device,
    size: wgpu::Extent3d,
    spec: TargetSpec,
) -> (wgpu::Texture, wgpu::TextureView) {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT
        .union(wgpu::TextureUsages::TEXTURE_BINDING)
        .union(wgpu::TextureUsages::COPY_SRC);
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
    pub(super) fn new(device: wgpu::Device, shown: (u32, u32)) -> Self {
        Self {
            device,
            shown,
            scale: 1.0,
            entries: Vec::new(),
            submitted: 0,
        }
    }

    pub(super) fn add(&mut self, spec: TargetSpec) -> Target {
        self.entries.push(Entry {
            spec,
            made: OnceLock::new(),
            written: 0,
            keeps: false,
        });
        Target(self.entries.len() - 1)
    }

    pub(super) fn drawn(&self) -> (u32, u32) {
        let (width, height) = self.shown;
        let share = |side: u32| whole(float(side) * self.scale).max(1);
        (share(width), share(height))
    }

    pub(super) fn remake(&mut self) {
        for entry in &mut self.entries {
            if !matches!(entry.spec.extent, Extent::Fixed { .. }) {
                entry.made = OnceLock::new();
                entry.keeps = false;
            }
        }
    }

    /// Draws the scene at `scale` from now on. A history that the last frame left keeps its image and the size it had, for the next frame to read.
    pub(super) fn rescale(&mut self, scale: f32) {
        self.scale = scale;
        for entry in &mut self.entries {
            let drawn = matches!(entry.spec.extent, Extent::Screen | Extent::Halved(_));
            if drawn && !entry.keeps {
                entry.made = OnceLock::new();
            }
        }
    }

    /// Makes `target` again if it still has the size of another scale, before it is drawn into.
    pub(super) fn fit(&mut self, target: Target) {
        let sizes = (self.shown, self.drawn());
        if let Some(entry) = self.entries.get_mut(target.0) {
            let size = size_of(entry.spec, sizes);
            let fits = |(texture, _): &(wgpu::Texture, _)| texture.size() == size;
            if !entry.made.get().is_none_or(fits) {
                entry.made = OnceLock::new();
            }
        }
    }

    /// Says that `history` holds an image for the next frame to read.
    pub(super) fn keeps(&mut self, history: Target) {
        if let Some(entry) = self.entries.get_mut(history.0) {
            entry.keeps = true;
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "a Target is made only by this table, which never shrinks"
    )]
    fn entry(&self, target: Target) -> &Entry {
        &self.entries[target.0]
    }

    pub(super) fn swap(&mut self, [one, other]: [Target; 2]) {
        if let Ok([one, other]) = self.entries.get_disjoint_mut([one.0, other.0]) {
            std::mem::swap(&mut one.made, &mut other.made);
        }
    }

    /// Leaves in the second of each pair what the first held, and in the first nothing that a frame wrote.
    pub(super) fn give(&mut self, pairs: &[[Target; 2]]) {
        for pair in pairs {
            self.swap(*pair);
        }
        for [image, history] in pairs {
            self.keeps(*history);
            if pairs.iter().any(|[_, history]| history == image) {
                continue;
            }
            self.fit(*image);
            if let Some(entry) = self.entries.get_mut(image.0) {
                (entry.written, entry.keeps) = (0, false);
            }
        }
    }

    /// The texture of `target` if it still holds what a frame wrote.
    pub(super) fn left(&self, target: Target) -> Option<&wgpu::Texture> {
        let entry = self.entry(target);
        let made = entry.made.get().filter(|_| entry.written > 0);
        made.map(|(texture, _)| texture)
    }

    fn made(&self, target: Target) -> &(wgpu::Texture, wgpu::TextureView) {
        let entry = self.entry(target);
        entry.made.get_or_init(|| {
            let size = size_of(entry.spec, (self.shown, self.drawn()));
            make(&self.device, size, entry.spec)
        })
    }

    /// Leaves every target as if no frame had written it.
    pub(super) fn forget(&mut self) {
        for entry in &mut self.entries {
            entry.written = 0;
        }
    }

    /// Counts a submitted frame, which wrote each of `wrote`.
    pub(super) fn submitted(&mut self, wrote: &[Target]) {
        self.submitted += 1;
        for target in wrote {
            if let Some(entry) = self.entries.get_mut(target.0) {
                entry.written = self.submitted;
            }
        }
    }

    pub(super) fn written(&self, target: Target) -> u64 {
        self.entry(target).written
    }

    pub(super) fn last_wrote(&self, target: Target) -> bool {
        self.submitted > 0 && self.written(target) == self.submitted
    }

    pub(super) fn spec(&self, target: Target) -> TargetSpec {
        self.entry(target).spec
    }

    pub(super) fn texture(&self, target: Target) -> &wgpu::Texture {
        &self.made(target).0
    }

    pub(super) fn view(&self, target: Target) -> &wgpu::TextureView {
        &self.made(target).1
    }

    pub(super) fn layer(&self, target: Target, layer: u32) -> wgpu::TextureView {
        self.texture(target)
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                ..wgpu::TextureViewDescriptor::default()
            })
    }
}
