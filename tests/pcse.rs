//! Compares against results produced by PCSE 6.1.1. See tools/compare.py for
//! how they were made and for the full day-by-day check.

use serde::Deserialize;
use serde_json::{Map, Value};
use wofost::{util, Scenario};

/// Maths libraries differ in the last bits between platforms.
const TOLERANCE: f64 = 1e-9;

#[derive(Deserialize)]
struct Case {
    name: String,
    scenario: Scenario,
    days: usize,
    daily: Vec<Vec<Value>>,
    summary: Option<Map<String, Value>>,
    terminal: Map<String, Value>,
}

fn same(expected: &Value, got: &Value) -> bool {
    match (expected.as_f64(), got.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() <= TOLERANCE * a.abs().max(1e-3),
        _ => expected == got,
    }
}

#[test]
fn seasons_match_pcse() {
    let names = [
        "day", "dvs", "lai", "tagp", "twso", "twlv", "twst", "twrt", "tra", "rd", "sm", "w",
        "wlow", "evs",
    ];
    let cases: Vec<Case> = serde_json::from_str(include_str!("data/seasons.json")).unwrap();
    assert_eq!(cases.len(), 112);
    for c in &cases {
        let out = serde_json::to_value(c.scenario.run().unwrap()).unwrap();
        let daily = out["daily"].as_array().unwrap();
        assert_eq!(daily.len(), c.days, "{} season length", c.name);
        for (i, row) in c.daily.iter().enumerate() {
            let day = &daily[(i * 10).min(c.days - 1)];
            for (name, want) in names.iter().zip(row) {
                assert!(
                    same(want, &day[name]),
                    "{} {} {name}: {want} != {}",
                    c.name,
                    row[0],
                    day[name]
                );
            }
        }
        assert_eq!(c.summary.is_none(), out["summary"].is_null(), "{}", c.name);
        let summary = c.summary.iter().flatten().map(|(k, v)| ("summary", k, v));
        let totals = c
            .terminal
            .iter()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| ("terminal", k, v));
        for (part, key, want) in summary.chain(totals) {
            // PCSE reports a few irrigation counters this port names differently.
            let Some(got) = out[part].get(key.to_lowercase()) else {
                assert!(key.starts_with("CTOTIRR"), "{part} {key} is missing");
                continue;
            };
            assert!(same(want, got), "{} {part} {key}: {want} != {got}", c.name);
        }
    }
}

#[test]
fn reference_evapotranspiration_matches_pcse() {
    let text = include_str!("data/reference_et.csv");
    assert_eq!(text.lines().count(), 400);
    for line in text.lines() {
        let (day, rest) = line.split_once(',').unwrap();
        let v: Vec<f64> = rest.split(',').map(|x| x.parse().unwrap()).collect();
        let (e0, es0, et0) = util::reference_et(&util::EtInput {
            day: day.parse().unwrap(),
            lat: v[0],
            elev: v[1],
            tmin: v[2],
            tmax: v[3],
            irrad: v[4],
            vap: v[5],
            wind: v[6],
            angst_a: v[7],
            angst_b: v[8],
        });
        for (want, got) in v[9..].iter().zip([e0, es0, et0]) {
            assert!(
                (want - got).abs() <= 1e-9 * want.abs().max(1e-3),
                "{line}: {got}"
            );
        }
    }
}

fn potato() -> Scenario {
    serde_json::from_str(include_str!("../examples/potato.json")).unwrap()
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    type Edit = fn(&mut Scenario);
    let edits: [(&str, Edit); 9] = [
        ("no weather", |s| s.weather.clear()),
        ("weather too short", |s| s.weather.truncate(30)),
        ("rain is NaN", |s| s.weather[3].rain = f64::NAN),
        ("latitude", |s| s.latitude = 91.),
        ("wilting point above field capacity", |s| s.soil.smw = 0.9),
        ("TSUM1 is zero", |s| s.crop.tsum1 = 0.),
        ("no vernalisation data", |s| s.crop.idsl = 2.),
        ("no harvest date", |s| s.schedule.crop_end = None),
        ("no season", |s| s.schedule.max_duration = 0),
    ];
    for (what, edit) in edits {
        let mut s = potato();
        edit(&mut s);
        assert!(s.run().is_err(), "{what}");
    }
}

#[test]
fn irrigation_raises_yield_in_a_dry_summer() {
    let dry = potato().run().unwrap().summary.unwrap();
    let mut s = potato();
    for date in ["2010-06-15", "2010-06-29", "2010-07-13", "2010-07-27"] {
        s.schedule.irrigation.push(wofost::Irrigation {
            date: date.parse().unwrap(),
            amount: 3.,
            efficiency: 0.8,
        });
    }
    let wet = s.run().unwrap().summary.unwrap();
    assert!(wet.twso > dry.twso);
    assert!((wet.irrigation - 9.6).abs() < 1e-9);
}

#[test]
fn kahului_sweet_potato_needs_irrigation() {
    let mut s: Scenario =
        serde_json::from_str(include_str!("../examples/kahului-sweet-potato.json")).unwrap();
    let wet = s.run().unwrap().summary.unwrap();
    // PCSE 6.1.1 gives 10885 kg/ha for the same input.
    assert_eq!(wet.twso.round(), 10885.);
    s.schedule.irrigation.clear();
    let dry = s.run().unwrap().summary.unwrap();
    assert!(dry.twso < 0.1 * wet.twso);
}
