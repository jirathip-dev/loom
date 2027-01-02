use crate::later::Later;
use crate::ticket::Ticket;
use crate::times::{Asked, BEGUN, BETWEEN, BUILT, MARKS, Times};
use loom_render::Frame;
use loom_render::recipe::{buffer, compute, group, wgsl};
use loom_render::wgpu::{
    self, Buffer, BufferUsages, CommandEncoder, ComputePassTimestampWrites, ComputePipeline,
    Features, QuerySet, QueryType,
};

const STAMP: usize = 8;

/// The marks that a pass stamps where it begins and where it ends.
pub type Ends = [Option<usize>; 2];

type On<'a> = (&'a wgpu::Device, &'a mut CommandEncoder);

struct Marked {
    set: QuerySet,
    was: [u64; MARKS],
    asked: Asked,
    stamped: Option<Ticket>,
}

impl Marked {
    fn ask(&mut self, ends: Ends) -> [Option<u32>; 2] {
        ends.map(|nth| {
            let nth = nth?;
            let known = std::mem::replace(self.asked.get_mut(nth)?, true);
            u32::try_from(nth).ok().filter(|_| !known)
        })
    }

    fn stamps(&mut self, ends: Ends) -> Option<ComputePassTimestampWrites<'_>> {
        let [begins, ends] = self.ask(ends);
        begins.or(ends).map(|_| ComputePassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: begins,
            end_of_pass_write_index: ends,
        })
    }
}

struct Passes {
    holds: ComputePipeline,
    sent: Vec<Marked>,
    later: Later<Marked>,
    free: Vec<Marked>,
}

enum Way {
    Between(QuerySet, Later<()>),
    Passes(Passes),
}

/// Stamps a frame at its stages, and reads the stamps without a wait. Some GPUs stamp passes alone: Metal then stamps none that has no work in it, and copies a frame's stamps before they are written if that frame asks for them. So there each frame has a set of its own, which a later one copies once the GPU is done, and a mark that is still what it was has not been written.
pub struct Stages {
    way: Option<Way>,
    kept: Buffer,
    period: f32,
    last: Option<Times>,
}

fn words(bytes: &[u8]) -> Vec<u64> {
    let stamps = bytes.as_chunks::<STAMP>().0.iter();
    stamps.map(|one| u64::from_ne_bytes(*one)).collect()
}

fn count(marks: usize) -> u32 {
    u32::try_from(marks).unwrap_or(0)
}

fn set(gpu: &wgpu::Device, marks: usize) -> QuerySet {
    gpu.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("stages"),
        ty: QueryType::Timestamp,
        count: count(marks),
    })
}

impl Passes {
    fn new(gpu: &wgpu::Device) -> Self {
        let shader = wgsl("stage", &[include_str!("shaders/stage.wgsl")]);
        Self {
            holds: compute(gpu, shader, "cs_main"),
            sent: Vec::new(),
            later: Later::new(),
            free: Vec::new(),
        }
    }

    fn hold(&mut self, (gpu, encoder): On<'_>, nth: usize, held: &Buffer) {
        let Some(now) = self.sent.last_mut() else {
            return;
        };
        let layout = self.holds.get_bind_group_layout(0);
        let bound = group(gpu, &layout, &[held.as_entire_binding()]);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("stage"),
            timestamp_writes: now.stamps([Some(nth), None]),
        });
        pass.set_pipeline(&self.holds);
        pass.set_bind_group(0, &bound, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }

    fn next(&mut self, (gpu, encoder): On<'_>, kept: &Buffer, ticket: &Ticket) {
        for own in std::mem::take(&mut self.sent) {
            let stamped = own.stamped.as_ref();
            if stamped.is_some_and(Ticket::waits) {
                self.sent.push(own);
            } else if stamped.is_some_and(Ticket::done) {
                encoder.resolve_query_set(&own.set, 0..count(MARKS), kept, 0);
                self.later.ask((gpu, encoder), kept, own);
            } else {
                self.free.push(own);
            }
        }
        let free = self.free.pop().unwrap_or_else(|| Marked {
            set: set(gpu, MARKS),
            was: [0; MARKS],
            asked: [false; MARKS],
            stamped: None,
        });
        self.sent.push(Marked {
            asked: [false; MARKS],
            stamped: Some(ticket.clone()),
            ..free
        });
    }

    fn listen(&mut self, period: f32, last: &mut Option<Times>) {
        for (mut own, bytes) in self.later.answers() {
            let stamps = words(&bytes);
            *last = Times::of_passes(&stamps, &own.was, own.asked, period);
            for (was, now) in own.was.iter_mut().zip(stamps) {
                *was = now;
            }
            self.free.push(own);
        }
    }
}

impl Stages {
    /// It stamps nothing on a GPU that cannot.
    pub fn new(gpu: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let has = |feature| gpu.features().contains(feature);
        let way = if has(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
            Some(Way::Between(set(gpu, BETWEEN), Later::new()))
        } else if has(Features::TIMESTAMP_QUERY) {
            Some(Way::Passes(Passes::new(gpu)))
        } else {
            None
        };
        let usage = BufferUsages::QUERY_RESOLVE.union(BufferUsages::COPY_SRC);
        Self {
            way,
            kept: buffer(gpu, "stages", u64::from(count(MARKS)) * 8, usage),
            period: queue.get_timestamp_period(),
            last: None,
        }
    }

    fn passes(&mut self) -> Option<&mut Passes> {
        match &mut self.way {
            Some(Way::Passes(passes)) => Some(passes),
            _ => None,
        }
    }

    /// Stamps where the stages of the frame of `ticket` begin. Where only a pass can, it is one that may write to `sought`, which the search reads and so has to wait for.
    pub fn begin(&mut self, (gpu, encoder): On<'_>, ticket: &Ticket, sought: &Buffer) {
        self.listen();
        self.mark(encoder, BEGUN);
        if let Some(Way::Passes(passes)) = &mut self.way {
            passes.next((gpu, &mut *encoder), &self.kept, ticket);
            passes.hold((gpu, encoder), BEGUN, sought);
        }
    }

    /// Stamps mark `nth` between two passes, where the GPU can.
    pub fn mark(&self, encoder: &mut CommandEncoder, nth: usize) {
        if let (Some(Way::Between(set, _)), Ok(nth)) = (&self.way, u32::try_from(nth)) {
            encoder.write_timestamp(set, nth);
        }
    }

    /// What the next compute pass is to stamp, where only a pass can: each mark once a frame.
    pub fn stamps(&mut self, ends: Ends) -> Option<ComputePassTimestampWrites<'_>> {
        self.passes()?.sent.last_mut()?.stamps(ends)
    }

    /// `stamps` for the next render pass of `frame`.
    pub fn stamp_next(&mut self, frame: &mut Frame<'_>, ends: Ends) {
        if let Some(now) = self.passes().and_then(|passes| passes.sent.last_mut()) {
            let at = now.ask(ends);
            frame.stamp_next(&now.set, at);
        }
    }

    /// Stamps, where only a pass can, when all is built that reads `from`: a pass that may write there has to wait for it.
    pub fn built(&mut self, on: On<'_>, from: &Buffer) {
        if let Some(passes) = self.passes() {
            passes.hold(on, BUILT, from);
        }
    }

    /// Ends the stages of a frame, all of whose marks are in `encoder`.
    pub fn end(&mut self, (gpu, encoder): On<'_>) {
        if let Some(Way::Between(set, later)) = &mut self.way {
            encoder.resolve_query_set(set, 0..count(BETWEEN), &self.kept, 0);
            later.ask((gpu, encoder), &self.kept, ());
        }
    }

    fn listen(&mut self) {
        match &mut self.way {
            Some(Way::Between(_, later)) => {
                if let Some(((), bytes)) = later.answers().pop() {
                    self.last = Times::between(&words(&bytes), self.period);
                }
            }
            Some(Way::Passes(passes)) => passes.listen(self.period, &mut self.last),
            None => {}
        }
    }

    /// The times of the last frame that has told them, and none if its stamps were not written.
    pub fn told(&mut self) -> Option<Times> {
        self.listen();
        self.last
    }

    pub fn forget(&mut self) {
        self.last = None;
        match &mut self.way {
            Some(Way::Between(_, later)) => *later = Later::new(),
            Some(Way::Passes(passes)) => {
                passes.sent.clear();
                passes.later = Later::new();
            }
            None => {}
        }
    }
}

#[cfg(test)]
impl Stages {
    /// How many frames have been asked for their stamps and not read.
    pub fn unread(&self) -> usize {
        match &self.way {
            Some(Way::Between(_, later)) => later.unread(),
            Some(Way::Passes(passes)) => passes.later.unread() + passes.sent.len(),
            None => 0,
        }
    }
}
