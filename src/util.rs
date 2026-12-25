//! Interpolation tables, solar geometry and reference evapotranspiration.
//!
//! Ported from `pcse/util.py`. Expressions keep the original's order of
//! operations so results agree to the last few bits.

use crate::{Date, Error};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Clamp `v` to `[lo, hi]`, with the original's handling when bounds touch.
#[inline]
pub fn limit(lo: f64, hi: f64, v: f64) -> f64 {
    if v < lo {
        lo
    } else if v < hi {
        v
    } else {
        hi
    }
}

/// Compensated (Neumaier) summation, which is what Python's `sum()` does for
/// floats since 3.12. Using it here keeps leaf totals identical to PCSE.
#[inline]
pub(crate) fn fsum(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut c) = (0.0f64, 0.0f64);
    for x in values {
        let t = sum + x;
        if sum.abs() >= x.abs() {
            c += (sum - t) + x;
        } else {
            c += (x - t) + sum;
        }
        sum = t;
    }
    if c != 0.0 && c.is_finite() {
        sum + c
    } else {
        sum
    }
}

/// Piecewise-linear lookup table given as `[x0, y0, x1, y1, ...]`.
///
/// Values outside the table take the first or last y. Trailing `0, 0` padding,
/// common in WOFOST crop files, is ignored as in the original.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<f64>", into = "Vec<f64>")]
pub struct Afgen {
    x: Vec<f64>,
    y: Vec<f64>,
    slope: Vec<f64>,
}

impl Afgen {
    pub fn new(xy: &[f64]) -> Result<Afgen, Error> {
        if xy.len() < 2 || xy.len() % 2 != 0 {
            return Err(Error::Table("needs a non-empty list of x, y pairs".into()));
        }
        if xy.iter().any(|v| !v.is_finite()) {
            return Err(Error::Table("contains a value that is not finite".into()));
        }
        let xs: Vec<f64> = xy.iter().step_by(2).copied().collect();
        let ys: Vec<f64> = xy.iter().skip(1).step_by(2).copied().collect();
        let asc: Vec<bool> = xs.windows(2).map(|w| w[1] > w[0]).collect();
        let breaks = asc.windows(2).filter(|w| w[0] != w[1]).count();
        let (x, y) = match breaks {
            0 if asc.first() != Some(&false) => (xs, ys),
            1 if asc[0] => {
                let n = 1 + asc.iter().take_while(|a| **a).count();
                (xs[..n].to_vec(), ys[..n].to_vec())
            }
            _ => return Err(Error::Table("x values are not strictly ascending".into())),
        };
        let slope = (1..x.len())
            .map(|i| (y[i] - y[i - 1]) / (x[i] - x[i - 1]))
            .collect();
        Ok(Afgen { x, y, slope })
    }

    #[inline]
    pub fn get(&self, x: f64) -> f64 {
        let last = self.x.len() - 1;
        if x <= self.x[0] {
            return self.y[0];
        }
        if x >= self.x[last] {
            return self.y[last];
        }
        let mut i = 0;
        while i < last && self.x[i + 1] < x {
            i += 1;
        }
        self.y[i] + self.slope[i.min(last - 1)] * (x - self.x[i])
    }
}

impl TryFrom<Vec<f64>> for Afgen {
    type Error = Error;
    fn try_from(v: Vec<f64>) -> Result<Afgen, Error> {
        Afgen::new(&v)
    }
}

impl From<Afgen> for Vec<f64> {
    fn from(a: Afgen) -> Vec<f64> {
        a.x.iter().zip(&a.y).flat_map(|(x, y)| [*x, *y]).collect()
    }
}

/// Solar geometry and radiation terms for one day.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Astro {
    /// Astronomical day length (h).
    pub dayl: f64,
    /// Photoperiodic day length, sun above -4 degrees (h).
    pub daylp: f64,
    pub sinld: f64,
    pub cosld: f64,
    /// Diffuse radiation perpendicular to the light (J m-2 s-1).
    pub difpp: f64,
    /// Atmospheric transmission (-).
    pub atmtr: f64,
    pub dsinbe: f64,
    /// Radiation at the top of the atmosphere (J m-2 d-1).
    pub angot: f64,
}

/// `irrad` is daily global radiation in J m-2 d-1.
pub fn astro(day: Date, lat: f64, irrad: f64) -> Astro {
    let iday = day.day_of_year() as f64;
    let rad = 1.0f64.to_radians();
    let dec = -((23.45 * rad).sin() * (2. * PI * (iday + 10.) / 365.).cos()).asin();
    let sc = 1370. * (1. + 0.033 * (2. * PI * iday / 365.).cos());
    let sinld = (rad * lat).sin() * dec.sin();
    let cosld = (rad * lat).cos() * dec.cos();
    let aob = sinld / cosld;
    let (dayl, dsinb, dsinbe);
    if aob.abs() <= 1.0 {
        dayl = 12.0 * (1. + 2. * aob.asin() / PI);
        dsinb = 3600. * (dayl * sinld + 24. * cosld * (1. - aob * aob).sqrt() / PI);
        dsinbe = 3600.
            * (dayl * (sinld + 0.4 * (sinld * sinld + cosld * cosld * 0.5))
                + 12. * cosld * (2. + 3. * 0.4 * sinld) * (1. - aob * aob).sqrt() / PI);
    } else {
        dayl = if aob > 1.0 { 24.0 } else { 0.0 };
        dsinb = 3600. * (dayl * sinld);
        dsinbe = 3600. * (dayl * (sinld + 0.4 * (sinld * sinld + cosld * cosld * 0.5)));
    }
    let aob_corr = (-(-4. * rad).sin() + sinld) / cosld;
    let daylp = if aob_corr.abs() <= 1.0 {
        12.0 * (1. + 2. * aob_corr.asin() / PI)
    } else if aob_corr > 1.0 {
        24.0
    } else {
        0.0
    };
    let angot = sc * dsinb;
    let atmtr = if dayl > 0.0 { irrad / angot } else { 0. };
    let frdif = if atmtr > 0.75 {
        0.23
    } else if atmtr > 0.35 {
        1.33 - 1.46 * atmtr
    } else if atmtr > 0.07 {
        1. - 2.3 * ((atmtr - 0.07) * (atmtr - 0.07))
    } else {
        1.
    };
    let difpp = frdif * atmtr * 0.5 * sc;
    Astro {
        dayl,
        daylp,
        sinld,
        cosld,
        difpp,
        atmtr,
        dsinbe,
        angot,
    }
}

/// Raw daily weather needed to derive evaporation rates.
#[derive(Clone, Copy, Debug)]
pub struct EtInput {
    pub day: Date,
    pub lat: f64,
    /// Elevation (m).
    pub elev: f64,
    pub tmin: f64,
    pub tmax: f64,
    /// Global radiation (J m-2 d-1).
    pub irrad: f64,
    /// Vapour pressure (hPa).
    pub vap: f64,
    /// Wind speed at 2 m (m s-1).
    pub wind: f64,
    /// Angstrom coefficients.
    pub angst_a: f64,
    pub angst_b: f64,
}

/// Evaporation from open water, bare soil and a reference crop, in mm d-1.
/// Open water and soil use Penman, the reference crop Penman-Monteith.
pub fn reference_et(w: &EtInput) -> (f64, f64, f64) {
    let (e0, es0, _) = penman(w);
    (e0, es0, penman_monteith(w))
}

/// Penman estimates `(E0, ES0, ET0)` in mm d-1.
pub fn penman(w: &EtInput) -> (f64, f64, f64) {
    const PSYCON: f64 = 0.67;
    const LHVAP: f64 = 2.45E6;
    const STBC: f64 = 5.670373E-8 * 24. * 60. * 60.;
    let tmpa = (w.tmin + w.tmax) / 2.;
    let tdif = w.tmax - w.tmin;
    let bu = 0.54 + 0.35 * limit(0., 1., (tdif - 12.) / 4.);
    let pbar = 1013. * (-0.034 * w.elev / (tmpa + 273.)).exp();
    let gamma = PSYCON * pbar / 1013.;
    let svap = 6.10588 * (17.32491 * tmpa / (tmpa + 238.102)).exp();
    let delta = 238.102 * 17.32491 * svap / (tmpa + 238.102).powi(2);
    let vap = w.vap.min(svap);
    let a = astro(w.day, w.lat, w.irrad);
    let relssd = limit(0., 1., (a.atmtr - w.angst_a.abs()) / w.angst_b.abs());
    let rb = STBC * (tmpa + 273.).powi(4) * (0.56 - 0.079 * vap.sqrt()) * (0.1 + 0.9 * relssd);
    let net = |refl: f64| (w.irrad * (1. - refl) - rb) / LHVAP;
    let ea = 0.26 * (svap - vap).max(0.) * (0.5 + bu * w.wind);
    let eac = 0.26 * (svap - vap).max(0.) * (1.0 + bu * w.wind);
    let et = |rn: f64, e: f64| ((delta * rn + gamma * e) / (delta + gamma)).max(0.);
    (et(net(0.05), ea), et(net(0.15), ea), et(net(0.25), eac))
}

/// FAO Penman-Monteith reference crop evapotranspiration in mm d-1.
pub fn penman_monteith(w: &EtInput) -> f64 {
    let svp = |t: f64| 0.6108 * ((17.27 * t) / (237.3 + t)).exp();
    let tmpa = (w.tmin + w.tmax) / 2.;
    let patm = 101.3 * ((293.0 - 0.0065 * w.elev) / 293.0).powf(5.26);
    let gamma = 0.665 * patm * 1.0E-3;
    let delta = (4098. * svp(tmpa)) / (tmpa + 237.3).powi(2);
    let svap = (svp(w.tmax) + svp(w.tmin)) / 2.;
    let vap = (w.vap / 10.).min(svap);
    let stb = |t: f64| 4.903E-3 * (t + 273.16).powi(4);
    let rnl_tmp = ((stb(w.tmax) + stb(w.tmin)) / 2.) * (0.34 - 0.14 * vap.sqrt());
    let a = astro(w.day, w.lat, w.irrad);
    let csky = (0.75 + (2e-05 * w.elev)) * a.angot;
    if csky <= 0. {
        return 0.;
    }
    let rnl = rnl_tmp * (1.35 * (w.irrad / csky) - 0.35);
    let rn = ((1. - 0.23) * w.irrad - rnl) / 2.45E6;
    let ea = (900. / (tmpa + 273.)) * w.wind * (svap - vap);
    let mgamma = gamma * (1. + (70. / 208. * w.wind));
    ((delta * rn) / (delta + mgamma) + (gamma * ea) / (delta + mgamma)).max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn afgen_interpolates_clamps_and_drops_padding() {
        let t = Afgen::new(&[0., 1., 1., 3., 2., 3., 0., 0., 0., 0.]).unwrap();
        assert_eq!(t.get(-1.), 1.);
        assert_eq!(t.get(0.5), 2.);
        assert_eq!(t.get(1.), 3.);
        assert_eq!(t.get(9.), 3.);
        assert_eq!(Afgen::new(&[5., 7.]).unwrap().get(0.), 7.);
    }

    #[test]
    fn afgen_rejects_bad_tables() {
        for bad in [
            &[][..],
            &[1.],
            &[1., 2., 3.],
            &[2., 0., 1., 0.],
            &[0., f64::NAN],
            &[0., 0., 2., 1., 1., 1., 3., 1.],
        ] {
            assert!(Afgen::new(bad).is_err(), "{bad:?}");
        }
    }
}
