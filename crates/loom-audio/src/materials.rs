use crate::rows::{crackle, hiss, ring, slide};
use crate::{Material, Pass, Wave};

pub const PLUSH: Material = Material {
    hard: 0.05,
    knocked: &[
        slide(Wave::Sine, [120., 62.], 0.6, [0., 0.008, 0., 0.13]),
        hiss(Pass::Low, [420., 0.6], 1.2, [0., 0.01, 0.01, 0.12]),
    ],
    pressed: &[hiss(Pass::Low, [500., 0.6], 1.1, [0., 0.08, 0.1, 0.3])],
    brushed: &[hiss(Pass::Band, [1100., 0.5], 0.5, [0., 0.06, 0.12, 0.25]).sways(7., [0.4, 0.2])],
    let_go: &[hiss(Pass::Band, [700., 0.6], 0.6, [0., 0.05, 0.02, 0.25])],
};

pub const WOOL: Material = Material {
    hard: 0.08,
    knocked: &[
        slide(Wave::Sine, [150., 85.], 0.5, [0., 0.005, 0., 0.09]),
        hiss(Pass::Low, [750., 0.6], 0.9, [0., 0.006, 0.01, 0.08]),
    ],
    pressed: &[
        hiss(Pass::Low, [800., 0.6], 0.7, [0., 0.06, 0.08, 0.25]),
        crackle(60., [1900., 1.], 0.6, [0., 0.05, 0.1, 0.2]),
    ],
    brushed: &[
        hiss(Pass::Band, [1900., 0.6], 0.4, [0., 0.05, 0.1, 0.22]).sways(9., [0.5, 0.2]),
        crackle(90., [2700., 1.], 0.7, [0., 0.05, 0.1, 0.2]),
    ],
    let_go: &[
        hiss(Pass::Band, [1300., 0.7], 0.4, [0., 0.03, 0.02, 0.16]),
        crackle(110., [2400., 1.], 0.8, [0., 0.02, 0.04, 0.12]),
    ],
};

pub const WOOD: Material = Material {
    hard: 0.6,
    knocked: &[
        ring(410., 0.5, [0., 0.12]),
        ring(1130., 0.22, [0., 0.06]),
        hiss(Pass::Low, [2600., 0.7], 0.4, [0., 0.001, 0., 0.02]),
    ],
    pressed: &[
        crackle(45., [620., 6.], 3., [0., 0.05, 0.15, 0.2]),
        slide(Wave::Saw, [95., 78.], 0.35, [0., 0.08, 0.1, 0.2]).through(Pass::Band, [560., 3.]),
    ],
    brushed: &[
        hiss(Pass::Band, [1500., 0.8], 0.35, [0., 0.04, 0.1, 0.2]),
        crackle(90., [900., 2.], 1.2, [0., 0.04, 0.1, 0.2]),
    ],
    let_go: &[
        ring(520., 0.25, [0., 0.05]),
        hiss(Pass::Band, [1800., 1.], 0.3, [0., 0.002, 0., 0.03]),
    ],
};

pub const STONE: Material = Material {
    hard: 1.,
    knocked: &[
        ring(1750., 0.3, [0., 0.05]),
        ring(2930., 0.18, [0., 0.03]),
        slide(Wave::Sine, [190., 90.], 0.5, [0., 0.001, 0., 0.05]),
        hiss(Pass::Band, [3400., 0.8], 0.6, [0., 0.001, 0., 0.018]),
    ],
    pressed: &[
        crackle(70., [1400., 1.5], 1.4, [0., 0.03, 0.12, 0.18]),
        hiss(Pass::Low, [350., 0.7], 0.8, [0., 0.05, 0.1, 0.2]),
    ],
    brushed: &[
        hiss(Pass::Band, [2600., 0.7], 0.35, [0., 0.03, 0.1, 0.2]),
        crackle(160., [3100., 1.5], 0.9, [0., 0.03, 0.1, 0.18]),
    ],
    let_go: &[
        hiss(Pass::Band, [3000., 1.], 0.4, [0., 0.001, 0., 0.025]),
        crackle(200., [2300., 1.5], 0.8, [0.01, 0.005, 0.02, 0.06]),
    ],
};

pub const LEAF: Material = Material {
    hard: 0.15,
    knocked: &[
        hiss(Pass::Band, [3800., 0.7], 0.45, [0., 0.002, 0., 0.05]),
        crackle(240., [4600., 1.], 1., [0., 0.003, 0.02, 0.09]),
    ],
    pressed: &[crackle(130., [4100., 0.9], 1.5, [0., 0.02, 0.14, 0.2])],
    brushed: &[
        hiss(Pass::High, [3600., 0.6], 0.22, [0., 0.05, 0.1, 0.25]).sways(12., [0.7, 0.3]),
        crackle(120., [5200., 0.9], 0.9, [0., 0.04, 0.1, 0.2]),
    ],
    let_go: &[hiss(Pass::Band, [3000., 0.8], 0.4, [0., 0.02, 0., 0.14]).sways(18., [0.8, 0.3])],
};

pub const CLOTH: Material = Material {
    hard: 0.1,
    knocked: &[
        hiss(Pass::Low, [950., 0.6], 1., [0., 0.003, 0.01, 0.09]),
        hiss(Pass::Band, [2400., 0.8], 0.2, [0., 0.002, 0., 0.04]),
    ],
    pressed: &[hiss(Pass::Band, [1500., 0.6], 0.4, [0., 0.07, 0.06, 0.2]).sways(10., [0.5, 0.2])],
    brushed: &[hiss(Pass::Band, [2900., 0.8], 0.45, [0., 0.04, 0.12, 0.2]).sways(5., [0.3, 0.2])],
    let_go: &[
        hiss(Pass::Low, [700., 0.7], 0.6, [0., 0.02, 0., 0.08]),
        hiss(Pass::Band, [2100., 0.7], 0.3, [0.03, 0.02, 0.01, 0.12]),
    ],
};

pub const WATER: Material = Material {
    hard: 0.12,
    knocked: &[
        slide(Wave::Sine, [380., 1050.], 0.4, [0.02, 0.004, 0.01, 0.07]),
        slide(Wave::Sine, [560., 1500.], 0.2, [0.09, 0.004, 0.01, 0.05]).again(3, 0.055),
        hiss(Pass::High, [1300., 0.6], 0.35, [0., 0.004, 0.03, 0.22]),
    ],
    pressed: &[
        slide(Wave::Sine, [240., 520.], 0.35, [0.02, 0.01, 0.02, 0.09]).again(3, 0.11),
        hiss(Pass::Low, [600., 0.7], 0.5, [0., 0.08, 0.1, 0.2]),
    ],
    brushed: &[
        hiss(Pass::High, [1000., 0.6], 0.25, [0., 0.06, 0.12, 0.25]).sways(8., [0.5, 0.4]),
        hiss(Pass::Low, [320., 0.8], 0.8, [0., 0.06, 0.12, 0.25]).sways(6., [0.5, 0.3]),
    ],
    let_go: &[
        slide(Wave::Sine, [900., 1700.], 0.25, [0.01, 0.003, 0., 0.05]).again(4, 0.075),
        hiss(Pass::High, [1800., 0.6], 0.12, [0., 0.01, 0.03, 0.15]),
    ],
};
