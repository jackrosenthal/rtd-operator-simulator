//! Downloads.  Partial files resume, and finished files stay cached until
//! `fetch --refresh`.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tracing::{info, warn};

use crate::{canopy, drcog, landcover, lidar, pavement, textures};

const USER_AGENT: &str = "asset-fetch/1.0";
const USGS: &str = "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation";
const DENVER: &str = "https://services1.arcgis.com/zdB7qR0BtYrg0Xpl/arcgis/rest/services";

/// 1/3 arc-second tiles covering RTD's district.
pub const DEM_FINE: [&str; 4] = ["n40w105", "n40w106", "n41w105", "n41w106"];
/// 1 arc-second tiles for the skyline.
pub const DEM_COARSE: [&str; 5] = ["n39w105", "n39w106", "n39w107", "n40w107", "n41w107"];
/// Zoom 9 Bing tiles covering the district.
pub const MS_QUADKEYS: [&str; 9] = [
    "023101003",
    "023101012",
    "023101013",
    "023101021",
    "023101023",
    "023101030",
    "023101031",
    "023101032",
    "023101033",
];

pub struct Layer {
    pub name: &'static str,
    url: String,
    fields: &'static str,
}

pub fn layers() -> Vec<Layer> {
    let denver = |name, service: &str, id, fields| Layer {
        name,
        url: format!("{DENVER}/{service}/FeatureServer/{id}"),
        fields,
    };
    vec![
        denver(
            "denver-trees",
            "ODC_PARK_TREEINVENTORY_P",
            241,
            "SPECIES_COMMON,SPECIES_BOTANIC,DIAMETER",
        ),
        denver(
            "denver-signals",
            "ODC_TRANS_TRAFFICSIGNAL_P",
            147,
            "SIGNAL_STATUS,SIGNAL_TYPE",
        ),
        denver(
            "denver-transit-lanes",
            "ODC_TRANS_TRANSITLANES_L",
            349,
            "CORRIDOR,TL_BEGIN,TL_END,TRAVEL_DIRECTION,LANE_TYPE",
        ),
        Layer {
            name: "cdot-sound-walls",
            url: "https://dtdapps.codot.gov/server/rest/services/Webapps/open_data_sde/FeatureServer/35".into(),
            // Height in feet, and material.
            fields: "item_53,item_43a",
        },
        Layer {
            name: "boulder-trees",
            url: "https://gis.bouldercolorado.gov/ags_svr2/rest/services/parks/TreesOpenData/MapServer/0".into(),
            fields: "LATINNAME,LEAFCYCLE,DBHINT",
        },
    ]
}

const DOWNLOADS: &str = include_str!("../../../assets/downloads.toml");

/// A download pinned in `assets/downloads.toml`.
#[derive(Debug, Deserialize)]
pub struct Pinned {
    /// Path under `<data dir>/assets`.
    dest: PathBuf,
    url: String,
    sha256: String,
    /// Extract a zip archive into `dest`, a directory.
    #[serde(default)]
    unzip: bool,
    license: String,
    attribution: String,
}

#[derive(Default, Deserialize)]
struct Manifest {
    #[serde(default)]
    file: Vec<Pinned>,
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .max_idle_connections(64)
        .max_idle_connections_per_host(64)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(120)))
        .build()
        .into()
}

pub fn retry<T>(what: &str, mut f: impl FnMut() -> Result<T>) -> Result<T> {
    for wait in [2, 5, 15, 30] {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) => warn!("{what}: {e:#}; retrying in {wait} s"),
        }
        std::thread::sleep(Duration::from_secs(wait));
    }
    f()
}

fn get_text(agent: &ureq::Agent, url: &str) -> Result<String> {
    retry(url, || {
        Ok(agent
            .get(url)
            .call()?
            .into_body()
            .into_with_config()
            .limit(1 << 30)
            .read_to_string()?)
    })
}

fn download(agent: &ureq::Agent, url: &str, dest: &Path) -> Result<()> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    info!("downloading {url}");
    retry(url, || {
        let have = fs::metadata(&part).map_or(0, |m| m.len());
        let mut req = agent.get(url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let resp = req.call()?;
        let resumed = resp.status().as_u16() == 206;
        let expected = resp.body().content_length();
        let mut out = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(!resumed)
            .open(&part)?;
        out.seek(std::io::SeekFrom::End(0))?;
        let got = std::io::copy(&mut resp.into_body().into_reader(), &mut out)?;
        out.flush()?;
        if let Some(n) = expected {
            ensure!(got == n, "connection closed after {got} of {n} bytes");
        }
        Ok(())
    })?;
    fs::rename(&part, dest).context("finishing download")
}

fn sha256(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    let mut f = File::open(path)?;
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect());
        }
        h.update(&buf[..n]);
    }
}

fn fetch_layer(agent: &ureq::Agent, layer: &Layer, dir: &Path) -> Result<()> {
    const PAGE: usize = 2000;
    let count: serde_json::Value = serde_json::from_str(&get_text(
        agent,
        &format!(
            "{}/query?where=1%3D1&returnCountOnly=true&f=json",
            layer.url
        ),
    )?)?;
    let count = count["count"].as_u64().context("layer has no count")? as usize;
    let dir = dir.join(layer.name);
    fs::create_dir_all(&dir)?;
    (0..count.div_ceil(PAGE))
        .into_par_iter()
        .try_for_each(|i| {
            let path = dir.join(format!("{i:04}.geojson"));
            if path.exists() {
                return Ok(());
            }
            let url = format!(
                "{}/query?where=1%3D1&outFields={}&outSR=4326&geometryPrecision=7\
             &orderByFields=OBJECTID&resultOffset={}&resultRecordCount={PAGE}&f=geojson",
                layer.url,
                layer.fields,
                i * PAGE
            );
            let body = get_text(agent, &url)?;
            ensure!(
                body.contains("\"FeatureCollection\""),
                "{}: unexpected response {}",
                layer.name,
                body.chars().take(200).collect::<String>()
            );
            fs::write(&path, body)?;
            Ok(())
        })?;
    info!("{}: {count} features", layer.name);
    Ok(())
}

fn fetch_ms_buildings(agent: &ureq::Agent, dir: &Path) -> Result<()> {
    let missing: Vec<_> = MS_QUADKEYS
        .iter()
        .filter(|q| !dir.join(format!("{q}.csv.gz")).exists())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let links = get_text(
        agent,
        "https://minedbuildings.z5.web.core.windows.net/global-buildings/dataset-links.csv",
    )?;
    missing.par_iter().try_for_each(|q| {
        let prefix = format!("UnitedStates,{q},");
        let Some(line) = links.lines().find(|l| l.starts_with(&prefix)) else {
            warn!("no Microsoft buildings for {q}");
            return Ok(());
        };
        let url = line.split(',').nth(2).context("malformed link")?;
        download(agent, url, &dir.join(format!("{q}.csv.gz")))
    })
}

/// Downloads a file unless cached, and returns the path of the verified copy.
pub fn fetch_checked(agent: &ureq::Agent, data: &Path, url: &str, sum: &str) -> Result<PathBuf> {
    let cached = data.join("sources/pinned").join(sum);
    if !cached.exists() {
        download(agent, url, &cached)?;
        let got = sha256(&cached)?;
        if got != sum.to_lowercase() {
            fs::remove_file(&cached)?;
            bail!("{url}: SHA-256 is {got}, expected {sum}");
        }
    }
    Ok(cached)
}

fn fetch_pinned(agent: &ureq::Agent, data: &Path, p: &Pinned) -> Result<()> {
    if p.license.is_empty() || p.attribution.is_empty() {
        bail!("{}: license and attribution are required", p.url);
    }
    let cached = fetch_checked(agent, data, &p.url, &p.sha256)?;
    let dest = data.join("assets").join(&p.dest);
    if dest.exists() {
        return Ok(());
    }
    if p.unzip {
        zip::ZipArchive::new(File::open(&cached)?)?.extract(&dest)?;
    } else {
        fs::create_dir_all(dest.parent().context("bad dest")?)?;
        fs::copy(&cached, &dest)?;
    }
    Ok(())
}

/// Files that change upstream, dropped by `--refresh`.
fn rolling(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![
        dir.join("google_transit.zip"),
        dir.join("colorado-latest.osm.pbf"),
    ];
    v.extend(layers().iter().map(|l| dir.join(l.name)));
    v
}

pub fn fetch(data: &Path, refresh: bool) -> Result<()> {
    let dir = data.join("sources");
    fs::create_dir_all(&dir)?;
    if refresh {
        for p in rolling(&dir) {
            if p.is_dir() {
                fs::remove_dir_all(&p)?;
            } else if p.exists() {
                fs::remove_file(&p)?;
            }
        }
    }
    let agent = agent();
    let mut files = vec![
        (
            "https://www.rtd-denver.com/files/gtfs/google_transit.zip".to_owned(),
            dir.join("google_transit.zip"),
        ),
        (
            "https://download.geofabrik.de/north-america/us/colorado-latest.osm.pbf".to_owned(),
            dir.join("colorado-latest.osm.pbf"),
        ),
    ];
    files.push((canopy::url(), dir.join(canopy::FILE)));
    files.extend(drcog::downloads().map(|(url, file)| (url, dir.join(file))));
    files.push((landcover::URL.to_owned(), dir.join(landcover::ARCHIVE)));
    files.push((pavement::URL.to_owned(), dir.join(pavement::FILE)));
    files.push((pavement::LINES_URL.to_owned(), dir.join(pavement::LINES)));
    files.push((pavement::WALKS_URL.to_owned(), dir.join(pavement::WALKS)));
    for (res, tiles) in [("13", &DEM_FINE[..]), ("1", &DEM_COARSE[..])] {
        files.extend(tiles.iter().map(|t| {
            let name = format!("USGS_{res}_{t}.tif");
            (
                format!("{USGS}/{res}/TIFF/current/{t}/{name}"),
                dir.join("dem").join(name),
            )
        }));
    }
    files.extend(lidar::downloads(&dir));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(6).build()?;
    pool.install(|| {
        files
            .par_iter()
            .filter(|(_, p)| !p.exists())
            .try_for_each(|(u, p)| download(&agent, u, p))?;
        landcover::unpack(&dir)?;
        fetch_ms_buildings(&agent, &dir.join("ms-buildings"))?;
        layers()
            .iter()
            .try_for_each(|l| fetch_layer(&agent, l, &dir))
    })?;

    let m: Manifest = toml::from_str(DOWNLOADS).context("assets/downloads.toml")?;
    pool.install(|| {
        m.file
            .par_iter()
            .try_for_each(|p| fetch_pinned(&agent, data, p))
    })?;
    pool.install(|| textures::fetch(&agent, data))
}
