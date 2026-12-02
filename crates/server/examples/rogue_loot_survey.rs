//! Sample fixed seeds of the production Rogue floor-population path.
use std::path::PathBuf;
use tor_server::{scenario_package, Engine};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [package, first, count] = args.as_slice() else {
        return Err("usage: rogue_loot_survey PACKAGE FIRST_SEED SEED_COUNT".into());
    };
    let first: u64 = first.to_string_lossy().parse()?;
    let count: u64 = count.to_string_lossy().parse()?;
    let end = first
        .checked_add(count)
        .filter(|_| count > 0)
        .ok_or("invalid seed range")?;
    let scenario = scenario_package::load(&PathBuf::from(package), first, None, false)?;
    for seed in first..end {
        for row in Engine::survey_rogue_loot(&scenario, seed) {
            println!("{row}");
        }
    }
    Ok(())
}
