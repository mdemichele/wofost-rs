# wofost-rs

A Rust port of the WOFOST 7.2 crop growth model. It simulates a crop day by day
from weather, soil and crop parameters, and predicts growth, water use and yield.

It is a translation of the Python version in
[PCSE](https://github.com/ajwdewit/pcse), by Allard de Wit and colleagues at
Wageningen Environmental Research. This is an independent project, not
affiliated with or endorsed by them.

## Does it give the same answers?

Yes, for the parts it covers. Compared with PCSE 6.1.1 on Linux:

| Check | Result |
| --- | --- |
| PCSE's 88 WOFOST 7.2 reference seasons, every day and variable listed below | identical |
| 2,000 randomised seasons | 1,993 identical, 7 differ in the last digit |
| WebAssembly build, 112 seasons | end-of-season leaf area, biomass and yield within 1e-14 |

Repeat it with `tools/compare.py`; CI runs it too. The variables are DVS, LAI,
TAGP, TWSO, TWLV, TWST, TWRT, TRA, RD, SM, W, WLOW and EVS, plus season
summaries and water totals.

## How fast is it?

One 260-day potato season takes about 0.19 ms, against 184 ms in PCSE on the
same machine: roughly 950 times faster. 10,000 seasons take about 2 seconds on
one core.

## Use it

```sh
cargo run --release -- examples/potato.json          # season summary
cargo run --release -- examples/potato.json --csv    # daily values
cargo run --release -- examples/kahului-sweet-potato.json
cargo run --release --example ensemble               # 10,000 seasons
```

As a library:

```rust
let scenario: wofost::Scenario = serde_json::from_str(&text)?;
let result = scenario.run()?;
```

For many runs, build one `WeatherSeries` and pass it to `simulate` each time.
[examples/potato.json](examples/potato.json) shows the input format. Parameter
names are the usual WOFOST ones. Watch the units: rain, irrigation and
evaporation are in **cm**, radiation in J/m2/day, and yields come out as kg of
**dry** matter per hectare. If you have humidity and wind instead of evaporation
rates, `WeatherDay::from_observations` works them out.

## Browser demo

A crop planner that runs the model in the browser: pick a place, crop, planting
month and watering, compare crops by month, or browse the weather. Harvests are
best-case and shown at typical harvest moisture.

```sh
cd demo && ./make-wasm-js.sh && python3 -m http.server
```

The script is only needed after changing the model.

## Hawaii data

[data/hawaii](data/hawaii) has daily 2025 weather for Kahului and Hilo, checked
against published monthly summaries. The demo and the Kahului example pair it
with WOFOST's tropical settings for sweet potato, corn and peanut.

Those settings are general ones from 1988, and the soil is a typical loam rather
than a measured one. Use the results to compare options, such as irrigation or
planting dates. They have not been checked against real Hawaii harvests.

`tools/make_demo_data.py` rebuilds these files.

## What is covered

- Potential and water-limited production, with PCSE's classic water balance for
  freely draining soil
- Day length and vernalisation, waterlogging, runoff, surface storage
- Irrigation on set dates, and the CO2 effect on transpiration

Not covered: nitrogen and other nutrients, WOFOST 7.3 and 8.1, the multi-layer
soil, frost damage, crop rotations in one run, state-triggered events, and
changing model state mid-run.

One difference: some nonsensical inputs that PCSE accepts are rejected with an
error here.

WOFOST leaves out pests, diseases and weeds, and parameters need calibrating for
your variety and site. Don't use the output on its own to make farm decisions.

## Licence

[EUPL-1.2](LICENSE). PCSE is copyright Wageningen Environmental Research and
licensed under the EUPL, version 1.1 or later. This is a modified version of its
WOFOST 7.2 code, translated to Rust in December 2026 from commit
`ecd5648803fd23e6d81bb0bfa9e2abef3f212c4f`. The files in `tests/data`,
`examples` and `demo/seasons.json` are derived from PCSE's test data. The
tropical crop settings come from
[WOFOST_crop_parameters](https://github.com/ajwdewit/WOFOST_crop_parameters)
(EUPL-1.2, commit `fc6eda4`), originally collected by H.D.J. van Heemst.
