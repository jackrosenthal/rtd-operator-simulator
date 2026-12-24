//! Downloads public sources, and compiles them into the packs described in
//! `rtd_core::pack`.

mod abutments;
mod against;
mod amenities;
mod apart;
mod bends;
mod boarding;
mod build;
mod buildings;
mod busways;
mod canopy;
mod crossings;
mod curbs;
mod dem;
mod drcog;
mod ease;
mod folds;
mod geom;
mod glide;
mod ground;
mod gtfs;
mod halls;
mod imagery;
mod inspect;
mod landcover;
mod lanes;
mod layers;
mod layout;
mod lidar;
mod matching;
mod merges;
mod observations;
mod operator_signs;
mod osm;
mod paths;
mod pavement;
mod paving;
mod people;
mod points;
mod rails;
mod restored;
mod ridership;
mod roads;
mod roofs;
mod shoulders;
mod sidewalks;
mod sources;
mod strands;
mod survey;
mod textures;
mod tiles;
mod tracks;
mod trees;
mod vertical;
mod voice;

use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::{Result, ensure};
use clap::{Args, Parser, Subcommand};
use rtd_core::geo;
use rtd_core::pack::DataArgs;
use tracing_subscriber::EnvFilter;

/// Download sources, and build data packs.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    data: DataArgs,
    /// Which messages to print, e.g., debug, or warn,rtd_data=debug.
    #[arg(long, global = true, value_name = "FILTER", default_value = "info")]
    log: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct FetchArgs {
    /// Download the schedule, map, and city data again.
    #[arg(long)]
    refresh: bool,
}

#[derive(Args)]
struct BuildArgs {
    /// Build only an area, in degrees.
    #[arg(long, num_args = 4, value_names = ["SOUTH", "WEST", "NORTH", "EAST"], allow_hyphen_values = true)]
    bbox: Option<Vec<f64>>,
    /// Build the network and graphs, but not the tiles.
    #[arg(long)]
    skip_tiles: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Download missing sources.
    Fetch(FetchArgs),
    /// Compile the packs from downloaded sources.
    Build(BuildArgs),
    /// Lay out the finished ground of the packed tiles, which `build` does, too.
    /// Run after a change to the shape of streets and terrain in `rtd-world`.
    Ground,
    /// Download photographed people, and pack them.
    People {
        /// Keep the 6 GB of downloads, and build again.
        #[arg(long)]
        keep: bool,
        /// Write each person's images to a folder while packing, with the kinds
        /// of clothing colored in.
        #[arg(long, value_name = "FOLDER")]
        inspect: Option<PathBuf>,
    },
    /// Speak every announcement, stop name, and line of dialogue, using `uv`.
    /// The first run takes hours, and later runs speak only what changed.
    Voice,
    /// Fetch, pack people, build, and speak.
    All {
        #[command(flatten)]
        fetch: FetchArgs,
        #[command(flatten)]
        build: BuildArgs,
    },
    /// Draw the packed map over aerial imagery.
    Imagery(imagery::Imagery),
    /// Measure the colors of the packed roofs from aerial photos, for the next
    /// `build`.
    Roofs,
    /// Find the trees near the routes in lidar and aerial photos, for the next
    /// `build`.  Resumes where the last run stopped.
    Trees {
        /// Only the 2 km around `lat,lon` or a stop ID.
        #[arg(long, allow_hyphen_values = true)]
        at: Option<String>,
    },
    /// Choose posts for operator turn signs, and write them to
    /// `assets/service/operator_signs.toml`.
    OperatorSigns,
    /// Look inside the packs.
    #[command(subcommand)]
    Inspect(inspect::Inspect),
    /// Mine archived vehicle positions for garages, vehicles, and punctuality.
    #[command(subcommand)]
    Observations(observations::Observations),
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    // Older branches set the variable for scratch builds, which would now replace
    // the shared packs.  Remove the check once the map stack is in main.
    ensure!(
        std::env::var_os("RTD_SIM_DATA").is_none(),
        "RTD_SIM_DATA no longer has an effect: unset the variable, and pass --data <FOLDER>"
    );
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(&cli.log))
        .with_target(false)
        .with_ansi(std::io::stderr().is_terminal())
        .with_writer(std::io::stderr)
        .init();
    let data = cli.data.dir;
    let options = |b: BuildArgs| build::Options {
        bbox: b
            .bbox
            .map(|v| (geo::project(v[0], v[1]), geo::project(v[2], v[3]))),
        tiles: !b.skip_tiles,
    };
    match cli.command {
        Command::Fetch(f) => sources::fetch(&data, f.refresh),
        Command::Build(b) => build::build(&data, &options(b)),
        Command::Ground => ground::build(&data),
        Command::All { fetch, build } => {
            sources::fetch(&data, fetch.refresh)?;
            people::build(&data, false, None)?;
            build::build(&data, &options(build))?;
            voice::build(&data)
        }
        Command::People { keep, inspect } => people::build(&data, keep, inspect.as_deref()),
        Command::Voice => voice::build(&data),
        Command::Roofs => roofs::run(&data),
        Command::Trees { at } => trees::run(&data, at.as_deref()),
        Command::OperatorSigns => operator_signs::run(&data),
        Command::Imagery(i) => imagery::run(&data, &i),
        Command::Inspect(i) => inspect::run(&data, i),
        Command::Observations(o) => observations::run(&data, o),
    }
}
