//! Own-model TDS1002 horizontal editing and exact decimal guard arithmetic.
use super::*;
use num_bigint::BigInt;
#[derive(Clone)]
pub(super) enum Check {
    View(Option<HorizontalView>),
    Main,
    Delay,
    PreserveMain,
    PreserveDelay,
    ObserveDelay,
    SameView,
    SameMode,
    ScaleActual(bool, f64),
    ScaleRead,
    ProspectiveMain(f64),
    ProspectiveDelay(f64),
    ProspectiveView(HorizontalView),
    Mode,
    PositionGuard(f64),
    PositionRead,
    ProbeRead,
    ProbeActual(u32),
    ResetEsr,
    Editing(bool),
}
fn q(m: &str, c: Check) -> Step<super::Check> {
    query(m, super::Check::Horizontal(c))
}
fn view_text(v: HorizontalView) -> &'static str {
    match v {
        HorizontalView::Main => "MAIN",
        HorizontalView::Window => "WINDOW",
        HorizontalView::Zone => "ZONE",
    }
}
fn view(b: &str) -> Result<HorizontalView> {
    match b {
        "MAIN" => Ok(HorizontalView::Main),
        "WINDOW" => Ok(HorizontalView::Window),
        "ZONE" => Ok(HorizontalView::Zone),
        _ => Err(parse()),
    }
}
fn pair(v: f64) -> Result<(BigInt, BigInt)> {
    if !v.is_finite() {
        return Err(bad());
    }
    let text = v.to_string();
    let (mantissa, exponent) = text
        .split_once(['e', 'E'])
        .map(|(m, e)| (m, e.parse::<i32>().unwrap()))
        .unwrap_or((&text, 0));
    let fractional = mantissa.split_once('.').map(|(_, f)| f.len()).unwrap_or(0) as i32;
    let digits = mantissa.replace('.', "");
    let mut numerator = digits.parse::<BigInt>().map_err(|_| parse())?;
    let power = fractional - exponent;
    let denominator = if power >= 0 {
        BigInt::from(10u8).pow(power as u32)
    } else {
        numerator *= BigInt::from(10u8).pow((-power) as u32);
        BigInt::from(1u8)
    };
    Ok((numerator, denominator))
}
pub(super) fn cmp_product(a: f64, b: f64, c: f64, d: f64) -> Result<bool> {
    let (a, ad) = pair(a)?;
    let (b, bd) = pair(b)?;
    let (c, cd) = pair(c)?;
    let (d, dd) = pair(d)?;
    Ok(a * b * cd * dd <= c * d * ad * bd)
}
pub(super) fn level_within(v: f64, scale: f64, position: f64) -> Result<bool> {
    let (v, vd) = pair(v)?;
    let (s, sd) = pair(scale)?;
    let (p, pd) = pair(position)?;
    let x = v * &pd * &sd + p * &s * &vd;
    let bound = BigInt::from(8) * s * vd * pd;
    Ok(x >= -&bound && x <= bound)
}
fn canonical(path: &str) -> String {
    path.trim_start_matches(':')
        .trim_end_matches('?')
        .to_ascii_uppercase()
        .split(':')
        .map(|part| match part {
            "MAI" => "MAIN",
            "HORIZONTAL" => "HOR",
            "DELAY" => "DEL",
            "SCALE" => "SCA",
            "POSITION" => "POS",
            "TRIGGER" => "TRIG",
            "SOURCE" => "SOU",
            "COUPLING" => "COUP",
            "ACQUIRE" => "ACQ",
            "NUMACQUIRE" | "NUMAC" => "NUMACQ",
            "NUMAV" => "NUMAVG",
            "STATE" => "STATE",
            "SELECT" => "SEL",
            "DISPLAY" => "DISP",
            "FORMAT" => "FORM",
            "PROBE" => "PRO",
            "INVERT" => "INV",
            "BANDWIDTH" => "BAN",
            "STOPAFTER" => "STOPA",
            "WAVEFORMPREAMBLE" => "WFMPRE",
            "MEASUREMENT" => "MEASU",
            "IMMEDIATE" => "IMM",
            "TYPE" => "TYP",
            "UNITS" => "UNI",
            "VALUE" => "VAL",
            "HOLDOFF" => "HOLD",
            "SLOPE" => "SLO",
            "PULSE" => "PUL",
            "WIDTH" => "WID",
            "POLARITY" => "POL",
            "LEVEL" => "LEV",
            "MOD" => "MODE",
            x => x,
        })
        .collect::<Vec<_>>()
        .join(":")
}
pub(super) fn scalar(path: &str, body: &str) -> Result<String> {
    if body.len() > 256 || body.contains(['\r', '\n', ';']) {
        return Err(parse());
    }
    let mut value = body;
    if let Some((header, tail)) = body.split_once(' ') {
        if header.starts_with(':')
            || header.contains(':')
            || header.starts_with('*')
            || canonical(header) == canonical(path)
        {
            if path.starts_with('*')
                || header.contains('?')
                || header.starts_with("::")
                || canonical(header) != canonical(path)
                || tail.is_empty()
                || tail.starts_with(' ')
            {
                return Err(parse());
            }
            value = tail;
        }
    }
    let key = canonical(path);
    let normalized = match (key.as_str(), value) {
        ("HOR:VIEW", "MAI") => "MAIN",
        ("HOR:VIEW", "WIN") => "WINDOW",
        ("HOR:VIEW", "ZON") => "ZONE",
        ("ACQ:MODE", "SAM" | "SAMP") => "SAMPLE",
        ("ACQ:MODE", "PEAK") => "PEAKDETECT",
        ("ACQ:MODE", "AVE") => "AVERAGE",
        ("MEASU:IMM:TYP", "FREQ") => "FREQUENCY",
        ("MEASU:IMM:TYP", "PERI") => "PERIOD",
        ("MEASU:IMM:TYP", "PK2") => "PK2PK",
        ("MEASU:IMM:TYP", "CRM") => "CRMS",
        ("MEASU:IMM:TYP", "MINI") => "MINIMUM",
        ("MEASU:IMM:TYP", "MAXI") => "MAXIMUM",
        ("MEASU:IMM:TYP", "RIS") => "RISE",
        ("MEASU:IMM:TYP", "PWI") => "PWIDTH",
        ("MEASU:IMM:TYP", "NWI") => "NWIDTH",
        ("TRIG:MAIN:MODE", "NORM") => "NORMAL",

        ("TRIG:MAIN:TYP", "PUL") => "PULSE",
        ("TRIG:MAIN:TYP", "VID") => "VIDEO",
        ("TRIG:MAIN:PUL:WID:POL", "POSITIV") => "POSITIVE",
        ("TRIG:MAIN:PUL:WID:POL", "NEGA") => "NEGATIVE",
        ("TRIG:MAIN:PUL:WID:WHEN", "EQ") => "EQUAL",
        ("TRIG:MAIN:PUL:WID:WHEN", "NOTEQ") => "NOTEQUAL",
        ("TRIG:MAIN:PUL:WID:WHEN", "IN") => "INSIDE",
        ("TRIG:MAIN:PUL:WID:WHEN", "OUT") => "OUTSIDE",
        ("ACQ:STOPA", "SEQ") => "SEQUENCE",
        ("ACQ:STOPA", "RUNST") => "RUNSTOP",
        _ => value,
    };
    Ok(normalized.into())
}
pub(super) fn valid_position(value: f64, scale: f64) -> Result<()> {
    let maximum = if scale <= 1e-8 {
        0.02
    } else if scale <= 1e-4 {
        0.05
    } else {
        50.0
    };
    if !value.is_finite() || !cmp_product(-value, 1.0, 4.0, scale)? || value > maximum {
        Err(bad())
    } else {
        Ok(())
    }
}

impl Core {
    fn geometry(&self) -> Vec<Step<super::Check>> {
        vec![
            q(":HOR:VIEW?", Check::View(None)),
            q(":HOR:MAIN:SCA?", Check::Main),
            q(":HOR:DEL:SCA?", Check::Delay),
        ]
    }
    pub(super) fn horizontal(&self, r: &CatalogRequest) -> Result<Option<Vec<Step<super::Check>>>> {
        use CatalogRequest::*;
        let actions = match r {
            Reset => {
                return Ok(Some(vec![
                    write("*RST"),
                    query("*OPC?", super::Check::Opc),
                    q("*ESR?", Check::ResetEsr),
                ]))
            }
            OscilloscopeReadProbeFactor { channel } => {
                self.probe(*channel)?;
                vec![q(&format!(":CH{channel}:PRO?"), Check::ProbeRead)]
            }
            OscilloscopeSetProbeFactor { channel, factor } => {
                if *factor != self.probe(*channel)? {
                    return Err(bad());
                }
                vec![
                    write(&format!(":CH{channel}:PRO {factor}")),
                    q(&format!(":CH{channel}:PRO?"), Check::ProbeActual(*factor)),
                ]
            }
            OscilloscopeReadTimebaseScale => vec![q(":HOR:MAIN:SCA?", Check::ScaleRead)],
            OscilloscopeReadDelayedTimebaseScale => vec![q(":HOR:DEL:SCA?", Check::ScaleRead)],
            OscilloscopeSetTimebaseScale { seconds_per_div } => {
                if !TIMEBASES.contains(seconds_per_div) {
                    return Err(bad());
                }
                let mut s = self.geometry();
                s.extend([
                    q(":ACQ:MODE?", Check::ProspectiveMain(*seconds_per_div)),
                    write(&format!(":HOR:MAIN:SCA {}", real12(*seconds_per_div))),
                    q(
                        ":HOR:MAIN:SCA?",
                        Check::ScaleActual(false, *seconds_per_div),
                    ),
                    q(":HOR:DEL:SCA?", Check::ObserveDelay),
                    q(":ACQ:MODE?", Check::SameMode),
                    q(":HOR:VIEW?", Check::SameView),
                ]);
                s
            }
            OscilloscopeSetDelayedTimebaseScale { seconds_per_div } => {
                if !TIMEBASES.contains(seconds_per_div) {
                    return Err(bad());
                }
                let mut s = self.geometry();
                s.extend([
                    q(":ACQ:MODE?", Check::ProspectiveDelay(*seconds_per_div)),
                    write(&format!(":HOR:DEL:SCA {}", real12(*seconds_per_div))),
                    q(":HOR:DEL:SCA?", Check::ScaleActual(true, *seconds_per_div)),
                    q(":HOR:MAIN:SCA?", Check::PreserveMain),
                    q(":ACQ:MODE?", Check::SameMode),
                    q(":HOR:VIEW?", Check::SameView),
                ]);
                s
            }
            OscilloscopeSetHorizontalView { view } => {
                let mut s = self.geometry();
                s.extend([
                    q(":ACQ:MODE?", Check::ProspectiveView(*view)),
                    write(&format!(":HOR:VIEW {}", view_text(*view))),
                    q(":HOR:VIEW?", Check::View(Some(*view))),
                    q(":HOR:MAIN:SCA?", Check::PreserveMain),
                    q(":HOR:DEL:SCA?", Check::PreserveDelay),
                    q(":ACQ:MODE?", Check::SameMode),
                ]);
                s
            }
            OscilloscopeSetAcquisitionMode { mode } => {
                let mut s = self.geometry();
                if *mode == AcquisitionMode::PeakDetect {
                    s.push(q(":ACQ:MODE?", Check::Mode));
                }
                s.extend([
                    write(&format!(
                        ":ACQ:MODE {}",
                        match mode {
                            AcquisitionMode::Sample => "SAMPLE",
                            AcquisitionMode::PeakDetect => "PEAKDETECT",
                            AcquisitionMode::Average => "AVERAGE",
                        }
                    )),
                    query(
                        ":ACQ:MODE?",
                        super::Check::Extra(acquisition::Check::Mode(*mode)),
                    ),
                ]);
                s
            }
            OscilloscopeSetHorizontalPosition { .. } | OscilloscopeReadHorizontalPosition => {
                let mut s = self.geometry();
                let setting = matches!(r, OscilloscopeSetHorizontalPosition { .. });
                let value = if let OscilloscopeSetHorizontalPosition { seconds } = r {
                    *seconds
                } else {
                    0.0
                };
                if setting {
                    s.push(q(":TRIG:MAIN:MODE?", Check::PositionGuard(value)));
                    let wire = real12(value);
                    for (delay, target) in [(false, "MAIN"), (true, "DEL")] {
                        s.push(Step::When {
                            condition: super::Check::Horizontal(Check::Editing(delay)),
                            step: Box::new(write(&format!(":HOR:{target}:POS {wire}"))),
                        });
                    }
                }
                for (delay, target) in [(false, "MAIN"), (true, "DEL")] {
                    s.push(Step::When {
                        condition: super::Check::Horizontal(Check::Editing(delay)),
                        step: Box::new(q(&format!(":HOR:{target}:POS?"), Check::PositionRead)),
                    });
                }
                if setting {
                    s.extend([
                        q(":HOR:VIEW?", Check::SameView),
                        q(":HOR:MAIN:SCA?", Check::PreserveMain),
                        q(":HOR:DEL:SCA?", Check::PreserveDelay),
                    ]);
                }
                s
            }
            _ => return Ok(None),
        };
        Ok(Some(acquisition::checked(actions, true)))
    }
    pub(super) fn horizontal_condition(&self, c: &Check) -> Result<bool> {
        let s = self.state.lock().unwrap();
        let view = s.view.ok_or_else(parse)?;
        match c {
            Check::Editing(delay) => Ok((view != HorizontalView::Main) == *delay),
            _ => Err(parse()),
        }
    }
    pub(super) fn decode_horizontal(&self, c: Check, b: &str) -> Result<Option<CatalogReply>> {
        let mut s = self.state.lock().unwrap();
        let quantity = |value| {
            Some(CatalogReply::Quantity(Quantity {
                value,
                unit: Unit::Second,
                status: MeasurementStatus::Valid,
            }))
        };
        match c {
            Check::View(expected) => {
                let v = view(b)?;
                if expected.is_some_and(|e| e != v) {
                    return Err(device());
                }
                s.view = Some(v);
            }
            Check::SameView => {
                if Some(view(b)?) != s.view {
                    return Err(device());
                }
            }
            Check::SameMode => {
                if Some(acquisition::mode(b)?) != s.mode_before {
                    return Err(device());
                }
            }
            Check::PreserveMain => {
                if nr3(b, false)? != s.main {
                    return Err(device());
                }
            }
            Check::PreserveDelay => {
                if nr3(b, false)? != s.delay {
                    return Err(device());
                }
            }
            Check::ObserveDelay => {
                let value = nr3(b, false)?;
                if !TIMEBASES.contains(&value) {
                    return Err(device());
                }
                if (s.delayed_owned || s.view != Some(HorizontalView::Main)) && value != s.delay {
                    return Err(device());
                }
                s.delay = value;
            }
            Check::Main | Check::Delay | Check::ScaleRead | Check::ScaleActual(..) => {
                let t = nr3(b, false)?;
                if !TIMEBASES.contains(&t) {
                    return Err(device());
                }
                match c {
                    Check::Main => s.main = t,
                    Check::Delay => s.delay = t,
                    Check::ScaleRead => return Ok(quantity(t)),
                    Check::ScaleActual(delay, target) => {
                        if t != target {
                            return Err(device());
                        }
                        if delay {
                            s.delay = t;
                            return Ok(quantity(t));
                        } else {
                            s.main = t;
                        }
                    }
                    _ => unreachable!(),
                }
            }
            Check::ProspectiveMain(_) | Check::ProspectiveDelay(_) | Check::ProspectiveView(_) => {
                let mode = acquisition::mode(b)?;
                s.mode_before = Some(mode);
                let peak = mode == AcquisitionMode::PeakDetect;
                let v = s.view.ok_or_else(parse)?;
                let (main, delay, new_view) = match c {
                    Check::ProspectiveMain(t) => {
                        if (v != HorizontalView::Main || s.delayed_owned) && t < s.delay {
                            return Err(bad());
                        }
                        (t, s.delay, v)
                    }
                    Check::ProspectiveDelay(t) => {
                        if t > s.main {
                            return Err(bad());
                        }
                        (s.main, t, v)
                    }
                    Check::ProspectiveView(v) => (s.main, s.delay, v),
                    _ => unreachable!(),
                };
                if new_view == HorizontalView::Window && delay > main
                    || peak
                        && (if new_view == HorizontalView::Window {
                            delay
                        } else {
                            main
                        }) < 5e-6
                {
                    return Err(bad());
                }
            }
            Check::Mode => {
                if (if s.view == Some(HorizontalView::Window) {
                    s.delay
                } else {
                    s.main
                }) < 5e-6
                {
                    return Err(bad());
                }
            }
            Check::PositionGuard(value) => {
                let scale = if s.view == Some(HorizontalView::Main) {
                    s.main
                } else {
                    s.delay
                };
                if !["NORMAL", "AUTO"].contains(&b) {
                    return Err(parse());
                }
                let acquiring = if s.view == Some(HorizontalView::Window) {
                    s.delay
                } else {
                    s.main
                };
                if b == "AUTO" && acquiring >= 0.1 {
                    return Err(bad());
                }
                let max = if scale <= 1e-8 {
                    0.02
                } else if scale <= 1e-4 {
                    0.05
                } else {
                    50.0
                };
                if !cmp_product(-value, 1.0, 4.0, scale)? || value > max {
                    return Err(bad());
                }
            }
            Check::PositionRead => {
                let value = nr3(b, false)?;
                valid_position(
                    value,
                    if s.view == Some(HorizontalView::Main) {
                        s.main
                    } else {
                        s.delay
                    },
                )
                .map_err(|_| device())?;
                return Ok(quantity(value));
            }
            Check::ProbeRead | Check::ProbeActual(_) => {
                let p = integer(b, 1000)?;
                if ![1, 10, 100, 1000].contains(&p) {
                    return Err(parse());
                }
                if let Check::ProbeActual(expected) = c {
                    if p != expected {
                        return Err(device());
                    }
                } else {
                    return Ok(Some(CatalogReply::Count(p)));
                }
            }
            Check::ResetEsr => {
                if integer(b, 255)? & 0x3c != 0 {
                    return Err(device());
                }
            }
            Check::Editing(_) => return Err(parse()),
        }
        Ok(None)
    }
}
