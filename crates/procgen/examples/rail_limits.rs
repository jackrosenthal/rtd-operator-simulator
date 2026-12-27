//! Lists the speed limit signs beside the tracks, and those without a place to
//! stand.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, Vec2, Vec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TileId};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{RailGraph, RailSpeedSign, RoadGraph, Tile};
use rtd_procgen::TileInput;
use rtd_procgen::facades::Detail;
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Library};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_render::Uploader;
use rtd_schedule::Schedule;
use rtd_world::surface::SurfaceBuilder;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
}

fn main() -> Result<()> {
    let dir = Args::parse().data.dir;
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&dir.join("pack/roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&dir.join("pack/rails.bin"))?);
    let schedule = Schedule::load(&dir)?;
    let mut service = Service::new(&schedule.net);
    service.limits.clone_from(&schedule.posted(&rails).signs);
    let library = Library::new(Palette::new(&Uploader::default()), 172);
    let streets = Streets::new(&roads, &rails);
    let surfaces = SurfaceBuilder::new(roads.clone(), rails.clone()).with_stored(&dir);

    let mut tiles: BTreeMap<TileId, Vec<&RailSpeedSign>> = BTreeMap::new();
    for s in &service.limits {
        let p = Vec3::from(s.pos).truncate().as_dvec2();
        tiles.entry(TileId::containing(p)).or_default().push(s);
    }
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    // The tracks reach beyond the map of a small area.
    let tiles: Vec<_> = tiles
        .into_iter()
        .filter(|(id, _)| pack::tile_path(&dir, *id).exists())
        .collect();
    let list = |(id, signs): &(TileId, Vec<&RailSpeedSign>)| -> Result<Vec<String>> {
        let mut tile: Tile = pack::load(&pack::tile_path(&dir, *id))?;
        rtd_world::correct(&mut tile);
        let surface = surfaces.build(&tile);
        let input = TileInput {
            tile: &tile,
            roads: &roads,
            rails: &rails,
            surface: &surface,
        };
        let props = props::build(&library, &streets, &service, &input, Detail::Middle);
        let stand: Vec<(DVec2, String)> = props
            .instances
            .iter()
            .filter_map(|i| Some((i.transform.position.truncate(), library.model(i.mesh)?.0)))
            .filter(|(_, name)| name.starts_with("RailLimit"))
            .collect();
        let row = |s: &&RailSpeedSign| {
            let p = Vec3::from(s.pos).truncate();
            let along = Vec2::from_angle(s.heading).as_dvec2();
            let (lat, lon) = geo::unproject(p.as_dvec2());
            let near = stand.iter().map(|(q, name)| (*q - p.as_dvec2(), name));
            let own = near
                .filter(|(_, name)| name.contains(&format!("mph: {},", s.mph)))
                .min_by(|a, b| a.0.length().total_cmp(&b.0.length()))
                .filter(|(d, _)| d.length() < 12.0);
            let place = own.map_or("NO PLACE".to_owned(), |(d, name)| {
                let (ahead, right) = (d.dot(along), -along.perp_dot(d));
                format!("{ahead:+.1} ahead, {right:+.1} right, {name}")
            });
            let heading = (90.0 - s.heading.to_degrees()).rem_euclid(360.0);
            format!("{lat:.6},{lon:.6} {heading:3.0} {:2} {place}", s.mph)
        };
        Ok(signs.iter().map(row).collect())
    };
    let rows: Vec<Vec<String>> =
        pool.install(|| tiles.par_iter().map(list).collect::<Result<_>>())?;
    let rows = rows.concat();
    for r in &rows {
        println!("{r}");
    }
    let lost = rows.iter().filter(|r| r.contains("NO PLACE")).count();
    println!("{} signs, {lost} without a place", rows.len());
    Ok(())
}
