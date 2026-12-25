//! The WOFOST 7.2 crop: development, photosynthesis, respiration, water use
//! and growth of leaves, stems, roots and storage organs.
//!
//! Ported from `pcse/crop/wofost72.py` and `pcse/crop/wofost/*.py`.

use crate::params::{CropParams, StartType};
use crate::util::{fsum, limit, Astro};
use crate::weather::Prepared;
use crate::{Date, Error, SoilParams};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Emerging,
    Vegetative,
    Reproductive,
    Mature,
}

/// What the crop asks of the soil today.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WaterDemand {
    pub evwmx: f64,
    pub evsmx: f64,
    pub tra: f64,
}

/// Soil conditions the crop sees.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SoilView {
    pub sm: f64,
    pub dsos: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Rates {
    dtsume: f64,
    dtsum: f64,
    dvr: f64,
    vernr: f64,
    gass: f64,
    mres: f64,
    grrt: f64,
    drrt: f64,
    rr: f64,
    grst: f64,
    drst: f64,
    grso: f64,
    grlv: f64,
    drlv: f64,
    slat: f64,
    fysage: f64,
    glaiex: f64,
}

/// Leaves that appeared on the same day.
#[derive(Clone, Copy, Debug)]
struct LeafClass {
    weight: f64,
    sla: f64,
    age: f64,
}

pub(crate) struct Crop<'a> {
    p: &'a CropParams,
    s: &'a SoilParams,
    rates: Rates,
    demand: Option<WaterDemand>,
    // Development
    pub stage: Stage,
    pub dvs: f64,
    tsum: f64,
    tsume: f64,
    vern: f64,
    vernalised: bool,
    force_vern: bool,
    pub dos: Option<Date>,
    pub doe: Option<Date>,
    pub doa: Option<Date>,
    pub dom: Option<Date>,
    pub dov: Option<Date>,
    // Partitioning
    fr: f64,
    fl: f64,
    fs: f64,
    fo: f64,
    /// Up to seven minimum temperatures, newest first.
    tmin_recent: [f64; 7],
    tmin_count: usize,
    // Roots
    pub rd: f64,
    rdm: f64,
    wrt: f64,
    dwrt: f64,
    pub twrt: f64,
    // Stems
    wst: f64,
    dwst: f64,
    pub twst: f64,
    sai: f64,
    // Storage organs
    wso: f64,
    pub twso: f64,
    pai: f64,
    /// Oldest first; entries before `oldest` have died.
    leaves: Vec<LeafClass>,
    oldest: usize,
    laiexp: f64,
    pub laimax: f64,
    pub lai: f64,
    wlv: f64,
    dwlv: f64,
    pub twlv: f64,
    // Totals
    pub tagp: f64,
    pub gasst: f64,
    pub mrest: f64,
    pub ctrat: f64,
    pub cevst: f64,
    pub rftra: f64,
    rftra_today: f64,
}

impl<'a> Crop<'a> {
    pub fn new(day: Date, start: StartType, p: &'a CropParams, s: &'a SoilParams) -> Crop<'a> {
        let (stage, dvs, dos, doe) = match start {
            StartType::Emergence => (Stage::Vegetative, p.dvsi, None, Some(day)),
            StartType::Sowing => (Stage::Emerging, -0.1, Some(day), None),
        };
        let (fr, fl, fs, fo) = (
            p.frtb.get(dvs),
            p.fltb.get(dvs),
            p.fstb.get(dvs),
            p.fotb.get(dvs),
        );
        let wrt = p.tdwi * fr;
        let wst = (p.tdwi * (1. - fr)) * fs;
        let sai = wst * p.ssatb.get(dvs);
        let wso = (p.tdwi * (1. - fr)) * fo;
        let pai = wso * p.spa;
        let wlv = (p.tdwi * (1. - fr)) * fl;
        let sla = p.slatb.get(dvs);
        let laiem = wlv * sla;
        let mut leaves = Vec::with_capacity(256);
        leaves.push(LeafClass {
            weight: wlv,
            sla,
            age: 0.,
        });
        Crop {
            p,
            s,
            rates: Rates::default(),
            demand: None,
            stage,
            dvs,
            tsum: 0.,
            tsume: 0.,
            vern: 0.,
            vernalised: false,
            force_vern: false,
            dos,
            doe,
            doa: None,
            dom: None,
            dov: None,
            fr,
            fl,
            fs,
            fo,
            tmin_recent: [0.; 7],
            tmin_count: 0,
            rd: p.rdi,
            rdm: p.rdi.max(p.rdmcr.min(s.rdmsol)),
            wrt,
            dwrt: 0.,
            twrt: wrt,
            wst,
            dwst: 0.,
            twst: wst,
            sai,
            wso,
            twso: wso,
            pai,
            leaves,
            oldest: 0,
            laiexp: laiem,
            laimax: laiem,
            lai: laiem + sai + pai,
            wlv,
            dwlv: 0.,
            twlv: wlv,
            tagp: wlv + wst + wso,
            gasst: 0.,
            mrest: 0.,
            ctrat: 0.,
            cevst: 0.,
            rftra: 1.,
            rftra_today: 0.,
        }
    }

    pub fn demand(&self) -> Option<WaterDemand> {
        self.demand
    }

    /// Work out today's growth from today's weather and soil moisture.
    pub fn calc_rates(&mut self, day: Date, w: &Prepared, soil: SoilView) -> Result<(), Error> {
        self.rates = Rates::default();
        self.demand = None;
        self.phenology_rates(w);
        if self.stage == Stage::Emerging {
            return Ok(());
        }
        let p = self.p;
        let pgass = self.assimilation(w);
        let rftra = self.evapotranspiration(w, soil);
        let gass = pgass * rftra;

        // Maintenance respiration comes first, growth gets the rest.
        let mut rmres = p.rmr * self.wrt + p.rml * self.wlv + p.rms * self.wst + p.rmo * self.wso;
        rmres *= p.rfsetb.get(self.dvs);
        let pmres = rmres * p.q10.powf((w.temp - 25.) / 10.);
        let mres = gass.min(pmres);
        let asrc = gass - mres;
        let (fr, fl, fs, fo) = (self.fr, self.fl, self.fs, self.fo);
        let cvf = 1. / ((fl / p.cvl + fs / p.cvs + fo / p.cvo) * (1. - fr) + fr / p.cvr);
        let dmi = cvf * asrc;
        let check =
            (gass - mres - (fr + (fl + fs + fo) * (1. - fr)) * dmi / cvf) * 1. / gass.max(0.0001);
        if !(check.abs() < 0.0001) {
            return Err(Error::Balance(format!(
                "carbon flows do not balance on {day}"
            )));
        }
        let admi = (1. - fr) * dmi;

        let r = &mut self.rates;
        r.gass = gass;
        r.mres = mres;
        r.grrt = fr * dmi;
        r.drrt = self.wrt * p.rdrrtb.get(self.dvs);
        r.rr = if fr == 0. {
            0.
        } else {
            (self.rdm - self.rd).min(p.rri)
        };
        r.grst = admi * fs;
        r.drst = p.rdrstb.get(self.dvs) * self.wst;
        r.grso = admi * fo;

        // Leaves die from drought, shading or old age, whichever takes most.
        r.grlv = admi * fl;
        let drought = self.wlv * (1. - rftra) * p.perdl;
        let laicr = 3.2 / p.kdiftb.get(self.dvs);
        let shade = self.wlv * limit(0., 0.03, 0.03 * (self.lai - laicr) / laicr);
        let mut aged = 0.;
        for c in self.leaves[self.oldest..].iter().rev() {
            if c.age > p.span {
                aged += c.weight;
            }
        }
        r.drlv = drought.max(shade).max(0.).max(aged);
        r.fysage = ((w.temp - p.tbase) / (35. - p.tbase)).max(0.);

        // Young canopies expand no faster than temperature allows.
        r.slat = p.slatb.get(self.dvs);
        if self.laiexp < 6. {
            let dteff = (w.temp - p.tbase).max(0.);
            r.glaiex = self.laiexp * p.rgrlai * dteff;
            let gla = r.glaiex.min(r.grlv * r.slat);
            if r.grlv > 0. {
                r.slat = gla / r.grlv;
            }
        }
        Ok(())
    }

    fn phenology_rates(&mut self, w: &Prepared) {
        let p = self.p;
        match self.stage {
            Stage::Emerging => {
                self.rates.dtsume = limit(0., p.teffmx - p.tbasem, w.temp - p.tbasem);
                self.rates.dvr = 0.1 * self.rates.dtsume / p.tsumem;
            }
            Stage::Vegetative => {
                let dvred = if p.idsl >= 1. {
                    limit(0., 1., (w.sun.daylp - p.dlc) / (p.dlo - p.dlc))
                } else {
                    1.
                };
                let vernfac = if p.idsl >= 2. {
                    self.vernalisation_rate(w)
                } else {
                    1.
                };
                self.rates.dtsum = p.dtsmtb.get(w.temp) * vernfac * dvred;
                self.rates.dvr = self.rates.dtsum / p.tsum1;
            }
            Stage::Reproductive => {
                self.rates.dtsum = p.dtsmtb.get(w.temp);
                self.rates.dvr = self.rates.dtsum / p.tsum2;
            }
            Stage::Mature => {}
        }
    }

    fn vernalisation_rate(&mut self, w: &Prepared) -> f64 {
        let p = self.p;
        // Presence is checked when the parameters are validated.
        let (Some(tb), Some(sat), Some(base), Some(crit)) =
            (&p.vernrtb, p.vernsat, p.vernbase, p.verndvs)
        else {
            return 1.;
        };
        if self.vernalised {
            return 1.;
        }
        if self.dvs < crit {
            self.rates.vernr = tb.get(w.temp);
            limit(0., 1., (self.vern - base) / (sat - base))
        } else {
            self.force_vern = true;
            1.
        }
    }

    /// Potential daily gross assimilation (kg CH2O ha-1 d-1).
    fn assimilation(&mut self, w: &Prepared) -> f64 {
        let p = self.p;
        self.tmin_recent.copy_within(0..6, 1);
        self.tmin_recent[0] = w.tmin;
        self.tmin_count = (self.tmin_count + 1).min(7);
        let n = self.tmin_count;
        let tminra = fsum(self.tmin_recent[..n].iter().copied()) / n as f64;

        let amax = p.amaxtb.get(self.dvs) * p.tmpftb.get(w.dtemp);
        let kdif = p.kdiftb.get(self.dvs);
        let eff = p.efftb.get(w.dtemp);
        let mut dtga = daily_assimilation(amax, eff, self.lai, kdif, w.irrad, &w.sun);
        dtga *= p.tmnftb.get(tminra);
        dtga * 30. / 44.
    }

    /// Sets the water demand and returns the water stress factor, 1 = none.
    fn evapotranspiration(&mut self, w: &Prepared, soil: SoilView) -> f64 {
        let (p, s) = (self.p, self.s);
        let kglob = 0.75 * p.kdiftb.get(self.dvs);
        let et0_crop = (p.cfet * w.et0).max(0.);
        let ekl = (-kglob * self.lai).exp();
        let mut tramx = et0_crop * (1. - ekl);
        if let (Some(tb), Some(co2)) = (&p.co2tratb, p.co2) {
            tramx *= tb.get(co2);
        }
        let swdep = easily_available_fraction(et0_crop, p.depnr);
        let smcr = (1. - swdep) * (s.smfcf - s.smw) + s.smw;
        let rfws = limit(0., 1., (soil.sm - s.smw) / (smcr - s.smw));
        let mut rfos = 1.;
        if p.iairdu == 0. && p.iox == 1. {
            let rfosmx = limit(0., 1., (s.sm0 - soil.sm) / s.crairc);
            rfos = rfosmx + (1. - f64::from(soil.dsos.min(4)) / 4.) * (1. - rfosmx);
        }
        let rftra = rfos * rfws;
        self.demand = Some(WaterDemand {
            evwmx: w.e0 * ekl,
            evsmx: (w.es0 * ekl).max(0.),
            tra: tramx * rftra,
        });
        self.rftra_today = rftra;
        rftra
    }

    /// Advance the crop by one day. `evs` is the soil evaporation that went
    /// with the rates. Returns true on the day the crop ripens.
    pub fn integrate(&mut self, day: Date, evs: f64) -> bool {
        let was_emerging = self.stage == Stage::Emerging;
        let ripened = self.integrate_phenology(day);
        if was_emerging {
            return false;
        }
        let p = self.p;
        let r = self.rates;
        self.fr = p.frtb.get(self.dvs);
        self.fl = p.fltb.get(self.dvs);
        self.fs = p.fstb.get(self.dvs);
        self.fo = p.fotb.get(self.dvs);

        self.wrt += r.grrt - r.drrt;
        self.dwrt += r.drrt;
        self.twrt = self.wrt + self.dwrt;
        self.rd += r.rr;

        self.wso += r.grso;
        self.twso = self.wso;
        self.pai = self.wso * p.spa;

        self.wst += r.grst - r.drst;
        self.dwst += r.drst;
        self.twst = self.wst + self.dwst;
        self.sai = self.wst * p.ssatb.get(self.dvs);

        self.integrate_leaves();

        self.tagp = self.twlv + self.twst + self.twso;
        self.gasst += r.gass;
        self.mrest += r.mres;
        self.ctrat += self.demand.map_or(0., |d| d.tra);
        self.cevst += evs;
        self.rftra = self.rftra_today;
        ripened
    }

    fn integrate_phenology(&mut self, day: Date) -> bool {
        let r = self.rates;
        if self.p.idsl >= 2. && self.stage == Stage::Vegetative {
            self.vern += r.vernr;
            if self.vern >= self.p.vernsat.unwrap_or(f64::INFINITY) {
                self.vernalised = true;
                self.dov.get_or_insert(day);
            } else {
                self.vernalised = self.force_vern;
            }
        }
        self.tsume += r.dtsume;
        self.dvs += r.dvr;
        self.tsum += r.dtsum;
        match self.stage {
            Stage::Emerging if self.dvs >= 0. => {
                self.stage = Stage::Vegetative;
                self.doe = Some(day);
                self.dvs = 0.;
            }
            Stage::Vegetative if self.dvs >= 1. => {
                self.stage = Stage::Reproductive;
                self.doa = Some(day);
                self.dvs = 1.;
            }
            Stage::Reproductive if self.dvs >= self.p.dvsend => {
                self.stage = Stage::Mature;
                self.dom = Some(day);
                self.dvs = self.p.dvsend;
                return true;
            }
            _ => {}
        }
        false
    }

    fn integrate_leaves(&mut self) {
        let r = self.rates;
        // Dead leaves come off the oldest classes first.
        let mut dying = r.drlv;
        while dying > 0. && self.oldest < self.leaves.len() {
            let c = &mut self.leaves[self.oldest];
            if dying >= c.weight {
                dying -= c.weight;
                self.oldest += 1;
            } else {
                c.weight -= dying;
                dying = 0.;
            }
        }
        for c in &mut self.leaves[self.oldest..] {
            c.age += r.fysage;
        }
        self.leaves.push(LeafClass {
            weight: r.grlv,
            sla: r.slat,
            age: 0.,
        });

        let alive = || self.leaves[self.oldest..].iter().rev();
        let lasum = fsum(alive().map(|c| c.weight * c.sla));
        self.wlv = fsum(alive().map(|c| c.weight));
        self.lai = lasum + self.sai + self.pai;
        self.laimax = self.lai.max(self.laimax);
        self.laiexp += r.glaiex;
        self.dwlv += r.drlv;
        self.twlv = self.wlv + self.dwlv;
    }
}

/// Fraction of easily available soil water (SWEAF in the original).
fn easily_available_fraction(et0: f64, depnr: f64) -> f64 {
    let mut f = 1. / (0.76 + 1.5 * et0) - (5. - depnr) * 0.10;
    if depnr < 3. {
        f += (et0 - 0.6) / (depnr * (depnr + 3.));
    }
    limit(0.10, 0.95, f)
}

const XGAUSS: [f64; 3] = [0.1127017, 0.5000000, 0.8872983];
const WGAUSS: [f64; 3] = [0.2777778, 0.4444444, 0.2777778];

/// Gross CO2 assimilation over the day, by Gaussian integration over three
/// moments between noon and sunset (`totass7`).
fn daily_assimilation(amax: f64, eff: f64, lai: f64, kdif: f64, irrad: f64, sun: &Astro) -> f64 {
    if !(amax > 0. && lai > 0. && sun.dayl > 0.) {
        return 0.;
    }
    let mut dtga = 0.;
    for i in 0..3 {
        let hour = 12.0 + 0.5 * sun.dayl * XGAUSS[i];
        let sinb = (sun.sinld + sun.cosld * (2. * PI * (hour + 12.) / 24.).cos()).max(0.);
        let par = 0.5 * irrad * sinb * (1. + 0.4 * sinb) / sun.dsinbe;
        let pardif = par.min(sinb * sun.difpp);
        dtga += canopy_assimilation(amax, eff, lai, kdif, sinb, par - pardif, pardif) * WGAUSS[i];
    }
    dtga * sun.dayl
}

/// Instantaneous assimilation of the whole canopy, integrated over three
/// depths of sunlit and shaded leaves (`assim7`).
fn canopy_assimilation(
    amax: f64,
    eff: f64,
    lai: f64,
    kdif: f64,
    sinb: f64,
    pardir: f64,
    pardif: f64,
) -> f64 {
    const SCV: f64 = 0.2;
    let root = (1. - SCV).sqrt();
    let refh = (1. - root) / (1. + root);
    let refs = refh * 2. / (1. + 1.6 * sinb);
    let kdirbl = (0.5 / sinb) * kdif / (0.8 * root);
    let kdirt = kdirbl * root;
    let cap = amax.max(2.0);
    let mut fgros = 0.;
    for i in 0..3 {
        let laic = lai * XGAUSS[i];
        let sunlit = (-kdirbl * laic).exp();
        let visdf = (1. - refs) * pardif * kdif * (-kdif * laic).exp();
        let vist = (1. - refs) * pardir * kdirt * (-kdirt * laic).exp();
        let visd = (1. - SCV) * pardir * kdirbl * sunlit;
        let visshd = visdf + vist - visd;
        let fgrsh = amax * (1. - (-visshd * eff / cap).exp());
        let vispp = (1. - SCV) * pardir / sinb;
        let fgrsun = if vispp <= 0. {
            fgrsh
        } else {
            amax * (1. - (amax - fgrsh) * (1. - (-vispp * eff / cap).exp()) / (eff * vispp))
        };
        fgros += (sunlit * fgrsun + (1. - sunlit) * fgrsh) * WGAUSS[i];
    }
    fgros * lai
}
