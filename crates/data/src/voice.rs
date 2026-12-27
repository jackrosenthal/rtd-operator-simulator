//! Generates the voice pack: every phrase in `assets/service`, and every stop,
//! route, and destination in the network pack.
//!
//! Clips are cached in `<data dir>/sources/voice` by content, so a rebuild
//! speaks only what changed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, ensure};
use rtd_core::network::{Mode, Network};
use rtd_core::voice::{
    self, Part, RiderVoice, VoiceClip, VoiceIndex, announced_stop, next_station, sentences,
    stop_pieces, template_parts,
};
use rtd_core::{assets, pack};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tracing::info;

use crate::hop;

const SCRIPT: &str = include_str!("voice.py");
/// Bump when `voice.py` or the model changes how clips sound.
const REVISION: u32 = 1;

/// Overlapping talkers in each crowd loop.
const MURMURS: [usize; 3] = [3, 8, 24];

#[derive(Deserialize)]
struct Speech {
    voices: Vec<Voice>,
    riders: Vec<Voice>,
    lines: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct Voice {
    id: String,
    blend: BTreeMap<String, f32>,
    speed: f32,
    #[serde(default)]
    high: bool,
}

#[derive(Deserialize)]
struct Announcements {
    announcements: Vec<Announcement>,
    operator_phrases: Vec<Phrase>,
    station_names: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Announcement {
    service: String,
    text: String,
}

#[derive(Deserialize)]
struct Phrase {
    text: String,
}

#[derive(Default, Deserialize)]
struct Phonemes {
    #[serde(flatten)]
    words: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Pronunciation {
    inferred: Phonemes,
    assumed: Phonemes,
    abbreviations: HashMap<String, String>,
}

struct Job {
    key: String,
    out: PathBuf,
    request: serde_json::Value,
}

pub fn build(data: &Path) -> Result<()> {
    let network: Network = pack::load(&data.join("pack/network.bin"))?;
    let speech: Speech = assets::load("service/speech.toml")?;
    let announcements: Announcements = assets::load("service/announcements.toml")?;
    let speaker = Speaker::new(assets::load("service/pronunciation.toml")?);
    let hop = hop::Table::load()?;
    let scripts = scripts(&network, &speech, &announcements, &hop);

    let cache = data.join("sources/voice");
    fs::create_dir_all(&cache)?;
    let mut jobs = Vec::new();
    for v in speech.voices.iter().chain(&speech.riders) {
        for text in scripts.get(v.id.as_str()).into_iter().flatten() {
            let spoken = speaker.expand(text);
            let name = digest(&format!("{REVISION}|{:?}|{}|{spoken}", v.blend, v.speed));
            let out = cache.join(format!("{name}.ogg"));
            jobs.push(Job {
                key: voice::key(&v.id, text),
                request: serde_json::json!({
                    "out": out, "text": spoken, "blend": v.blend, "speed": v.speed,
                }),
                out,
            });
        }
    }
    speak(data, &jobs)?;

    let talk: Vec<&PathBuf> = jobs
        .iter()
        .filter(|j| j.key.starts_with("rider-"))
        .map(|j| &j.out)
        .collect();
    let murmurs: Vec<Job> = MURMURS
        .into_iter()
        .map(|voices| {
            let name = digest(&format!("{REVISION}|{voices}|{talk:?}"));
            let out = cache.join(format!("{name}.ogg"));
            Job {
                key: voice::key("murmur", &voices.to_string()),
                request: serde_json::json!({ "out": out, "murmur": talk, "voices": voices }),
                out,
            }
        })
        .collect();
    speak(data, &murmurs)?;

    jobs.extend(murmurs);
    write_pack(data, &jobs, &speech.riders)
}

fn digest(text: &str) -> String {
    let hash = Sha256::digest(text);
    hash[..12].iter().map(|b| format!("{b:02x}")).collect()
}

/// Text to speak, by voice.
fn scripts<'a>(
    network: &Network,
    speech: &'a Speech,
    announcements: &'a Announcements,
    hop: &hop::Table,
) -> HashMap<&'a str, BTreeSet<String>> {
    let mut scripts: HashMap<&str, BTreeSet<String>> = HashMap::new();
    let mut add = |voice: &'a str, text: &str| {
        let text = text.trim();
        if !text.is_empty() {
            scripts.entry(voice).or_default().insert(text.to_owned());
        }
    };
    fn literals(template: &str) -> impl Iterator<Item = &str> {
        template_parts(template)
            .into_iter()
            .filter_map(|p| match p {
                Part::Literal(text) => Some(text),
                Part::Variable(_) => None,
            })
    }
    for a in &announcements.announcements {
        literals(&a.text)
            .flat_map(|t| sentences(&a.service, t))
            .for_each(|t| add(&a.service, t));
    }
    for p in &announcements.operator_phrases {
        literals(&p.text).for_each(|t| add("operator", t));
    }
    for (group, lines) in &speech.lines {
        for line in lines {
            if group == "rider" {
                speech.riders.iter().for_each(|v| add(&v.id, line));
            } else {
                speech
                    .voices
                    .iter()
                    .filter(|v| v.id.starts_with(group))
                    .for_each(|v| add(&v.id, line));
            }
        }
    }
    // Vehicle numbers are read in pairs.
    for voice in ["dispatch", "dispatch-2", "operator"] {
        (0..100).for_each(|n| add(voice, &format!("{n:02}")));
    }

    for pattern in &network.patterns {
        let route = &network.routes[pattern.route.ix()];
        let voice = match route.mode {
            Mode::Bus => "bus",
            Mode::LightRail => "light-rail",
            Mode::CommuterRail => "commuter-rail",
        };
        for s in &pattern.stops {
            let name = announced_stop(&network.stops[s.stop.ix()].name);
            if route.mode == Mode::LightRail {
                let name = announcements.station_names.get(&name).unwrap_or(&name);
                add(voice, name);
                add(voice, next_station(name));
            } else if route.mode == Mode::Bus {
                stop_pieces(&name).into_iter().for_each(|p| add(voice, p));
            } else {
                add(voice, &name);
            }
        }
        add(voice, &pattern.headsign);
        if route.mode == Mode::Bus {
            add(voice, &route.short_name);
        } else {
            add(voice, &format!("{} Line", route.short_name));
        }
    }
    // The game adds the HOP's trips.
    add("bus", "HOP");
    for line in &hop.line {
        add("bus", &line.sign);
        for call in &line.stops {
            stop_pieces(&announced_stop(&call.name))
                .into_iter()
                .for_each(|p| add("bus", p));
        }
    }
    scripts
}

fn speak(data: &Path, jobs: &[Job]) -> Result<()> {
    let mut seen = BTreeSet::new();
    let missing: Vec<&Job> = jobs
        .iter()
        .filter(|j| !j.out.exists() && seen.insert(&j.out))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = (cores / 4).clamp(1, 10).min(missing.len());
    info!("speaking {} clips with {workers} workers", missing.len());
    let script = data.join("sources/voice/voice.py");
    fs::write(&script, SCRIPT)?;
    // Resolve the environment once, before the workers race for the lock.
    let sync = Command::new("uv")
        .env_remove("RUST_LOG") // uv logs in response
        .args(["sync", "--quiet", "--script"])
        .arg(&script)
        .status()
        .context("running uv")?;
    ensure!(sync.success(), "uv could not prepare voice.py");

    let next = AtomicUsize::new(0);
    let failure = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                if let Err(e) = run_worker(data, &script, &missing, &next) {
                    next.store(missing.len(), Ordering::Relaxed);
                    failure.lock().unwrap().get_or_insert(e);
                }
            });
        }
    });
    failure.into_inner().unwrap().map_or(Ok(()), Err)
}

fn run_worker(data: &Path, script: &Path, jobs: &[&Job], next: &AtomicUsize) -> Result<()> {
    let mut child = Command::new("uv")
        .env_remove("RUST_LOG")
        .args(["run", "--quiet", "--script"])
        .arg(script)
        .arg(data.join("assets/voice/kokoro-v1.0.onnx"))
        .arg(data.join("assets/voice/voices-v1.0.bin"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut requests = child.stdin.take().context("no stdin")?;
    let mut replies = BufReader::new(child.stdout.take().context("no stdout")?).lines();
    loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(job) = jobs.get(i) else { break };
        writeln!(requests, "{}", job.request)?;
        replies
            .next()
            .with_context(|| format!("voice.py stopped at {}", job.key))??;
        if (i + 1).is_multiple_of(500) {
            info!("spoke {} of {}", i + 1, jobs.len());
        }
    }
    drop(requests);
    ensure!(child.wait()?.success(), "voice.py failed");
    Ok(())
}

fn write_pack(data: &Path, jobs: &[Job], riders: &[Voice]) -> Result<()> {
    let mut index = VoiceIndex {
        clips: HashMap::new(),
        riders: riders
            .iter()
            .map(|v| RiderVoice {
                name: v.id.clone(),
                high: v.high,
            })
            .collect(),
    };
    let mut blob = Vec::new();
    let mut placed: HashMap<&Path, VoiceClip> = HashMap::new();
    for job in jobs {
        let clip = match placed.get(job.out.as_path()) {
            Some(clip) => *clip,
            None => {
                let bytes = fs::read(&job.out)?;
                let clip = VoiceClip {
                    offset: blob.len() as u64,
                    len: bytes.len() as u32,
                    duration: ogg_duration(&bytes)
                        .with_context(|| format!("reading {}", job.out.display()))?,
                };
                blob.extend(bytes);
                placed.insert(&job.out, clip);
                clip
            }
        };
        index.clips.insert(job.key.clone(), clip);
    }
    let seconds: f32 = placed.values().map(|c| c.duration).sum();
    info!(
        "voice pack: {} clips, {:.0} minutes, {:.1} MB",
        index.clips.len(),
        seconds / 60.0,
        blob.len() as f64 / 1e6
    );
    pack::replace(&voice::clips_path(data), &blob)?;
    pack::save_source(&voice::index_path(data), &index)
}

/// Seconds, from the granule position of the last Ogg page.
fn ogg_duration(bytes: &[u8]) -> Option<f32> {
    let page = bytes.windows(4).rposition(|w| w == b"OggS")?;
    let samples = u64::from_le_bytes(bytes.get(page + 6..page + 14)?.try_into().ok()?);
    let header = bytes.windows(7).position(|w| w == b"\x01vorbis")?;
    let rate = u32::from_le_bytes(bytes.get(header + 12..header + 16)?.try_into().ok()?);
    Some(samples as f32 / rate as f32)
}

/// Turns text as written in the feed into words the model can speak, with
/// phonemes inline as `[word](/phonemes/)`.
struct Speaker {
    phonemes: HashMap<String, String>,
    abbreviations: HashMap<String, String>,
}

impl Speaker {
    fn new(p: Pronunciation) -> Self {
        let mut phonemes = p.assumed.words;
        phonemes.extend(p.inferred.words);
        phonemes.remove("source");
        Self {
            phonemes,
            abbreviations: p.abbreviations,
        }
    }

    fn expand(&self, text: &str) -> String {
        if let Some(line) = text.strip_suffix(" Line").filter(|l| l.len() == 1) {
            return format!("the {} Line", letter(line));
        }
        let text = text
            .replace('&', " and ")
            .replace('@', " at ")
            .replace('/', " and ")
            .replace(['#', '[', ']'], " ");
        let mut words: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            let base = word.trim_end_matches(['.', ',']);
            if self.abbreviations.contains_key(base) || !splits(word) {
                words.push(word.to_owned());
            } else {
                // "Decatur-Federal" names two places.
                let (a, b) = word.split_once('-').unwrap_or((word, ""));
                words.extend([format!("{a},"), b.to_owned()]);
            }
        }
        let mut out: Vec<String> = Vec::new();
        for i in 0..words.len() {
            let spoken = self.word(&words, i);
            if spoken == "," {
                if let Some(last) = out.last_mut().filter(|w| !w.ends_with(',')) {
                    last.push(',');
                }
            } else if !spoken.is_empty() && out.last() != Some(&spoken) {
                out.push(spoken);
            }
        }
        while out.len() > 1 && out.last().is_some_and(|w| w == "and") {
            out.pop();
        }
        let mut text = out.join(" ");
        if !text.ends_with(['.', '!', '?', ',']) {
            text.push('.');
        }
        text
    }

    fn word(&self, words: &[String], i: usize) -> String {
        let at = |i: usize| words.get(i).map(String::as_str);
        let word = &*words[i];
        let (previous, next) = (i.checked_sub(1).and_then(at), at(i + 1));
        if word == "-" {
            return ",".into();
        }
        // Sentence punctuation stays; the feed's stray "St." does not.
        let base = word.trim_end_matches(['.', ',', '!', '?', ':']);
        let end = &word[base.len()..];
        let end = if next.is_some_and(|n| n == "and") {
            ""
        } else if end == ":" {
            ","
        } else {
            end
        };
        // "E St", as opposed to "E St Vrain St".
        let lettered = at(i + 2).is_none_or(|w| w == "and")
            && next.is_some_and(|n| {
                let n = n.trim_end_matches('.');
                matches!(
                    n,
                    "Ave" | "St" | "Rd" | "Dr" | "Ln" | "Ct" | "Cir" | "Blvd" | "Pl" | "Way"
                )
            });
        // A street type ends the street's name.
        let ends_name = previous.is_some_and(|p| p != "and")
            && next.is_none_or(|n| {
                matches!(
                    n,
                    "and"
                        | "Station"
                        | "Stn"
                        | "PnR"
                        | "Park-n-Ride"
                        | "via"
                        | "Farside"
                        | "Nearside"
                ) || n.starts_with('(')
                    || n == "-"
            });
        let highway = previous
            .is_some_and(|p| matches!(p.trim_end_matches('.'), "US" | "CO" | "Hwy" | "Sh" | "SH"));
        let spoken = match base {
            "N" | "S" | "E" | "W" if next.is_some() && !lettered => match base {
                "N" => "North",
                "S" => "South",
                "E" => "East",
                _ => "West",
            }
            .into(),
            "St" if ends_name || next.is_none() => "Street".into(),
            "St" => "Saint".into(),
            "Dr" if ends_name || next.is_none() => "Drive".into(),
            "Dr" => "Doctor".into(),
            "US" if next.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())) => {
                format!("{} {}", letter("U"), letter("S"))
            }
            "CO" => "Colorado".into(),
            _ if self.abbreviations.contains_key(base) => self.abbreviations[base]
                .split(' ')
                .map(|w| self.pronounce(w))
                .collect::<Vec<_>>()
                .join(" "),
            _ => {
                if let Some(n) = ordinal_number(base) {
                    ordinal(n)
                } else if let Ok(n) = base.parse::<u32>() {
                    if base.len() == 2 && base.starts_with('0') {
                        format!("oh {}", digits(n))
                    } else if highway || next == Some("Block") || n > 99 {
                        paired(n)
                    } else {
                        cardinal(n)
                    }
                } else if let Some(code) = coded(base) {
                    code
                } else {
                    self.pronounce(base)
                }
            }
        };
        if spoken.is_empty() {
            spoken
        } else {
            format!("{spoken}{end}")
        }
    }

    fn pronounce(&self, word: &str) -> String {
        match self.phonemes.get(word) {
            Some(p) => format!("[{word}](/{p}/)"),
            None if word.len() == 1
                && word.chars().all(|c| c.is_ascii_uppercase())
                && word != "I" =>
            {
                letter(word)
            }
            None => word.to_owned(),
        }
    }
}

fn splits(word: &str) -> bool {
    word.split_once('-').is_some_and(|(a, b)| {
        let long = |s: &str| s.len() > 3 && s.chars().all(|c| c.is_alphabetic());
        long(a) && b.split('-').all(long)
    })
}

/// A lone "A" would be read as the article.
fn letter(c: &str) -> String {
    if c == "A" {
        "[A](/ˈA/)".into()
    } else {
        c.to_owned()
    }
}

/// Route and highway codes mixing letters and digits, e.g., `15L`, `E-470`,
/// `C-Line`, `FF1`.
fn coded(word: &str) -> Option<String> {
    let letters = |s: &str| {
        s.chars()
            .map(|c| letter(&c.to_string()))
            .collect::<Vec<_>>()
            .join(" ")
    };
    if let Some(line) = word.strip_suffix("-Line") {
        return Some(format!("{} Line", letters(line)));
    }
    let word = word.replace('-', "");
    let digit = word.find(|c: char| c.is_ascii_digit());
    let upper = |s: &str| s.chars().all(|c| c.is_ascii_uppercase());
    let Some(start) = digit else {
        let route = matches!(
            word.as_str(),
            "AL" | "AT"
                | "ATA"
                | "CV"
                | "DTC"
                | "EV"
                | "GS"
                | "IBM"
                | "CPV"
                | "NRL"
                | "PD"
                | "RX"
                | "DIA"
                | "GVR"
        );
        return route.then(|| letters(&word));
    };
    let end = word[start..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(word.len(), |n| start + n);
    if !upper(&word[..start]) || !upper(&word[end..]) || word.len() > 6 {
        return None;
    }
    let number = paired(word[start..end].parse().ok()?);
    let parts = [letters(&word[..start]), number, letters(&word[end..])];
    Some(parts.join(" ").trim().to_owned())
}

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

fn digits(n: u32) -> &'static str {
    ONES[n as usize % 20]
}

fn cardinal(n: u32) -> String {
    match n {
        0..20 => digits(n).into(),
        20..100 if n.is_multiple_of(10) => TENS[n as usize / 10].into(),
        20..100 => format!("{}-{}", TENS[n as usize / 10], digits(n % 10)),
        100..1000 if n.is_multiple_of(100) => format!("{} hundred", digits(n / 100)),
        100..1000 => format!("{} hundred {}", digits(n / 100), cardinal(n % 100)),
        _ if n.is_multiple_of(1000) => format!("{} thousand", cardinal(n / 1000)),
        _ => format!("{} thousand {}", cardinal(n / 1000), cardinal(n % 1000)),
    }
}

/// As routes, highways, and addresses are read: 287 is "two eighty-seven",
/// 104 "one oh four", and 4200 "forty-two hundred".
fn paired(n: u32) -> String {
    let (high, low) = (n / 100, n % 100);
    match (high, low) {
        (0, _) => cardinal(n),
        (_, 0) if high.is_multiple_of(10) => cardinal(n),
        (_, 0) => format!("{} hundred", cardinal(high)),
        (_, 1..10) => format!("{} oh {}", cardinal(high), digits(low)),
        _ => format!("{} {}", cardinal(high), cardinal(low)),
    }
}

fn ordinal_number(word: &str) -> Option<u32> {
    let n = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|s| word.strip_suffix(s))?;
    n.parse().ok()
}

fn ordinal(n: u32) -> String {
    let words = cardinal(n);
    let cut = words.rfind([' ', '-']).map_or(0, |i| i + 1);
    let (head, last) = words.split_at(cut);
    let last = match last {
        "one" => "first".into(),
        "two" => "second".into(),
        "three" => "third".into(),
        "five" => "fifth".into(),
        "eight" => "eighth".into(),
        "nine" => "ninth".into(),
        "twelve" => "twelfth".into(),
        w if w.ends_with('y') => format!("{}ieth", &w[..w.len() - 1]),
        w => format!("{w}th"),
    };
    format!("{head}{last}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_feed_text() {
        let speaker = Speaker::new(assets::load("service/pronunciation.toml").unwrap());
        for (text, expect) in [
            (
                "W 100th Ave & Pecos St",
                "West one hundredth Avenue and [Pecos](/pˈAkOs/) Street.",
            ),
            (
                "S St Vrain St & E St",
                "South Saint Vrain Street and E Street.",
            ),
            (
                "US 287 & Niwot Rd",
                "U S two eighty-seven and [Niwot](/nˈIwɑt/) Road.",
            ),
            (
                "4200 Block 9th Ave",
                "forty-two hundred Block ninth Avenue.",
            ),
            ("104L", "one oh four L."),
            ("15", "fifteen."),
            ("AB1", "[A](/ˈA/) B one."),
            ("07", "oh seven."),
            ("A Line", "the [A](/ˈA/) Line"),
            (
                "C-470 Univ Park-n-Ride",
                "C four seventy University Park and Ride.",
            ),
            ("Decatur-Federal Station", "Decatur, Federal Station."),
            (
                "Dtwn Boulder via 28th St",
                "Downtown Boulder via twenty-eighth Street.",
            ),
            (
                "US 36 & Broomfield Stn via 120th Ave",
                "U S thirty-six and Broomfield Station via one hundred twentieth Avenue.",
            ),
            ("Next stop,", "Next stop,"),
            ("and", "and."),
            ("Attention: ramp", "Attention, ramp."),
        ] {
            assert_eq!(speaker.expand(text), expect, "{text}");
        }
    }
}
