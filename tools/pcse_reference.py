"""Shared helpers: turn PCSE test files into scenarios and run them in PCSE."""
import datetime as dt
import yaml
from pcse.base import ParameterProvider
from pcse.base.weather import WeatherDataProvider, WeatherDataContainer
from pcse.models import Wofost72_PP, Wofost72_WLP_CWB

try:
    Loader = yaml.CSafeLoader
except AttributeError:
    Loader = yaml.SafeLoader

DAILY = ["DVS", "LAI", "TAGP", "TWSO", "TWLV", "TWST", "TWRT", "TRA", "RD", "SM", "W", "WLOW", "EVS"]
SUMMARY = ["DVS", "LAIMAX", "TAGP", "TWSO", "TWLV", "TWST", "TWRT", "CTRAT", "CEVST", "GASST",
           "MREST", "HI", "RD", "DOS", "DOE", "DOA", "DOM", "DOH", "DOV"]
TERMINAL = ["WTRAT", "EVST", "EVWT", "TSR", "RAINT", "TOTINF", "TOTIRR", "PERCT", "LOSST"]
SOIL = ["SMFCF", "SM0", "SMW", "CRAIRC", "SOPE", "KSUB", "RDMSOL", "IFUNRN", "SSMAX", "SSI",
        "WAV", "NOTINF", "SMLIM"]
CROP = """TSUMEM TBASEM TEFFMX TSUM1 TSUM2 IDSL DLO DLC DVSI DVSEND DTSMTB VERNRTB VERNSAT
VERNBASE VERNDVS AMAXTB EFFTB KDIFTB TMPFTB TMNFTB CVL CVO CVR CVS Q10 RML RMO RMR RMS RFSETB
FRTB FLTB FSTB FOTB TDWI RGRLAI SLATB SPA SSATB SPAN TBASE PERDL RDRRTB RDRSTB CFET DEPNR IAIRDU
IOX CO2TRATB CO2 RDI RRI RDMCR""".split()
WEATHER = ["TMIN", "TMAX", "TEMP", "IRRAD", "RAIN", "E0", "ES0", "ET0"]


def load(path):
    with open(path) as f:
        return yaml.load(f, Loader)


def scenario(y, mode):
    """Build the JSON scenario wofost-rs reads from a parsed PCSE test file."""
    (start, campaign), = y["AgroManagement"][0].items()
    cal = campaign["CropCalendar"]
    params = y["ModelParameters"]
    days = sorted(y["WeatherVariables"], key=lambda d: d["DAY"])
    for a, b in zip(days, days[1:]):
        assert b["DAY"] - a["DAY"] == dt.timedelta(days=1)
    crop = {k: params[k] for k in CROP if params.get(k) not in (None, [])}
    if crop["IDSL"] < 2:
        for k in ("VERNRTB", "VERNSAT", "VERNBASE", "VERNDVS"):
            crop.pop(k, None)
    return {
        "mode": mode,
        "crop": crop,
        "soil": {k: params[k] for k in SOIL if k in params},
        "schedule": {
            "simulation_start": str(start),
            "crop_start": str(cal["crop_start_date"]),
            "start_type": cal["crop_start_type"],
            "crop_end": str(cal["crop_end_date"]) if cal.get("crop_end_date") else None,
            "end_type": cal["crop_end_type"],
            "max_duration": cal["max_duration"],
            "irrigation": [],
        },
        "latitude": days[0]["LAT"],
        "weather_start": str(days[0]["DAY"]),
        "weather": [{k.lower(): d[k] for k in WEATHER if k in d} for d in days],
    }


class Weather(WeatherDataProvider):
    def __init__(self, s):
        super().__init__()
        day = dt.date.fromisoformat(s["weather_start"])
        for d in s["weather"]:
            c = WeatherDataContainer(LAT=s["latitude"], LON=0., ELEV=0., DAY=day, VAP=10., WIND=2.,
                                     **{k.upper(): v for k, v in d.items()})
            self._store_WeatherDataContainer(c, day)
            day += dt.timedelta(days=1)


def run_pcse(s):
    """Run a scenario in PCSE. Returns daily rows, season summary and totals."""
    sch, date = s["schedule"], dt.date.fromisoformat
    events = [{date(i["date"]): {"amount": i["amount"], "efficiency": i["efficiency"]}}
              for i in sch["irrigation"]]
    agro = [{date(sch["simulation_start"]): {
        "CropCalendar": {
            "crop_name": "c", "variety_name": "v",
            "crop_start_date": date(sch["crop_start"]), "crop_start_type": sch["start_type"],
            "crop_end_date": date(sch["crop_end"]) if sch["crop_end"] else None,
            "crop_end_type": sch["end_type"], "max_duration": sch["max_duration"]},
        "TimedEvents": [{"event_signal": "irrigate", "name": "i", "comment": "",
                         "events_table": events}] if events else None,
        "StateEvents": None}}]
    params = ParameterProvider(cropdata=dict(s["crop"]), soildata=dict(s["soil"]), sitedata={})
    model = Wofost72_PP if s["mode"] == "potential" else Wofost72_WLP_CWB
    m = model(params, Weather(s), agro, output_vars=DAILY, summary_vars=SUMMARY,
              terminal_vars=TERMINAL)
    m.run_till_terminate()
    clean = lambda v: str(v) if isinstance(v, dt.date) else v
    summ = m.get_summary_output()
    return {
        "daily": [[str(r["day"])] + [clean(r[k]) for k in DAILY] for r in m.get_output()],
        "summary": {k: clean(v) for k, v in summ[0].items()} if summ else None,
        "terminal": dict(m.get_terminal_output()),
    }
