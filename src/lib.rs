//! A Rust port of the WOFOST 7.2 crop growth model.
//!
//! WOFOST simulates a crop day by day from weather, soil and crop parameters.
//! This crate reproduces the Python implementation in
//! [PCSE](https://github.com/ajwdewit/pcse) for two production levels:
//!
//! * **potential**: growth limited only by light, temperature and the crop itself
//! * **water-limited**: rain, irrigation and a freely draining soil also count
//!
//! ```no_run
//! let text = std::fs::read_to_string("examples/potato.json").unwrap();
//! let scenario: wofost::Scenario = serde_json::from_str(&text).unwrap();
//! let result = scenario.run().unwrap();
//! println!("yield: {:.0} kg/ha dry matter", result.summary.unwrap().twso);
//! ```

// `!(x > 0.)` is deliberate throughout: unlike `x <= 0.` it also catches NaN.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod crop;
mod date;
mod engine;
mod ffi;
mod params;
mod soil;
pub mod util;
mod weather;

pub use date::Date;
pub use engine::{simulate, DayOutput, Mode, Output, Scenario, Summary, Terminal};
pub use params::{CropParams, EndType, Irrigation, Schedule, SoilParams, StartType};
pub use util::Afgen;
pub use weather::{WeatherDay, WeatherSeries};

/// Everything that can go wrong in setting up or running a simulation.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A lookup table is malformed.
    Table(String),
    /// A parameter is missing or out of range.
    Parameter(String),
    /// The weather series is malformed or does not cover the simulation.
    Weather(String),
    /// A planting, harvest or irrigation setting makes no sense.
    Schedule(String),
    /// Carbon or water did not balance, usually a sign of bad parameters.
    Balance(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Table(m) => write!(f, "lookup table {m}"),
            Error::Parameter(m) => write!(f, "parameter problem: {m}"),
            Error::Weather(m) => write!(f, "weather problem: {m}"),
            Error::Schedule(m) => write!(f, "schedule problem: {m}"),
            Error::Balance(m) => write!(f, "balance error: {m}"),
        }
    }
}

impl std::error::Error for Error {}
