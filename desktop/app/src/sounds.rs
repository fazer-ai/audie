//! The sounds that say a dictation started and ended, for who is not looking at the bar.

use std::f32::consts::TAU;
use std::sync::mpsc::{Sender, channel};

use audie_audio::{DeviceId, PlayOptions, Playback, Player};
use audie_contract::{Activity, Loudness, Settings};

const RATE: u32 = 48_000;
/// Two short notes, going up when it starts to listen and down when it stops.
const LOW: f32 = 587.33;
const HIGH: f32 = 880.0;
const NOTE_MS: usize = 70;
/// The device needs a moment of silence, or the first note is cut.
const LEAD_MS: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sound {
    Started,
    Stopped,
}

struct Order {
    sound: Sound,
    volume: f32,
    device: Option<DeviceId>,
}

pub(crate) struct Sounds {
    orders: Sender<Order>,
    last: Activity,
}

impl Sounds {
    /// Opening a device takes time, so it is done on a thread.
    pub(crate) fn start(player: Player) -> std::io::Result<Self> {
        let (orders, inbox) = channel::<Order>();
        std::thread::Builder::new()
            .name("sounds".to_owned())
            .spawn(move || {
                // Held until the next one: letting it go would silence it.
                let mut _playing: Option<Playback> = None;
                for order in inbox {
                    match play(&player, order) {
                        Ok(playback) => _playing = Some(playback),
                        Err(error) => tracing::warn!(%error, "a sound did not play"),
                    }
                }
            })?;
        Ok(Self {
            orders,
            last: Activity::Idle,
        })
    }

    pub(crate) fn follow(&mut self, activity: Activity, settings: &Settings) {
        let last = std::mem::replace(&mut self.last, activity);
        if let Some(sound) = sound(last, activity) {
            self.play(sound, settings);
        }
    }

    /// For the person to hear how loud it is.
    pub(crate) fn sample(&self, settings: &Settings) {
        self.play(Sound::Started, settings);
    }

    fn play(&self, sound: Sound, settings: &Settings) {
        let Some(volume) = volume(settings.dictation.sounds) else {
            return;
        };
        let device = settings.reading.output_device.clone().map(DeviceId::new);
        let order = Order {
            sound,
            volume,
            device,
        };
        if self.orders.send(order).is_err() {
            tracing::error!("the thread of the sounds is gone");
        }
    }
}

fn sound(last: Activity, now: Activity) -> Option<Sound> {
    let listens = |activity| matches!(activity, Activity::Recording { ready: true, .. });
    match (listens(last), listens(now)) {
        (false, true) => Some(Sound::Started),
        (true, false) => Some(Sound::Stopped),
        _ => None,
    }
}

fn volume(loudness: Loudness) -> Option<f32> {
    match loudness {
        Loudness::Off => None,
        Loudness::Low => Some(0.05),
        Loudness::Medium => Some(0.14),
        Loudness::High => Some(0.35),
    }
}

fn play(player: &Player, order: Order) -> Result<Playback, audie_audio::AudioError> {
    let options = PlayOptions {
        device: order.device,
        ..PlayOptions::default()
    };
    let (playback, mut feed) = player.play(options, |_| {})?;
    let notes = match order.sound {
        Sound::Started => [LOW, HIGH],
        Sound::Stopped => [HIGH, LOW],
    };
    if feed
        .segment()
        .push(&samples(notes, order.volume), RATE)
        .is_ok()
    {
        feed.finish();
    }
    Ok(playback)
}

fn samples(notes: [f32; 2], volume: f32) -> Vec<f32> {
    let per_ms = RATE as usize / 1000;
    let note = NOTE_MS * per_ms;
    let mut sound = vec![0.0; LEAD_MS * per_ms];
    for tone in notes {
        sound.extend((0..note).map(|at| {
            let part = at as f32 / note as f32;
            // Comes in fast and dies away, with no click at either end.
            let shape = (part * 12.0).min(1.0) * (1.0 - part).powi(2);
            (at as f32 / RATE as f32 * tone * TAU).sin() * shape * volume
        }));
    }
    sound
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sounds_when_the_microphone_really_listens_and_when_it_stops() {
        let recording = |ready| Activity::Recording {
            ready,
            locked: false,
        };
        assert_eq!(sound(Activity::Idle, recording(false)), None);
        assert_eq!(
            sound(recording(false), recording(true)),
            Some(Sound::Started)
        );
        assert_eq!(sound(recording(true), recording(true)), None);
        assert_eq!(
            sound(recording(true), Activity::Transcribing),
            Some(Sound::Stopped)
        );
        assert_eq!(sound(Activity::Transcribing, Activity::Idle), None);
    }

    #[test]
    fn a_sound_is_as_loud_as_it_was_asked_and_starts_and_ends_in_silence() {
        let sound = samples([LOW, HIGH], 0.35);
        let loudest = sound.iter().fold(0.0_f32, |most, now| most.max(now.abs()));
        assert!((0.2..=0.35).contains(&loudest), "{loudest}");
        assert!(sound[0].abs() < 0.001 && sound[sound.len() - 1].abs() < 0.001);
    }
}
