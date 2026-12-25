"""Build demo/seasons.json and the Hawaii example from PCSE's test files and data/hawaii.

    git clone -b wofost72 https://github.com/ajwdewit/WOFOST_crop_parameters
    python tools/make_demo_data.py path/to/pcse path/to/WOFOST_crop_parameters
"""
import json, pathlib, sys
import pcse_reference as ref

CROPS = {"potato": "Potato", "maize": "Grain maize", "barley": "Spring barley", "beet": "Sugar beet"}
PLACES = {
    "rhine": ("Upper Rhine, Germany", dict(potato=40, maize=13, barley=35, beet=2)),
    "poland": ("Central Poland", dict(potato=43, maize=14, barley=34, beet=4)),
    "spain": ("Central Spain", dict(potato=42, maize=11, barley=30, beet=3)),
}
COLUMNS = ["tmin", "tmax", "temp", "irrad", "rain", "e0", "es0", "et0"]


def europe(data):
    places = []
    for key, (name, files) in PLACES.items():
        days, crops, soil = {}, [], None
        for crop, number in files.items():
            y = ref.load(data / f"test_waterlimitedproduction_wofost72_{number:02}.yaml")
            s = ref.scenario(y, "water_limited")
            for d in y["WeatherVariables"]:
                row = [round(d.get(c.upper(), 0), 5) for c in COLUMNS]
                assert days.setdefault(str(d["DAY"]), row) == row
            soil = s["soil"]
            crops.append({"id": crop, "name": CROPS[crop], "params": s["crop"], "schedule": s["schedule"]})
        dates = sorted(d for d in days if d < "2011")
        n = ref.dt.date.fromisoformat
        assert (n(dates[-1]) - n(dates[0])).days == len(dates) - 1, "gap in the weather"
        places.append({"id": key, "name": name, "year": 2010, "latitude": s["latitude"], "soil": soil, "soil_name": "As measured on site",
                       "max_shift": 60, "crops": crops,
                       "weather_start": dates[0], "weather": [days[d] for d in dates]})
    return places


def write(path, value):
    path.write_text(value)
    print(path, path.stat().st_size)


def main():
    import hawaii
    root = pathlib.Path(__file__).resolve().parent.parent
    local = hawaii.places(sys.argv[2])
    places = [{**p, "columns": COLUMNS} for p in local + europe(pathlib.Path(sys.argv[1]) / "tests/test_data/wofost72")]
    write(root / "demo/seasons.json", "[\n" + ",\n".join(json.dumps(p, separators=(",", ":")) for p in places) + "\n]\n")
    example = hawaii.scenario(local[0], "sweetpotato", "2025-03-01", irrigation_mm=50)
    write(root / "examples/kahului-sweet-potato.json", json.dumps(example))


if __name__ == "__main__":
    main()
