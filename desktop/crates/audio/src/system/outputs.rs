use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};

use super::connection;
use crate::{AudioError, Device, DeviceId, OpenOutput, OutputStream, Outputs, Render};

/// More than any real device: a delay above it is a mistake of the driver.
const LONGEST_DELAY: Duration = Duration::from_secs(2);

/// The outputs of the computer.
///
/// Each call connects to the audio system again, because a connection to a sound server that was
/// restarted never works again.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemOutputs;

impl Outputs for SystemOutputs {
    fn list(&self) -> Result<Vec<Device>, AudioError> {
        let host = cpal::default_host();
        let default = host
            .default_output_device()
            .and_then(|device| device.id().ok());
        let devices = host.output_devices().map_err(error)?;
        Ok(devices
            .filter_map(|device| {
                let id = device.id().ok()?;
                Some(Device {
                    name: device.description().ok()?.name().to_owned(),
                    connection: connection::of(&id),
                    is_default: default.as_ref() == Some(&id),
                    id_is_stable: id_is_stable(&id),
                    id: DeviceId::new(id.to_string()),
                })
            })
            .collect())
    }

    fn open(&self, id: Option<&DeviceId>) -> Result<Box<dyn OpenOutput>, AudioError> {
        let host = cpal::default_host();
        let device = match id {
            Some(id) => id
                .as_str()
                .parse()
                .ok()
                .and_then(|id| host.device_by_id(&id)),
            None => host.default_output_device(),
        }
        .ok_or(AudioError::NoDevice)?;
        let config = device.default_output_config().map_err(error)?;
        Ok(Box::new(SystemOutput { device, config }))
    }
}

/// Plain ALSA, without a sound server, names a device after the order it was found in.
#[cfg(target_os = "linux")]
fn id_is_stable(id: &cpal::DeviceId) -> bool {
    id.host() != cpal::HostId::Alsa
}

#[cfg(not(target_os = "linux"))]
fn id_is_stable(_: &cpal::DeviceId) -> bool {
    true
}

struct SystemOutput {
    device: cpal::Device,
    config: cpal::SupportedStreamConfig,
}

impl OpenOutput for SystemOutput {
    fn id(&self) -> Option<DeviceId> {
        let id = self.device.id().ok()?;
        Some(DeviceId::new(id.to_string()))
    }

    fn rate(&self) -> u32 {
        self.config.sample_rate()
    }

    fn start(
        self: Box<Self>,
        render: Render,
        failed: Box<dyn Fn() + Send>,
    ) -> Result<Box<dyn OutputStream>, AudioError> {
        let stream = match self.config.sample_format() {
            SampleFormat::I8 => self.build::<i8>(render, failed),
            SampleFormat::I16 => self.build::<i16>(render, failed),
            SampleFormat::I24 => self.build::<cpal::I24>(render, failed),
            SampleFormat::I32 => self.build::<i32>(render, failed),
            SampleFormat::U8 => self.build::<u8>(render, failed),
            SampleFormat::U16 => self.build::<u16>(render, failed),
            SampleFormat::U32 => self.build::<u32>(render, failed),
            SampleFormat::F32 => self.build::<f32>(render, failed),
            SampleFormat::F64 => self.build::<f64>(render, failed),
            other => Err(AudioError::failed(format!("samples as {other}"))),
        }?;
        stream.play().map_err(error)?;
        Ok(Box::new(SystemStream(stream)))
    }
}

impl SystemOutput {
    fn build<T: SizedSample + FromSample<f32>>(
        &self,
        mut render: Render,
        failed: Box<dyn Fn() + Send>,
    ) -> Result<cpal::Stream, AudioError> {
        let mut config = self.config.config();
        config.buffer_size = buffer_size(&self.device, config.sample_rate);
        let channels = usize::from(config.channels.max(1));
        self.device
            .build_output_stream(
                config,
                move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                    let times = info.timestamp();
                    let delay = times.playback.saturating_duration_since(times.callback);
                    let heard_at = Instant::now() + delay.min(LONGEST_DELAY);
                    let frames = data.len() / channels;
                    let mut out = data.chunks_exact_mut(channels);
                    render.render(frames, heard_at, |sample| {
                        if let Some(frame) = out.next() {
                            // Left and right only: a voice does not come from behind.
                            let (front, rest) = frame.split_at_mut(channels.min(2));
                            front.fill(T::from_sample(sample));
                            rest.fill(T::EQUILIBRIUM);
                        }
                    });
                },
                move |error: cpal::Error| {
                    // The stream goes on after these. After any other it is over, or plays on a
                    // device it was not opened for.
                    if !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                        failed();
                    }
                },
                None,
            )
            .map_err(error)
    }
}

/// 20 ms from PulseAudio. Left alone, it may take seconds of sound at once, and a stop would only be
/// heard after them.
#[cfg(target_os = "linux")]
fn buffer_size(device: &cpal::Device, rate: u32) -> cpal::BufferSize {
    match device.id() {
        Ok(id) if id.host() == cpal::HostId::PulseAudio => cpal::BufferSize::Fixed(rate / 50),
        _ => cpal::BufferSize::Default,
    }
}

/// These systems take little at a time by themselves.
#[cfg(not(target_os = "linux"))]
fn buffer_size(_: &cpal::Device, _: u32) -> cpal::BufferSize {
    cpal::BufferSize::Default
}

struct SystemStream(
    #[allow(
        dead_code,
        reason = "it plays while it is here, and closes when dropped"
    )]
    cpal::Stream,
);

impl OutputStream for SystemStream {}

fn error(error: cpal::Error) -> AudioError {
    match error.kind() {
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => AudioError::NoDevice,
        ErrorKind::DeviceBusy => AudioError::DeviceBusy,
        kind => AudioError::failed(kind),
    }
}

#[cfg(test)]
mod tests;
