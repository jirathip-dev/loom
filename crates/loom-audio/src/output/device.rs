use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, SizedSample, StreamConfig};

use super::Status;
use super::queue::{Feed, Speaker, i16_sample, i32_sample, queue};

pub(super) struct Device {
    _stream: cpal::Stream,
}

pub(super) fn open(cushion: f32) -> Result<(Device, Feed), Status> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or(Status::NoDevice)?;
    let default = device.default_output_config().map_err(|e| status(&e))?;
    let config = default.config();
    let (feed, speaker) = queue(config.sample_rate, config.channels, cushion).ok_or_else(|| {
        let (rate, channels) = (config.sample_rate, config.channels);
        Status::Unsupported(format!("{channels} channels at {rate} Hz"))
    })?;
    let stream = match default.sample_format() {
        SampleFormat::I16 => build(&device, config, speaker, i16_sample),
        SampleFormat::I32 => build(&device, config, speaker, i32_sample),
        _ => build(&device, config, speaker, |sample: f32| sample),
    }
    .and_then(|stream| stream.play().map(|()| stream))
    .map_err(|e| status(&e))?;
    feed.expect_block(stream.buffer_size().unwrap_or(0));
    Ok((Device { _stream: stream }, feed))
}

fn build<T: SizedSample + 'static>(
    device: &cpal::Device,
    config: StreamConfig,
    mut speaker: Speaker,
    to: fn(f32) -> T,
) -> Result<cpal::Stream, cpal::Error> {
    let alarm = speaker.alarm();
    device.build_output_stream(
        config,
        move |out: &mut [T], _| speaker.fill(out, to),
        move |error| {
            if ends(error.kind()) {
                alarm.raise();
            }
        },
        None,
    )
}

pub(super) const fn ends(kind: ErrorKind) -> bool {
    !matches!(
        kind,
        ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied | ErrorKind::Xrun
    )
}

pub(super) fn status(error: &cpal::Error) -> Status {
    match error.kind() {
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => Status::NoDevice,
        ErrorKind::UnsupportedConfig | ErrorKind::UnsupportedOperation => {
            Status::Unsupported(error.to_string())
        }
        _ => Status::Refused(error.to_string()),
    }
}
