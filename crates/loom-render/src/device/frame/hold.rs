use super::{Attach, Frame};
use crate::GpuError;
use crate::device::{Device, Target};
use crate::recipe::{copied, failed, filled};
use wgpu::{BufferUsages, TexelCopyBufferInfo, TexelCopyBufferLayout};

impl Device {
    pub(super) fn hand_over(&mut self) {
        self.targets.give(&std::mem::take(&mut self.last.kept));
    }

    pub(in crate::device) fn holder(&self, target: Target) -> Target {
        let kept = self.last.kept.iter().rev();
        let given = |held, [image, history]: &[Target; 2]| {
            if held == *history { *image } else { held }
        };
        kept.fold(target, given)
    }
}

impl Frame<'_> {
    /// Replaces every texel of the one-layer colour `target` where it stands among the passes: those before it are done, and those after it read `target` as one that this frame drew.
    pub fn fill(&mut self, target: Target, texels: &[u8]) -> Result<(), GpuError> {
        let into = self.targets.texture(target).clone();
        let size = into.size();
        let (row, padded, bytes) = copied(self.wgpu(), size, into.format())?;
        let wanted = u64::from(row) * u64::from(size.height);
        if u64::try_from(texels.len()).ok() != Some(wanted) {
            return Err(failed(format!(
                "{} bytes do not fill {}x{} texels",
                texels.len(),
                size.width,
                size.height
            )));
        }
        let mut rows = Vec::with_capacity(usize::try_from(bytes).unwrap_or(0));
        let [row, whole] = [row, padded].map(|n| usize::try_from(n).unwrap_or(0));
        for line in texels.chunks(row.max(1)) {
            rows.extend_from_slice(line);
            rows.resize(rows.len().next_multiple_of(whole), 0);
        }
        self.save(target);
        self.wrote.push(target);
        let rows = filled(self.wgpu(), "fill", &rows, BufferUsages::COPY_SRC);
        let layout = TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded),
            rows_per_image: None,
        };
        let from = TexelCopyBufferInfo {
            buffer: &rows,
            layout,
        };
        self.encoder
            .copy_buffer_to_texture(from, into.as_image_copy(), size);
        Ok(())
    }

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

    /// Leaves in `history` for the next frame what `image` holds now, a target of its size and format. Nothing is copied unless a later pass of this frame draws into either, or `image` is kept already.
    pub fn keep(&mut self, image: Target, history: Target) {
        if self.kept.as_flattened().contains(&image) {
            return self.copy("keep", image, history);
        }
        self.wrote.push(history);
        self.kept.retain(|[_, own]| *own != history);
        self.kept.push([image, history]);
    }

    pub(super) fn save(&mut self, drawn: Target) {
        while let Some(at) = self.kept.iter().position(|pair| pair.contains(&drawn)) {
            let [image, history] = self.kept.remove(at);
            self.copy("keep", image, history);
        }
    }
}
