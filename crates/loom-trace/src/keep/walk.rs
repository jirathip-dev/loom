use crate::PaintError;

pub(super) type Done = Result<(), PaintError>;

pub(super) trait Walk {
    fn word(&mut self, word: &mut u32) -> Done;
    fn many(&mut self, many: usize, each: usize) -> Result<usize, PaintError>;
}

pub(super) struct Writer(pub Vec<u8>);

impl Walk for Writer {
    fn word(&mut self, word: &mut u32) -> Done {
        self.0.extend(word.to_le_bytes());
        Ok(())
    }

    fn many(&mut self, many: usize, _: usize) -> Result<usize, PaintError> {
        self.word(&mut crate::words::count(many)?)?;
        Ok(many)
    }
}

pub(super) struct Reader<'a>(pub std::slice::Iter<'a, [u8; 4]>);

pub(super) fn broken(why: &str) -> PaintError {
    PaintError::Broken(format!("these are not whole bytes of a film: {why}"))
}

impl Walk for Reader<'_> {
    fn word(&mut self, word: &mut u32) -> Done {
        let next = self.0.next().ok_or_else(|| broken("they end too soon"))?;
        *word = u32::from_le_bytes(*next);
        Ok(())
    }

    fn many(&mut self, _: usize, each: usize) -> Result<usize, PaintError> {
        let mut many = 0;
        self.word(&mut many)?;
        let many = usize::try_from(many).map_err(|_| broken("a list is too long"))?;
        let words = many.checked_mul(each.max(1));
        if words.is_none_or(|words| words > self.0.len()) {
            return Err(broken("a list is longer than all of them"));
        }
        Ok(many)
    }
}

pub(super) struct Counter(pub usize);

impl Walk for Counter {
    fn word(&mut self, _: &mut u32) -> Done {
        self.0 += 1;
        Ok(())
    }

    fn many(&mut self, many: usize, _: usize) -> Result<usize, PaintError> {
        self.0 += 1;
        Ok(many)
    }
}
