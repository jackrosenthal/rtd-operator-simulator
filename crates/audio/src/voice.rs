//! Loads speech from the voice pack.

use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::{Context, Result};
use kira::sound::static_sound::StaticSoundData;
use rtd_core::files::DataFile;
use rtd_core::voice::{self, Part, VoiceClip, VoiceIndex, sentences, stop_pieces, template_parts};
use tracing::warn;

/// Seconds between the clips of one announcement.
pub(crate) const GAP: f64 = 0.07;
// The bus's pauses, less the 0.07 s of silence which the ends of two clips
// hold.  Those in stop names are measured from "Table Mesa and 40th Street"
// on a bus, and the one between sentences is assumed.
const BEFORE_AND: f64 = 0.52;
const AFTER_AND: f64 = 0.35;
const BEFORE_STREET_TYPE: f64 = 0.2;
const BETWEEN_SENTENCES: f64 = 0.35;

/// A clip, or the sound decoded from one, and the seconds of silence after.
pub(crate) type Paused<T> = (T, f64);

/// Decodes clips on a thread, so that playing speech never stalls a frame.
pub(crate) struct Voices {
    index: VoiceIndex,
    requests: Sender<(u64, Vec<Paused<VoiceClip>>)>,
    loaded: Receiver<(u64, Vec<Paused<StaticSoundData>>)>,
    next: u64,
    waiting: usize,
    /// Wait for clips instead of playing them when ready, to render offline
    /// repeatably.
    blocking: bool,
}

impl Voices {
    pub fn open(data: &Path, blocking: bool) -> Result<Self> {
        let index: VoiceIndex = rtd_core::pack::load_source(&voice::index_path(data))?;
        let path = voice::clips_path(data);
        let mut file =
            DataFile::open(&path).with_context(|| format!("opening {}", path.display()))?;
        let (requests, incoming) = channel::<(u64, Vec<Paused<VoiceClip>>)>();
        let (outgoing, loaded) = channel();
        std::thread::Builder::new()
            .name("voice".into())
            .spawn(move || {
                for (ticket, clips) in incoming {
                    let sounds = clips
                        .iter()
                        .filter_map(|&(clip, pause)| {
                            decode(&mut file, clip)
                                .inspect_err(|e| warn!("voice clip: {e:#}"))
                                .ok()
                                .map(|sound| (sound, pause))
                        })
                        .collect();
                    if outgoing.send((ticket, sounds)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            index,
            requests,
            loaded,
            next: 0,
            waiting: 0,
            blocking,
        })
    }

    pub fn riders(&self) -> &[voice::RiderVoice] {
        &self.index.riders
    }

    pub fn find(&self, voice: &str, text: &str) -> Option<VoiceClip> {
        self.index.clips.get(&voice::key(voice, text)).copied()
    }

    /// Something `voice` says which takes about as long as `letters` of text.
    pub fn similar(&self, voice: &str, letters: usize) -> Option<VoiceClip> {
        let prefix = voice::key(voice, "");
        let clips = self
            .index
            .clips
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix));
        let clip = clips.min_by_key(|(k, _)| ((k.len() - prefix.len()).abs_diff(letters), *k));
        clip.map(|(_, c)| *c)
    }

    /// Clips for a template from `assets/service/announcements.toml`.
    /// Variables with several values, separated by commas, become several
    /// clips.
    pub fn compose(
        &self,
        voice: &str,
        template: &str,
        variables: &HashMap<&str, String>,
    ) -> Vec<Paused<VoiceClip>> {
        let mut clips = Vec::new();
        let mut say = |text: &str, pause: f64| match self.find(voice, text) {
            Some(clip) => clips.push((clip, pause)),
            None => warn!("{voice} cannot say {text:?}"),
        };
        let end = if voice == "bus" {
            BETWEEN_SENTENCES
        } else {
            GAP
        };
        for part in template_parts(template) {
            match part {
                Part::Literal(text) => {
                    for text in sentences(voice, text) {
                        let ends = text.ends_with(['.', '!', '?']);
                        say(text, if ends { end } else { GAP });
                    }
                }
                Part::Variable("vehicle") => {
                    // Read in pairs, e.g., "sixty-five, oh seven".
                    let number = variables.get("vehicle").map_or("", String::as_str);
                    let odd = number.len() % 2;
                    if odd == 1 {
                        say(&format!("0{}", &number[..1]), GAP);
                    }
                    for pair in number.as_bytes()[odd..].chunks(2) {
                        say(&String::from_utf8_lossy(pair), GAP);
                    }
                }
                Part::Variable("stop") => {
                    let name = variables.get("stop").map_or("", String::as_str);
                    let pieces = stop_pieces(name);
                    for (i, piece) in pieces.iter().enumerate() {
                        let pause = match (*piece, pieces.get(i + 1)) {
                            (_, None) => end,
                            ("and", _) => AFTER_AND,
                            (_, Some(&"and")) => BEFORE_AND,
                            _ => BEFORE_STREET_TYPE,
                        };
                        say(piece, pause);
                    }
                }
                Part::Variable(name) => match variables.get(name) {
                    Some(value) if self.find(voice, value).is_some() => say(value, end),
                    Some(value) => value.split(',').for_each(|v| say(v.trim(), end)),
                    None => {}
                },
            }
        }
        clips
    }

    pub fn load(&mut self, clips: Vec<Paused<VoiceClip>>) -> u64 {
        self.next += 1;
        if self.requests.send((self.next, clips)).is_ok() {
            self.waiting += 1;
        }
        self.next
    }

    pub fn ready(&mut self) -> Option<(u64, Vec<Paused<StaticSoundData>>)> {
        if self.waiting == 0 {
            return None;
        }
        let done = if self.blocking {
            self.loaded.recv().ok()
        } else {
            self.loaded.try_recv().ok()
        };
        if done.is_some() {
            self.waiting -= 1;
        }
        done
    }
}

fn decode(file: &mut DataFile, clip: VoiceClip) -> Result<StaticSoundData> {
    let mut bytes = vec![0; clip.len as usize];
    file.seek(SeekFrom::Start(clip.offset))?;
    file.read_exact(&mut bytes)?;
    Ok(StaticSoundData::from_cursor(Cursor::new(bytes))?)
}
