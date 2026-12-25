use std::io::{self, Write};
use std::process::ExitCode;

const USAGE: &str = "\
Run a WOFOST 7.2 crop simulation.

Usage: wofost <scenario.json> [--csv | --json]

  (default)  print a short season summary
  --csv      print daily output as CSV
  --json     print everything as JSON";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wofost: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let (mut path, mut format) = (None, "summary");
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--csv" => format = "csv",
            "--json" => format = "json",
            a if a.starts_with('-') => return Err(format!("unknown option {a}\n\n{USAGE}")),
            a if path.is_none() => path = Some(a.to_string()),
            _ => return Err(format!("only one scenario at a time\n\n{USAGE}")),
        }
    }
    let path = path.ok_or(USAGE)?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let scenario: wofost::Scenario =
        serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let out = scenario.run().map_err(|e| e.to_string())?;

    let mut text = String::new();
    match format {
        "json" => text = serde_json::to_string(&out).map_err(|e| e.to_string())? + "\n",
        "csv" => csv(&out, &mut text),
        _ => summary(&out, &mut text),
    }
    match io::stdout().write_all(text.as_bytes()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn csv(out: &wofost::Output, text: &mut String) {
    text.push_str("day,dvs,lai,tagp,twso,twlv,twst,twrt,tra,rd,sm,w,wlow,evs\n");
    for d in &out.daily {
        text.push_str(&d.day.to_string());
        for v in [
            d.dvs,
            d.lai,
            d.tagp,
            d.twso,
            d.twlv,
            d.twst,
            d.twrt,
            d.tra,
            d.rd,
            Some(d.sm),
            d.w,
            d.wlow,
            Some(d.evs),
        ] {
            text.push(',');
            if let Some(v) = v {
                text.push_str(&v.to_string());
            }
        }
        text.push('\n');
    }
}

fn summary(out: &wofost::Output, text: &mut String) {
    let Some(s) = &out.summary else {
        text.push_str("The simulation ended before the crop did.\n");
        return;
    };
    let date = |d: Option<wofost::Date>| d.map_or("not reached".into(), |d| d.to_string());
    text.push_str(&format!(
        "Emergence          {}\nFlowering          {}\nMaturity           {}\n\
         Yield              {:.0} kg/ha dry matter\nAbove-ground total {:.0} kg/ha dry matter\n\
         Harvest index      {:.2}\nPeak leaf area     {:.2} m2/m2\n\
         Transpiration      {:.0} mm\nSoil evaporation   {:.0} mm\n",
        date(s.doe),
        date(s.doa),
        date(s.dom),
        s.twso,
        s.tagp,
        s.hi,
        s.laimax,
        s.ctrat * 10.,
        s.cevst * 10.,
    ));
}
