use super::Status;
use super::queue::Feed;

pub(super) enum Device {}

pub(super) const fn open(_cushion: f32) -> Result<(Device, Feed), Status> {
    Err(Status::Silent)
}
