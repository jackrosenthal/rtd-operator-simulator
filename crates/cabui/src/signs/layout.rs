//! Headsigns split into pages, and fit to each sign.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use super::SignKind;
use crate::dots::{DotFont, Dots};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignPage {
    /// Empty for a page without a route.
    pub route: String,
    /// Starts with `via` on a page which names the way.
    pub text: String,
}

impl SignPage {
    pub fn text(text: &str) -> Self {
        Self {
            route: String::new(),
            text: text.to_owned(),
        }
    }
}

/// Misspellings in the feed.
const CORRECTIONS: [(&str, &str); 5] = [
    ("Broomfiled", "Broomfield"),
    ("Prarie", "Prairie"),
    ("Dwtn", "Dtwn"),
    ("Pnr", "PnR"),
    ("Xing", "Crossing"),
];

/// A number, perhaps with letters, e.g., `83D`, unlike `72nd`.
fn looks_like_route(word: &str) -> bool {
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    (1..=3).contains(&digits)
        && word.len() <= digits + 1
        && word.bytes().skip(digits).all(|b| b.is_ascii_uppercase())
}

/// Splits a GTFS headsign into the pages which a sign shows in turn.
///
/// A page ends at `via`, at two spaces, and at a route number inside the
/// headsign, e.g., `Leetsdale 11 I-25/Broadway`, where a trip changes routes.
pub fn pages(route: &str, headsign: &str) -> Vec<SignPage> {
    if let Some(place) = ["Free MallRide ", "Free MetroRide "]
        .iter()
        .find_map(|p| headsign.strip_prefix(p))
    {
        let ride = &headsign[..headsign.len() - place.len() - 1];
        return vec![SignPage::text(ride), SignPage::text(place)];
    }
    // Photos: `HOP/COUNTERCLOCKWISE`.
    if route == "HOP" {
        let direction = headsign.to_uppercase();
        return vec![SignPage::text(&format!("{route}/{direction}"))];
    }
    // The sign list has one sign for every SeniorShopper trip, 055A.
    if route == "Shopper" {
        return vec![SignPage::text("Shopper Special")];
    }
    // Photo: `FF1 Dtwn Boulder`, and then `FF1 All Stations`.
    for (suffix, pattern) in [(" All-Station", "All Stations"), (" Express", "Express")] {
        if let Some(place) = headsign.strip_suffix(suffix) {
            let mut out = pages(route, place);
            out.push(SignPage {
                route: route.to_uppercase(),
                text: pattern.to_owned(),
            });
            return out;
        }
    }
    let mut pages = Vec::new();
    let mut current = route.to_uppercase();
    let mut words: Vec<String> = Vec::new();
    let mut via = false;
    let mut flush = |words: &mut Vec<String>, via: &mut bool, route: &str| {
        if !words.is_empty() {
            let text = words.join(" ");
            pages.push(SignPage {
                route: route.to_owned(),
                text: if *via { format!("via {text}") } else { text },
            });
            words.clear();
            *via = false;
        }
    };
    let mut previous = "";
    let headsign = headsign.replace(" / ", "/").replace("/ ", "/");
    for word in headsign.split(' ') {
        let same = word.eq_ignore_ascii_case(route);
        if word.is_empty() || word == "-" {
            // `124th - Eastlake` keeps its dash.
            if word.is_empty() {
                flush(&mut words, &mut via, &current);
            } else {
                words.push(word.to_owned());
            }
        } else if word.eq_ignore_ascii_case("via") {
            flush(&mut words, &mut via, &current);
            via = true;
        } else if same && !via
            || looks_like_route(word) && !words.is_empty() && previous != "US" && previous != "&"
        {
            flush(&mut words, &mut via, &current);
            current = word.to_owned();
        } else {
            let word = CORRECTIONS
                .iter()
                .find(|(from, _)| *from == word)
                .map_or(word, |(_, to)| to);
            words.push(word.replace("Broomfiled", "Broomfield"));
        }
        previous = word;
    }
    flush(&mut words, &mut via, &current);
    pages
}

/// Pages of a train's signs: the line, and then the destination.
pub fn rail_pages(line: &str, headsign: &str) -> Vec<String> {
    let name = format!("{} LINE", line.to_uppercase());
    let place = [
        format!("{line}-Line "),
        format!("{line} Line "),
        "Train ".to_owned(),
    ]
    .iter()
    .find_map(|p| headsign.strip_prefix(p.as_str()))
    .unwrap_or(headsign);
    let place = place.strip_prefix("to ").unwrap_or(place);
    vec![name, place.to_uppercase()]
}

/// Shorter forms, in the order tried.  RTD writes most of them in the feed.
const SHORTER: [(&str, &str); 19] = [
    ("Eastbound", "EB"),
    ("Park-n-Ride", "PnR"),
    ("Station", "Stn"),
    ("Downtown", "Dtwn"),
    ("High School", "HS"),
    ("Community College", "CC"),
    ("Cntr", "Ctr"),
    ("Center", "Ctr"),
    ("Community", "Comm"),
    ("Commerce City", "Comm City"),
    ("Crossroads", "Xroads"),
    ("Crossing", "Xing"),
    ("Original", "Orig"),
    ("Westminster", "Westmnstr"),
    ("Lakewood", "Lkwd"),
    ("Broomfield", "Bfld"),
    ("University", "Univ"),
    ("Premium ", ""),
    ("Medical ", "Med "),
];

/// Forms for the side sign, where the choice is to page.
const SHORTEST: [(&str, &str); 9] = [
    (" St ", " "),
    ("Aurora Metro", "Aurora Met"),
    ("Northglenn", "Nrthglnn"),
    ("Arapahoe", "Arap"),
    ("Colorado", "Colo"),
    ("Boulder", "Bldr"),
    ("National Western", "Natl Western"),
    (" Ave", ""),
    (" Stn", ""),
];

/// The text shortened step by step until `fits`.
fn shorten(text: &str, forms: &[(&str, &str)], fits: impl Fn(&str) -> bool) -> Option<String> {
    let mut text = text.to_owned();
    if fits(&text) {
        return Some(text);
    }
    for (from, to) in forms {
        if text.contains(from) {
            text = text.replace(from, to);
            if fits(&text) {
                return Some(text);
            }
        }
    }
    None
}

/// Every split into two lines, the most even first.
///
/// Lines may break after a slash.  Splits which leave a word of a name
/// alone, e.g., `Table` and `Mesa Station`, or an `&` hanging, come later.
fn halves(text: &str) -> Vec<(String, String)> {
    let mut splits: Vec<_> = text
        .match_indices([' ', '/'])
        .map(|(i, _)| {
            let (a, b) = text.split_at(i + 1);
            let b = b.trim_start_matches("- ");
            (a.trim_end_matches(" - ").trim().to_owned(), b.to_owned())
        })
        .filter(|(a, b)| a != "-" && !b.is_empty())
        .collect();
    splits.sort_by_key(|(a, b)| {
        let lone = match (a.contains([' ', '/']), b.starts_with('&')) {
            (true, _) if b == "PnR" => 3,
            (true, _) => 0,
            (false, true) => 2,
            (false, false) if b.contains(' ') => 3,
            (false, false) => 0,
        };
        let hanging = a.ends_with('&') || a.ends_with(" -") || a == "via";
        a.len().max(b.len()) + lone + if hanging { 4 } else { 0 }
    });
    splits
}

fn center(panel: &mut Dots, text: &Dots, left: usize, y: usize) {
    let x = left + (panel.width - left).saturating_sub(text.width) / 2;
    panel.blit(text, x as i32, y as i32);
}

/// The route at the left, and the text centered in the rest.
pub fn front(page: &SignPage) -> Dots {
    let (w, h) = SignKind::Front.matrix();
    let mut panel = Dots::new(w, h);
    let route = DotFont::Large.render(&page.route);
    panel.blit(&route, 0, 0);
    let left = if route.width == 0 { 0 } else { route.width + 5 };
    let room = w - left;

    for font in [DotFont::Large, DotFont::Medium] {
        if font.width(&page.text) <= room {
            center(
                &mut panel,
                &font.render(&page.text),
                left,
                h - font.height(),
            );
            return panel;
        }
    }
    let medium = DotFont::Medium;
    if page.text.len() < 26
        && let Some(text) = shorten(&page.text, &SHORTER, |t| medium.width(t) <= room)
    {
        center(&mut panel, &medium.render(&text), left, h - medium.height());
        return panel;
    }
    // Photo: `JUMP via Sir Galahad` closes up the letters.
    let tight = DotFont::Tight;
    if tight.width(&page.text) <= room {
        center(
            &mut panel,
            &tight.render(&page.text),
            left,
            h - tight.height(),
        );
        return panel;
    }
    let one = DotFont::Dash;
    if !page.text.contains(' ') && one.width(&page.text) <= room {
        center(&mut panel, &one.render(&page.text), left, 2);
        return panel;
    }
    for font in [DotFont::TextBold, DotFont::Text] {
        let fits = |(a, b): &(String, String)| font.width(a).max(font.width(b)) <= room;
        if let Some((a, b)) = halves(&page.text).into_iter().find(fits) {
            center(&mut panel, &font.render(&a), left, 0);
            center(&mut panel, &font.render(&b), left, 8);
            return panel;
        }
    }
    let text = shorten(&page.text, &SHORTER, |t| DotFont::Text.width(t) <= room)
        .unwrap_or_else(|| page.text.clone());
    center(&mut panel, &DotFont::Text.render(&text), left, 4);
    panel
}

/// The side sign is short, so long names take several pages.
pub fn side(page: &SignPage) -> Vec<Dots> {
    let (w, h) = SignKind::Side.matrix();
    let route = DotFont::Route.render(&page.route);
    let left = if route.width == 0 { 0 } else { route.width + 5 };
    let (font, lines) = side_lines(&page.text, route.width, left);
    let compose = |text: &String| {
        let mut panel = Dots::new(w, h);
        panel.blit(&route, 0, 0);
        let text = font.render(text);
        if text.width <= w - left {
            center(&mut panel, &text, left, 0);
        } else {
            panel.blit(&text, (w - text.width) as i32, 0);
        }
        panel
    };
    lines.iter().map(compose).collect()
}

fn side_lines(text: &str, route: usize, left: usize) -> (DotFont, Vec<String>) {
    let (w, _) = SignKind::Side.matrix();
    let room = w - left;
    for font in [DotFont::TextBold, DotFont::Text] {
        if font.width(text) <= room {
            return (font, vec![text.to_owned()]);
        }
    }
    let font = DotFont::Narrow;
    let forms = [&SHORTER[..], &SHORTEST].concat();
    // Photo: `JUMP Lafayette PnR` fills the sign from edge to edge.
    let edge = |t: &str| route + 1 + font.width(t) <= w;
    if let Some(text) = shorten(text, &forms, edge) {
        return (font, vec![text]);
    }
    let fits = |(a, b): &(String, String)| font.width(a).max(font.width(b)) <= room;
    let short = forms
        .iter()
        .fold(text.to_owned(), |t, (long, short)| t.replace(long, short));
    if let Some((a, b)) = [text, &short]
        .into_iter()
        .find_map(|t| halves(t).into_iter().find(fits))
    {
        return (font, vec![a, b]);
    }
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_inclusive([' ', '/']) {
        match lines.last_mut() {
            Some(line) if font.width(format!("{line}{word}").trim_end()) <= room => {
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    let lines = lines.iter().map(|l| l.trim_end().to_owned()).collect();
    (font, lines)
}

/// The widest face which fits, in the middle of the panel.
pub fn centered(text: &str, (w, h): (usize, usize)) -> Dots {
    let mut panel = Dots::new(w, h);
    // FREERIDE and METRORIDE.
    if let Some(first) = text.strip_suffix("RIDE")
        && DotFont::Small.width(text) > w
        && h >= 16
    {
        center(&mut panel, &DotFont::TextBold.render(first), 0, 0);
        center(&mut panel, &DotFont::TextBold.render("RIDE"), 0, 8);
        return panel;
    }
    let font = [DotFont::Large, DotFont::Medium, DotFont::Small]
        .into_iter()
        .find(|f| f.width(text) <= w)
        .unwrap_or(DotFont::Text);
    center(&mut panel, &font.render(text), 0, (h - font.height()) / 2);
    panel
}

/// Wider than the panel when the name has to scroll.
pub fn interior(text: &str) -> Dots {
    let (w, h) = SignKind::Interior.matrix();
    let font = [DotFont::TextBold, DotFont::Text]
        .into_iter()
        .find(|f| f.width(text) <= w)
        .unwrap_or(DotFont::TextBold);
    let text = font.render(text);
    let mut panel = Dots::new(w.max(text.width), h);
    center(&mut panel, &text, 0, 0);
    panel
}

/// The controller's picture of a page: the route, and up to two lines.
pub fn preview(page: &SignPage) -> Dots {
    let mut panel = Dots::new(128, 18);
    let font = DotFont::Text;
    let route = font.render(&page.route);
    panel.blit(&route, 0, 1);
    let left = if route.width == 0 { 0 } else { route.width + 6 };
    let room = panel.width - left;
    let fits = |(a, b): &(String, String)| font.width(a).max(font.width(b)) <= room;
    let (first, second) = if font.width(&page.text) <= room {
        (page.text.clone(), String::new())
    } else {
        // The first line holds as much as possible.
        halves(&page.text)
            .into_iter()
            .filter(fits)
            .max_by_key(|(a, _)| a.len())
            .unwrap_or_else(|| (page.text.clone(), String::new()))
    };
    center(&mut panel, &font.render(&first), left, 1);
    center(&mut panel, &font.render(&second), left, 10);
    panel
}

pub fn train(text: &str, kind: SignKind) -> Dots {
    let (w, h) = kind.matrix();
    let mut panel = Dots::new(w, h);
    let font = DotFont::Small;
    let y = (h - font.height()) / 2;
    // The shorter forms are in mixed case.
    let title = title(text);
    if let Some(short) = shorten(&title, &[&SHORTER[..], &[(" Stn", "")]].concat(), |t| {
        font.width(&t.to_uppercase()) <= w
    }) {
        let text = font.render(&short.to_uppercase());
        if kind == SignKind::TrainInterior {
            panel.blit(&text, 0, y as i32);
        } else {
            center(&mut panel, &text, 0, y);
        }
        return panel;
    }
    // Photo: `NOT IN SERVICE` enters from the right.
    let text = font.render(text);
    let mut panel = Dots::new(text.width.max(w), h);
    panel.blit(&text, 0, y as i32);
    panel
}

/// RTD's logo as commuter train signs show it, read LED by LED from a photo of 2023.
const LOGO: [&str; 14] = [
    "XXXXXXXX..XXXXXXXXXXXXXXXXX...",
    "X.......X..................X..",
    "X.XXXXX..XXXXX.XXXXX.XXXXX..X.",
    "X.X....X..X..X.X...X.X....X..X",
    "X.X....X..X..X.X...X.X.....X.X",
    "X.X....X..X..X.X...X.X.....X.X",
    "X.XXXXX..X...X.X...X.X.....X.X",
    "X.......X....X.X...X.X.....X.X",
    "X.XXXX..X....X.X...X.X.....X.X",
    "X.X...X..X...X.X...X.X.....X.X",
    "X.X....X..X..X.X...X.X....X..X",
    "X.X.....X..X.X.X...X.XXXXX..X.",
    "X.X......X..XX.X...X.......X..",
    "X.X.......X....X...XXXXXXXX...",
];

pub fn logo() -> Dots {
    Dots {
        width: LOGO[0].len(),
        height: LOGO.len(),
        lit: LOGO.concat().bytes().map(|b| b == b'X').collect(),
    }
}

/// Mixed case, on two lines where the sign is tall enough, left of the logo.
pub fn commuter(text: &str, kind: SignKind, logo: usize) -> Dots {
    let (w, h) = kind.matrix();
    let mut panel = Dots::new(w - logo, h);
    let text = title(text);
    let one = [DotFont::Dash, DotFont::Text];
    if h >= 32 && DotFont::Dash.width(&text) > panel.width {
        for font in one {
            let fits = |(a, b): &(String, String)| font.width(a).max(font.width(b)) <= w - logo;
            if let Some((a, b)) = halves(&text).into_iter().find(fits) {
                center(&mut panel, &font.render(&a), 0, 3);
                center(&mut panel, &font.render(&b), 0, 18);
                return widen(&panel, w);
            }
        }
    }
    let font = DotFont::Dash;
    let text = shorten(&text, &SHORTER, |t| font.width(t) <= w - logo).unwrap_or(text);
    center(&mut panel, &font.render(&text), 0, (h - font.height()) / 2);
    widen(&panel, w)
}

fn widen(panel: &Dots, width: usize) -> Dots {
    let mut out = Dots::new(width, panel.height);
    out.blit(panel, 0, 0);
    out
}

/// `UNION STATION` as `Union Station`.
fn title(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let mut c = word.chars();
            c.next().map_or(String::new(), |first| {
                format!("{first}{}", c.as_str().to_lowercase())
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Deserialize)]
struct Announcements {
    sign_codes: Codes,
    public_relations: Messages,
}

#[derive(Deserialize)]
struct Codes {
    codes: Vec<Code>,
}

#[derive(Deserialize)]
struct Code {
    code: String,
    text: String,
}

#[derive(Deserialize)]
struct Messages {
    messages: Vec<PublicMessage>,
}

#[derive(Deserialize)]
struct PublicMessage {
    number: u8,
    text: String,
    #[serde(default)]
    retired: bool,
}

struct Tables {
    codes: HashMap<String, String>,
    messages: HashMap<u8, String>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let file: Announcements = rtd_core::assets::load("service/announcements.toml")
        .expect("shipped announcements are valid");
    Tables {
        codes: file
            .sign_codes
            .codes
            .into_iter()
            .map(|c| (c.code, c.text))
            .collect(),
        messages: file
            .public_relations
            .messages
            .into_iter()
            .filter(|m| !m.retired)
            .map(|m| (m.number, m.text))
            .collect(),
    }
});

/// The sign text of a code which the operator types after Dest A, e.g.,
/// `0728`.
pub fn code_text(code: &str) -> Option<&'static str> {
    TABLES.codes.get(code).map(String::as_str)
}

/// The text of a P/R number.
pub fn public_message(number: u8) -> Option<&'static str> {
    TABLES.messages.get(&number).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(route: &str, headsign: &str) -> Vec<String> {
        pages(route, headsign)
            .into_iter()
            .map(|p| format!("{}|{}", p.route, p.text))
            .collect()
    }

    #[test]
    fn headsigns_split_into_pages() {
        for (route, headsign, expected) in [
            ("6", "Auraria via 6th", &["6|Auraria", "6|via 6th"][..]),
            (
                "73",
                "Leetsdale 11 I-25/Broadway",
                &["73|Leetsdale", "11|I-25/Broadway"],
            ),
            (
                "RX",
                "Civic Center via US 85",
                &["RX|Civic Center", "RX|via US 85"],
            ),
            ("72", "72nd Ave", &["72|72nd Ave"]),
            ("HOP", "Clockwise", &["|HOP/CLOCKWISE"]),
            (
                "FF1",
                "Union Station All-Station",
                &["FF1|Union Station", "FF1|All Stations"],
            ),
            (
                "MetroRide",
                "Free MetroRide Union Stn",
                &["|Free MetroRide", "|Union Stn"],
            ),
        ] {
            assert_eq!(texts(route, headsign), expected, "{headsign}");
        }
    }

    #[test]
    fn two_lines_keep_names_together() {
        for (text, first) in [
            ("Table Mesa/Broadway", "Table Mesa/"),
            ("40th & Airport Stn", "40th & Airport"),
            ("Green Valley Ranch", "Green Valley"),
            ("23rd/Main - Longmont", "23rd/Main"),
        ] {
            assert_eq!(halves(text)[0].0, first);
        }
    }

    #[test]
    fn long_names_never_cross_the_route_or_the_edge() {
        let (w, h) = SignKind::Front.matrix();
        for text in [
            "Commerce City & 72nd Ave Stn",
            "Eastlake & 124th Ave Stn Eastbound",
            "via Sir Galahad",
        ] {
            let page = |text: &str| SignPage {
                route: "JUMP".to_owned(),
                text: text.to_owned(),
            };
            let (full, alone) = (front(&page(text)), front(&page("")));
            let left = DotFont::Large.width("JUMP");
            for y in 0..h {
                assert_eq!(
                    full.lit[y * w..y * w + left],
                    alone.lit[y * w..y * w + left],
                    "{text}"
                );
            }
        }
    }
}
