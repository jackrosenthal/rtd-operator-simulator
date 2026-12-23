//! Mines a git history of GTFS-realtime vehicle positions.
//!
//! `extract` turns the snapshots into a SQLite database, and resumes where the
//! last run stopped.  `analyze` compiles the database into `assets/service`.

mod feed;
mod garages;
mod report;
mod runs;
mod trips;

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use rusqlite::{Connection, params};

#[derive(clap::Subcommand)]
pub enum Observations {
    /// Decode new snapshots into the observations database.
    Extract {
        /// Clone of the snapshot repository.  Default: `sources/gtfs-snapshots`.
        #[arg(long)]
        repo: Option<PathBuf>,
        #[arg(long, default_value = "HEAD")]
        rev: String,
        /// Database directory.  Default: `sources/observations`.
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value_t = 12)]
        jobs: usize,
    },
    /// Match observations to trips, and write the evidence to `derived.db`.
    Match {
        /// First service day, as `YYYYMMDD`.
        #[arg(long)]
        from: u32,
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value_t = 12)]
        jobs: usize,
    },
    /// Compile the evidence files.
    Summarize {
        /// First day of the runboard, as `YYYYMMDD`.
        #[arg(long)]
        from: u32,
        #[arg(long)]
        db: Option<PathBuf>,
        /// Default: `assets/service` in the source tree.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 12)]
        jobs: usize,
    },
    /// Add each month missing from `punctuality_months.csv`.
    History {
        #[arg(long)]
        db: Option<PathBuf>,
        /// Default: `assets/service` in the source tree.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 12)]
        jobs: usize,
    },
}

pub fn run(cmd: Observations) -> Result<()> {
    let sources = rtd_core::pack::data_dir().join("sources");
    match cmd {
        Observations::Extract {
            repo,
            rev,
            db,
            jobs,
        } => extract(
            &repo.unwrap_or_else(|| sources.join("gtfs-snapshots")),
            &rev,
            &db.unwrap_or_else(|| sources.join("observations")),
            jobs,
        ),
        Observations::Match { from, db, jobs } => {
            let db = db.unwrap_or_else(|| sources.join("observations"));
            pool(jobs)?.install(|| export(&db, from))
        }
        Observations::Summarize {
            from,
            db,
            out,
            jobs,
        } => {
            let db = db.unwrap_or_else(|| sources.join("observations"));
            pool(jobs)?.install(|| summarize(&db, from, &out.unwrap_or_else(assets)))
        }
        Observations::History { db, out, jobs } => {
            let db = db.unwrap_or_else(|| sources.join("observations"));
            pool(jobs)?.install(|| history(&db, &out.unwrap_or_else(assets)))
        }
    }
}

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/service")
}

fn pool(jobs: usize) -> Result<rayon::ThreadPool> {
    Ok(rayon::ThreadPoolBuilder::new().num_threads(jobs).build()?)
}

fn history(dir: &Path, out: &Path) -> Result<()> {
    let path = out.join("punctuality_months.csv");
    let mut text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => format!("{}\n", trips::MONTH_COLUMNS),
    };
    let (first, last): (i64, i64) = Connection::open(dir.join("observations.db"))?.query_row(
        "SELECT min(time), max(time) FROM snapshot",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let zone = jiff::tz::TimeZone::get("America/Denver")?;
    let date = |t| anyhow::Ok(zone.to_datetime(jiff::Timestamp::from_second(t)?).date());
    // The first and last days are incomplete.
    let (first, last) = (date(first)?.tomorrow()?, date(last)?.yesterday()?);
    let number = |d: jiff::civil::Date| d.strftime("%Y%m%d").to_string().parse::<u32>();
    let mut month = first.first_of_month();
    while month <= last {
        let name = month.strftime("%Y-%m").to_string();
        if !text.lines().any(|l| l.starts_with(&name)) {
            let (from, to) = (month.max(first), month.last_of_month().min(last));
            let (_, _, matched) = load(dir, number(from)?, Some(number(to)?))?;
            text += &trips::month(&name, &matched);
            std::fs::write(&path, &text)?;
        }
        month = month.last_of_month().tomorrow()?;
    }
    Ok(())
}

fn summarize(dir: &Path, from: u32, out: &Path) -> Result<()> {
    let (labels, pings, matched) = load(dir, from, None)?;
    let types = vehicle_types(&labels)?;
    let garages = garages::Garages::load()?;
    let buses = || {
        matched
            .runs
            .iter()
            .filter(|r| types.contains_key(&r.vehicle))
    };
    let kind = |v| types.get(&v).cloned();
    let mut homes = garages::Homes::from_yards(&garages, &pings);
    let blocks = garages::blocks(buses(), &homes, kind);
    homes.add_blocks(buses(), &blocks);
    let blocks = garages::blocks(buses(), &homes, kind);
    let report = report::Report {
        labels: &labels,
        matched: &matched,
        garages: &garages,
        homes: &homes,
        blocks: &blocks,
        types: &types,
    };
    std::fs::write(dir.join("vehicle_garages.csv"), report.vehicle_garages())?;
    report.write(out)
}

/// Vehicle type ids of the buses among `labels`, by label index.
fn vehicle_types(labels: &[String]) -> Result<HashMap<u32, String>> {
    let specs = rtd_core::assets::vehicle_specs()?;
    let mut types = HashMap::new();
    for (i, label) in labels.iter().enumerate() {
        let Ok(number) = label.parse::<u32>() else {
            continue;
        };
        for range in specs
            .iter()
            .flat_map(|s| s.fleet_numbers.iter().map(move |r| (s, r)))
        {
            let (first, last) = range.1.split_once('-').unwrap_or((range.1, range.1));
            if number >= 1000 && (first.parse()?..=last.parse()?).contains(&number) {
                types.insert(i as u32, range.0.id.clone());
            }
        }
    }
    Ok(types)
}

/// Loads service days `from` to `to`, or to the newest report.
fn load(
    dir: &Path,
    from: u32,
    to: Option<u32>,
) -> Result<(Vec<String>, Vec<runs::Ping>, runs::Matched)> {
    let path = dir.join("observations.db");
    let epochs = feed::epochs(&Connection::open(&path)?)?;
    let (labels, pings) = runs::load_pings(
        &path,
        runs::midnight(from),
        // A service day runs past midnight.
        to.map_or(i64::MAX, |d| runs::midnight(d) + 30 * 3600),
    )?;
    tracing::info!(pings = pings.len(), epochs = epochs.len(), "loaded");
    let mut dates: Vec<u32> = pings
        .iter()
        .map(|p| p.date)
        .filter(|d| (from..=to.unwrap_or(u32::MAX)).contains(d))
        .collect();
    dates.sort();
    dates.dedup();
    let matched = runs::match_trips(&pings, &epochs, &dir.join("feeds"), &dates)?;
    tracing::info!(
        runs = matched.runs.len(),
        scheduled = matched.scheduled.len(),
        unknown_trips = matched.unknown_trips,
        "matched"
    );
    Ok((labels, pings, matched))
}

fn export(dir: &Path, from: u32) -> Result<()> {
    let (labels, _, matched) = load(dir, from, None)?;
    let path = dir.join("derived.db");
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    let mut db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
         CREATE TABLE run (vehicle TEXT, trip INTEGER, date INTEGER, route TEXT, direction INTEGER,
            block TEXT, day_type TEXT, runboard INTEGER, start INTEGER, end INTEGER, pings INTEGER,
            off_route INTEGER, located INTEGER);
         CREATE TABLE scheduled (date INTEGER, trip INTEGER, route TEXT, direction INTEGER, block TEXT,
            day_type TEXT, runboard INTEGER, start INTEGER, end INTEGER);
         CREATE TABLE passing (vehicle TEXT, trip INTEGER, date INTEGER, ix INTEGER, stop INTEGER,
            timepoint INTEGER, schedule INTEGER, arrive INTEGER, depart INTEGER);",
    )?;
    let tx = db.transaction()?;
    {
        let mut run = tx.prepare("INSERT INTO run VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)")?;
        let mut passing = tx.prepare("INSERT INTO passing VALUES (?,?,?,?,?,?,?,?,?)")?;
        for r in &matched.runs {
            run.execute(params![
                labels[r.vehicle as usize],
                r.trip,
                r.date,
                &*r.route,
                r.direction,
                &*r.block,
                r.day_type.name(),
                r.runboard,
                r.start,
                r.end,
                r.pings as i64,
                r.off_route as i64,
                r.located.len() as i64
            ])?;
            for p in r.passings.iter().filter(|p| p.timepoint) {
                passing.execute(params![
                    labels[r.vehicle as usize],
                    r.trip,
                    r.date,
                    p.index,
                    p.stop,
                    p.timepoint,
                    p.schedule,
                    p.arrive,
                    p.depart
                ])?;
            }
        }
        let mut scheduled = tx.prepare("INSERT INTO scheduled VALUES (?,?,?,?,?,?,?,?,?)")?;
        for s in &matched.scheduled {
            scheduled.execute(params![
                s.date,
                s.trip,
                &*s.route,
                s.direction,
                &*s.block,
                s.day_type.name(),
                s.runboard,
                s.start,
                s.end
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

const VEHICLES: &str = "rtd/realtime/vehicles/";
const STATIC: &str = "rtd/static/";
/// Commits per transaction.
const CHUNK: usize = 400;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS snapshot (
    time INTEGER PRIMARY KEY, commit_id TEXT NOT NULL, changed INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS progress (commit_id TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS observation (
    vehicle TEXT NOT NULL,
    time INTEGER NOT NULL,
    trip INTEGER, start_date INTEGER, route TEXT, direction INTEGER,
    relationship TEXT,
    lat REAL NOT NULL, lon REAL NOT NULL, bearing REAL, speed REAL,
    status TEXT, stop TEXT,
    occupancy TEXT, occupancy_percent INTEGER,
    PRIMARY KEY (vehicle, time)) WITHOUT ROWID;
-- One row per file of each feed version.  `blob` names `feeds/<blob>.zst`.
CREATE TABLE IF NOT EXISTS feed_file (
    time INTEGER NOT NULL, name TEXT NOT NULL, blob TEXT NOT NULL,
    PRIMARY KEY (time, name)) WITHOUT ROWID;
";

#[derive(Debug, Default, PartialEq)]
struct Observation {
    vehicle: String,
    time: i64,
    trip: Option<i64>,
    start_date: Option<i64>,
    route: Option<String>,
    direction: Option<i64>,
    relationship: Option<String>,
    lat: f64,
    lon: f64,
    bearing: Option<f64>,
    /// Meters per second.  Only some vehicles report speed.
    speed: Option<f64>,
    status: Option<String>,
    stop: Option<String>,
    occupancy: Option<String>,
    occupancy_percent: Option<i64>,
}

/// Parses protobuf text format for a `VehiclePosition`.
fn parse_vehicle(text: &str) -> Result<Observation> {
    let mut o = Observation::default();
    let mut position = false;
    for line in text.lines().map(str::trim) {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        let value = value.trim_matches('"');
        let string = || Some(value.to_owned());
        match key {
            "trip_id" => o.trip = value.parse().ok(),
            "start_date" => o.start_date = value.parse().ok(),
            "route_id" => o.route = string(),
            "direction_id" => o.direction = value.parse().ok(),
            "schedule_relationship" => o.relationship = string(),
            "latitude" => (o.lat, position) = (value.parse()?, true),
            "longitude" => o.lon = value.parse()?,
            "bearing" => o.bearing = value.parse().ok(),
            "speed" => o.speed = value.parse().ok(),
            "current_status" => o.status = string(),
            "timestamp" => o.time = value.parse()?,
            "stop_id" => o.stop = string(),
            "label" => o.vehicle = value.to_owned(),
            "occupancy_status" => o.occupancy = string(),
            "occupancy_percentage" => o.occupancy_percent = value.parse().ok(),
            _ => {}
        }
    }
    ensure!(
        position && o.time > 0 && !o.vehicle.is_empty(),
        "incomplete vehicle position"
    );
    Ok(o)
}

fn git(repo: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(repo).args(args);
    c
}

/// Runs git with `input` on stdin, and hands stdout to `read`.
fn pipe<T>(
    mut command: Command,
    input: impl Iterator<Item = String> + Send,
    read: impl FnOnce(&mut dyn BufRead) -> Result<T>,
) -> Result<T> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("running git")?;
    let mut stdin = BufWriter::new(child.stdin.take().unwrap());
    let mut stdout = BufReader::with_capacity(1 << 18, child.stdout.take().unwrap());
    let result = std::thread::scope(|s| {
        s.spawn(move || input.map(|l| writeln!(stdin, "{l}")).all(|r| r.is_ok()));
        read(&mut stdout)
    });
    drop(stdout);
    let status = child.wait()?;
    let result = result?;
    ensure!(status.success(), "git exited with {status}");
    Ok(result)
}

struct Commit {
    id: String,
    time: i64,
    vehicles: Vec<String>,
    /// `(file name, blob)`
    feed: Vec<(String, String)>,
}

fn changed_files(repo: &Path, commits: &[(String, i64)]) -> Result<Vec<Commit>> {
    let mut args = vec!["diff-tree", "--stdin", "--root", "-r", "--raw"];
    args.extend(["--no-abbrev", "--no-renames", "--", VEHICLES, STATIC]);
    let times: HashMap<&str, i64> = commits.iter().map(|(c, t)| (&**c, *t)).collect();
    pipe(
        git(repo, &args),
        commits.iter().map(|c| c.0.clone()),
        |out| {
            let mut changes: Vec<Commit> = vec![];
            for line in out.lines() {
                let line = line?;
                let Some(raw) = line.strip_prefix(':') else {
                    changes.push(Commit {
                        time: times[&*line],
                        id: line,
                        vehicles: vec![],
                        feed: vec![],
                    });
                    continue;
                };
                let (meta, path) = raw.split_once('\t').context("diff-tree output")?;
                let blob = meta.split(' ').nth(3).context("diff-tree output")?;
                let commit = changes.last_mut().context("diff-tree output")?;
                if blob.bytes().all(|b| b == b'0') {
                    continue;
                } else if let Some(name) = path.strip_prefix(STATIC) {
                    commit.feed.push((name.to_owned(), blob.to_owned()));
                } else {
                    commit.vehicles.push(blob.to_owned());
                }
            }
            Ok(changes)
        },
    )
}

/// Calls `visit` with the contents of each blob, in order.
fn read_blobs<'a>(
    repo: &Path,
    blobs: impl Iterator<Item = &'a String> + Clone + Send,
    mut visit: impl FnMut(&str, &[u8]) -> Result<()>,
) -> Result<()> {
    let requests = blobs.clone().cloned();
    pipe(
        git(repo, &["cat-file", "--batch", "--buffer"]),
        requests,
        |out| {
            let (mut header, mut data) = (String::new(), vec![]);
            for blob in blobs {
                header.clear();
                out.read_line(&mut header)?;
                let Some(size) = header.trim().split(" blob ").nth(1) else {
                    bail!("cat-file: {}", header.trim());
                };
                data.resize(size.parse::<usize>()? + 1, 0);
                out.read_exact(&mut data)?;
                visit(blob, &data[..data.len() - 1])?;
            }
            Ok(())
        },
    )
}

struct Chunk {
    commits: Vec<Commit>,
    observations: Vec<Observation>,
    malformed: usize,
}

fn decode(repo: &Path, feeds: &Path, commits: &[(String, i64)]) -> Result<Chunk> {
    let commits = changed_files(repo, commits)?;
    let (mut observations, mut malformed) = (vec![], 0);
    let mut seen = HashSet::new();
    read_blobs(repo, commits.iter().flat_map(|c| &c.vehicles), |_, data| {
        match std::str::from_utf8(data).map(parse_vehicle) {
            Ok(Ok(o)) => {
                if seen.insert((o.vehicle.clone(), o.time)) {
                    observations.push(o);
                }
            }
            _ => malformed += 1,
        }
        Ok(())
    })?;
    read_blobs(
        repo,
        commits.iter().flat_map(|c| &c.feed).map(|f| &f.1),
        |blob, data| {
            let path = feeds.join(format!("{blob}.zst"));
            if !path.exists() {
                let partial = feeds.join(format!("{blob}.{:?}", std::thread::current().id()));
                std::fs::write(&partial, zstd::encode_all(data, 9)?)?;
                std::fs::rename(partial, path)?;
            }
            Ok(())
        },
    )?;
    Ok(Chunk {
        commits,
        observations,
        malformed,
    })
}

fn store(db: &mut Connection, ids: &[(String, i64)], chunk: Chunk) -> Result<()> {
    let tx = db.transaction()?;
    {
        let mut insert =
            tx.prepare("INSERT OR IGNORE INTO observation VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")?;
        for o in &chunk.observations {
            insert.execute(params![
                o.vehicle,
                o.time,
                o.trip,
                o.start_date,
                o.route,
                o.direction,
                o.relationship,
                o.lat,
                o.lon,
                o.bearing,
                o.speed,
                o.status,
                o.stop,
                o.occupancy,
                o.occupancy_percent
            ])?;
        }
        let mut snapshot = tx.prepare("INSERT OR IGNORE INTO snapshot VALUES (?,?,?)")?;
        let mut feed = tx.prepare("INSERT OR REPLACE INTO feed_file VALUES (?,?,?)")?;
        for c in &chunk.commits {
            if !c.vehicles.is_empty() {
                snapshot.execute(params![c.time, c.id, c.vehicles.len() as i64])?;
            }
            for (name, blob) in &c.feed {
                feed.execute(params![c.time, name, blob])?;
            }
        }
        let mut progress = tx.prepare("INSERT OR IGNORE INTO progress VALUES (?)")?;
        for (id, _) in ids {
            progress.execute([id])?;
        }
    }
    tx.commit()?;
    if chunk.malformed > 0 {
        tracing::warn!(count = chunk.malformed, "skipped malformed vehicle files");
    }
    Ok(())
}

fn extract(repo: &Path, rev: &str, dir: &Path, jobs: usize) -> Result<()> {
    let feeds = dir.join("feeds");
    std::fs::create_dir_all(&feeds)?;
    let mut db = Connection::open(dir.join("observations.db"))?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=OFF; PRAGMA cache_size=-4000000;",
    )?;
    db.execute_batch(SCHEMA)?;
    let done: HashSet<String> = db
        .prepare("SELECT commit_id FROM progress")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;

    let log = git(repo, &["log", "--reverse", "--format=%H %ct", rev]).output()?;
    ensure!(log.status.success(), "git log failed in {}", repo.display());
    let commits: Vec<(String, i64)> = String::from_utf8(log.stdout)?
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(id, _)| !done.contains(*id))
        .map(|(id, t)| Ok((id.to_owned(), t.parse()?)))
        .collect::<Result<_>>()?;
    let chunks: Vec<_> = commits.chunks(CHUNK).collect();
    tracing::info!(done = done.len(), new = commits.len(), "commits");

    let pool = pool(jobs)?;
    let (send, receive) = std::sync::mpsc::sync_channel(jobs);
    std::thread::scope(|s| {
        let (chunks, feeds) = (&chunks, &feeds);
        s.spawn(move || {
            pool.install(|| {
                // Newest first, so an interrupted run holds the current schedule.
                chunks
                    .iter()
                    .rev()
                    .par_bridge()
                    .try_for_each_with(send, |send, c| {
                        send.send((c, decode(repo, feeds, c))).map_err(drop)
                    })
            })
        });
        for (n, (ids, chunk)) in receive.into_iter().enumerate() {
            store(&mut db, ids, chunk?)?;
            if n % 10 == 9 {
                tracing::info!("{} of {} chunks", n + 1, chunks.len());
            }
        }
        Ok(())
    })
}
