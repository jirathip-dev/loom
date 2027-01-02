use crate::shapes::bytes;
use loom_render::recipe::Binding::{Depth, Texels, Uniform};
use loom_render::recipe::{EFFECTS, Recipe, SCREEN, group, layout, pipeline_into, uniform, wgsl};
use loom_render::wgpu::{self, BindGroupLayout, Buffer, RenderPipeline, TextureFormat};
use loom_render::{Attach, Device, Frame, Target, TargetSpec};

/// Which pixels cast rays in a frame, as WGSL.
pub const FEW: &str = include_str!("shaders/few.wgsl");
const MEMORY: TextureFormat = TextureFormat::Rg16Float;
const REMEMBERED: f32 = 16.0;

/// What every effect reads of the frame: its depth and normals, and how far each pixel moved.
#[derive(Clone, Copy, Debug)]
pub struct Reads {
    pub depth: Target,
    pub normal: Target,
    /// `Motion`'s, drawn before the rays; where it is not, only the eye's own movement is known.
    pub moved: Target,
}

/// The turn of a frame and which part of its pixels casts rays in it.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub turn: u32,
    pub part: u32,
}

impl Turn {
    /// How many columns of `rough` the rays of a picture this wide fill.
    pub fn columns(self, wide: u32) -> u32 {
        if self.part < 2 {
            wide
        } else {
            wide.div_ceil(2)
        }
    }
}

/// The cleanup that every traced effect shares: an effect draws the few rays of a frame into `rough`, and `clean` has what they come to over the pixels about each and the frames before.
pub struct Cleanup {
    pub rough: Target,
    pub clean: Target,
    label: &'static str,
    open: f32,
    memory: Target,
    last: [Target; 2],
    layout: BindGroupLayout,
    settings: Buffer,
    pipeline: RenderPipeline,
}

impl Cleanup {
    /// For an effect whose light has `formats` as its rays are drawn and as it is cleaned, and which is `open` where there is only sky.
    pub fn new(
        device: &mut Device,
        label: &'static str,
        [rough, clean]: [TextureFormat; 2],
        open: f32,
    ) -> Self {
        let mut target = |label, format| device.target(TargetSpec::screen(label, format));
        let (rough, kept) = (target("rough", rough), target("clean", clean));
        let (memory, last) = (target("memory", MEMORY), target("last clean", clean));
        let last = [last, target("last memory", MEMORY)];
        let gpu = device.wgpu();
        let binds = [Texels, Depth, Texels, Texels, Texels, Texels, Uniform];
        let own = layout(gpu, label, &binds);
        let parts = [EFFECTS, SCREEN, FEW, include_str!("shaders/clean.wgsl")];
        let layouts = [&own, device.scene_layout(), device.effects_layout()];
        let recipe = Recipe {
            layouts: &layouts,
            ..Recipe::fullscreen(label, wgsl(label, &parts), clean)
        };
        Self {
            pipeline: pipeline_into(gpu, recipe, &[clean, MEMORY]),
            settings: uniform::<[f32; 4]>(gpu, label),
            layout: own,
            rough,
            clean: kept,
            label,
            open,
            memory,
            last,
        }
    }

    /// Cleans what this frame drew into `rough`, and keeps it for the next.
    pub fn record(&self, frame: &mut Frame<'_>, reads: Reads, Turn { turn, part }: Turn) {
        let known = self.last.iter().all(|own| frame.last_wrote(*own));
        let most = if known { REMEMBERED } else { 0.0 };
        let settings = bytes([turn, part, most.to_bits(), self.open.to_bits()]);
        frame.queue().write_buffer(&self.settings, 0, &settings);
        let blank = frame.blank();
        let held = |target: Target, there: bool| if there { target } else { blank };
        let moved = held(reads.moved, frame.wrote(reads.moved));
        let [light, memory] = self.last.map(|own| held(own, known));
        let normal = reads.normal;
        let texels =
            [self.rough, reads.depth, moved, light, memory, normal].map(|own| frame.read(own));
        let all: Vec<wgpu::BindingResource<'_>> = texels
            .into_iter()
            .chain([self.settings.as_entire_binding()])
            .collect();
        let bound = group(frame.wgpu(), &self.layout, &all);
        let to = [self.clean, self.memory].map(Attach::clear);
        let mut pass = frame.pass_into(self.label, &to, None);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.bind_scene(1);
        pass.bind_effects(2);
        pass.fullscreen();
        drop(pass);
        for (now, last) in [self.clean, self.memory].into_iter().zip(self.last) {
            frame.keep(now, last);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Turn;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn prop_the_rays_of_a_row_fill_its_columns_and_no_more(wide in 1_u32..9000, turn in 0_u32..9) {
            for (part, most) in [(1, wide), (2, wide.div_ceil(2))] {
                let columns = Turn { turn, part }.columns(wide);
                prop_assert_eq!(columns, most);
                let last = columns - 1;
                let first = last * part.min(2);
                prop_assert!(first < wide && first + part >= wide);
            }
        }
    }
}
