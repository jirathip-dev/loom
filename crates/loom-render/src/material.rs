use crate::TextureId;

const WRAP: u32 = 1;
const HEMISPHERE: u32 = 2;
const RIM: u32 = 4;
const TRIPLANAR: u32 = 8;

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

impl Material {
    pub(crate) fn uniform(&self) -> [u32; 24] {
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
        let [r, g, b] = self.colour;
        let [sr, sg, sb] = self.sheen;
        let [wr, wg, wb] = hemisphere.map_or([0.0; 3], |h| h.warm);
        let [cr, cg, cb] = hemisphere.map_or([0.0; 3], |h| h.cool);
        let ([rr, rg, rb], strength) = rim.map_or(([0.0; 3], 0.0), |r| (r.colour, r.strength));
        let tiles = triplanar.map_or(0.0, |t| t.tiles);
        let floats = [
            r,
            g,
            b,
            self.roughness,
            sr,
            sg,
            sb,
            self.fuzz,
            wr,
            wg,
            wb,
            wrap.unwrap_or(0.0),
            cr,
            cg,
            cb,
            tiles,
            rr,
            rg,
            rb,
            strength,
        ];
        let mut words = [0; 24];
        let values = floats.map(f32::to_bits).into_iter().chain([terms]);
        for (word, value) in words.iter_mut().zip(values) {
            *word = value;
        }
        words
    }
}
