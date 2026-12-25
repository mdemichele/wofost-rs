"""Check wofost-rs against PCSE, value by value.

    pip install pcse
    git clone https://github.com/ajwdewit/pcse
    cargo build --release
    python tools/compare.py path/to/pcse                    # the 88 reference seasons
    python tools/compare.py path/to/pcse --random 1000      # plus randomised seasons
    python tools/compare.py path/to/pcse --write-fixtures   # refresh tests/data/seasons.json
"""
import argparse, collections, copy, datetime as dt, json, logging, pathlib, random
import subprocess, sys, tempfile, warnings
import pcse_reference as ref

ROOT = pathlib.Path(__file__).resolve().parent.parent
BINARY = ROOT / "target/release/wofost"


def run_rust(scenario):
    with tempfile.NamedTemporaryFile("w", suffix=".json") as f:
        json.dump(scenario, f)
        f.flush()
        p = subprocess.run([BINARY, f.name, "--json"], capture_output=True, text=True)
    return json.loads(p.stdout) if p.returncode == 0 else p.stderr.strip()


def differences(expected, got):
    """Yield (relative error, description) for every value that is not identical."""
    def check(where, a, b):
        if a == b:
            return
        if isinstance(a, (int, float)) and isinstance(b, (int, float)):
            yield abs(a - b) / max(abs(a), 1e-6), f"{where}: {a!r} != {b!r}"
        else:
            yield float("inf"), f"{where}: {a!r} != {b!r}"

    yield from check("season length", len(expected["daily"]), len(got["daily"]))
    for row, day in zip(expected["daily"], got["daily"]):
        yield from check("date", row[0], day["day"])
        for name, value in zip(ref.DAILY, row[1:]):
            yield from check(f"{row[0]} {name}", value, day[name.lower()])
    yield from check("has summary", expected["summary"] is None, got["summary"] is None)
    if expected["summary"] and got["summary"]:
        for name in ref.SUMMARY:
            yield from check(f"summary {name}", expected["summary"][name], got["summary"][name.lower()])
    for name, value in expected["terminal"].items():
        if value is not None:
            yield from check(f"total {name}", value, got["terminal"][name.lower()])


def published_problems(y, got):
    """Compare with the results stored in PCSE's test files, at their tolerances."""
    if len(y["ModelResults"]) != len(got["daily"]):
        return 1
    return sum(
        abs(row[name] - day[name.lower()]) >= tol
        for row, day in zip(y["ModelResults"], got["daily"])
        for name, tol in y["Precision"].items()
        if name.lower() in day and row[name] is not None and day[name.lower()] is not None)


def randomise(rng, base):
    """Vary parameters, soil, dates, rain and irrigation of a water-limited season."""
    s = copy.deepcopy(rng.choice(base))
    crop, soil, sch = s["crop"], s["soil"], s["schedule"]
    s["mode"] = rng.choice(["potential"] + ["water_limited"] * 4)
    fixed = ("IDSL", "IAIRDU", "IOX", "DLO", "DLC", "DVSI", "DVSEND")
    for k, v in crop.items():
        if isinstance(v, (int, float)) and k not in fixed and rng.random() < .5:
            crop[k] = v * rng.uniform(.7, 1.35)
    if rng.random() < .3:
        crop.update(IDSL=1, DLC=rng.uniform(6, 10), DLO=rng.uniform(12, 17))
    if crop["IDSL"] == 2 and rng.random() < .5:
        crop["VERNDVS"] = rng.uniform(.05, .6)
    crop.update(IOX=rng.choice([0, 1]), IAIRDU=rng.choice([0, 0, 1]))
    if rng.random() < .4:
        crop.update(CO2=rng.uniform(300, 800), CO2TRATB=[40., 0., 360., 1., 720., .9, 1000., .9])
    ssmax = rng.choice([0, rng.uniform(0, 5)])
    soil.update(IFUNRN=rng.choice([0, 1]), NOTINF=rng.choice([0, rng.random()]), SSMAX=ssmax,
                SSI=rng.choice([0, rng.uniform(0, ssmax)]), WAV=rng.uniform(0, 40),
                SMLIM=rng.uniform(soil["SMW"], soil["SM0"]), SOPE=rng.uniform(.1, 20),
                KSUB=rng.uniform(.05, 20), RDMSOL=rng.uniform(15, 180))
    wetness = rng.choice([1, 1, 2.5, .3])
    for d in s["weather"]:
        d["rain"] *= wetness
    if rng.random() < .2:
        s["latitude"] = -s["latitude"]
    day, date = dt.timedelta(days=1), dt.date.fromisoformat
    last = date(s["weather_start"]) + (len(s["weather"]) - 1) * day
    start = date(sch["crop_start"]) + rng.choice([0, 0, rng.randint(0, 40)]) * day
    room = (last - start).days
    sch.update(crop_start=str(start), end_type=rng.choice(["maturity", "harvest", "earliest"]),
               start_type=rng.choice(["sowing", "emergence"]),
               max_duration=rng.randint(min(20, room), room),
               crop_end=str(start + rng.randint(min(20, room), room) * day))
    first = date(sch["simulation_start"])
    events = sorted(rng.sample(range((last - first).days + 1), rng.choice([0, 0, 3, 8])))
    sch["irrigation"] = [{"date": str(first + e * day), "amount": rng.uniform(0, 8),
                          "efficiency": rng.uniform(.4, 1)} for e in events]
    return s


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("pcse", type=pathlib.Path)
    ap.add_argument("--random", type=int, default=0, metavar="N")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--write-fixtures", action="store_true")
    args = ap.parse_args()
    logging.disable(logging.CRITICAL)
    warnings.filterwarnings("ignore")

    data = args.pcse / "tests/test_data/wofost72"
    cases, published = [], 0
    for kind, mode in (("potential", "potential"), ("waterlimited", "water_limited")):
        for path in sorted(data.glob(f"test_{kind}production_*.yaml")):
            y = ref.load(path)
            cases.append((path.stem, ref.scenario(y, mode), y))
    if not cases:
        sys.exit(f"no WOFOST 7.2 test files under {data}")
    rng = random.Random(args.seed)
    base = [s for _, s, _ in cases if s["mode"] == "water_limited"]
    extra = max(args.random, 24 if args.write_fixtures else 0)
    cases += [(f"random_{args.seed}_{i}", randomise(rng, base), None) for i in range(extra)]

    tally, fixtures = collections.Counter(), []
    for name, scenario, y in cases:
        try:
            expected = ref.run_pcse(scenario)
        except Exception as e:
            expected = f"{type(e).__name__}: {e}"
        got = run_rust(scenario)
        if isinstance(expected, str) or isinstance(got, str):
            both = isinstance(expected, str) and isinstance(got, str)
            tally["rejected by both" if both else "FAILED"] += 1
            if not both:
                print(name, "| PCSE:", str(expected)[:200], "| Rust:", str(got)[:200])
            continue
        worst = max(differences(expected, got), default=(0, ""))
        if y:
            published += published_problems(y, got)
        tally["identical" if worst[0] == 0 else "within 1e-12" if worst[0] < 1e-12 else "FAILED"] += 1
        if worst[0] >= 1e-12:
            print(name, worst)
        if len(fixtures) < 112:
            rows = expected["daily"]
            keep = [r for i, r in enumerate(rows) if i % 10 == 0 or i == len(rows) - 1]
            fixtures.append({"name": name, "scenario": scenario, "days": len(rows), "daily": keep,
                             "summary": expected["summary"], "terminal": expected["terminal"]})
    print(f"{sum(tally.values())} seasons:", dict(tally))
    print("published PCSE values outside their tolerance:", published)
    if args.write_fixtures:
        out = ROOT / "tests/data/seasons.json"
        out.write_text("[\n" + ",\n".join(json.dumps(f, separators=(",", ":")) for f in fixtures) + "\n]\n")
        print("wrote", out)
    sys.exit(1 if tally["FAILED"] or published else 0)


if __name__ == "__main__":
    main()
