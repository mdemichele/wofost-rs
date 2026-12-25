"""Hawaii places for the demo: station weather plus WOFOST's tropical crops."""
import csv, datetime as dt, json, math, pathlib
import numpy as np
import yaml
from pcse.util import astro, check_angstromAB, ea_from_tdew, reference_ET, wind10to2
from pcse.exceptions import PCSEError
import pcse_reference as ref

DATA = pathlib.Path(__file__).resolve().parent.parent / "data/hawaii"
# name, latitude, elevation (m)
STATIONS = {"kahului": ("Kahului, Maui", 20.900, 16.), "hilo": ("Hilo, Hawaii Island", 19.719, 12.)}
CROPS = [
    ("sweetpotato", "Sweet potato", "sweetpotato", "Sweetpotato_VanHeemst_1988", "sowing"),
    ("maize", "Corn, tropical", "maize", "Maize_VanHeemst_1988", "sowing"),
    ("peanut", "Peanut", "groundnut", None, "sowing"),
]
# Typical loam. Not measured at either site.
SOIL = {"SMW": .10, "SMFCF": .27, "SM0": .43, "CRAIRC": .06, "SOPE": 10., "KSUB": 10., "RDMSOL": 100.,
        "IFUNRN": 0, "SSMAX": 0., "SSI": 0., "WAV": 10., "NOTINF": 0., "SMLIM": .27}


def weather(station):
    """Rows of tmin, tmax, temp, irrad, rain, e0, es0, et0 in the model's units."""
    _, lat, elev = STATIONS[station]
    c = lambda f: (float(f) - 32) / 1.8
    days = []
    for r in csv.DictReader(open(DATA / f"{station}-2025.csv")):
        vap = sum(ea_from_tdew(c(r[k])) for k in ("dewpoint_max_f", "dewpoint_min_f")) / 2 * 10
        days.append((dt.date.fromisoformat(r["date"]), c(r["tmin_f"]), c(r["tmax_f"]),
                     float(r["sun_mj_m2"]) * 1e6, 0. if r["rain_in"] == "T" else float(r["rain_in"]) * 2.54,
                     vap, wind10to2(float(r["wind_kt"]) * .514444)))
    # Angstrom coefficients the way PCSE derives them from NASA POWER data.
    clear = [d[3] / astro(d[0], lat, d[3]).ANGOT for d in days]
    a = float(np.percentile(clear, 5))
    b = float(np.percentile(clear, 98)) - a
    try:
        check_angstromAB(a, b)
    except PCSEError:
        a, b = .29, .49
    rows = []
    for day, tmin, tmax, sun, rain, vap, wind in days:
        et = [x / 10 for x in reference_ET(day, lat, elev, tmin, tmax, sun, vap, wind, a, b)]
        rows.append([round(x, 5) for x in (tmin, tmax, (tmin + tmax) / 2, sun, rain, *et)])
    return str(days[0][0]), rows


def crop(folder, file, variety):
    tree = yaml.safe_load(open(pathlib.Path(folder) / f"{file}.yaml"))["CropParameters"]["Varieties"]
    raw = tree[variety or next(iter(tree))]
    p = {k: raw[k][0] for k in ref.CROP if k in raw and not k.startswith(("CO2", "VERN"))}
    assert p["IDSL"] < 2
    return p


def places(crop_folder):
    out = []
    for key, (name, lat, _) in STATIONS.items():
        start, rows = weather(key)
        crops = [{"id": i, "name": n, "params": crop(crop_folder, f, v),
                  "schedule": {"simulation_start": start, "crop_start": start, "start_type": s, "crop_end": None,
                               "end_type": "maturity", "max_duration": 365, "irrigation": []}}
                 for i, n, f, v, s in CROPS]
        out.append({"id": key, "name": name, "year": 2025, "latitude": lat, "soil": SOIL,
                    "soil_name": "Typical loam, not measured", "max_shift": 210, "crops": crops,
                    "weather_start": start, "weather": rows})
    return out


def scenario(place, crop_id, start, irrigation_mm=0, every=10):
    """A ready-to-run scenario from one place and crop."""
    from make_demo_data import COLUMNS
    c = next(c for c in place["crops"] if c["id"] == crop_id)
    first, day = dt.date.fromisoformat(start), dt.timedelta(days=1)
    last = dt.date.fromisoformat(place["weather_start"]) + (len(place["weather"]) - 1) * day
    events = [{"date": str(first + n * day), "amount": irrigation_mm / 10, "efficiency": 1.}
              for n in range(every, 121, every) if irrigation_mm and first + n * day < last]
    return {"mode": "water_limited", "crop": c["params"], "soil": place["soil"],
            "schedule": {**c["schedule"], "simulation_start": start, "crop_start": start, "end_type": "earliest",
                         "crop_end": str(last), "irrigation": events},
            "latitude": place["latitude"], "weather_start": place["weather_start"],
            "weather": [dict(zip(COLUMNS, r)) for r in place["weather"]]}
