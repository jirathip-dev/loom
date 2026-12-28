use crate::take::{Body, Copied, Corner, Frame, Mesh, Moment, Picture, Thing, World};
use loom_render::{
    Device, GpuError, HandedDraw, Handout, Identity, Mat4, MaterialId, MeshId, Scene, TextureId,
    Vec3, Vertex,
};
use std::collections::{BTreeSet, HashMap};

mod bend;
mod coats;
mod lens;
mod light;
mod missing;
mod paint;

pub use missing::Missing;

/// Turns the scenes of a film, all made for one GPU, into what a `Painter` draws, each mesh, texture and material once. A frame it makes looks the same whichever frames it made before.
#[derive(Debug, Default)]
pub struct Reel {
    /// All that the frames made so far draw: give it to a `Painter` after the last of them.
    pub world: World,
    /// What those frames lack of their scenes.
    pub missing: BTreeSet<Missing>,
    gpu: Option<Identity>,
    meshes: HashMap<MeshId, usize>,
    pictures: HashMap<TextureId, usize>,
    surfaces: HashMap<MaterialId, usize>,
    square: Option<usize>,
    coats: coats::Coats,
}

fn rows(place: Mat4) -> [[f32; 4]; 3] {
    let [x, y, z, _] = place.transpose().to_cols_array_2d();
    [x, y, z]
}

fn square([x, y, z]: [Vec3; 3], at: [f32; 3]) -> [[f32; 4]; 3] {
    let column = |[x, y, z]: [f32; 3], w| [x, y, z, w];
    let [x, y, z] = [x, y, z].map(|way| column(way.to_array(), 0.0));
    rows(Mat4::from_cols_array_2d(&[x, y, z, column(at, 1.0)]))
}

fn corner(from: &Vertex) -> Corner {
    let Vertex {
        at,
        normal,
        uv,
        colour,
    } = *from;
    Corner {
        at,
        normal,
        uv,
        colour,
    }
}

fn once<T: PartialEq>(all: &mut Vec<T>, one: T) -> usize {
    all.iter().position(|own| *own == one).unwrap_or_else(|| {
        all.push(one);
        all.len() - 1
    })
}

impl Reel {
    /// The frame `number` of a film, of `samples` ways of light a pixel, from what `moment` made of the scenes its open shutter sees, in order. Its `grain` is 0: a caller that lets a pixel stop sooner sets it.
    pub fn frame(
        &mut self,
        device: &Device,
        mut moments: Vec<Moment>,
        (number, samples): (u32, u32),
    ) -> Frame {
        self.coats.settle(&mut self.world, &mut moments);
        let (width, height) = device.shown();
        Frame {
            size: [width, height],
            samples,
            grain: 0.0,
            number,
            moments,
        }
    }

    /// All that is drawn of `scene`, as plain data: what the scene drew may be freed after it. `device` is the one the scene was made for, and draws nothing; one that is not the device of the moments before is `GpuError::OtherGpu`, as its meshes and materials have the same ids.
    pub fn moment(&mut self, device: &mut Device, scene: &Scene) -> Result<Moment, GpuError> {
        let own = device.identity();
        if self.gpu.get_or_insert_with(|| own.clone()) != own {
            return Err(GpuError::OtherGpu);
        }
        let out = device.hand_out(scene)?;
        self.told(&out);
        let mut things = Vec::new();
        for draw in &out.draws {
            self.draw(device, &out, draw, &mut things)?;
        }
        for coat in &out.coats {
            things.push(self.coat(device, coat)?);
        }
        self.particles(&out, &mut things);
        self.falling(&out, &mut things);
        let decals = self.decals(device, &out)?;
        Ok(Moment {
            lens: self.lens(device, &out.eye, out.look.focus),
            studio: light::studio(device, &out, decals)?,
            things,
        })
    }

    fn mesh(&mut self, device: &Device, id: MeshId) -> Result<usize, GpuError> {
        if let Some(which) = self.meshes.get(&id) {
            return Ok(*which);
        }
        let (vertices, indices) = device.mesh_back(id)?;
        let corners = vertices.iter().map(corner).collect();
        let which = once(&mut self.world.meshes, Mesh { corners, indices });
        self.meshes.insert(id, which);
        Ok(which)
    }

    fn picture(&mut self, device: &Device, id: TextureId) -> Result<Option<usize>, GpuError> {
        if let Some(which) = self.pictures.get(&id) {
            return Ok(Some(*which));
        }
        let Some(own) = device.texture_back(id)? else {
            return Ok(None);
        };
        let (width, height) = own.size;
        self.world.pictures.push(Picture {
            size: [width, height],
            texels: own.texels.as_chunks::<4>().0.to_vec(),
        });
        let which = self.world.pictures.len() - 1;
        self.pictures.insert(id, which);
        Ok(Some(which))
    }

    fn draw(
        &mut self,
        device: &Device,
        out: &Handout,
        draw: &HandedDraw,
        things: &mut Vec<Thing>,
    ) -> Result<(), GpuError> {
        let which = self.mesh(device, draw.mesh)?;
        let surface = self.surface(device, draw.material)?;
        let placed = out.placed.get(draw.instances.clone()).unwrap_or_default();
        let own = self.world.meshes.get(which);
        let own = own.map_or(&[][..], |mesh| &mesh.corners);
        let (mut stiff, mut posed, mut corners) = (Vec::new(), Vec::new(), Vec::new());
        for one in placed.iter().filter(|one| one.place.is_finite()) {
            let copy = Copied {
                place: rows(one.place),
                tint: one.tint,
            };
            if draw.bent.is_none() && bend::is_stiff(one) {
                stiff.push(copy);
            } else {
                posed.push(copy);
                bend::posed(own, draw.bent.as_deref(), one, &mut corners);
            }
        }
        let bodies = [
            (Body::Mesh(which), stiff),
            (Body::Posed(which, corners), posed),
        ];
        let bodies = bodies.into_iter().filter(|(_, copies)| !copies.is_empty());
        things.extend(bodies.map(|(body, copies)| Thing {
            body,
            surface,
            copies,
            casts: draw.casts,
        }));
        Ok(())
    }
}
