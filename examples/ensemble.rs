//! Runs one scenario many times with shifted planting dates, to show how to
//! share weather between runs and to measure speed.
//!
//! cargo run --release --example ensemble -- examples/potato.json 10000

use std::time::Instant;
use wofost::{simulate, Scenario, WeatherSeries};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "examples/potato.json".into());
    let runs: usize = args.next().map_or(Ok(10_000), |n| n.parse())?;
    let s: Scenario = serde_json::from_str(&std::fs::read_to_string(path)?)?;

    let started = Instant::now();
    let weather = WeatherSeries::new(s.weather_start, s.latitude, &s.weather)?;
    let mut yields = [0.0f64; 21];
    for i in 0..runs {
        let mut schedule = s.schedule.clone();
        schedule.crop_start = schedule.crop_start.add_days((i % 21) as i32);
        let out = simulate(s.mode, &s.crop, &s.soil, &schedule, &weather)?;
        yields[i % 21] = out.summary.map_or(0., |s| s.twso);
    }
    let secs = started.elapsed().as_secs_f64();

    println!("days later  yield (kg/ha dry)");
    for (i, y) in yields.iter().enumerate().take(runs) {
        println!("{i:>10}  {y:.0}");
    }
    println!(
        "{runs} seasons in {secs:.2} s, {:.1} microseconds each",
        secs / runs as f64 * 1e6
    );
    Ok(())
}
