use crate::TextureId;

const WRAP: u32 = 1;
const HEMISPHERE: u32 = 2;
const RIM: u32 = 4;
const TRIPLANAR: u32 = 8;
const WATER: u32 = 16;
const PBR_SURFACE: u32 = 32;

/// The one material model: a base colour, a cloth sheen, a fibre texture and the stylised terms it turns on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub colour: [f32; 3],
    pub sheen: [f32; 3],
    pub roughness: f32,
    pub fuzz: f32,
    pub fibre: TextureId,
    pub stylised: Stylised,
}

/// The four stylised lighting terms, each on when set; all unset is plain PBR.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stylised {
    pub wrap: Option<f32>,
    pub hemisphere: Option<Hemisphere>,
    pub rim: Option<Rim>,
    pub triplanar: Option<Triplanar>,
}

/// The ambient's tint on a face that looks up and on one that looks down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hemisphere {
    pub warm: [f32; 3],
    pub cool: [f32; 3],
}

/// A soft Fresnel rim lit by the ambient: its colour and strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rim {
    pub colour: [f32; 3],
    pub strength: f32,
}

/// The fibre read on the three planes of the mesh's own space, `tiles` times a metre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triplanar {
    pub tiles: f32,
}

/// Animated water surface parameters; vertex alpha × `tint[3]` encodes shallowness (`0` deep, mid `shallow`, `>= 0.79` including default `255` shoreline `foam`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    pub shallow: [f32; 3],
    pub deep: [f32; 3],
    pub foam: [f32; 3],
    pub wave_scale: f32,
    pub wave_speed: f32,
    pub clarity: f32,
}

impl Default for Water {
    fn default() -> Self {
        Self {
            shallow: [0.16, 0.48, 0.50],
            deep: [0.04, 0.17, 0.24],
            foam: [0.88, 0.94, 0.95],
            wave_scale: 0.45,
            wave_speed: 1.15,
            clarity: 0.65,
        }
    }
}

/// World-space PBR surface with optional metallic finish, HDR emissive glow and triplanar normal detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PbrSurface {
    pub colour: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: [f32; 3],
    pub texture: TextureId,
    pub world_tiles: f32,
    pub bump: f32,
    pub hemisphere: Option<Hemisphere>,
}

/// A blended surface: glass, a ghost, a ward. Drawn only by `Scene::translucent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Translucent {
    /// Colour and opacity, multiplied by the vertex's and the instance's.
    pub colour: [f32; 4],
    /// Light of its own, added whatever the opacity.
    pub glow: [f32; 3],
    /// Opacity added where the surface turns from the eye, 0 to 1; the glow gathers there too.
    pub edge: f32,
}

impl Translucent {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        let [r, g, b, a] = self.colour.map(finite_unit);
        let [gr, gg, gb] = self.glow.map(finite_non_neg);
        let mut head = [0.0; 20];
        for (slot, value) in head
            .iter_mut()
            .zip([r, g, b, a, gr, gg, gb, finite_unit(self.edge)])
        {
            *slot = value;
        }
        pack_surface(&head, 0, &[0.0; 8])
    }
}

impl Material {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        let Stylised {
            wrap,
            hemisphere,
            rim,
            triplanar,
        } = self.stylised;
        let terms = [
            (wrap.is_some(), WRAP),
            (hemisphere.is_some(), HEMISPHERE),
            (rim.is_some(), RIM),
            (triplanar.is_some(), TRIPLANAR),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |terms, (_, bit)| terms | bit);
        let [r, g, b] = self.colour.map(finite_or_zero);
        let [sr, sg, sb] = self.sheen.map(finite_or_zero);
        let [wr, wg, wb] = hemisphere.map_or([0.0; 3], |h| h.warm).map(finite_or_zero);
        let [cr, cg, cb] = hemisphere.map_or([0.0; 3], |h| h.cool).map(finite_or_zero);
        let ([rr, rg, rb], strength) = rim.map_or(([0.0; 3], 0.0), |r| {
            (r.colour.map(finite_or_zero), finite_non_neg(r.strength))
        });
        let tiles = triplanar.map_or(0.0, |t| finite_non_neg(t.tiles));
        let floats = [
            r,
            g,
            b,
            finite_unit(self.roughness),
            sr,
            sg,
            sb,
            finite_unit(self.fuzz),
            wr,
            wg,
            wb,
            wrap.map_or(0.0, finite_non_neg),
            cr,
            cg,
            cb,
            tiles,
            rr,
            rg,
            rb,
            strength,
        ];
        pack_surface(&floats, terms, &[0.0; 8])
    }
}

impl PbrSurface {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        let mut terms = PBR_SURFACE;
        let (wr, wg, wb, cr, cg, cb) = if let Some(h) = self.hemisphere {
            terms |= HEMISPHERE;
            let [wr, wg, wb] = h.warm.map(finite_non_neg);
            let [cr, cg, cb] = h.cool.map(finite_non_neg);
            (wr, wg, wb, cr, cg, cb)
        } else {
            (1.0, 1.0, 1.0, 1.0, 1.0, 1.0)
        };
        let [r, g, b] = self.colour.map(finite_non_neg);
        let [er, eg, eb] = self.emissive.map(finite_non_neg);
        let head = [
            r,
            g,
            b,
            finite_unit(self.roughness),
            0.0,
            0.0,
            0.0,
            0.0,
            wr,
            wg,
            wb,
            0.0,
            cr,
            cg,
            cb,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        let tail = [
            er,
            eg,
            eb,
            finite_unit(self.metallic),
            finite_non_neg(self.world_tiles),
            finite_unit(self.bump),
            0.0,
            0.0,
        ];
        pack_surface(&head, terms, &tail)
    }
}

impl Water {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        let [sr, sg, sb] = self.shallow.map(finite_non_neg);
        let [dr, dg, db] = self.deep.map(finite_non_neg);
        let [fr, fg, fb] = self.foam.map(finite_non_neg);
        let head = [
            sr,
            sg,
            sb,
            0.08,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            finite_unit(self.clarity),
        ];
        let tail = [
            dr,
            dg,
            db,
            finite_non_neg(self.wave_scale),
            fr,
            fg,
            fb,
            finite_non_neg(self.wave_speed),
        ];
        pack_surface(&head, WATER, &tail)
    }
}

fn pack_surface(head: &[f32; 20], terms: u32, tail: &[f32; 8]) -> [u32; 32] {
    let mut words = [0; 32];
    for (word, value) in words.iter_mut().zip(head.map(f32::to_bits)) {
        *word = value;
    }
    if let Some(slot) = words.get_mut(20) {
        *slot = terms;
    }
    for (word, value) in words.iter_mut().skip(24).zip(tail.map(f32::to_bits)) {
        *word = value;
    }
    words
}

pub(crate) fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

pub(crate) fn finite_non_neg(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

pub(crate) fn finite_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(kani)]
pub(crate) fn wrap_diffuse(n_l: f32, wrap: f32) -> f32 {
    let w = finite_non_neg(wrap);
    ((finite_or_zero(n_l) + w) / (1.0 + w)).clamp(0.0, 1.0)
}

#[cfg(kani)]
pub(crate) fn hemisphere_blend(n_y: f32) -> f32 {
    0.5 + 0.5 * finite_or_zero(n_y).clamp(-1.0, 1.0)
}

#[cfg(kani)]
pub(crate) fn rim_term(n_v: f32) -> f32 {
    let base = (1.0 - finite_or_zero(n_v).max(0.0)).clamp(0.0, 1.0);
    base * base * base.sqrt()
}

#[cfg(kani)]
pub(crate) fn fuzzed_shade(fuzz: f32) -> f32 {
    0.93 + 0.12 * finite_unit(fuzz)
}
