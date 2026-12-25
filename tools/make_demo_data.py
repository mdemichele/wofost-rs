"""Build demo/seasons.json (places, crops and 2010 weather) from PCSE's test files.

    python tools/make_demo_data.py path/to/pcse
"""
import json, pathlib, sys
import pcse_reference as ref

DATA = pathlib.Path(sys.argv[1]) / "tests/test_data/wofost72"
CROPS = {"potato": "Potato", "maize": "Grain maize", "barley": "Spring barley", "beet": "Sugar beet"}
PLACES = {
    "rhine": ("Upper Rhine, Germany", dict(potato=40, maize=13, barley=35, beet=2)),
    "poland": ("Central Poland", dict(potato=43, maize=14, barley=34, beet=4)),
    "spain": ("Central Spain", dict(potato=42, maize=11, barley=30, beet=3)),
}
COLUMNS = ["tmin", "tmax", "temp", "irrad", "rain", "e0", "es0", "et0"]

places = []
for key, (name, files) in PLACES.items():
    days, crops, soil = {}, [], None
    for crop, number in files.items():
        y = ref.load(DATA / f"test_waterlimitedproduction_wofost72_{number:02}.yaml")
        s = ref.scenario(y, "water_limited")
        for d in y["WeatherVariables"]:
            row = [round(d.get(c.upper(), 0), 5) for c in COLUMNS]
            assert days.setdefault(str(d["DAY"]), row) == row
        soil = s["soil"]
        crops.append({"id": crop, "name": CROPS[crop], "params": s["crop"], "schedule": s["schedule"]})
    dates = sorted(d for d in days if d < "2011")
    n = ref.dt.date.fromisoformat
    assert (n(dates[-1]) - n(dates[0])).days == len(dates) - 1, "gap in the weather"
    places.append({"id": key, "name": name, "latitude": s["latitude"], "soil": soil, "crops": crops,
                   "weather_start": dates[0], "columns": COLUMNS, "weather": [days[d] for d in dates]})
out = pathlib.Path(__file__).resolve().parent.parent / "demo/seasons.json"
out.write_text("[\n" + ",\n".join(json.dumps(p, separators=(",", ":")) for p in places) + "\n]\n")
print(out, out.stat().st_size, [(p["id"], p["latitude"], p["weather_start"], len(p["weather"])) for p in places])
