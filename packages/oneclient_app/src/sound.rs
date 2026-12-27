//! The launcher's few interface sounds. They play on a thread of their own, so a slow or missing
//! audio device never holds up the window

use std::sync::atomic::{AtomicBool, Ordering};

use freya::prelude::*;

use crate::hooks::use_settings_snapshot;

/// Where each one comes from is in `assets/sounds/SOURCES.md`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    /// The pointer moved onto a card, a page in the sidebar or the play button
    Hover,
    Click,
    /// Another version or instance was picked
    Switch,
    /// A game is starting
    Launch,
    /// The game is up
    Finish,
}

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Keeps the player in step with the setting
#[derive(PartialEq)]
pub struct SoundDriver;

impl Component for SoundDriver {
    fn render(&self) -> impl IntoElement {
        ENABLED.store(
            use_settings_snapshot().settings.interface_sounds,
            Ordering::Relaxed,
        );
        rect()
    }
}

pub fn play(sound: Sound) {
    if ENABLED.load(Ordering::Relaxed) {
        player::send(sound);
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod player {
    use std::io::Cursor;
    use std::sync::OnceLock;
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
    use std::time::{Duration, Instant};

    use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Source};

    use super::Sound;
    use crate::AppAssets;

    /// On top of how quietly the files themselves are saved
    const VOLUME: f32 = 0.6;
    /// Sweeping the pointer across a row of cards ticks along instead of rattling
    const HOVER_GAP: Duration = Duration::from_millis(70);
    /// A sound this late no longer belongs to what the person did
    const TOO_LATE: Duration = Duration::from_millis(250);
    /// The audio device is let go once nothing has played for this long
    const IDLE: Duration = Duration::from_secs(45);

    static PLAYER: OnceLock<Option<Sender<(Sound, Instant)>>> = OnceLock::new();

    pub fn send(sound: Sound) {
        let player = PLAYER.get_or_init(|| {
            let (sender, receiver) = mpsc::channel();
            std::thread::Builder::new()
                .name("interface-sounds".into())
                .spawn(move || run(&receiver))
                .inspect_err(|err| tracing::warn!("interface sounds are off: {err}"))
                .ok()
                .map(|_| sender)
        });
        if let Some(player) = player {
            let _ = player.send((sound, Instant::now()));
        }
    }

    fn run(sounds: &Receiver<(Sound, Instant)>) {
        let mut output: Option<MixerDeviceSink> = None;
        let mut last_played: Option<Instant> = None;

        loop {
            let (sound, asked) = if output.is_some() {
                match sounds.recv_timeout(IDLE) {
                    Ok(next) => next,
                    Err(RecvTimeoutError::Timeout) => {
                        output = None;
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(next) = sounds.recv() else { return };
                next
            };

            if sound == Sound::Hover && last_played.is_some_and(|at| at.elapsed() < HOVER_GAP) {
                continue;
            }
            if output.is_none() {
                output = open_output();
            }
            let Some(output) = &output else { continue };
            // Opening the device can take a while, and headphones longer still
            if asked.elapsed() > TOO_LATE {
                continue;
            }
            if let Some(source) = source(sound) {
                output.mixer().add(source.amplify(VOLUME));
                last_played = Some(Instant::now());
            }
        }
    }

    fn open_output() -> Option<MixerDeviceSink> {
        DeviceSinkBuilder::open_default_sink()
            .inspect_err(|err| tracing::debug!("no audio device for interface sounds: {err}"))
            .ok()
            .map(|mut output| {
                output.log_on_drop(false);
                output
            })
    }

    fn source(sound: Sound) -> Option<impl Source + Send + 'static> {
        let bytes = AppAssets::get_bytes(path(sound))?;
        Decoder::new(Cursor::new(bytes))
            .inspect_err(|err| tracing::warn!("{} can't be played: {err}", path(sound)))
            .ok()
    }

    fn path(sound: Sound) -> &'static str {
        match sound {
            Sound::Hover => "sounds/hover.wav",
            Sound::Click => "sounds/click.wav",
            Sound::Switch => "sounds/switch.wav",
            Sound::Launch => "sounds/launch.wav",
            Sound::Finish => "sounds/finish.wav",
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const ALL: [Sound; 5] = [
            Sound::Hover,
            Sound::Click,
            Sound::Switch,
            Sound::Launch,
            Sound::Finish,
        ];

        #[test]
        fn every_sound_is_short_and_quiet() {
            for sound in ALL {
                let source = source(sound).unwrap_or_else(|| panic!("{sound:?} is missing"));
                let length = source.total_duration().expect("a length");
                assert!(length < Duration::from_millis(450), "{sound:?}: {length:?}");
                let peak = source.fold(0_f32, |peak, sample| peak.max(sample.abs()));
                assert!((0.02..0.4).contains(&peak), "{sound:?} peaks at {peak}");
            }
        }

        #[test]
        fn every_sound_names_its_source_and_licence() {
            let sources = AppAssets::get_bytes("sounds/SOURCES.md").unwrap();
            let sources = std::str::from_utf8(&sources).unwrap();
            for sound in ALL {
                let file = path(sound).trim_start_matches("sounds/");
                let row = sources
                    .lines()
                    .find(|line| line.contains(&format!("`{file}`")))
                    .unwrap_or_else(|| panic!("{file} has no row"));
                assert!(row.contains("CC0") && row.contains("https://"), "{row}");
            }
        }
    }
}

/// Linux would need ALSA's development files to build
#[cfg(not(any(windows, target_os = "macos")))]
mod player {
    pub fn send(_: super::Sound) {}
}
