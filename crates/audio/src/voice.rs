//! Loads speech from the voice pack.

use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::{Context, Result};
use kira::sound::static_sound::StaticSoundData;
use rtd_core::files::DataFile;
use rtd_core::voice::{self, Part, VoiceClip, VoiceIndex, template_parts};
use tracing::warn;

/// Decodes clips on a thread, so that playing speech never stalls a frame.
pub(crate) struct Voices {
    index: VoiceIndex,
    requests: Sender<(u64, Vec<VoiceClip>)>,
    loaded: Receiver<(u64, Vec<StaticSoundData>)>,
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
        let (requests, incoming) = channel::<(u64, Vec<VoiceClip>)>();
        let (outgoing, loaded) = channel();
        std::thread::Builder::new()
            .name("voice".into())
            .spawn(move || {
                for (ticket, clips) in incoming {
                    let sounds = clips
                        .iter()
                        .filter_map(|c| {
                            decode(&mut file, *c)
                                .inspect_err(|e| warn!("voice clip: {e:#}"))
                                .ok()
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
    ) -> Vec<VoiceClip> {
        let mut clips = Vec::new();
        let mut say = |text: &str| match self.find(voice, text) {
            Some(clip) => clips.push(clip),
            None => warn!("{voice} cannot say {text:?}"),
        };
        for part in template_parts(template) {
            match part {
                Part::Literal(text) => say(text),
                Part::Variable("vehicle") => {
                    // Read in pairs, e.g., "sixty-five, oh seven".
                    let number = variables.get("vehicle").map_or("", String::as_str);
                    let odd = number.len() % 2;
                    if odd == 1 {
                        say(&format!("0{}", &number[..1]));
                    }
                    for pair in number.as_bytes()[odd..].chunks(2) {
                        say(&String::from_utf8_lossy(pair));
                    }
                }
                Part::Variable(name) => match variables.get(name) {
                    Some(value) if self.find(voice, value).is_some() => say(value),
                    Some(value) => value.split(',').map(str::trim).for_each(&mut say),
                    None => {}
                },
            }
        }
        clips
    }

    pub fn load(&mut self, clips: Vec<VoiceClip>) -> u64 {
        self.next += 1;
        if self.requests.send((self.next, clips)).is_ok() {
            self.waiting += 1;
        }
        self.next
    }

    pub fn ready(&mut self) -> Option<(u64, Vec<StaticSoundData>)> {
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
