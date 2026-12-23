mod ridership;

use rtd_core::network::Network;
use rtd_core::pack;

/// Builds `pack/ridership.bin` from `pack/network.bin`.
fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let dir = pack::data_dir().join("pack");
    let net: Network = pack::load(&dir.join("network.bin"))?;
    let (ridership, report) = ridership::build(&net)?;
    pack::save(&dir.join("ridership.bin"), &ridership)?;
    tracing::info!("ridership:\n{report}");
    Ok(())
}
