use crate::PaintError;
use crate::take::{
    Ball, Beam, Body, Copied, Corner, Decal, Dome, Frame, Haze, Kind, Laid, Lamp, Lens, Mesh,
    Moment, Pane, Picture, Shafts, Sky, StrandLook, Strands, Studio, Sun, Surface, Thing, Weather,
    World,
};

const WORLD: u32 = u32::from_le_bytes(*b"LTW3");
const FRAME: u32 = u32::from_le_bytes(*b"LTF7");

trait Kept: Default {
    fn walk(&mut self, by: &mut dyn Walk) -> Done;
}

impl Kept for u32 {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        by.word(self)
    }
}

impl Kept for f32 {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let mut bits = self.to_bits();
        by.word(&mut bits)?;
        *self = Self::from_bits(bits);
        Ok(())
    }
}

impl Kept for bool {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let mut bit = u32::from(*self);
        by.word(&mut bit)?;
        *self = bit != 0;
        Ok(())
    }
}

impl Kept for usize {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let mut number = crate::words::count(*self)?;
        by.word(&mut number)?;
        *self = Self::try_from(number).map_err(|_| broken("a number is too large"))?;
        Ok(())
    }
}

impl Kept for [u8; 4] {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let mut word = u32::from_le_bytes(*self);
        by.word(&mut word)?;
        *self = word.to_le_bytes();
        Ok(())
    }
}

fn least<T: Kept>() -> Result<usize, PaintError> {
    let mut by = Counter(0);
    T::default().walk(&mut by)?;
    Ok(by.0)
}

fn each<T: Kept>(list: &mut [T], by: &mut dyn Walk) -> Done {
    list.iter_mut().try_for_each(|one| one.walk(by))
}

impl Kept for [u32; 2] {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        each(self, by)
    }
}

impl Kept for [f32; 2] {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        each(self, by)
    }
}

impl Kept for [f32; 3] {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        each(self, by)
    }
}

impl Kept for [f32; 4] {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        each(self, by)
    }
}

impl Kept for [f32; 6] {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        each(self, by)
    }
}

impl Kept for [[f32; 4]; 3] {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        each(self, by)
    }
}

impl<T: Kept> Kept for Vec<T> {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let many = by.many(self.len(), least::<T>()?)?;
        let more = many.saturating_sub(self.len());
        self.try_reserve_exact(more)
            .map_err(|why| PaintError::TooBig(format!("{many} of one list: {why}")))?;
        self.resize_with(many, T::default);
        each(self, by)
    }
}

impl<T: Kept> Kept for Option<T> {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let mut some = self.is_some();
        some.walk(by)?;
        if some {
            self.get_or_insert_with(T::default).walk(by)?;
        }
        Ok(())
    }
}

fn all<const N: usize>(parts: [&mut dyn Part; N], by: &mut dyn Walk) -> Done {
    parts.into_iter().try_for_each(|part| part.go(by))
}

trait Part {
    fn go(&mut self, by: &mut dyn Walk) -> Done;
}

impl<T: Kept> Part for T {
    fn go(&mut self, by: &mut dyn Walk) -> Done {
        self.walk(by)
    }
}

impl Kept for World {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            meshes,
            strands,
            surfaces,
            pictures,
        } = self;
        all([meshes, strands, surfaces, pictures], by)
    }
}

impl Kept for Corner {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            at,
            normal,
            uv,
            colour,
        } = self;
        all([at, normal, uv, colour], by)
    }
}

impl Kept for Mesh {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.corners, &mut self.indices], by)
    }
}

impl Kept for Picture {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.size, &mut self.texels], by)
    }
}

impl Kept for StrandLook {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            root,
            rise,
            along,
            around,
            tip,
            lift,
        } = self;
        all([root, rise, along, around, tip, lift], by)
    }
}

impl Kept for Strands {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            steps,
            points,
            colours,
            normals,
            look,
        } = self;
        all([steps, points, colours, normals, look], by)
    }
}

impl Kept for Kind {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let (mut tag, mut colours, mut rest) = match *self {
            Self::Solid => (0, [[0.0; 3]; 2], [0.0; 3]),
            Self::Sheer { opacity, edge } => (1, [[0.0; 3]; 2], [opacity, edge, 0.0]),
            Self::Puff { adds, lit, soft } => (2, [[0.0; 3]; 2], [adds, lit, soft]),
            Self::Water {
                deep,
                foam,
                waves,
                speed,
                clarity,
            } => (3, [deep, foam], [waves, speed, clarity]),
            Self::Falling { flake } => {
                let flake = if flake { 1.0 } else { 0.0 };
                (4, [[0.0; 3]; 2], [flake, 0.0, 0.0])
            }
        };
        by.word(&mut tag)?;
        each(&mut colours, by)?;
        rest.walk(by)?;
        let ([deep, foam], [first, second, third]) = (colours, rest);
        *self = match tag {
            0 => Self::Solid,
            1 => Self::Sheer {
                opacity: first,
                edge: second,
            },
            2 => Self::Puff {
                adds: first,
                lit: second,
                soft: third,
            },
            3 => Self::Water {
                deep,
                foam,
                waves: first,
                speed: second,
                clarity: third,
            },
            4 => Self::Falling { flake: first > 0.5 },
            _ => return Err(broken("no such kind of surface")),
        };
        Ok(())
    }
}

impl Kept for Laid {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let (mut tag, mut tiles) = match *self {
            Self::Uv => (0_u32, 1.0),
            Self::Own(tiles) => (1, tiles),
            Self::World(tiles) => (2, tiles),
        };
        all([&mut tag, &mut tiles], by)?;
        *self = match tag {
            0 => Self::Uv,
            1 => Self::Own(tiles),
            2 => Self::World(tiles),
            _ => return Err(broken("no such way to lay a picture")),
        };
        Ok(())
    }
}

impl Kept for Surface {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            kind,
            colour,
            roughness,
            metallic,
            gloss,
            sheen,
            fuzz,
            glow,
            picture,
            laid,
            bump,
        } = self;
        all([kind, colour, roughness, metallic, gloss, sheen], by)?;
        all([fuzz, glow, picture, laid, bump], by)
    }
}

impl Kept for Body {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let (mut corners, mut grown) = (Vec::new(), None);
        let (mut tag, mut which) = match self {
            Self::Mesh(which) => (0, *which),
            Self::Posed(which, posed) => {
                corners = std::mem::take(posed);
                (1, *which)
            }
            Self::Strands(which) => (2, *which),
            Self::Grown(strands) => {
                grown = Some(std::mem::take(strands));
                (3, 0)
            }
        };
        all([&mut tag, &mut which, &mut corners, &mut grown], by)?;
        *self = match tag {
            0_u32 => Self::Mesh(which),
            1 => Self::Posed(which, corners),
            2 => Self::Strands(which),
            3 => Self::Grown(grown.unwrap_or_default()),
            _ => return Err(broken("no such body")),
        };
        Ok(())
    }
}

impl Kept for Copied {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.place, &mut self.tint], by)
    }
}

impl Kept for Thing {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            body,
            surface,
            copies,
            casts,
        } = self;
        all([body, surface, copies, casts], by)
    }
}

impl Kept for Lens {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            at,
            right,
            up,
            ahead,
            tall,
            parallel,
            opening,
            focus,
            near,
            far,
        } = self;
        all([at, right, up, ahead, tall, parallel, opening], by)?;
        all([focus, near, far], by)
    }
}

impl Kept for Ball {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.at, &mut self.radius, &mut self.light], by)
    }
}

impl Kept for Dome {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            all: every,
            glow,
            glow_towards,
            glow_power,
            floor,
        } = self;
        all([every, glow, glow_towards, glow_power, floor], by)
    }
}

impl Kept for Pane {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.towards, &mut self.half, &mut self.light], by)
    }
}

impl Kept for Beam {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            towards,
            light,
            at,
            right,
            up,
            soft,
        } = self;
        all([towards, light, at, right, up, soft], by)
    }
}

impl Kept for Sun {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.towards, &mut self.light, &mut self.half], by)
    }
}

impl Kept for Lamp {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            at,
            radius,
            light,
            reach,
            casts,
            clear,
        } = self;
        all([at, radius, light, reach, casts, clear], by)
    }
}

impl Kept for Haze {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            density,
            start,
            falloff,
            colour,
            sun,
        } = self;
        all([density, start, falloff, colour, sun], by)
    }
}

impl Kept for Weather {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.rain, &mut self.wet, &mut self.lying], by)
    }
}

impl Kept for Shafts {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.density, &mut self.reach], by)
    }
}

impl Kept for Sky {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.size, &mut self.texels], by)
    }
}

impl Kept for Decal {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            place,
            inverse,
            colour,
            soft,
            picture,
        } = self;
        all([place, inverse, colour, soft, picture], by)
    }
}

impl Kept for Studio {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            dome,
            balls,
            pane,
            beam,
            sun,
            lamps,
            haze,
            shafts,
            weather,
            wind,
            sky,
            decals,
            time,
        } = self;
        all([dome, balls, pane, beam, sun], by)?;
        all([lamps, haze, shafts, weather, wind], by)?;
        all([sky, decals, time], by)
    }
}

impl Kept for Moment {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        all([&mut self.lens, &mut self.studio, &mut self.things], by)
    }
}

impl Kept for Frame {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            size,
            samples,
            grain,
            number,
            moments,
        } = self;
        all([size, samples, grain, number, moments], by)
    }
}

fn written(mut mark: u32, mut own: impl Kept) -> Result<Vec<u8>, PaintError> {
    let mut by = Writer(Vec::new());
    by.word(&mut mark)?;
    own.walk(&mut by)?;
    Ok(by.0)
}

fn read<T: Kept>(mark: u32, bytes: &[u8]) -> Result<T, PaintError> {
    let (words, []) = bytes.as_chunks::<4>() else {
        return Err(broken("they end within a number"));
    };
    let mut by = Reader(words.iter());
    let (mut found, mut own) = (0, T::default());
    by.word(&mut found)?;
    if found != mark {
        return Err(broken("they do not begin as such a file does"));
    }
    own.walk(&mut by)?;
    match by.0.len() {
        0 => Ok(own),
        _ => Err(broken("there are more than it needs")),
    }
}

impl World {
    /// The world as bytes for a file, the same on every machine.
    pub fn into_bytes(self) -> Result<Vec<u8>, PaintError> {
        written(WORLD, self)
    }

    /// The world that `into_bytes` wrote.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PaintError> {
        read(WORLD, bytes)
    }
}

impl Frame {
    /// The frame as bytes for a file, the same on every machine.
    pub fn into_bytes(self) -> Result<Vec<u8>, PaintError> {
        written(FRAME, self)
    }

    /// The frame that `into_bytes` wrote.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PaintError> {
        read(FRAME, bytes)
    }
}

mod painted;
#[cfg(test)]
mod tests;
mod walk;

use walk::{Counter, Done, Reader, Walk, Writer, broken};
