use super::{Binding, Reads, Recipe, coated, depth, pipeline, skinned, wgsl};
use crate::{Attach, Device, Frame, Pass, Target};
use wgpu::{CompareFunction, RenderPipeline, TextureFormat};

/// A pass over the scene's surfaces as data: its colour target, its depth test, its shaders as WGSL parts and what they read.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub label: &'static str,
    pub target: TextureFormat,
    /// Which depths it draws at; it writes them unless they must be equal.
    pub depth: CompareFunction,
    /// What it reads at group 2, with each draw's material at group 1; `None` binds neither.
    pub reads: Option<&'static [Binding]>,
    /// Whether it binds the scene's effects, after every other group.
    pub effects: bool,
    /// The meshes' shader, from `vs_main`.
    pub solid: &'static [&'static str],
    /// The fibres' shader, from `vs_coat`; with `reads` the bent meshes' too, from `vs_skinned`, which `solid` draws without.
    pub coat: &'static [&'static str],
}

type Make = fn(&wgpu::Device, Recipe) -> RenderPipeline;
type Draw<'f> = fn(&mut Pass<'f>, Option<u32>);

/// The pass of a `Surface`: a pipeline each for the scene's meshes, bent meshes and fibres, made on its first use.
pub struct SurfacePass {
    surface: Surface,
    reads: Option<Reads>,
    made: [Option<RenderPipeline>; 3],
}

impl SurfacePass {
    /// The pass with no pipeline yet, or with the meshes' when the surface has no effects.
    #[must_use]
    pub fn new(device: &Device, surface: Surface) -> Self {
        let own = |reads| Reads::new(device.wgpu(), surface.label, reads);
        let mut made = Self {
            surface,
            reads: surface.reads.map(own),
            made: [None, None, None],
        };
        made.grow(device, [!surface.effects, false, false]);
        made
    }

    fn grow(&mut self, device: &Device, drawn: [bool; 3]) {
        let (surface, label) = (self.surface, self.surface.label);
        let mut layouts = vec![device.scene_layout()];
        if let Some(reads) = &self.reads {
            layouts.extend([device.material_layout(), &reads.layout]);
        }
        layouts.extend(surface.effects.then(|| device.effects_layout()));
        let kinds: [(Make, _); 3] = [
            (pipeline, surface.solid),
            (skinned, surface.coat),
            (coated, surface.coat),
        ];
        for ((slot, drawn), (make, parts)) in self.made.iter_mut().zip(drawn).zip(kinds) {
            if drawn && slot.is_none() {
                let depth = depth(surface.depth != CompareFunction::Equal, surface.depth);
                let recipe = Recipe {
                    layouts: &layouts,
                    ..Recipe::mesh(label, wgsl(label, parts), surface.target, depth)
                };
                *slot = Some(make(device.wgpu(), recipe));
            }
        }
    }

    /// Draws the scene into a colour and a depth in one pass, for two surfaces that read nothing: through this one what a cutaway leaves whole, and through `cut`, which binds the effects, what it may open and every fibre.
    pub fn record_beside(&mut self, frame: &mut Frame<'_>, to: [Attach; 2], cut: &mut Self) {
        let (_, fibres) = frame.figures();
        self.grow(frame, [true, false, false]);
        cut.grow(frame, [true, false, fibres]);
        let [colour, depth] = to.map(Some);
        let mut pass = frame.pass(self.surface.label, colour, depth);
        pass.bind_scene(0);
        let [whole, _, _] = &self.made;
        let [cut, _, coat] = &cut.made;
        if let Some(whole) = whole {
            pass.set_pipeline(whole);
            pass.draw_uncut();
        }
        if let Some(cut) = cut {
            pass.set_pipeline(cut);
            pass.bind_scene(0);
            pass.bind_effects(1);
            pass.draw_cut();
        }
        if let Some(coat) = coat {
            pass.set_pipeline(coat);
            pass.draw_coats(None);
        }
    }

    /// Draws the scene into a colour and a depth, its `reads` in the order of the texture bindings.
    pub fn record(&mut self, frame: &mut Frame<'_>, to: [Attach; 2], reads: &[Target]) {
        let (bent, fibres) = frame.figures();
        let own = self.reads.as_ref();
        let own = own.map(|own| own.bind(frame, reads, [0.0; 4]));
        let (material, effects, whole): (_, _, Draw<'_>) = match own {
            Some(_) => (Some(1), 3, Pass::draw_rigid),
            None => (None, 1, Pass::draw_scene),
        };
        self.grow(frame, [true, bent && own.is_some(), fibres]);
        let [colour, depth] = to.map(Some);
        let mut pass = frame.pass(self.surface.label, colour, depth);
        pass.bind_scene(0);
        if own.is_some() {
            pass.set_bind_group(2, &own, &[]);
        }
        if self.surface.effects {
            pass.bind_effects(effects);
        }
        let draws = [whole, Pass::draw_skinned, Pass::draw_coats];
        for (made, draw) in self.made.iter().zip(draws) {
            if let Some(made) = made {
                pass.set_pipeline(made);
                draw(&mut pass, material);
            }
        }
    }
}
