//! Crop, soil and management inputs. Names follow the WOFOST manual, so
//! existing parameter files can be used directly.

use crate::{Afgen, Date, Error};
use serde::{Deserialize, Serialize};

/// WOFOST 7.2 crop parameters. Unknown keys in a file are ignored.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub struct CropParams {
    // Phenology
    pub tsumem: f64,
    pub tbasem: f64,
    pub teffmx: f64,
    pub tsum1: f64,
    pub tsum2: f64,
    /// 0: temperature only, 1: plus day length, 2: plus vernalisation.
    pub idsl: f64,
    #[serde(default)]
    pub dlo: f64,
    #[serde(default)]
    pub dlc: f64,
    pub dvsi: f64,
    pub dvsend: f64,
    pub dtsmtb: Afgen,
    #[serde(default, deserialize_with = "maybe_table")]
    pub vernrtb: Option<Afgen>,
    #[serde(default)]
    pub vernsat: Option<f64>,
    #[serde(default)]
    pub vernbase: Option<f64>,
    #[serde(default)]
    pub verndvs: Option<f64>,
    // Assimilation
    pub amaxtb: Afgen,
    pub efftb: Afgen,
    pub kdiftb: Afgen,
    pub tmpftb: Afgen,
    pub tmnftb: Afgen,
    // Conversion to biomass
    pub cvl: f64,
    pub cvo: f64,
    pub cvr: f64,
    pub cvs: f64,
    // Maintenance respiration
    pub q10: f64,
    pub rml: f64,
    pub rmo: f64,
    pub rmr: f64,
    pub rms: f64,
    pub rfsetb: Afgen,
    // Partitioning
    pub frtb: Afgen,
    pub fltb: Afgen,
    pub fstb: Afgen,
    pub fotb: Afgen,
    // Leaves, stems and storage organs
    pub tdwi: f64,
    pub rgrlai: f64,
    pub slatb: Afgen,
    pub spa: f64,
    pub ssatb: Afgen,
    pub span: f64,
    pub tbase: f64,
    pub perdl: f64,
    pub rdrrtb: Afgen,
    pub rdrstb: Afgen,
    // Water use
    pub cfet: f64,
    pub depnr: f64,
    pub iairdu: f64,
    #[serde(default)]
    pub iox: f64,
    /// Transpiration correction for CO2; used only when `CO2` is also given.
    #[serde(default, deserialize_with = "maybe_table")]
    pub co2tratb: Option<Afgen>,
    #[serde(default)]
    pub co2: Option<f64>,
    // Rooting
    pub rdi: f64,
    pub rri: f64,
    pub rdmcr: f64,
}

/// An empty list counts as "not given", as in PCSE's own crop files.
fn maybe_table<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Afgen>, D::Error> {
    match Option::<Vec<f64>>::deserialize(d)? {
        Some(v) if !v.is_empty() => Afgen::new(&v).map(Some).map_err(serde::de::Error::custom),
        _ => Ok(None),
    }
}

impl CropParams {
    pub(crate) fn validate(&self) -> Result<(), Error> {
        let bad = |m: &str| Err(Error::Parameter(m.into()));
        if !(self.tdwi >= 0.) {
            return bad("TDWI must be zero or more");
        }
        for (name, v) in [
            ("TSUMEM", self.tsumem),
            ("TSUM1", self.tsum1),
            ("TSUM2", self.tsum2),
            ("CVL", self.cvl),
            ("CVO", self.cvo),
            ("CVR", self.cvr),
            ("CVS", self.cvs),
            ("Q10", self.q10),
            ("RDI", self.rdi),
        ] {
            if !(v > 0.) {
                return Err(Error::Parameter(format!(
                    "{name} must be greater than zero"
                )));
            }
        }
        if !(self.teffmx >= self.tbasem) {
            return bad("TEFFMX must not be below TBASEM");
        }
        if !(self.dvsend > 1.) {
            return bad("DVSEND must be greater than 1");
        }
        if self.idsl >= 1. && self.dlo == self.dlc {
            return bad("DLO and DLC must differ when IDSL is 1 or 2");
        }
        if self.idsl >= 2. {
            match (&self.vernrtb, self.vernsat, self.vernbase, self.verndvs) {
                (Some(_), Some(sat), Some(base), Some(_)) if sat != base => {}
                (Some(_), Some(_), Some(_), Some(_)) => {
                    return bad("VERNSAT and VERNBASE must differ")
                }
                _ => return bad("IDSL=2 needs VERNRTB, VERNSAT, VERNBASE and VERNDVS"),
            }
        }
        Ok(())
    }
}

/// Soil and site parameters. Potential production uses only the moisture
/// contents and the maximum rooting depth.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub struct SoilParams {
    /// Moisture content at field capacity (cm3 cm-3).
    pub smfcf: f64,
    /// Porosity (cm3 cm-3).
    pub sm0: f64,
    /// Moisture content at wilting point (cm3 cm-3).
    pub smw: f64,
    /// Critical air content for waterlogging (cm3 cm-3).
    pub crairc: f64,
    /// Maximum percolation rate from the root zone (cm d-1).
    #[serde(default)]
    pub sope: f64,
    /// Maximum percolation rate to the subsoil (cm d-1).
    #[serde(default)]
    pub ksub: f64,
    /// Maximum rootable depth of the soil (cm).
    pub rdmsol: f64,
    /// 0: fixed fraction of rain runs off; 1: fraction depends on rainfall.
    #[serde(default)]
    pub ifunrn: f64,
    /// Maximum surface storage (cm).
    #[serde(default)]
    pub ssmax: f64,
    /// Initial surface storage (cm).
    #[serde(default)]
    pub ssi: f64,
    /// Initial water in the rootable soil above wilting point (cm).
    #[serde(default)]
    pub wav: f64,
    /// Maximum fraction of rain that does not infiltrate.
    #[serde(default)]
    pub notinf: f64,
    /// Highest allowed initial moisture content in the root zone. PCSE
    /// requires it; here it defaults to field capacity.
    #[serde(default)]
    pub smlim: Option<f64>,
}

impl SoilParams {
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if !(0. <= self.smw && self.smw < self.smfcf && self.smfcf <= self.sm0 && self.sm0 <= 1.) {
            return Err(Error::Parameter(
                "soil moisture must satisfy 0 <= SMW < SMFCF <= SM0 <= 1".into(),
            ));
        }
        for (name, v) in [("CRAIRC", self.crairc), ("RDMSOL", self.rdmsol)] {
            if !(v > 0.) {
                return Err(Error::Parameter(format!(
                    "{name} must be greater than zero"
                )));
            }
        }
        for (name, v) in [
            ("SOPE", self.sope),
            ("KSUB", self.ksub),
            ("SSMAX", self.ssmax),
            ("SSI", self.ssi),
            ("WAV", self.wav),
            ("NOTINF", self.notinf),
        ] {
            if !(v >= 0.) {
                return Err(Error::Parameter(format!("{name} must be zero or more")));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartType {
    /// The crop is sown and has to emerge first.
    Sowing,
    /// The crop emerges on the start date.
    Emergence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EndType {
    /// Stop when the crop is ripe.
    Maturity,
    /// Stop on the end date, ripe or not.
    Harvest,
    /// Whichever of the two comes first.
    Earliest,
}

/// Water applied on one day.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Irrigation {
    pub date: Date,
    /// Amount applied (cm, so 1.0 is 10 mm).
    pub amount: f64,
    /// Fraction that reaches the soil.
    #[serde(default = "one")]
    pub efficiency: f64,
}

fn one() -> f64 {
    1.0
}

/// When the simulation and the crop start and stop.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Schedule {
    /// First day of the simulation; defaults to the crop start. Starting
    /// earlier lets the soil wet or dry before planting.
    #[serde(default)]
    pub simulation_start: Option<Date>,
    pub crop_start: Date,
    pub start_type: StartType,
    /// Required unless `end_type` is `maturity`.
    #[serde(default)]
    pub crop_end: Option<Date>,
    pub end_type: EndType,
    /// Longest allowed season in days. Always enforced.
    pub max_duration: u32,
    #[serde(default)]
    pub irrigation: Vec<Irrigation>,
}

impl Schedule {
    pub(crate) fn start(&self) -> Date {
        self.simulation_start.unwrap_or(self.crop_start)
    }

    /// Last day the simulation could run, including late irrigation.
    pub(crate) fn last_day(&self) -> Date {
        let crop = match self.end_type {
            EndType::Maturity => self.crop_start.add_days(self.max_duration as i32),
            _ => self.crop_end.unwrap_or(self.crop_start),
        };
        self.irrigation.iter().map(|i| i.date).fold(crop, Date::max)
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        let bad = |m: String| Err(Error::Schedule(m));
        if self.start() > self.crop_start {
            return bad("simulation_start is after crop_start".into());
        }
        if !(1..=1000).contains(&self.max_duration) {
            return bad("max_duration must be between 1 and 1000 days".into());
        }
        if self.end_type != EndType::Maturity {
            match self.crop_end {
                None => return bad("crop_end is required unless end_type is maturity".into()),
                Some(e) if e <= self.crop_start => {
                    return bad("crop_end must be after crop_start".into())
                }
                _ => {}
            }
        }
        for (n, i) in self.irrigation.iter().enumerate() {
            if i.date < self.start() {
                return bad(format!("irrigation on {} is before the simulation", i.date));
            }
            if !(i.amount >= 0.) || !(0. ..=1.).contains(&i.efficiency) {
                return bad(format!(
                    "irrigation on {} has a bad amount or efficiency",
                    i.date
                ));
            }
            if self.irrigation[..n].iter().any(|j| j.date == i.date) {
                return bad(format!("more than one irrigation on {}", i.date));
            }
        }
        Ok(())
    }
}
