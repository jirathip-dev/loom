use loom_render::{Coat, Fibres};

pub fn fur() -> Fibres {
    Fibres {
        clump: 0.35,
        tuft: 0.022,
        mottle: 0.15,
        strays: 0.02,
        tip: [1.35, 1.25, 1.1],
        finer: 7.0,
        ..Fibres::from(Coat {
            length: 0.036,
            width: 0.0028,
            curl: 0.45,
            lean: 0.65,
            density: 60_000.0,
            ..Coat::default()
        })
    }
}

pub fn felt() -> Fibres {
    Fibres {
        loose: 0.12,
        under: 0.55,
        short: 0.4,
        thick: 0.0005,
        ..Fibres::from(Coat {
            length: 0.010,
            width: 0.0014,
            curl: 1.0,
            lean: 0.95,
            density: 110_000.0,
            ..Coat::default()
        })
    }
}

pub(crate) fn yarn() -> Fibres {
    Fibres {
        thread: Some(0.55),
        strays: 0.03,
        loose: 0.10,
        thick: 0.0004,
        mottle: 0.1,
        ..Fibres::from(Coat {
            length: 0.026,
            width: 0.0016,
            curl: 0.18,
            lean: 1.0,
            density: 110_000.0,
            ..Coat::default()
        })
    }
}

pub fn moss() -> Fibres {
    Fibres {
        clump: 0.5,
        tuft: 0.05,
        mottle: 0.5,
        strays: 0.03,
        under: 0.3,
        short: 0.5,
        stiff: 0.9,
        tip: [1.5, 1.45, 1.0],
        rises: 40.0,
        thick: 0.0012,
        finer: 8.0,
        ..Fibres::from(Coat {
            length: 0.032,
            width: 0.0038,
            curl: 0.7,
            lean: 0.25,
            density: 45_000.0,
            ..Coat::default()
        })
    }
}

pub fn grass() -> Fibres {
    Fibres {
        clump: 0.3,
        tuft: 0.09,
        mottle: 0.35,
        under: 0.35,
        short: 0.45,
        stiff: 0.35,
        droop: 0.8,
        tip: [1.7, 1.45, 0.9],
        rises: 4.0,
        thick: 0.003,
        ..Fibres::from(Coat {
            length: 0.15,
            width: 0.0065,
            curl: 0.12,
            lean: 0.3,
            density: 14_000.0,
            ..Coat::default()
        })
    }
}
