use super::*;
use std::collections::BTreeMap;
#[derive(Clone)]
pub(super) struct Epoch {
    mode: AcquisitionMode,
    average: u32,
    visible: u32,
    timebase: f64,
    view: Option<HorizontalView>,
    geometry: BTreeMap<&'static str, f64>,
}
impl Default for Epoch {
    fn default() -> Self {
        Self {
            mode: AcquisitionMode::Sample,
            average: 0,
            visible: 0,
            timebase: 0.0,
            view: None,
            geometry: BTreeMap::new(),
        }
    }
}
impl Epoch {
    fn count(&self) -> u32 {
        if self.mode == AcquisitionMode::Average {
            self.average
        } else {
            1
        }
    }
}
#[derive(Default)]
pub(super) struct State {
    draft: Option<Epoch>,
    pub(super) pending: Option<Epoch>,
    completed: Option<Epoch>,
    frame: BTreeMap<&'static str, f64>,
    scale: [f64; 2],
    position: [f64; 2],
    inverted: [bool; 2],
    source: Option<u32>,
    pub(super) view: Option<HorizontalView>,
    pub(super) main: f64,
    pub(super) delay: f64,
    pub(super) delayed_owned: bool,
    pub(super) mode_before: Option<AcquisitionMode>,
}
#[derive(Clone)]
pub(super) enum Check {
    Geometry(&'static str, bool),
    Visible(u32),
    DraftMode,
    DraftAverage,
    DraftVisible(u32),
    Integer(u32, u32),
    Mode(AcquisitionMode),
    PeakTime,
    ModeForTime(f64),
    PositionScale(u32, u32, f64),
    PositionResult(u32, f64),
    PositionValue(u32),
    SelectSource,
    WhenSource(u32),
    ValidateLevel(f64),
    AdmitLevel(f64),
    ReadLevel(f64),
    Holdoff(Option<f64>),
    SourceCoupling(TriggerCoupling),
    Scale(u32),
    Position(u32),
    Invert(u32),
    Frame(&'static str, bool),
    Quoted(&'static str),
    Curve(bool),
}
fn q(message: &str, check: Check) -> Step<super::Check> {
    query(message, super::Check::Extra(check))
}
pub(super) fn checked(actions: Vec<Step<super::Check>>, headers: bool) -> Vec<Step<super::Check>> {
    let mut result = vec![
        query(":DESE?", super::Check::Mask),
        query("*ESR?", super::Check::Esr),
    ];
    let mut normalized = !headers;
    for action in actions {
        let changes = match &action {
            Step::Write(_) | Step::MutatingQuery(..) => true,
            Step::When { step, .. } => {
                matches!(step.as_ref(), Step::Write(_) | Step::MutatingQuery(..))
            }
            _ => false,
        };
        if changes && !normalized {
            result.extend([write(":HEAD OFF"), write(":VERB ON")]);
            normalized = true;
        }
        result.push(action);
    }
    result.push(query("*ESR?", super::Check::Esr));
    result
}
fn exact_real12(value: f64) -> Result<String> {
    let text = super::real12(value);
    if text.parse::<f64>().ok() != Some(value) {
        return Err(error(
            ErrorKind::InvalidArgument,
            "Exact setting exceeds SDK 12-significant-digit wire precision",
        ));
    }
    Ok(text)
}
pub(super) fn mode(body: &str) -> Result<AcquisitionMode> {
    match body {
        "SAMPLE" => Ok(AcquisitionMode::Sample),
        "PEAKDETECT" => Ok(AcquisitionMode::PeakDetect),
        "AVERAGE" => Ok(AcquisitionMode::Average),
        _ => Err(parse()),
    }
}
fn mode_token(mode: AcquisitionMode) -> &'static str {
    match mode {
        AcquisitionMode::Sample => "SAMPLE",
        AcquisitionMode::PeakDetect => "PEAKDETECT",
        AcquisitionMode::Average => "AVERAGE",
    }
}
fn actual_scale(body: &str, probe: u32) -> Result<f64> {
    let scale = nr3(body, false)?;
    if !horizontal::cmp_product(0.002, f64::from(probe), scale, 1.0)?
        || !horizontal::cmp_product(scale, 1.0, 5.0, f64::from(probe))?
    {
        return Err(device());
    }
    Ok(scale)
}
fn position(divisions: f64, scale: f64, probe: u32) -> Result<()> {
    let limit = if horizontal::cmp_product(scale, 1.0, 0.2, f64::from(probe))? {
        2.0
    } else {
        50.0
    };
    if !divisions.is_finite()
        || !horizontal::cmp_product(divisions.abs(), scale, limit, f64::from(probe))?
    {
        return Err(bad());
    }
    Ok(())
}
impl Core {
    pub(super) fn begin_extended(&mut self, request: &CatalogRequest) {
        if !matches!(
            request,
            CatalogRequest::OscilloscopeWaitSingle
                | CatalogRequest::OscilloscopeCaptureWaveform { .. }
                | CatalogRequest::OscilloscopeReadTimebaseScale
                | CatalogRequest::OscilloscopeReadChannelPosition { .. }
                | CatalogRequest::OscilloscopeReadTriggerHoldoff
                | CatalogRequest::OscilloscopeReadDelayedTimebaseScale
                | CatalogRequest::OscilloscopeReadHorizontalPosition
                | CatalogRequest::OscilloscopeReadProbeFactor { .. }
        ) {
            let state = self.state.get_mut().unwrap();
            state.pending = None;
            state.completed = None;
        }
    }
    pub(super) fn commit_extended(&mut self, request: &CatalogRequest) {
        let state = self.state.get_mut().unwrap();
        match request {
            CatalogRequest::OscilloscopeSingle => {
                let view = state.view;
                state.pending = state.draft.take().map(|mut e| {
                    e.view = view;
                    e
                });
            }
            CatalogRequest::OscilloscopeWaitSingle => state.completed = state.pending.take(),
            _ => {}
        }
    }
    fn start_single(&self) -> Vec<Step<super::Check>> {
        self.state.lock().unwrap().draft = Some(Epoch::default());
        checked(
            vec![
                query(
                    ":HOR:VIEW?",
                    super::Check::Horizontal(horizontal::Check::View(None)),
                ),
                query(":DISP:FORM?", token("YT", &["YT", "XY"])),
                query(
                    ":TRIG:MAIN:TYPE?",
                    token("EDGE", &["EDGE", "PULSE", "VIDEO"]),
                ),
                query(":TRIG:MAIN:MODE?", token("NORMAL", &["NORMAL", "AUTO"])),
                q(":HOR:MAIN:SCA?", Check::Geometry("MAIN:SCA", true)),
                q(":HOR:DEL:SCA?", Check::Geometry("DEL:SCA", true)),
                q(":HOR:MAIN:POS?", Check::Geometry("MAIN:POS", true)),
                q(":HOR:DEL:POS?", Check::Geometry("DEL:POS", true)),
                q(":ACQ:MODE?", Check::DraftMode),
                q(":ACQ:NUMAVG?", Check::DraftAverage),
                q(":SEL:CH1?", Check::DraftVisible(1)),
                q(":SEL:CH2?", Check::DraftVisible(2)),
                Step::When {
                    condition: super::Check::Extra(Check::Visible(1)),
                    step: Box::new(query(":CH1:PRO?", super::Check::Probe(self.probes[0]))),
                },
                Step::When {
                    condition: super::Check::Extra(Check::Visible(2)),
                    step: Box::new(query(":CH2:PRO?", super::Check::Probe(self.probes[1]))),
                },
                write(":ACQ:STATE STOP"),
                write(":ACQ:STOPA SEQ"),
                query(":ACQ:STOPA?", token("SEQUENCE", &["SEQUENCE", "RUNSTOP"])),
                write(":ACQ:STATE RUN"),
            ],
            true,
        )
    }
    fn owned_geometry(&self, epoch: &Epoch, include_view: bool) -> Vec<Step<super::Check>> {
        let mut s = vec![];
        if include_view {
            s.push(query(
                ":HOR:VIEW?",
                super::Check::Horizontal(horizontal::Check::View(epoch.view)),
            ));
        }
        for key in ["MAIN:SCA", "DEL:SCA", "MAIN:POS", "DEL:POS"] {
            s.push(q(&format!(":HOR:{key}?"), Check::Geometry(key, false)));
        }
        s
    }
    fn owned_visibility(&self, epoch: &Epoch) -> Vec<Step<super::Check>> {
        let mut s = vec![];
        for ch in [1, 2] {
            s.push(q(
                &format!(":SEL:CH{ch}?"),
                Check::Integer(1, (epoch.visible >> (ch - 1)) & 1),
            ));
        }
        for ch in [1, 2] {
            if epoch.visible & (1 << (ch - 1)) != 0 {
                s.push(query(
                    &format!(":CH{ch}:PRO?"),
                    super::Check::Probe(self.probes[(ch - 1) as usize]),
                ));
            }
        }
        s
    }
    fn wait_single(&self) -> Result<Vec<Step<super::Check>>> {
        let epoch = self.state.lock().unwrap().pending.clone().ok_or_else(bad)?;
        let mut steps = vec![
            query("*OPC?", super::Check::Opc),
            q(":ACQ:STATE?", Check::Integer(1, 0)),
            query(":ACQ:STOPA?", token("SEQUENCE", &["SEQUENCE", "RUNSTOP"])),
            q(":ACQ:MODE?", Check::Mode(epoch.mode)),
            q(":ACQ:NUMACQ?", Check::Integer(2147483647, epoch.count())),
        ];
        steps.extend(self.owned_geometry(&epoch, true));
        steps.extend(self.owned_visibility(&epoch));
        Ok(checked(steps, false))
    }

    pub(super) fn extended(
        &self,
        request: &CatalogRequest,
    ) -> Result<Option<Vec<Step<super::Check>>>> {
        use CatalogRequest::*;
        if self.state.lock().unwrap().pending.is_some()
            && matches!(
                request,
                OscilloscopeReadTimebaseScale
                    | OscilloscopeReadChannelPosition { .. }
                    | OscilloscopeReadTriggerHoldoff
            )
        {
            return Err(bad());
        }
        let actions = match request {
            OscilloscopeSingle => return Ok(Some(self.start_single())),
            OscilloscopeWaitSingle => return self.wait_single().map(Some),
            OscilloscopeCaptureWaveform { channel } => return self.capture(*channel).map(Some),
            OscilloscopeAutoset { settle_seconds } => {
                if !(0.001..=60.0).contains(settle_seconds) {
                    return Err(bad());
                }
                vec![
                    write(":AUTOSET EXECUTE"),
                    Step::Settle(std::time::Duration::from_secs_f64(*settle_seconds)),
                ]
            }
            OscilloscopeSetAcquisitionMode { mode } => {
                let mut steps = vec![];
                if *mode == AcquisitionMode::PeakDetect {
                    steps.push(q(":HOR:MAIN:SCA?", Check::PeakTime));
                }
                steps.extend([
                    write(&format!(":ACQ:MODE {}", mode_token(*mode))),
                    q(":ACQ:MODE?", Check::Mode(*mode)),
                ]);
                steps
            }
            OscilloscopeSetAverageCount { count } => {
                if ![4, 16, 64, 128].contains(count) {
                    return Err(bad());
                }
                vec![
                    write(&format!(":ACQ:NUMAVG {count}")),
                    q(":ACQ:NUMAVG?", Check::Integer(128, *count)),
                ]
            }
            OscilloscopeSetTimebaseScale { seconds_per_div } => {
                if !TIMEBASES.contains(seconds_per_div) {
                    return Err(bad());
                }
                vec![
                    query(
                        ":HOR:VIEW?",
                        super::Check::Horizontal(horizontal::Check::View(None)),
                    ),
                    q(":ACQ:MODE?", Check::ModeForTime(*seconds_per_div)),
                    write(&format!(":HOR:MAIN:SCA {}", real12(*seconds_per_div))),
                ]
            }
            OscilloscopeSetChannelPosition { channel, divisions } => {
                let probe = self.probe(*channel)?;
                let wire = exact_real12(*divisions)?;
                if divisions.abs() > 1000.0 {
                    return Err(bad());
                }
                vec![
                    query(&format!(":CH{channel}:PRO?"), super::Check::Probe(probe)),
                    q(
                        &format!(":CH{channel}:SCA?"),
                        Check::PositionScale(*channel, probe, *divisions),
                    ),
                    write(&format!(":CH{channel}:POS {wire}")),
                    q(
                        &format!(":CH{channel}:POS?"),
                        Check::PositionResult(*channel, *divisions),
                    ),
                ]
            }
            OscilloscopeReadChannelPosition { channel } => {
                let probe = self.probe(*channel)?;
                vec![
                    query(&format!(":CH{channel}:PRO?"), super::Check::Probe(probe)),
                    q(&format!(":CH{channel}:SCA?"), Check::Scale(*channel)),
                    q(
                        &format!(":CH{channel}:POS?"),
                        Check::PositionValue(*channel),
                    ),
                ]
            }
            OscilloscopeSetChannelBandwidthLimit { channel, enabled } => {
                self.probe(*channel)?;
                vec![write(&format!(
                    ":CH{channel}:BAN {}",
                    if *enabled { "ON" } else { "OFF" }
                ))]
            }
            OscilloscopeSetChannelInverted { channel, inverted } => {
                self.probe(*channel)?;
                vec![write(&format!(
                    ":CH{channel}:INV {}",
                    if *inverted { "ON" } else { "OFF" }
                ))]
            }
            OscilloscopeSetTriggerMode { mode } => vec![
                write(":TRIG:MAIN:TYPE EDGE"),
                write(&format!(
                    ":TRIG:MAIN:MODE {}",
                    if *mode == TriggerMode::Normal {
                        "NORMAL"
                    } else {
                        "AUTO"
                    }
                )),
            ],
            OscilloscopeSetTriggerSource { source } => {
                let source = match source.as_str() {
                    "CH1" => "CH1",
                    "CH2" => "CH2",
                    "EXT" => "EXT",
                    "EXT5" => "EXT5",
                    "LINE" | "ACLINE" => "AC LINE",
                    _ => return Err(bad()),
                };
                vec![
                    write(":TRIG:MAIN:TYPE EDGE"),
                    write(&format!(":TRIG:MAIN:EDGE:SOU {source}")),
                ]
            }
            OscilloscopeSetTriggerSlope { slope } => {
                let slope = match slope.as_str() {
                    "POS" | "RISE" => "RISE",
                    "NEG" | "FALL" => "FALL",
                    _ => return Err(bad()),
                };
                vec![
                    write(":TRIG:MAIN:TYPE EDGE"),
                    write(&format!(":TRIG:MAIN:EDGE:SLO {slope}")),
                ]
            }
            OscilloscopeSetTriggerCoupling { coupling } => {
                let token = match coupling {
                    TriggerCoupling::Ac => "AC",
                    TriggerCoupling::Dc => "DC",
                    TriggerCoupling::HighFrequencyReject => "HFREJ",
                    TriggerCoupling::LowFrequencyReject => "LFREJ",
                    TriggerCoupling::NoiseReject => "NOISEREJ",
                };
                vec![
                    q(":TRIG:MAIN:EDGE:SOU?", Check::SourceCoupling(*coupling)),
                    write(":TRIG:MAIN:TYPE EDGE"),
                    write(&format!(":TRIG:MAIN:EDGE:COUP {token}")),
                ]
            }
            OscilloscopeSetTriggerLevel { volts } => return self.trigger_level(*volts).map(Some),
            OscilloscopeSetTriggerHoldoff { seconds } => {
                if !(500e-9..=10.0).contains(seconds) {
                    return Err(bad());
                }
                let wire = exact_real12(*seconds)?;
                vec![
                    write(&format!(":TRIG:MAIN:HOLD:VAL {wire}")),
                    q(":TRIG:MAIN:HOLD:VAL?", Check::Holdoff(Some(*seconds))),
                ]
            }
            OscilloscopeReadTriggerHoldoff => vec![q(":TRIG:MAIN:HOLD:VAL?", Check::Holdoff(None))],
            _ => return Ok(None),
        };
        Ok(Some(checked(actions, true)))
    }
    fn trigger_level(&self, volts: f64) -> Result<Vec<Step<super::Check>>> {
        if !volts.is_finite() || volts.abs() > 90000.0 {
            return Err(bad());
        }
        let wire = exact_real12(volts)?;
        self.state.lock().unwrap().source = None;
        let mut steps = vec![
            query(
                ":TRIG:MAIN:TYPE?",
                token("EDGE", &["EDGE", "PULSE", "VIDEO"]),
            ),
            q(":TRIG:MAIN:EDGE:SOU?", Check::SelectSource),
        ];
        for channel in [1, 2] {
            let probe = self.probe(channel)?;
            for step in [
                query(&format!(":CH{channel}:PRO?"), super::Check::Probe(probe)),
                q(&format!(":CH{channel}:SCA?"), Check::Scale(channel)),
                q(&format!(":CH{channel}:POS?"), Check::Position(channel)),
                q(&format!(":CH{channel}:INV?"), Check::Invert(channel)),
            ] {
                steps.push(Step::When {
                    condition: super::Check::Extra(Check::WhenSource(channel)),
                    step: Box::new(step),
                });
            }
        }
        steps.extend([
            q("*ESR?", Check::AdmitLevel(volts)),
            Step::When {
                condition: super::Check::Extra(Check::ValidateLevel(volts)),
                step: Box::new(write(&format!(":TRIG:MAIN:LEV {wire}"))),
            },
            q(":TRIG:MAIN:LEV?", Check::ReadLevel(volts)),
        ]);
        Ok(checked(steps, true))
    }
    pub(super) fn conditional(&self, c: &Check) -> Result<bool> {
        let state = self.state.lock().unwrap();
        if let Check::Visible(ch) = c {
            return Ok(state.draft.as_ref().ok_or_else(parse)?.visible & (1 << (*ch - 1)) != 0);
        }
        let source = state.source.ok_or_else(|| {
            error(
                ErrorKind::DriverContractViolation,
                "Trigger source guard uninitialized",
            )
        })?;
        match c {
            Check::WhenSource(channel) => Ok(*channel == source),
            Check::ValidateLevel(volts) => {
                match source {
                    1 | 2 => {
                        let i = (source - 1) as usize;
                        if state.inverted[i] {
                            return Err(error(
                                ErrorKind::UnsupportedOperation,
                                "inverted trigger not qualified",
                            ));
                        }
                        if !horizontal::level_within(*volts, state.scale[i], state.position[i])? {
                            return Err(bad());
                        }
                    }
                    3 if volts.abs() <= 1.6 => {}
                    4 if volts.abs() <= 8.0 => {}
                    _ => return Err(bad()),
                }
                Ok(true)
            }
            _ => Err(error(
                ErrorKind::DriverContractViolation,
                "Invalid conditional token",
            )),
        }
    }
    fn capture(&self, channel: u32) -> Result<Vec<Step<super::Check>>> {
        self.probe(channel)?;
        let epoch = self
            .state
            .lock()
            .unwrap()
            .completed
            .clone()
            .ok_or_else(bad)?;
        if epoch.visible & (1 << (channel - 1)) == 0 {
            return Err(bad());
        }
        self.state.lock().unwrap().frame.clear();
        let format = if epoch.mode == AcquisitionMode::PeakDetect {
            "ENV"
        } else {
            "Y"
        };
        let mut steps = vec![
            query(
                ":HOR:VIEW?",
                super::Check::Horizontal(horizontal::Check::View(epoch.view)),
            ),
            query(":DISP:FORM?", token("YT", &["YT", "XY"])),
            query(
                ":TRIG:MAIN:TYPE?",
                token("EDGE", &["EDGE", "PULSE", "VIDEO"]),
            ),
            query(":TRIG:MAIN:MODE?", token("NORMAL", &["NORMAL", "AUTO"])),
            q(":HOR:MAIN:SCA?", Check::Geometry("MAIN:SCA", false)),
            q(":HOR:DEL:SCA?", Check::Geometry("DEL:SCA", false)),
            q(":HOR:MAIN:POS?", Check::Geometry("MAIN:POS", false)),
            q(":HOR:DEL:POS?", Check::Geometry("DEL:POS", false)),
            q(":ACQ:STATE?", Check::Integer(1, 0)),
            query(":ACQ:STOPA?", token("SEQUENCE", &["SEQUENCE", "RUNSTOP"])),
            q(":ACQ:MODE?", Check::Mode(epoch.mode)),
            q(":ACQ:NUMACQ?", Check::Integer(2147483647, epoch.count())),
            q(":SEL:CH1?", Check::Integer(1, epoch.visible & 1)),
            q(":SEL:CH2?", Check::Integer(1, (epoch.visible >> 1) & 1)),
            write(&format!(":DATA:SOURCE CH{channel}")),
            write(":DATA:ENCDG ASCII"),
            write(":DATA:WIDTH 1"),
            write(":DATA:START 1"),
            write(":DATA:STOP 2500"),
            query(
                ":DATA:SOURCE?",
                token(&format!("CH{channel}"), &["CH1", "CH2"]),
            ),
            q(":DATA:START?", Check::Integer(2500, 1)),
            q(":DATA:STOP?", Check::Integer(2500, 2500)),
            q(":WFMPRE:BYT_NR?", Check::Integer(2, 1)),
            q(":WFMPRE:BIT_NR?", Check::Integer(16, 8)),
            query(":WFMPRE:ENCDG?", token("ASC", &["ASC", "BIN"])),
            q(":WFMPRE:NR_PT?", Check::Integer(2500, 2500)),
            query(":WFMPRE:PT_FMT?", token(format, &["Y", "ENV"])),
            q(":WFMPRE:PT_OFF?", Check::Integer(2500, 0)),
            q(":WFMPRE:XINCR?", Check::Frame("XINCR", true)),
            q(":WFMPRE:XZERO?", Check::Frame("XZERO", false)),
            q(":WFMPRE:XUNIT?", Check::Quoted("s")),
            q(":WFMPRE:YMULT?", Check::Frame("YMULT", false)),
            q(":WFMPRE:YOFF?", Check::Frame("YOFF", false)),
            q(":WFMPRE:YZERO?", Check::Frame("YZERO", false)),
            q(":WFMPRE:YUNIT?", Check::Quoted("Volts")),
            query("*ESR?", super::Check::Esr),
        ];
        let insertion = steps
            .iter()
            .position(|s| matches!(s,Step::Write(m) if m.starts_with(":DATA:SOURCE ")))
            .ok_or_else(parse)?;
        let probes = (1..=2)
            .filter(|ch| epoch.visible & (1 << (ch - 1)) != 0)
            .map(|ch| {
                query(
                    &format!(":CH{ch}:PRO?"),
                    super::Check::Probe(self.probes[(ch - 1) as usize]),
                )
            })
            .collect::<Vec<_>>();
        steps.splice(insertion..insertion, probes);
        steps.push(Step::Raw {
            message: ":CURVE?".into(),
            check: super::Check::Extra(Check::Curve(epoch.mode == AcquisitionMode::PeakDetect)),
            max_bytes: 12500,
        });
        steps.extend([
            q(":ACQ:STATE?", Check::Integer(1, 0)),
            q(":ACQ:NUMACQ?", Check::Integer(2147483647, epoch.count())),
            q(":ACQ:MODE?", Check::Mode(epoch.mode)),
        ]);
        steps.extend(self.owned_geometry(&epoch, true));
        steps.extend(self.owned_visibility(&epoch));
        Ok(checked(steps, false))
    }
    pub(super) fn decode_extended(&self, check: Check, body: &str) -> Result<Option<CatalogReply>> {
        let mut state = self.state.lock().unwrap();
        match check {
            Check::SelectSource => {
                state.source = Some(match body {
                    "CH1" => 1,
                    "CH2" => 2,
                    "EXT" => 3,
                    "EXT5" => 4,
                    "ACLINE" | "AC LINE" => return Err(bad()),
                    _ => return Err(parse()),
                })
            }
            Check::WhenSource(_) | Check::ValidateLevel(_) | Check::Visible(_) => {
                return Err(error(
                    ErrorKind::DriverContractViolation,
                    "Predicate used as response decoder",
                ))
            }
            Check::ReadLevel(expected) => {
                if body
                    .bytes()
                    .any(|b| !b.is_ascii_digit() && !matches!(b, b'+' | b'-' | b'.' | b'E' | b'e'))
                {
                    return Err(parse());
                }
                let value = body.parse::<f64>().map_err(|_| parse())?;
                let mantissa = body.split(['E', 'e']).next().ok_or_else(parse)?;
                if value == 0.0 && mantissa.bytes().any(|b| matches!(b, b'1'..=b'9')) {
                    return Err(parse());
                }
                let source = state.source.ok_or_else(parse)?;
                let within = match source {
                    1 | 2 => {
                        let i = (source - 1) as usize;
                        !state.inverted[i]
                            && horizontal::level_within(value, state.scale[i], state.position[i])?
                    }
                    3 => value.abs() <= 1.6,
                    4 => value.abs() <= 8.0,
                    _ => false,
                };
                if !value.is_finite() || !within || value != expected {
                    return Err(device());
                }
            }
            Check::Holdoff(expected) => {
                let value = nr3(body, false)?;
                if !(500e-9..=10.0).contains(&value) || expected.is_some_and(|e| e != value) {
                    return Err(device());
                }
                if expected.is_none() {
                    return Ok(Some(CatalogReply::Quantity(Quantity {
                        value,
                        unit: Unit::Second,
                        status: MeasurementStatus::Valid,
                    })));
                }
            }
            Check::Geometry(key, draft) => {
                let value = nr3(body, false)?;
                if key.ends_with(":SCA") && !TIMEBASES.contains(&value) {
                    return Err(device());
                }
                let view = state.view;
                if draft {
                    let e = state.draft.as_mut().ok_or_else(parse)?;
                    if key.ends_with(":POS") {
                        let scale = e
                            .geometry
                            .get(if key == "MAIN:POS" {
                                "MAIN:SCA"
                            } else {
                                "DEL:SCA"
                            })
                            .copied()
                            .ok_or_else(parse)?;
                        horizontal::valid_position(value, scale).map_err(|_| device())?;
                    }
                    if key == "DEL:SCA"
                        && view == Some(HorizontalView::Window)
                        && value > *e.geometry.get("MAIN:SCA").ok_or_else(parse)?
                    {
                        return Err(device());
                    }
                    e.geometry.insert(key, value);
                    if (key == "MAIN:SCA" && view != Some(HorizontalView::Window))
                        || (key == "DEL:SCA" && view == Some(HorizontalView::Window))
                    {
                        e.timebase = value;
                    }
                } else {
                    let e = state
                        .pending
                        .as_ref()
                        .or(state.completed.as_ref())
                        .ok_or_else(parse)?;
                    if e.geometry.get(key) != Some(&value) {
                        return Err(device());
                    }
                }
            }
            Check::DraftMode => {
                let mode = mode(body)?;
                let epoch = state.draft.as_mut().ok_or_else(parse)?;
                if mode == AcquisitionMode::PeakDetect && epoch.timebase < 5e-6 {
                    return Err(device());
                }
                epoch.mode = mode;
            }
            Check::DraftAverage => {
                let count = integer(body, 128)?;
                if ![4, 16, 64, 128].contains(&count) {
                    return Err(device());
                }
                state.draft.as_mut().ok_or_else(parse)?.average = count;
            }
            Check::DraftVisible(channel) => {
                let value = integer(body, 1)?;
                let epoch = state.draft.as_mut().ok_or_else(parse)?;
                if value == 1 {
                    epoch.visible |= 1 << (channel - 1);
                }
                if channel == 2 && epoch.visible == 0 {
                    return Err(device());
                }
            }
            Check::AdmitLevel(volts) => {
                if integer(body, 255)? != 0 {
                    return Err(device());
                }
                drop(state);
                self.conditional(&Check::ValidateLevel(volts))?;
                return Ok(None);
            }
            Check::Integer(max, expected) => {
                if integer(body, max)? != expected {
                    return Err(device());
                }
            }
            Check::Mode(expected) => {
                if mode(body)? != expected {
                    return Err(device());
                }
            }
            Check::PeakTime => {
                if nr3(body, false)? < 5e-6 {
                    return Err(bad());
                }
            }
            Check::ModeForTime(time) => {
                if mode(body)? == AcquisitionMode::PeakDetect && time < 5e-6 {
                    return Err(bad());
                }
            }
            Check::PositionScale(channel, probe, divisions) => {
                let scale = actual_scale(body, probe)?;
                state.scale[(channel - 1) as usize] = scale;
                position(divisions, scale, probe)?;
            }
            Check::PositionResult(channel, expected) => {
                let value = nr3(body, false)?;
                position(
                    value,
                    state.scale[(channel - 1) as usize],
                    self.probe(channel)?,
                )
                .map_err(|_| device())?;
                if value != expected {
                    return Err(device());
                }
            }
            Check::PositionValue(channel) => {
                let value = nr3(body, false)?;
                position(
                    value,
                    state.scale[(channel - 1) as usize],
                    self.probe(channel)?,
                )
                .map_err(|_| device())?;
                if matches!(check, Check::PositionValue(_)) {
                    return Ok(Some(CatalogReply::Quantity(Quantity {
                        value,
                        unit: Unit::Division,
                        status: MeasurementStatus::Valid,
                    })));
                }
            }

            Check::SourceCoupling(_coupling) => {
                if !["CH1", "CH2", "EXT", "EXT5", "ACLINE", "AC LINE"].contains(&body) {
                    return Err(parse());
                }
                if ["ACLINE", "AC LINE"].contains(&body) {
                    return Err(bad());
                }
            }
            Check::Scale(channel) => {
                state.scale[(channel - 1) as usize] = actual_scale(body, self.probe(channel)?)?
            }
            Check::Position(channel) => {
                let value = nr3(body, false)?;
                position(
                    value,
                    state.scale[(channel - 1) as usize],
                    self.probe(channel)?,
                )?;
                state.position[(channel - 1) as usize] = value;
            }
            Check::Invert(channel) => {
                state.inverted[(channel - 1) as usize] = match body {
                    "OFF" => false,
                    "ON" => true,
                    _ => return Err(parse()),
                }
            }

            Check::Frame(key, positive) => {
                let value = nr3(body, false)?;
                if positive && value <= 0.0 || key == "YMULT" && value == 0.0 {
                    return Err(parse());
                }
                if key == "EPOCH_TIMEBASE" {
                    if value != state.completed.as_ref().ok_or_else(parse)?.timebase {
                        return Err(device());
                    }
                } else {
                    state.frame.insert(key, value);
                }
            }
            Check::Quoted(expected) => {
                let b = body.as_bytes();
                if b.len() != expected.len() + 2
                    || !matches!(b[0], b'\'' | b'"')
                    || b[b.len() - 1] != b[0]
                    || &body[1..body.len() - 1] != expected
                {
                    return Err(parse());
                }
            }
            Check::Curve(envelope) => {
                let fields = body.split(',').collect::<Vec<_>>();
                if fields.len() != 2500 {
                    return Err(parse());
                }
                let mut codes = Vec::with_capacity(2500);
                for field in fields {
                    let digits = field.trim_start_matches(['+', '-']);
                    if !(1..=3).contains(&digits.len())
                        || !digits.bytes().all(|b| b.is_ascii_digit())
                        || field
                            .as_bytes()
                            .get(1)
                            .is_some_and(|b| matches!(b, b'+' | b'-'))
                    {
                        return Err(parse());
                    }
                    let value = field.parse::<i16>().map_err(|_| parse())?;
                    if !(-128..=127).contains(&value) {
                        return Err(parse());
                    }
                    codes.push(value);
                }
                let get = |key| state.frame.get(key).copied().ok_or_else(parse);
                let dx = get("XINCR")?;
                let x0 = get("XZERO")?;
                let dy = get("YMULT")?;
                let off = get("YOFF")?;
                let y0 = get("YZERO")?;
                let time_s = (0..if envelope { 1250 } else { 2500 })
                    .map(|i| x0 + dx * f64::from(if envelope { 2 * i } else { i }))
                    .collect::<Vec<_>>();
                let mut volts = codes
                    .iter()
                    .map(|c| (f64::from(*c) - off) * dy + y0)
                    .collect::<Vec<_>>();
                if envelope {
                    for i in (0..2500).step_by(2) {
                        if codes[i] > codes[i + 1] {
                            return Err(parse());
                        }
                        if dy < 0.0 {
                            volts.swap(i, i + 1);
                        }
                    }
                }
                let waveform = CalibratedWaveform {
                    time_s,
                    volts,
                    representation: if envelope {
                        WaveformRepresentation::MinMaxEnvelope
                    } else {
                        WaveformRepresentation::Samples
                    },
                    envelope_bin_duration_s: envelope.then_some(2.0 * dx),
                };
                if !waveform.is_valid() {
                    return Err(parse());
                }
                return Ok(Some(CatalogReply::CalibratedWaveform(waveform)));
            }
        }
        Ok(None)
    }
}
