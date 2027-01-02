use super::{Missing, Reel, lens, once, rows, square};
use crate::take::{
    Body, Copied, Decal, Kind, Laid, Mesh, Picture, StrandLook, Strands, Surface, Thing,
};
use loom_render::{
    Cel, Device, Finish, Flesh, GpuError, Hair, HandedCoat, HandedFall, Handout, Mat4, Material,
    MaterialId, Particle, PbrSurface, Stylised, Vec3, Vertex, Water,
};

const FLEECE_BEND: f32 = 0.35;
const LOST_AMONG_FIBRES: f32 = 0.45;
const FUZZED: f32 = 0.93;
const FUZZED_BY_SHADE: f32 = 0.12;
const RIBBON: StrandLook = StrandLook {
    root: 0.66,
    rise: 0.5,
    along: 0.4,
    around: 0.42,
    tip: [1.0; 3],
    lift: LOST_AMONG_FIBRES,
};

fn mean(all: impl Iterator<Item = f32>) -> f32 {
    let (sum, many) = all.fold((0.0, 0.0), |(sum, many), own| (sum + own, many + 1.0));
    sum / f32::max(many, 1.0)
}

fn shaded(own: &Picture, bump: bool) -> (f32, bool) {
    let shade = |[.., shade]: &[u8; 4]| f32::from(*shade) / 255.0;
    let [width, _] = own
        .size
        .map(|side| usize::try_from(side).unwrap_or(1).max(1));
    let rows = own.texels.chunks(width);
    let rows = rows.map(|row| mean(row.iter().map(shade)));
    let even = own.texels.iter().all(|[bends @ .., shade]| {
        let first = own.texels.first();
        first.is_some_and(|[flat @ .., first]| first == shade && (!bump || bends == flat))
    });
    (mean(rows), even)
}

fn water(own: Water) -> Surface {
    let Water {
        shallow,
        deep,
        foam,
        wave_scale,
        wave_speed,
        clarity,
    } = own;
    Surface {
        kind: Kind::Water {
            deep,
            foam,
            waves: wave_scale,
            speed: wave_speed,
            clarity,
        },
        colour: shallow,
        ..Surface::default()
    }
}

impl Reel {
    pub(super) fn surface(&mut self, device: &Device, id: MaterialId) -> Result<usize, GpuError> {
        if let Some(which) = self.surfaces.get(&id) {
            return Ok(*which);
        }
        let made = match device.finish(id)? {
            Finish::Material(own) => self.cloth(device, &own)?,
            Finish::Surface(own) => self.solid(device, &own)?,
            Finish::Flesh(own) => self.flesh(device, &own)?,
            Finish::Hair(own) => self.hair(&own),
            Finish::Cel(own) => self.cel(&own),
            Finish::Water(own) => water(own),
            Finish::Translucent(own) => {
                let [r, g, b, opacity] = own.colour;
                let edge = own.edge;
                Surface {
                    kind: Kind::Sheer { opacity, edge },
                    colour: [r, g, b],
                    glow: own.glow,
                    gloss: 0.0,
                    ..Surface::default()
                }
            }
        };
        let which = once(&mut self.world.surfaces, made);
        self.surfaces.insert(id, which);
        Ok(which)
    }

    fn cloth(&mut self, device: &Device, own: &Material) -> Result<Surface, GpuError> {
        let Material {
            colour,
            sheen,
            roughness,
            fuzz,
            fibre,
            stylised,
        } = *own;
        let Stylised {
            wrap,
            hemisphere,
            rim,
            triplanar,
        } = stylised;
        self.lacks([
            (wrap.is_some(), Missing::WrappedLight),
            (hemisphere.is_some(), Missing::TintedAmbient),
            (rim.is_some(), Missing::Rim),
        ]);
        let sides = |by: loom_render::Triplanar| (Laid::Own(by.tiles), FLEECE_BEND);
        let (laid, bump) = triplanar.map_or((Laid::Uv, 1.0), sides);
        Ok(Surface {
            colour,
            roughness,
            sheen,
            fuzz,
            picture: self.picture(device, fibre)?,
            laid,
            bump,
            ..Surface::default()
        })
    }

    fn solid(&mut self, device: &Device, own: &PbrSurface) -> Result<Surface, GpuError> {
        let PbrSurface {
            colour,
            roughness,
            metallic,
            emissive,
            texture,
            world_tiles,
            bump,
            hemisphere,
        } = *own;
        self.lacks([(hemisphere.is_some(), Missing::TintedAmbient)]);
        let laid = if world_tiles > 0.0 {
            Laid::World(world_tiles)
        } else {
            Laid::Uv
        };
        Ok(Surface {
            colour,
            roughness,
            metallic,
            glow: emissive,
            picture: self.picture(device, texture)?,
            laid,
            bump,
            ..Surface::default()
        })
    }

    fn flesh(&mut self, device: &Device, own: &Flesh) -> Result<Surface, GpuError> {
        self.lacks([(true, Missing::LightInSkin)]);
        Ok(Surface {
            colour: own.colour,
            roughness: own.roughness,
            picture: self.picture(device, own.pores)?,
            laid: Laid::Own(own.tiles),
            bump: own.depth,
            ..Surface::default()
        })
    }

    fn cel(&mut self, own: &Cel) -> Surface {
        self.lacks([(true, Missing::DrawnShade)]);
        Surface {
            colour: own.colour,
            roughness: 1.0,
            ..Surface::default()
        }
    }

    fn hair(&mut self, own: &Hair) -> Surface {
        self.lacks([(true, Missing::ShineAlongHair)]);
        Surface {
            colour: own.colour,
            roughness: 1.0,
            ..Surface::default()
        }
    }

    fn shade(&mut self, own: &Surface) -> f32 {
        let picture = own.picture.and_then(|which| self.world.pictures.get(which));
        let (shade, even) = picture.map_or((1.0, true), |picture| shaded(picture, own.bump > 0.0));
        self.lacks([
            (!even, Missing::PatternOnFibres),
            (
                own.glow.iter().any(|light| *light > 0.0),
                Missing::GlowOnFibres,
            ),
            (
                own.metallic > 0.0 || matches!(own.kind, Kind::Water { .. }),
                Missing::ShineOnFibres,
            ),
        ]);
        match own.laid {
            Laid::Own(_) => shade * (FUZZED + FUZZED_BY_SHADE * shade),
            _ => shade,
        }
    }

    pub(super) fn coat(&mut self, device: &Device, coat: &HandedCoat) -> Result<Thing, GpuError> {
        let surface = self.surface(device, coat.material)?;
        let own = self.world.surfaces.get(surface).copied();
        let own = own.unwrap_or_default();
        let paint = Vec3::from_array(own.colour) * self.shade(&own);
        let lifted = |c: f32| c + LOST_AMONG_FIBRES * c * (1.0 - c).max(0.0);
        let colour = |own: &[f32; 3]| (Vec3::from_array(*own) * paint).to_array().map(lifted);
        let strands = Strands {
            steps: coat.steps,
            points: coat.points.clone(),
            colours: coat.colours.iter().map(colour).collect(),
            normals: coat.normals.clone(),
            look: StrandLook {
                tip: coat.tip,
                ..RIBBON
            },
        };
        let copy = Copied {
            place: rows(Mat4::IDENTITY),
            tint: [1.0; 4],
        };
        Ok(Thing {
            body: Body::Grown(strands),
            surface,
            copies: vec![copy],
            casts: true,
        })
    }

    fn soft(&mut self, things: &mut Vec<Thing>, kind: Kind, copy: Copied) {
        let square = *self.square.get_or_insert_with(|| {
            let corner = |[x, y]: [f32; 2]| Vertex {
                at: [x, y, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: [x, y],
                colour: [255; 4],
            };
            let round = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(corner);
            self.world.meshes.push(Mesh {
                corners: round.iter().map(super::corner).collect(),
                indices: vec![0, 1, 2, 0, 2, 3],
            });
            self.world.meshes.len() - 1
        });
        let made = Surface {
            kind,
            ..Surface::default()
        };
        let surface = once(&mut self.world.surfaces, made);
        let body = Body::Mesh(square);
        match things.last_mut() {
            Some(last) if last.surface == surface && last.body == body => last.copies.push(copy),
            _ => things.push(Thing {
                body,
                surface,
                copies: vec![copy],
                casts: false,
            }),
        }
    }

    pub(super) fn particles(&mut self, out: &Handout, things: &mut Vec<Thing>) {
        let [right, up, ahead] = lens::ways(&out.eye);
        for one in &out.particles {
            let Particle {
                at,
                size,
                colour,
                additive: adds,
                lit,
                soft,
                pad: _,
            } = *one;
            let copy = Copied {
                place: square([right, up, -ahead].map(|way| way * size), at),
                tint: colour,
            };
            self.soft(things, Kind::Puff { adds, lit, soft }, copy);
        }
    }

    pub(super) fn falling(&mut self, out: &Handout, things: &mut Vec<Thing>) {
        for one in &out.falling {
            let HandedFall {
                at,
                across,
                along,
                colour,
                flake,
            } = *one;
            let [across, along] = [across, along].map(Vec3::from_array);
            let facing = across.cross(along).normalize_or(Vec3::Z);
            let copy = Copied {
                place: square([across, along, facing], at),
                tint: colour,
            };
            self.soft(things, Kind::Falling { flake }, copy);
        }
    }

    pub(super) fn decals(
        &mut self,
        device: &Device,
        out: &Handout,
    ) -> Result<Vec<Decal>, GpuError> {
        let own = |one: &loom_render::Decal| {
            let picture = one.texture.map(|id| self.picture(device, id));
            Ok(Decal {
                place: rows(one.place),
                inverse: rows(one.place.inverse()),
                colour: one.colour,
                soft: one.soft,
                picture: picture.transpose()?.flatten(),
            })
        };
        out.decals.iter().map(own).collect()
    }
}
