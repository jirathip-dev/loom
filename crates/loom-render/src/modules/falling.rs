use crate::recipe::{
    Binding, EFFECTS, FullscreenPass, OVER_LIT, Recipe, Shared, depth, group, layout,
    pipeline_into, wgsl,
};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use std::collections::BTreeMap;
use wgpu::{BindGroupLayout, CompareFunction, RenderPipeline, TextureFormat};

const OPEN: TextureFormat = TextureFormat::R16Float;

/// Drops and flakes in a box before the eye, over the settled image: they move too fast to be smoothed over frames. What falls before the sky goes into `light` as well and thins the sky's `share`, so `Tone` exposes it as it does before a surface.
pub struct Falling {
    hdr: Target,
    depth: Target,
    cover: Target,
    light: Target,
    share: Target,
    open: Target,
    format: TextureFormat,
    opened: FullscreenPass,
    reads: BindGroupLayout,
    pipelines: BTreeMap<usize, RenderPipeline>,
}

impl Falling {
    /// Falls over `hdr` before what `depth` holds, except under what `cover` shows from above.
    pub fn new(
        device: &mut Device,
        hdr: Target,
        depth: Target,
        cover: Target,
        [light, share]: [Target; 2],
    ) -> Self {
        let open = include_str!("../shaders/falling_open.wgsl");
        let recipe = Recipe::screen("falling", open, OPEN);
        Self {
            hdr,
            depth,
            cover,
            light,
            share,
            open: device.target(TargetSpec::screen("open", OPEN)),
            format: device.format(hdr),
            opened: FullscreenPass::on_use(device, &[Binding::Texels], Shared::Effects, recipe),
            reads: layout(device.wgpu(), "falling", &[Binding::Depth, Binding::Texels]),
            pipelines: BTreeMap::new(),
        }
    }

    fn pipeline(&self, device: &Device, targets: usize) -> RenderPipeline {
        let own = include_str!("../shaders/falling.wgsl");
        let recipe = Recipe {
            layouts: &[device.scene_layout(), &self.reads, device.effects_layout()],
            depth: Some(depth(false, CompareFunction::LessEqual)),
            blend: Some(OVER_LIT),
            ..Recipe::fullscreen("falling", wgsl("falling", &[EFFECTS, own]), self.format)
        };
        pipeline_into(device.wgpu(), recipe, &[self.format].repeat(targets))
    }
}

impl Module for Falling {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let [drops, flakes] = frame.features().weather.falling();
        if drops + flakes == 0 {
            return;
        }
        let light = if frame.wrote(self.light) {
            Attach::keep(self.light)
        } else {
            Attach::clear(self.light)
        };
        let to = [Attach::keep(self.hdr), light, Attach::keep(self.share)];
        let to = if frame.wrote(self.share) {
            &to[..]
        } else {
            &to[..2]
        };
        let made = self.pipelines.remove(&to.len());
        let made = made.unwrap_or_else(|| self.pipeline(frame, to.len()));
        let made = self.pipelines.entry(to.len()).or_insert(made);
        self.opened
            .record(frame, Attach::clear(self.open), &[self.hdr]);
        let reads = [frame.read(self.cover), frame.read(self.open)];
        let around = group(frame.wgpu(), &self.reads, &reads);
        let mut pass = frame.pass_into("falling", to, Some(Attach::read(self.depth)));
        pass.set_pipeline(made);
        pass.bind_scene(0);
        pass.set_bind_group(1, &around, &[]);
        pass.bind_effects(2);
        for (first, count) in [(0, drops), (1 << 16, flakes)] {
            if count > 0 {
                pass.draw(0..6, first..first + count);
            }
        }
    }
}
