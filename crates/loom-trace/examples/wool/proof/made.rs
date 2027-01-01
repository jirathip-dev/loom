use loom_physics::{
    Outline, Part, PieceId, Quat, Shape, Slice, Soak, Soft, SoftId, Thing as Body, Vec2, Vec3,
    Wetness, World,
};
use loom_render::Touchable;

use super::bones::Bones;
use super::cast::{Cast, Cut, Lump, Strip, Toy, moss};
use super::feel::{Feel, Thing, touchable};
use super::form::{self, Form, sheet, strip, stuffed};
use super::script::{BEFORE, pose};
use super::stage::Detail;
use crate::number::real;

const PILE: f32 = 0.007;
const SUNK: f32 = 0.007;
const FACING: f32 = 0.16;
const SMOOTH: u32 = 10;

pub(crate) struct Soften {
    pub thing: Thing,
    pub id: SoftId,
}

pub(crate) fn ground(at: Vec2) -> f32 {
    let waves = Vec2::from_angle(at.x * 7.0 + 0.8).y * Vec2::from_angle(at.y * 6.0).x;
    let bank = form::eased(-0.3, -2.0, at.y) * 0.95;
    let sides = form::eased(0.5, 2.2, at.x.abs()) * 0.2;
    0.0025 * waves + bank + sides + 0.02 * bank * Vec2::from_angle(at.x * 3.0).y
}

pub(crate) fn seat(cast: &Cast, who: usize) -> Vec3 {
    let x = if who == 0 { -cast.apart } else { cast.apart };
    Vec3::new(x, ground(Vec2::new(x, 0.0)) - SUNK, 0.0)
}

pub(crate) fn facing(who: usize) -> Quat {
    Quat::from_rotation_y(if who == 0 { FACING } else { -FACING })
}

pub(crate) fn placed(cast: &Cast, who: usize, secs: f32) -> impl Fn(Vec3) -> Vec3 + '_ {
    let (seat, turn, pose) = (seat(cast, who), facing(who), pose(who, secs));
    move |at| {
        let toy = if who == 0 {
            &cast.toys[0]
        } else {
            &cast.toys[1]
        };
        seat + turn * pose.place(toy, at)
    }
}

pub(crate) fn held(cast: &Cast, secs: f32) -> impl Fn(Vec3) -> Vec3 {
    let [toy, _] = &cast.toys;
    let hand = placed(cast, 0, secs)(toy.arm.mirrored().to);
    let first = pose(0, -BEFORE).hold(toy);
    let turn = facing(0) * pose(0, secs).hold(toy) * first.inverse();
    move |own| hand + turn * own
}

pub(crate) fn part(own: Lump, density: f32) -> Part {
    let along = own.to - own.from;
    let half = along.length() * 0.5;
    let shape = if half > 0.0 {
        Shape::Capsule {
            half,
            radius: own.radius,
        }
    } else {
        Shape::Ball { radius: own.radius }
    };
    Part {
        shape,
        at: own.middle(),
        turn: Quat::from_rotation_arc(Vec3::Y, along.normalize_or(Vec3::Y)),
        density,
    }
}

pub(crate) fn body(toy: &Toy) -> Soft {
    let parts = toy.lumps().map(|own| part(own, 60.0));
    let mut soft = Soft::stuffed(parts, toy.grain);
    soft.firmness = toy.firmness;
    soft.damping = 14.0;
    soft.surface.friction = 1.2;
    soft
}

pub(crate) fn bendy(own: &Strip, live: bool) -> Soft {
    let slices = own.cuts.iter().map(|cut| Slice {
        at: cut.at,
        wide: cut.wide,
        thick: cut.thick,
    });
    let mut soft = Soft::bendy(slices, Vec3::X, own.density, if live { 5 } else { 10 });
    soft.firmness = own.firmness;
    soft.damping = 7.0;
    soft.rough = live;
    soft
}

pub(crate) fn mirrored(own: &Strip) -> Strip {
    let flip = Vec3::new(-1.0, 1.0, 1.0);
    let cuts = own.cuts.iter().map(|cut| Cut {
        at: cut.at * flip,
        ..*cut
    });
    Strip {
        cuts: cuts.collect(),
        ..own.clone()
    }
}

fn smooth(own: &Strip) -> Strip {
    let cuts = (0..=SMOOTH).map(|nth| {
        let (at, wide, thick) = form::along(own, real(nth) / real(SMOOTH));
        Cut { at, wide, thick }
    });
    Strip {
        cuts: cuts.collect(),
        ..own.clone()
    }
}

pub(crate) struct Made {
    pub world: World,
    pub softs: Vec<Soften>,
    pub forms: Vec<Form>,
}

impl Made {
    fn add(&mut self, thing: Thing, soft: Soft, form: Form) {
        let id = self.world.add_soft(soft);
        self.softs.push(Soften { thing, id });
        self.forms.push(form);
    }

    pub(crate) fn toys(&mut self, cast: &Cast, detail: Detail) -> Option<()> {
        for (who, toy) in cast.toys.iter().enumerate() {
            let soft = body(toy);
            let form = stuffed(toy, detail.cell, Bones::within(toy, &soft))?;
            self.add(Thing::Toy(who), soft, form);
        }
        for (who, toy) in cast.toys.iter().enumerate() {
            let Some(ear) = &toy.ear else { continue };
            for (side, own) in [ear.clone(), mirrored(ear)].iter().enumerate() {
                let root = own.cuts.first().map_or(Vec3::ZERO, |cut| cut.at);
                let mut soft = bendy(&smooth(own), detail.live).held(root);
                soft.rough = false;
                let cells = if detail.live { [12, 4] } else { [28, 8] };
                let form = strip(own, Bones::down(own, &soft, 12), cells);
                self.add(Thing::Ear(side * 2 + who), soft, form);
            }
        }
        Some(())
    }

    pub(crate) fn leaf(&mut self, cast: &Cast, live: bool) {
        let place = held(cast, -BEFORE);
        let soft = bendy(&cast.leaf, live).held(Vec3::ZERO);
        let cells = if live { [20, 6] } else { [60, 14] };
        let form = strip(&cast.leaf, Bones::down(&cast.leaf, &soft, 24), cells);
        self.add(Thing::Leaf, soft.placed(place(Vec3::ZERO), facing(0)), form);
    }

    pub(crate) fn sheet(&mut self, cast: &Cast, detail: Detail) {
        let own = cast.sheet;
        let half = own.half;
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let corners = corners.map(|(x, z)| Vec3::new(x * half.x, 0.0, z * half.y));
        let mut of = own.of;
        of.thick = PILE;
        of.grain *= if detail.live { 2.0 } else { 1.0 };
        let mut soft = Soft::cloth([corners], of);
        soft.surface.friction = 1.5;
        soft.damping = 4.0;
        soft.firmness = 1e5;
        soft.rough = detail.live;
        let bones = Bones::over(&own, &soft, detail.joints);
        let form = sheet(
            &own,
            bones,
            detail.joints,
            if detail.live { 18 } else { 44 },
        );
        let at = placed(cast, 1, -BEFORE)(own.on + Vec3::Y * own.high);
        let turn = facing(1) * Quat::from_rotation_y(own.turn);
        self.add(Thing::Sheet, soft.placed(at, turn), form);
    }
}

pub(crate) fn thing_of(all: &[Soften], on: Option<Body>) -> Thing {
    match on {
        None => Thing::Ground,
        Some(Body::Piece(_)) => Thing::Hard,
        Some(Body::Soft(id)) => {
            let own = all.iter().find(|own| own.id == id);
            own.map_or(Thing::Ground, |own| own.thing)
        }
    }
}

pub(crate) fn wet_by(detail: Detail, softs: &[Soften], hard: PieceId) -> Wetness {
    let mut wetness = if detail.live {
        Wetness::live()
    } else {
        Wetness::default()
    };
    let coarse = if detail.live { 2.0 } else { 1.0 };
    let deep = Soak {
        grain: 0.006 * coarse,
        holds: 9e-5,
        soaks: 0.004,
        spreads: 6e-7,
        dries: 3e-6,
        ..Soak::default()
    };
    for own in softs {
        let soak = match own.thing {
            Thing::Leaf => Soak {
                grain: 0.006 * coarse,
                ..Soak::hard()
            },
            Thing::Sheet => Soak {
                holds: 1.5e-4,
                ..deep
            },
            _ => deep,
        };
        wetness.make(Some(own.id.into()), soak);
    }
    wetness.make(Some(hard.into()), Soak::hard());
    let soil = Soak {
        grain: 0.014 * coarse,
        holds: 0.002,
        soaks: 0.02,
        spreads: 6e-6,
        ..deep
    };
    wetness.make(None, soil);
    wetness
}

pub(crate) fn felt(
    world: &World,
    (softs, forms): (&[Soften], &[Form]),
    hard: (Outline, f32),
    detail: Detail,
) -> Feel {
    let all = softs.iter().zip(forms).map(|(own, form)| {
        let weight = world.soft(own.id).map_or(0.1, Soft::mass);
        (own.thing, weight, touchable(form))
    });
    let step = if detail.live { 0.03 } else { 0.015 };
    let (low, high) = (Vec2::new(-0.5, -0.35), Vec2::new(0.6, 0.4));
    let soil = Touchable::heights(|at| Some(ground(at)), low, high, step);
    Feel::new(all, hard, soil.with_coat(&moss().coat, &[]), detail.level)
}
