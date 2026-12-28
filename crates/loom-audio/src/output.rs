#[cfg_attr(
    all(
        feature = "device",
        any(
            target_os = "macos",
            target_os = "windows",
            target_os = "ios",
            all(target_os = "linux", linux_devices)
        )
    ),
    path = "output/device.rs"
)]
#[cfg_attr(
    not(all(
        feature = "device",
        any(
            target_os = "macos",
            target_os = "windows",
            target_os = "ios",
            all(target_os = "linux", linux_devices)
        )
    )),
    path = "output/silent.rs"
)]
mod device;
#[cfg_attr(
    not(all(
        feature = "device",
        any(
            target_os = "macos",
            target_os = "windows",
            target_os = "ios",
            all(target_os = "linux", linux_devices)
        )
    )),
    allow(dead_code, reason = "only a device pulls the queue")
)]
mod queue;
use crate::level::{clean, frames};
use crate::mixer::Mixer;
use device::Device;
use queue::Feed;

const SILENT_RATE: u32 = 48_000;
const LONGEST_STEP: f32 = 0.25;

/// What became of the output device; after `Lost`, `open` again for the one that took its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Playing,
    Silent,
    NoDevice,
    Unsupported(String),
    Refused(String),
    Lost,
}

/// The default output device, fed from a mixer once a frame; dropping it stops the sound.
pub struct Output {
    status: Status,
    rate: u32,
    missed: u64,
    feed: Option<Feed>,
    device: Option<Device>,
    unheard: Vec<f32>,
}

impl Output {
    /// Opens the default device; `cushion` (0.01 to 0.5) is the seconds between two pumps it rides over.
    #[must_use]
    pub fn open(cushion: f32) -> Self {
        Self::from_device(device::open(cushion))
    }

    /// An output with no device, for a muted game or a test.
    #[must_use]
    pub fn silent() -> Self {
        Self::from_device(Err(Status::Silent))
    }

    pub(crate) fn refused(why: String) -> Self {
        Self::from_device(Err(Status::Refused(why)))
    }

    fn from_device(opened: Result<(Device, Feed), Status>) -> Self {
        let (status, device, feed) = match opened {
            Ok((device, feed)) => (Status::Playing, Some(device), Some(feed)),
            Err(status) => (status, None, None),
        };
        Self {
            status,
            rate: feed.as_ref().map_or(SILENT_RATE, Feed::rate),
            missed: 0,
            feed,
            device,
            unheard: Vec::new(),
        }
    }

    /// The device's state as the last `pump` found it.
    #[must_use]
    pub const fn status(&self) -> &Status {
        &self.status
    }

    /// The device's frames a second; a mixer made at this rate is not resampled.
    #[must_use]
    pub const fn rate(&self) -> u32 {
        self.rate
    }

    /// Frames of silence the device has played because no pump came in time.
    #[must_use]
    pub fn missed(&self) -> u64 {
        self.feed.as_ref().map_or(self.missed, Feed::missed)
    }

    /// Mixes what the device needs; with none, moves the mixer on by `dt` seconds (to 0.25), unheard.
    pub fn pump(&mut self, mixer: &mut Mixer, dt: f32) {
        if let Some(feed) = &mut self.feed {
            if !feed.lost() {
                feed.pump(mixer);
                return;
            }
            self.missed = feed.missed();
            self.status = Status::Lost;
            self.feed = None;
            self.device = None;
        }
        let count = frames(clean(dt, 0.0, LONGEST_STEP), mixer.rate());
        self.unheard
            .resize(usize::try_from(count).unwrap_or(0) * 2, 0.0);
        mixer.fill(&mut self.unheard);
    }
}

#[cfg(test)]
mod tests;
