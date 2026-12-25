use super::{Attach, Frame};
use crate::device::{Device, Target};

impl Device {
    pub(super) fn hand_over(&mut self) {
        for pair in std::mem::take(&mut self.last.kept) {
            self.targets.swap(pair);
        }
    }
}

impl Frame<'_> {
    /// Copies the whole of `from` over `to`, a target of its size and format, and adds a line with no draws to the log.
    pub fn copy(&mut self, label: &'static str, from: Target, to: Target) {
        self.save(to);
        self.log(label, Some(Attach::keep(to)), None);
        self.wrote.push(to);
        let targets = &self.device.targets;
        let [from, to] = [from, to].map(|target| targets.texture(target));
        self.encoder
            .copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), from.size());
    }

    /// Leaves in each of two targets of one size and format what the other holds, with no copy: what a pass drew beside `to` from it takes its place.
    pub fn swap(&mut self, from: Target, to: Target) {
        self.device.targets.swap([from, to]);
        for [kept, _] in &mut self.kept {
            if *kept == from {
                *kept = to;
            } else if *kept == to {
                *kept = from;
            }
        }
        self.wrote.push(to);
    }

    /// Leaves in `history` for the next frame what `image` holds now, a target of its size and format. Nothing is copied unless a later pass of this frame draws into it.
    pub fn keep(&mut self, image: Target, history: Target) {
        self.wrote.push(history);
        self.kept.push([image, history]);
    }

    pub(super) fn save(&mut self, drawn: Target) {
        while let Some(at) = self.kept.iter().position(|[image, _]| *image == drawn) {
            let [image, history] = self.kept.swap_remove(at);
            self.copy("keep", image, history);
        }
    }
}
