//! The daily loop tying weather, crop, soil and management together.

use crate::crop::Crop;
use crate::params::{CropParams, EndType, Schedule, SoilParams};
use crate::soil::Soil;
use crate::{Date, Error, WeatherDay, WeatherSeries};
use serde::{Deserialize, Serialize};

/// What limits growth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Light and temperature only.
    Potential,
    /// Also rain, irrigation and soil water.
    WaterLimited,
}

/// Model state at the end of a day. Crop values are `None` on days without a
/// crop. Weights are kg dry matter per hectare and include dead material.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DayOutput {
    pub day: Date,
    /// Development stage: 0 emergence, 1 flowering, 2 ripe.
    pub dvs: Option<f64>,
    /// Leaf area index.
    pub lai: Option<f64>,
    /// Total above-ground biomass.
    pub tagp: Option<f64>,
    /// Storage organs: grain, tubers, roots or seeds, i.e. the yield.
    pub twso: Option<f64>,
    pub twlv: Option<f64>,
    pub twst: Option<f64>,
    pub twrt: Option<f64>,
    /// Transpiration (cm d-1).
    pub tra: Option<f64>,
    /// Rooting depth (cm).
    pub rd: Option<f64>,
    /// Soil moisture in the root zone (cm3 cm-3).
    pub sm: f64,
    /// Water in root zone and below it (cm); water-limited runs only.
    pub w: Option<f64>,
    pub wlow: Option<f64>,
    /// Soil evaporation (cm d-1).
    pub evs: f64,
}

/// The crop at the end of the season.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub dvs: f64,
    pub laimax: f64,
    pub tagp: f64,
    pub twso: f64,
    pub twlv: f64,
    pub twst: f64,
    pub twrt: f64,
    /// Total transpiration and soil evaporation since emergence (cm).
    pub ctrat: f64,
    pub cevst: f64,
    /// Total gross assimilation and maintenance respiration (kg CH2O ha-1).
    pub gasst: f64,
    pub mrest: f64,
    /// Harvest index: storage organs over above-ground biomass.
    pub hi: f64,
    pub rd: f64,
    /// Irrigation reaching the soil during the season (cm).
    pub irrigation: f64,
    /// Dates of sowing, emergence, flowering, maturity, harvest and
    /// completed vernalisation.
    pub dos: Option<Date>,
    pub doe: Option<Date>,
    pub doa: Option<Date>,
    pub dom: Option<Date>,
    pub doh: Option<Date>,
    pub dov: Option<Date>,
}

/// Water totals over the whole simulation (cm). Potential runs track only
/// `wtrat` and `evst`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Terminal {
    /// Transpiration.
    pub wtrat: f64,
    /// Evaporation from the soil surface.
    pub evst: f64,
    /// Evaporation from standing water.
    pub evwt: f64,
    /// Surface runoff.
    pub tsr: f64,
    pub raint: f64,
    pub totinf: f64,
    pub totirr: f64,
    /// Percolation out of the root zone.
    pub perct: f64,
    /// Loss to the deep subsoil.
    pub losst: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Output {
    pub daily: Vec<DayOutput>,
    /// `None` if the simulation ended before the crop did.
    pub summary: Option<Summary>,
    pub terminal: Terminal,
}

/// A complete, self-contained simulation, as read from a JSON file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scenario {
    pub mode: Mode,
    pub crop: CropParams,
    pub soil: SoilParams,
    pub schedule: Schedule,
    pub latitude: f64,
    /// Date of the first entry in `weather`.
    pub weather_start: Date,
    pub weather: Vec<WeatherDay>,
}

impl Scenario {
    pub fn run(&self) -> Result<Output, Error> {
        let weather = WeatherSeries::new(self.weather_start, self.latitude, &self.weather)?;
        simulate(self.mode, &self.crop, &self.soil, &self.schedule, &weather)
    }
}

/// Run one season. Inputs are only borrowed, so many variations can share
/// the same weather, on one thread or several.
pub fn simulate(
    mode: Mode,
    crop_params: &CropParams,
    soil_params: &SoilParams,
    schedule: &Schedule,
    weather: &WeatherSeries,
) -> Result<Output, Error> {
    crop_params.validate()?;
    soil_params.validate()?;
    schedule.validate()?;

    let mut soil = match mode {
        Mode::Potential => Soil::moist(soil_params),
        Mode::WaterLimited => Soil::draining(soil_params),
    };
    let mut crop: Option<Crop> = None;
    let mut summary = None;
    let last_day = schedule.last_day();
    let last_event = schedule.irrigation.iter().map(|i| i.date).max();
    let mut day = schedule.start();
    let mut daily = Vec::with_capacity((last_day.0 - day.0 + 1).max(0) as usize);
    let mut first = true;

    loop {
        // Yesterday's rates turn into today's state.
        let mut finished = false;
        let mut harvested = false;
        if !first {
            if let Some(c) = &mut crop {
                let ripened = c.integrate(day, soil.evs());
                finished = ripened && schedule.end_type != EndType::Harvest;
            }
            soil.integrate(day, crop.as_ref().map(|c| c.rd))?;
        }
        first = false;
        let today = weather.get(day)?;

        // Management
        if day == schedule.crop_start {
            soil.crop_started();
            crop = Some(Crop::new(
                day,
                schedule.start_type,
                crop_params,
                soil_params,
            ));
        }
        if crop.is_some() && !finished {
            if schedule.end_type != EndType::Maturity && Some(day) == schedule.crop_end {
                finished = true;
                harvested = true;
            }
            if day.0 - schedule.crop_start.0 == schedule.max_duration as i32 {
                finished = true;
                harvested = false;
            }
        }
        if let Some(i) = schedule.irrigation.iter().find(|i| i.date == day) {
            soil.irrigate(i.amount, i.efficiency);
        }

        // Today's rates
        if let Some(c) = &mut crop {
            c.calc_rates(day, today, soil.view())?;
        }
        let demand = crop.as_ref().and_then(|c| c.demand());
        soil.calc_rates(day, today, demand, crop.as_ref().map(|c| c.rd))?;

        let c = crop.as_ref();
        let water = soil.water();
        daily.push(DayOutput {
            day,
            dvs: c.map(|c| c.dvs),
            lai: c.map(|c| c.lai),
            tagp: c.map(|c| c.tagp),
            twso: c.map(|c| c.twso),
            twlv: c.map(|c| c.twlv),
            twst: c.map(|c| c.twst),
            twrt: c.map(|c| c.twrt),
            tra: c.map(|_| demand.map_or(0., |d| d.tra)),
            rd: c.map(|c| c.rd),
            sm: soil.view().sm,
            w: water.map(|w| w.0),
            wlow: water.map(|w| w.1),
            evs: soil.evs(),
        });

        if finished {
            if let Some(c) = crop.take() {
                summary = Some(Summary {
                    dvs: c.dvs,
                    laimax: c.laimax,
                    tagp: c.tagp,
                    twso: c.twso,
                    twlv: c.twlv,
                    twst: c.twst,
                    twrt: c.twrt,
                    ctrat: c.ctrat,
                    cevst: c.cevst,
                    gasst: c.gasst,
                    mrest: c.mrest,
                    hi: if c.tagp > 0. { c.twso / c.tagp } else { -1. },
                    rd: c.rd,
                    irrigation: soil.crop_irrigation(),
                    dos: c.dos,
                    doe: c.doe,
                    doa: c.doa,
                    dom: c.dom,
                    doh: harvested.then_some(day),
                    dov: c.dov,
                });
            }
        }
        let more_events = last_event.is_some_and(|e| e > day);
        if day >= last_day || (finished && !more_events) {
            break;
        }
        day = day.add_days(1);
    }

    Ok(Output {
        daily,
        summary,
        terminal: soil.finish()?,
    })
}
