//! Daily weather, with the solar geometry worked out once up front so many
//! runs can share it.

use crate::util::{astro, reference_et, Astro, EtInput};
use crate::{Date, Error};
use serde::{Deserialize, Serialize};

/// One day of weather in the units the model uses internally.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeatherDay {
    /// Minimum temperature (C).
    pub tmin: f64,
    /// Maximum temperature (C).
    pub tmax: f64,
    /// Mean temperature (C); defaults to the middle of `tmin` and `tmax`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp: Option<f64>,
    /// Global radiation (J m-2 d-1).
    pub irrad: f64,
    /// Rainfall (cm d-1).
    pub rain: f64,
    /// Evaporation from open water (cm d-1).
    pub e0: f64,
    /// Evaporation from bare wet soil (cm d-1).
    pub es0: f64,
    /// Evapotranspiration of a reference crop (cm d-1).
    pub et0: f64,
}

impl WeatherDay {
    /// Derive the three evaporation rates from vapour pressure and wind.
    /// `rain` is in cm; everything else uses the units of [`EtInput`].
    pub fn from_observations(w: &EtInput, rain: f64) -> WeatherDay {
        let (e0, es0, et0) = reference_et(w);
        WeatherDay {
            tmin: w.tmin,
            tmax: w.tmax,
            temp: None,
            irrad: w.irrad,
            rain,
            e0: e0 / 10.,
            es0: es0 / 10.,
            et0: et0 / 10.,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Prepared {
    pub tmin: f64,
    pub temp: f64,
    /// Mean daytime temperature.
    pub dtemp: f64,
    pub irrad: f64,
    pub rain: f64,
    pub e0: f64,
    pub es0: f64,
    pub et0: f64,
    pub sun: Astro,
}

/// Consecutive days of weather for one place.
#[derive(Clone, Debug)]
pub struct WeatherSeries {
    start: Date,
    days: Vec<Prepared>,
}

impl WeatherSeries {
    pub fn new(start: Date, latitude: f64, days: &[WeatherDay]) -> Result<WeatherSeries, Error> {
        if !(latitude.abs() <= 90.) {
            return Err(Error::Weather("latitude must be between -90 and 90".into()));
        }
        let mut out = Vec::with_capacity(days.len());
        for (i, d) in days.iter().enumerate() {
            let day = start.add_days(i as i32);
            let all = [
                d.tmin,
                d.tmax,
                d.temp.unwrap_or(0.),
                d.irrad,
                d.rain,
                d.e0,
                d.es0,
                d.et0,
            ];
            if all.iter().any(|v| !v.is_finite()) {
                return Err(Error::Weather(format!("a value on {day} is not a number")));
            }
            if d.tmin > d.tmax || d.irrad < 0. || d.rain < 0. {
                return Err(Error::Weather(format!(
                    "{day} has tmin above tmax, or negative radiation or rain"
                )));
            }
            let temp = d.temp.unwrap_or((d.tmin + d.tmax) / 2.);
            out.push(Prepared {
                tmin: d.tmin,
                temp,
                dtemp: (temp + d.tmax) / 2.,
                irrad: d.irrad,
                rain: d.rain,
                e0: d.e0,
                es0: d.es0,
                et0: d.et0,
                sun: astro(day, latitude, d.irrad),
            });
        }
        Ok(WeatherSeries { start, days: out })
    }

    pub(crate) fn get(&self, day: Date) -> Result<&Prepared, Error> {
        usize::try_from(day.0 - self.start.0)
            .ok()
            .and_then(|i| self.days.get(i))
            .ok_or_else(|| Error::Weather(format!("no weather for {day}")))
    }
}
