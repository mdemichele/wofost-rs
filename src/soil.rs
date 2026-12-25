//! Soil water: a constant moist soil for potential production, and a freely
//! draining soil with a root zone and a layer below it.
//!
//! Ported from `pcse/soil/classic_waterbalance.py`.

use crate::crop::{SoilView, WaterDemand};
use crate::params::SoilParams;
use crate::util::limit;
use crate::weather::Prepared;
use crate::{Date, Error, Terminal};

/// Rooting depth assumed while there is no crop (cm).
const DEFAULT_RD: f64 = 10.;

/// Use the crop's demand, or bare-soil evaporation when nothing is growing.
fn bare(w: &Prepared, d: Option<WaterDemand>) -> WaterDemand {
    d.unwrap_or(WaterDemand {
        evwmx: w.e0,
        evsmx: w.es0,
        tra: 0.,
    })
}

/// Soil kept at field capacity.
pub(crate) struct Moist {
    sm: f64,
    /// Days since last rain.
    dslr: f64,
    rain_old: f64,
    evs: f64,
    wtra: f64,
    evst: f64,
    wtrat: f64,
}

/// Freely draining soil.
pub(crate) struct Draining<'a> {
    p: &'a SoilParams,
    rdm: f64,
    rd_old: f64,
    dslr: f64,
    rin_old: f64,
    irrigation: (f64, f64),
    r: Rates,
    sm: f64,
    ss: f64,
    w: f64,
    wlow: f64,
    w_init: f64,
    wlow_init: f64,
    dsos: u32,
    wdrt: f64,
    pub ctotirr: f64,
    t: Terminal,
}

#[derive(Default)]
struct Rates {
    evs: f64,
    evw: f64,
    wtra: f64,
    rin: f64,
    rirr: f64,
    perc: f64,
    loss: f64,
    dw: f64,
    dwlow: f64,
    dtsr: f64,
    dss: f64,
    rain: f64,
}

pub(crate) enum Soil<'a> {
    Moist(Moist),
    Draining(Box<Draining<'a>>),
}

impl<'a> Soil<'a> {
    pub fn moist(p: &SoilParams) -> Soil<'a> {
        Soil::Moist(Moist {
            sm: p.smfcf,
            dslr: 1.,
            rain_old: 0.,
            evs: 0.,
            wtra: 0.,
            evst: 0.,
            wtrat: 0.,
        })
    }

    pub fn draining(p: &'a SoilParams) -> Soil<'a> {
        let smlim = limit(p.smw, p.sm0, p.smlim.unwrap_or(p.smfcf));
        let rd = DEFAULT_RD;
        let rdm = rd.max(p.rdmsol);
        let sm = limit(p.smw, smlim, p.smw + p.wav / rd);
        let w = sm * rd;
        let wlow = limit(0., p.sm0 * (rdm - rd), p.wav + rdm * p.smw - w);
        Soil::Draining(Box::new(Draining {
            p,
            rdm,
            rd_old: rd,
            dslr: if sm >= p.smw + 0.5 * (p.smfcf - p.smw) {
                1.
            } else {
                5.
            },
            rin_old: 0.,
            irrigation: (0., 0.),
            r: Rates::default(),
            sm,
            ss: p.ssi,
            w,
            wlow,
            w_init: w,
            wlow_init: wlow,
            dsos: 0,
            wdrt: 0.,
            ctotirr: 0.,
            t: Terminal::default(),
        }))
    }

    pub fn view(&self) -> SoilView {
        match self {
            Soil::Moist(m) => SoilView { sm: m.sm, dsos: 0 },
            Soil::Draining(d) => SoilView {
                sm: d.sm,
                dsos: d.dsos,
            },
        }
    }

    /// Today's evaporation from the soil surface.
    pub fn evs(&self) -> f64 {
        match self {
            Soil::Moist(m) => m.evs,
            Soil::Draining(d) => d.r.evs,
        }
    }

    /// Water in the root zone and below it (cm).
    pub fn water(&self) -> Option<(f64, f64)> {
        match self {
            Soil::Moist(_) => None,
            Soil::Draining(d) => Some((d.w, d.wlow)),
        }
    }

    pub fn irrigate(&mut self, amount: f64, efficiency: f64) {
        if let Soil::Draining(d) = self {
            d.irrigation = (amount * efficiency, amount);
        }
    }

    pub fn crop_started(&mut self) {
        if let Soil::Draining(d) = self {
            d.ctotirr = 0.;
        }
    }

    pub fn crop_irrigation(&self) -> f64 {
        match self {
            Soil::Moist(_) => 0.,
            Soil::Draining(d) => d.ctotirr,
        }
    }

    pub fn calc_rates(
        &mut self,
        day: Date,
        w: &Prepared,
        demand: Option<WaterDemand>,
        rd: Option<f64>,
    ) -> Result<(), Error> {
        let demand = bare(w, demand);
        match self {
            Soil::Moist(m) => {
                m.calc_rates(w, demand);
                Ok(())
            }
            Soil::Draining(d) => d.calc_rates(day, w, demand, rd.unwrap_or(DEFAULT_RD)),
        }
    }

    pub fn integrate(&mut self, day: Date, rd: Option<f64>) -> Result<(), Error> {
        match self {
            Soil::Moist(m) => {
                m.evst += m.evs;
                m.wtrat += m.wtra;
                Ok(())
            }
            Soil::Draining(d) => d.integrate(day, rd.unwrap_or(DEFAULT_RD)),
        }
    }

    pub fn finish(&self) -> Result<Terminal, Error> {
        match self {
            Soil::Moist(m) => Ok(Terminal {
                evst: m.evst,
                wtrat: m.wtrat,
                ..Terminal::default()
            }),
            Soil::Draining(d) => d.finish(),
        }
    }
}

impl Moist {
    fn calc_rates(&mut self, w: &Prepared, d: WaterDemand) {
        self.wtra = d.tra;
        if self.rain_old >= 1. {
            self.evs = d.evsmx;
            self.dslr = 1.;
        } else {
            self.dslr += 1.;
            let dry = d.evsmx * (self.dslr.sqrt() - (self.dslr - 1.).sqrt());
            self.evs = d.evsmx.min(dry + self.rain_old);
        }
        self.rain_old = w.rain;
    }
}

impl Draining<'_> {
    fn calc_rates(
        &mut self,
        day: Date,
        w: &Prepared,
        d: WaterDemand,
        rd: f64,
    ) -> Result<(), Error> {
        let p = self.p;
        let (rirr, _) = std::mem::take(&mut self.irrigation);
        let mut r = Rates {
            rirr,
            wtra: d.tra,
            rain: w.rain,
            ..Rates::default()
        };

        if self.ss > 1. {
            r.evw = d.evwmx;
        } else if self.rin_old >= 1. {
            r.evs = d.evsmx;
            self.dslr = 1.;
        } else {
            let dry = d.evsmx * ((self.dslr + 1.).sqrt() - self.dslr.sqrt());
            r.evs = d.evsmx.min(dry + self.rin_old);
            self.dslr += 1.;
        }

        // Rain that could infiltrate, before looking at the soil.
        let runoff = if p.ifunrn == 0. {
            p.notinf
        } else {
            // Heavier rain runs off more: 0 below 0.5 cm, full from 1.5 cm.
            p.notinf * storm_factor(w.rain)
        };
        let mut rinpre = (1. - runoff) * w.rain;
        rinpre = rinpre + r.rirr + self.ss;
        if self.ss > 0.1 {
            rinpre = p.sope.min(rinpre - r.evw);
        }

        let we = p.smfcf * rd;
        let perc1 = limit(0., p.sope, (self.w - we) - r.wtra - r.evs);
        let welow = p.smfcf * (self.rdm - rd);
        r.loss = limit(0., p.ksub, self.wlow - welow + perc1);
        let perc2 = ((self.rdm - rd) * p.sm0 - self.wlow) + r.loss;
        r.perc = perc1.min(perc2);
        r.rin = rinpre.min((p.sm0 - self.sm) * rd + r.wtra + r.evs + r.perc);
        self.rin_old = r.rin;

        r.dw = r.rin - r.wtra - r.evs - r.perc;
        r.dwlow = r.perc - r.loss;
        let after = self.w + r.dw;
        if after < 0. {
            r.evs += after;
            if r.evs < 0. {
                return Err(Error::Balance(format!(
                    "negative soil evaporation on {day}"
                )));
            }
            r.dw = -self.w;
        }
        let surplus = w.rain + r.rirr - r.evw - r.rin;
        r.dss = surplus.min(p.ssmax - self.ss);
        r.dtsr = surplus - r.dss;
        self.r = r;
        Ok(())
    }

    fn integrate(&mut self, day: Date, rd: f64) -> Result<(), Error> {
        let (p, r, t) = (self.p, &self.r, &mut self.t);
        t.wtrat += r.wtra;
        t.evwt += r.evw;
        t.evst += r.evs;
        t.raint += r.rain;
        t.totinf += r.rin;
        t.totirr += r.rirr;
        self.ctotirr += r.rirr;
        t.tsr += r.dtsr;
        t.perct += r.perc;
        t.losst += r.loss;
        self.ss += r.dss;
        self.w += r.dw;
        self.wlow += r.dwlow;
        if !(self.w >= 0.) {
            return Err(Error::Balance(format!("negative root zone water on {day}")));
        }

        // Roots growing deeper take over water from the layer below.
        let change = rd - self.rd_old;
        let moved = if change > 0.001 {
            self.wlow.min(self.wlow * change / (p.rdmsol - self.rd_old))
        } else {
            self.w * change / self.rd_old
        };
        if moved.abs() > 0. {
            self.wlow -= moved;
            self.w += moved;
            self.wdrt += moved;
        }

        self.sm = self.w / rd;
        self.dsos = if self.sm >= p.sm0 - p.crairc {
            self.dsos + 1
        } else {
            0
        };
        self.rd_old = rd;
        Ok(())
    }

    fn finish(&self) -> Result<Terminal, Error> {
        let t = self.t;
        let root = t.totinf + self.w_init + self.wdrt - t.evst - t.wtrat - t.perct - self.w;
        let whole = self.p.ssi + t.raint + t.totirr + self.w_init - self.w + self.wlow_init
            - self.wlow
            - t.wtrat
            - t.evwt
            - t.evst
            - t.tsr
            - t.losst
            - self.ss;
        if !(root.abs() <= 0.0001 && whole.abs() <= 0.0001) {
            return Err(Error::Balance(
                "soil water does not add up at the end".into(),
            ));
        }
        Ok(t)
    }
}

fn storm_factor(rain: f64) -> f64 {
    if rain <= 0.5 {
        0.
    } else if rain >= 1.5 {
        1.
    } else {
        rain - 0.5
    }
}
