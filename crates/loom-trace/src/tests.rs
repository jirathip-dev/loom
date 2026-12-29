#[test]
fn an_error_tells_what_was_found() {
    let told = crate::TraceError::NoRays("a, b".to_owned()).to_string();
    assert_eq!(told, "no ray hardware we know in a, b");
}

pub(crate) struct Chance(pub u32);

impl Chance {
    pub(crate) fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        crate::words::real(self.0 >> 16) / 65_536.0
    }

    pub(crate) fn hit(&mut self, share: f32) -> bool {
        self.next() < share
    }

    pub(crate) fn within(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.next()
    }

    pub(crate) fn three(&mut self, from: f32, to: f32) -> [f32; 3] {
        [(); 3].map(|()| self.within(from, to))
    }
}
