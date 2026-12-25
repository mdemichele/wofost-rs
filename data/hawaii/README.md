# Hawaii weather, 2025

Daily weather for Kahului Airport (PHOG, Maui) and Hilo Airport (PHTO, Hawaii
Island), 1 January to 31 December 2025. Retrieved 25 December 2026.

| Column | Source |
| --- | --- |
| `tmax_f`, `tmin_f` (F), `dewpoint_max_f`, `dewpoint_min_f` (F), `rain_in` (inches, `T` = trace), `wind_kt` (mean, knots, about 10 m up) | Airport weather station, via the [Iowa Environmental Mesonet](https://mesonet.agron.iastate.edu/request/daily.phtml?network=HI_ASOS). Wind is rounded to 0.1 knot. |
| `sun_mj_m2` (MJ/m2/day) | [NASA POWER](https://power.larc.nasa.gov/) `ALLSKY_SFC_SW_DWN`, a satellite estimate |

Monthly rain totals and mean highs and lows were checked against the Mesonet's
own monthly summaries.

Limits worth knowing:

- Sunlight is an average over a grid cell of about 100 km, so it misses local
  cloud, such as over the slopes above Hilo.
- Weather changes over very short distances in Hawaii. These two stations don't
  represent upcountry, leeward or mountain sites.
- 2025 is one year, not a climate average.
