//! Commissioned non-B TDS1002 scalar operations. Fresh measurements change
//! acquisition state and consume status; resource close never restores either.
use crate::message_backend::{self as tx, error, Engine, Step};
use instrument_api::{catalog::*, *};
use instrument_scpi::Connector;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommunicationModule {
    Unknown,
    Tds2Cm,
    Tds2Cma,
    Tds2Cmax,
    Tds2Mem,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Unknown,
    X1,
    X10,
    X100,
    X1000,
}
impl Probe {
    fn factor(self) -> Result<u32> {
        match self {
            Self::X1 => Ok(1),
            Self::X10 => Ok(10),
            Self::X100 => Ok(100),
            Self::X1000 => Ok(1000),
            _ => Err(bad()),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commissioning {
    Unknown,
    QualifiedGpibNormalModeConfirmed,
    /// Everything in `QualifiedGpibNormalModeConfirmed`, plus nonblocking
    /// polling, verified abort and pulse-width triggering. Applications can select
    /// it for bench bring-up. The added operations have not been tested on a
    /// physical scope.
    GpibPollAndPulseTriggerPreview,
}
#[derive(Clone, Copy, Debug)]
pub struct Configuration {
    pub communication_module: CommunicationModule,
    pub channel_1_probe: Probe,
    pub channel_2_probe: Probe,
    pub commissioning: Commissioning,
}
#[derive(Clone, Debug)]
pub struct Binding {
    pub endpoint: Endpoint,
    pub configuration: Configuration,
}
#[derive(Clone)]
pub struct Factory {
    routes: BTreeMap<(String, String), Core>,
    connector: Arc<dyn Connector>,
    #[cfg(feature = "async")]
    native: Option<Arc<dyn instrument_scpi::AsyncConnector>>,
}
fn bad() -> DriverError {
    error(
        ErrorKind::InvalidArgument,
        "Require qualified GPIB module, probes and exact endpoint",
    )
}
fn parse() -> DriverError {
    error(ErrorKind::Parse, "Unexpected non-B TDS1002 scalar body")
}
fn device() -> DriverError {
    error(
        ErrorKind::Device,
        "Scope state or measurement violates commissioned contract",
    )
}
fn endpoint(value: &Endpoint) -> Result<()> {
    if !value.scheme.is_ascii()
        || !value.scheme.trim().eq_ignore_ascii_case("scpi")
        || value.address.trim().is_empty()
    {
        return Err(bad());
    }
    Ok(())
}
#[path = "tds1002_acquisition.rs"]
mod acquisition;
fn operations(poll_and_pulse: bool) -> BTreeSet<Operation> {
    use CatalogOperation::*;
    let commissioned: &[CatalogOperation] = if poll_and_pulse {
        &[
            OscilloscopePollSingle,
            OscilloscopeAbortAcquisition,
            OscilloscopeConfigurePulseWidthTrigger,
        ]
    } else {
        &[]
    };
    [
        DeviceClear,
        ClearStatus,
        Reset,
        OscilloscopeSetHorizontalView,
        OscilloscopeSetDelayedTimebaseScale,
        OscilloscopeReadDelayedTimebaseScale,
        OscilloscopeSetHorizontalPosition,
        OscilloscopeReadHorizontalPosition,
        OscilloscopeSetProbeFactor,
        OscilloscopeReadProbeFactor,
        OscilloscopeSetTimebaseScale,
        OscilloscopeReadTimebaseScale,
        OscilloscopeSetChannelScale,
        OscilloscopeSetChannelDisplay,
        OscilloscopeSetChannelCoupling,
        OscilloscopeRun,
        OscilloscopeStop,
        OscilloscopeSingle,
        OscilloscopeMeasureVpp,
        OscilloscopeMeasureFrequency,
        OscilloscopeSetAcquisitionMode,
        OscilloscopeSetAverageCount,
        OscilloscopeSetTriggerCoupling,
        OscilloscopeSetTriggerHoldoff,
        OscilloscopeReadTriggerHoldoff,
        OscilloscopeSetTriggerMode,
        OscilloscopeSetTriggerSource,
        OscilloscopeSetTriggerSlope,
        OscilloscopeSetTriggerLevel,
        OscilloscopeSetChannelPosition,
        OscilloscopeReadChannelPosition,
        OscilloscopeSetChannelBandwidthLimit,
        OscilloscopeSetChannelInverted,
        OscilloscopeAutoset,
        OscilloscopeWaitSingle,
        OscilloscopeCaptureWaveform,
    ]
    .iter()
    .chain(commissioned)
    .copied()
    .map(Operation::Catalog)
    .collect()
}
impl Factory {
    pub fn new(bindings: Vec<Binding>, connector: Arc<dyn Connector>) -> Result<Self> {
        if bindings.is_empty() || bindings.len() > 4096 {
            return Err(bad());
        }
        let mut routes = BTreeMap::new();
        for binding in bindings {
            endpoint(&binding.endpoint)?;
            let c = binding.configuration;
            if !matches!(
                c.communication_module,
                CommunicationModule::Tds2Cm
                    | CommunicationModule::Tds2Cma
                    | CommunicationModule::Tds2Cmax
            ) || c.commissioning == Commissioning::Unknown
            {
                return Err(bad());
            }
            let core = Core {
                poll_and_pulse: c.commissioning
                    == Commissioning::GpibPollAndPulseTriggerPreview,
                probes: [c.channel_1_probe.factor()?, c.channel_2_probe.factor()?],
                state: std::sync::Mutex::new(acquisition::State::default()),
            };
            if routes
                .insert(tx::endpoint_key(&binding.endpoint), core)
                .is_some()
            {
                return Err(bad());
            }
        }
        Ok(Self {
            routes,
            connector,
            #[cfg(feature = "async")]
            native: None,
        })
    }
    #[cfg(feature = "async")]
    pub fn with_native_connector(
        mut self,
        connector: Arc<dyn instrument_scpi::AsyncConnector>,
    ) -> Self {
        self.native = Some(connector);
        self
    }
    fn selected(&self, context: &OpenContext<'_>) -> Result<Core> {
        endpoint(&context.candidate.endpoint)?;
        let core = self
            .routes
            .get(&tx::endpoint_key(&context.candidate.endpoint))
            .ok_or_else(bad)?;
        if !context.required.is_subset(&operations(core.poll_and_pulse)) {
            return Err(error(
                ErrorKind::UnsupportedOperation,
                "Unsupported TDS1002 operation",
            ));
        }
        Ok(core.clone())
    }
}
const INPUT_CHANNELS: [u32; 2] = [1, 2];

impl instrument_scpi::ScpiFactoryInspection for Factory {
    fn inspect_numeric_channels(
        &self,
        context: &OpenContext<'_>,
        declared: instrument_scpi::MessageCapabilities,
    ) -> Result<Option<instrument_scpi::NumericChannelInventory>> {
        self.inspect_operations(context, declared)?;
        // The same fixed input keys accepted by Core::probe for this non-B model.
        instrument_scpi::NumericChannelInventory::new(INPUT_CHANNELS).map(Some)
    }
    fn inspect_operations(
        &self,
        context: &OpenContext<'_>,
        declared: instrument_scpi::MessageCapabilities,
    ) -> Result<BTreeSet<Operation>> {
        instrument_scpi::procedural::inspect_operations(
            &self.selected(context)?,
            declared,
            context.required,
        )
    }
}
impl DriverFactory for Factory {
    fn descriptor(&self) -> DriverDescriptor {
        DriverDescriptor {
            id: "tektronix.tds1002".into(),
            contract_major: CONTRACT_MAJOR,
            rules: ["TDS1002", "TDS 1002"]
                .into_iter()
                .map(|model| MatchRule::ExactIdentity {
                    scheme: "scpi".into(),
                    manufacturer: "TEKTRONIX".into(),
                    model: model.into(),
                })
                .collect(),
            // The union across bindings; each open narrows it to its own commissioning.
            operations: operations(self.routes.values().any(|core| core.poll_and_pulse)),
        }
    }
    fn execution_modes(&self) -> BTreeSet<ExecutionMode> {
        #[cfg(feature = "async")]
        let native = self.native.is_some();
        #[cfg(not(feature = "async"))]
        let native = false;
        tx::modes(native)
    }
    fn open(&self, context: &OpenContext<'_>) -> Result<Box<dyn DeviceBackend>> {
        let core = self.selected(context)?;
        Ok(Box::new(tx::Device::new(
            core,
            self.connector.open(context)?,
            context.ownership,
        )))
    }
    #[cfg(feature = "async")]
    fn open_native<'a>(
        &'a self,
        context: &'a OpenContext<'_>,
    ) -> DriverFuture<'a, Box<dyn AsyncDeviceBackend>> {
        Box::pin(async move {
            let core = self.selected(context)?;
            let native = self.native.as_ref().ok_or_else(|| {
                error(
                    ErrorKind::UnsupportedExecutionMode,
                    "Native connector not configured",
                )
            })?;
            Ok(Box::new(tx::AsyncDevice::new(
                core,
                native.open(context).await?,
                context.ownership,
            )) as Box<dyn AsyncDeviceBackend>)
        })
    }
}
struct Core {
    poll_and_pulse: bool,
    probes: [u32; 2],
    state: std::sync::Mutex<acquisition::State>,
}
impl Clone for Core {
    fn clone(&self) -> Self {
        Self {
            poll_and_pulse: self.poll_and_pulse,
            probes: self.probes,
            state: std::sync::Mutex::new(acquisition::State::default()),
        }
    }
}
// Canonical decimal literals, rather than multiplication of rounded doubles.
const TIMEBASES: [f64; 31] = [
    5e-9, 1e-8, 2.5e-8, 5e-8, 1e-7, 2.5e-7, 5e-7, 1e-6, 2.5e-6, 5e-6, 1e-5, 2.5e-5, 5e-5, 1e-4,
    2.5e-4, 5e-4, 1e-3, 2.5e-3, 5e-3, 1e-2, 2.5e-2, 5e-2, 1e-1, 2.5e-1, 5e-1, 1.0, 2.5, 5.0, 10.0,
    25.0, 50.0,
];
fn real12(value: f64) -> String {
    let raw = format!("{value:.11E}");
    let (m, e) = raw.split_once('E').expect("scientific formatter");
    format!("{m}E{:+03}", e.parse::<i32>().expect("scientific exponent"))
}
fn integer(body: &str, max: u32) -> Result<u32> {
    let digits = body.strip_prefix('+').unwrap_or(body);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(parse());
    }
    // Leading zeros are valid even when the bounded record exceeds u32 length.
    let significant = digits.trim_start_matches('0');
    let value = if significant.is_empty() {
        0
    } else {
        significant.parse::<u32>().map_err(|_| parse())?
    };
    if value > max {
        return Err(parse());
    }
    Ok(value)
}
fn nr3(body: &str, measurement: bool) -> Result<f64> {
    let bytes = body.as_bytes();
    let mut i = usize::from(matches!(bytes.first(), Some(b'+') | Some(b'-')));
    let start = i;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i == start {
        return Err(parse());
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        let fraction = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == fraction {
            return Err(parse());
        }
    }
    let mantissa_end = i;
    if !matches!(bytes.get(i), Some(b'E') | Some(b'e')) {
        return Err(parse());
    }
    i += 1;
    if matches!(bytes.get(i), Some(b'+') | Some(b'-')) {
        i += 1;
    }
    let exponent = i;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i != bytes.len() || !(1..=3).contains(&(i - exponent)) {
        return Err(parse());
    }
    let value = body.parse::<f64>().map_err(|_| parse())?;
    if measurement && value == 9.9e37 {
        return Err(device());
    }
    if !value.is_finite()
        || value.abs() >= 1e30
        || (value == 0.0
            && bytes[start..mantissa_end]
                .iter()
                .any(|b| matches!(b, b'1'..=b'9')))
    {
        return Err(parse());
    }
    Ok(value)
}
#[derive(Clone)]
enum Check {
    Header(String, Box<Check>),
    Horizontal(horizontal::Check),
    Extra(acquisition::Check),
    Mask,
    Esr,
    Token(String, &'static [&'static str]),
    Probe(u32),
    Timebase,
    Opc,
    State,
    Count,
    Value(Unit),
}
fn token(expected: &str, known: &'static [&'static str]) -> Check {
    Check::Token(expected.into(), known)
}
fn query(message: &str, check: Check) -> Step<Check> {
    Step::Query(
        message.into(),
        Check::Header(message.into(), Box::new(check)),
    )
}
fn write(message: &str) -> Step<Check> {
    Step::Write(message.into())
}

impl Core {
    fn probe(&self, channel: u32) -> Result<u32> {
        INPUT_CHANNELS
            .iter()
            .position(|candidate| *candidate == channel)
            .map(|index| self.probes[index])
            .ok_or_else(bad)
    }
    fn measure(&self, channel: u32, frequency: bool) -> Result<Vec<Step<Check>>> {
        let probe = self.probe(channel)?;
        let source = format!("CH{channel}");
        let kind = if frequency { "FREQ" } else { "PK2PK" };
        Ok(vec![
            query(":HOR:VIEW?", token("MAIN", &["MAIN", "WINDOW", "ZONE"])),
            query(":DISP:FORM?", token("YT", &["YT", "XY"])),
            query(":TRIG:MAIN:MODE?", token("NORMAL", &["NORMAL", "AUTO"])),
            query(&format!(":SEL:CH{channel}?"), token("1", &["0", "1"])),
            query(&format!(":CH{channel}:PRO?"), Check::Probe(probe)),
            write(":ACQ:STATE STOP"),
            write(":ACQ:MODE SAMPLE"),
            query(
                ":ACQ:MODE?",
                token("SAMPLE", &["SAMPLE", "PEAKDETECT", "AVERAGE"]),
            ),
            write(":ACQ:STOPA SEQ"),
            query(":ACQ:STOPA?", token("SEQUENCE", &["SEQUENCE", "RUNSTOP"])),
            write(":ACQ:STATE RUN"),
            query("*OPC?", Check::Opc),
            query(":ACQ:STATE?", Check::State),
            query(":ACQ:NUMACQ?", Check::Count),
            write(&format!(":MEASU:IMM:SOU {source}")),
            write(&format!(":MEASU:IMM:TYP {kind}")),
            query(":MEASU:IMM:SOU?", token(&source, &["CH1", "CH2"])),
            query(
                ":MEASU:IMM:TYP?",
                token(
                    if frequency { "FREQUENCY" } else { "PK2PK" },
                    &[
                        "FREQUENCY",
                        "MEAN",
                        "PERIOD",
                        "PK2PK",
                        "CRMS",
                        "MINIMUM",
                        "MAXIMUM",
                        "RISE",
                        "FALL",
                        "PWIDTH",
                        "NWIDTH",
                    ],
                ),
            ),
            query(
                ":MEASU:IMM:UNI?",
                token(
                    if frequency { "\"Hz\"" } else { "\"V\"" },
                    &["\"V\"", "\"s\"", "\"Hz\""],
                ),
            ),
            query(
                ":MEASU:IMM:VAL?",
                Check::Value(if frequency { Unit::Hertz } else { Unit::Volt }),
            ),
        ])
    }
}
impl Engine for Core {
    type Check = Check;
    fn operations(&self) -> BTreeSet<Operation> {
        operations(self.poll_and_pulse)
    }
    fn prepare(&self, request: &CatalogRequest) -> Result<Vec<Step<Check>>> {
        use CatalogRequest::*;
        if self.state.lock().unwrap().pending.is_some()
            && !matches!(
                request,
                OscilloscopeWaitSingle
                    | OscilloscopePollSingle
                    | OscilloscopeAbortAcquisition
                    | DeviceClear
                    | Reset
            )
        {
            return Err(bad());
        }
        if let Some(plan) = self.horizontal(request)? {
            return Ok(plan);
        }
        if matches!(request, CatalogRequest::DeviceClear) {
            return Ok(vec![Step::DeviceClear]);
        }
        if matches!(request, CatalogRequest::ClearStatus) {
            return Ok(vec![write("*CLS"), query("*ESR?", Check::Esr)]);
        }
        if let Some(extended) = self.extended(request)? {
            return Ok(extended);
        }
        let actions = match request {
            OscilloscopeSetTimebaseScale { seconds_per_div } => {
                if !TIMEBASES.contains(seconds_per_div) {
                    return Err(bad());
                }
                vec![
                    query(":HOR:VIEW?", token("MAIN", &["MAIN", "WINDOW", "ZONE"])),
                    write(&format!(":HOR:MAIN:SCA {}", real12(*seconds_per_div))),
                ]
            }
            OscilloscopeReadTimebaseScale => vec![
                query(":HOR:VIEW?", token("MAIN", &["MAIN", "WINDOW", "ZONE"])),
                query(":HOR:MAIN:SCA?", Check::Timebase),
            ],
            OscilloscopeSetChannelScale {
                channel,
                volts_per_div,
            } => {
                let probe = self.probe(*channel)?;
                if ![2u32, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000]
                    .iter()
                    .any(|m| f64::from(m * probe) / 1000.0 == *volts_per_div)
                {
                    return Err(bad());
                }
                vec![
                    query(&format!(":CH{channel}:PRO?"), Check::Probe(probe)),
                    write(&format!(":CH{channel}:SCA {}", real12(*volts_per_div))),
                ]
            }
            OscilloscopeSetChannelDisplay { channel, enabled } => {
                self.probe(*channel)?;
                vec![write(&format!(
                    ":SEL:CH{channel} {}",
                    if *enabled { "ON" } else { "OFF" }
                ))]
            }
            OscilloscopeSetChannelCoupling { channel, coupling } => {
                self.probe(*channel)?;
                if !["AC", "DC", "GND"].contains(&coupling.as_str()) {
                    return Err(bad());
                }
                vec![write(&format!(":CH{channel}:COUP {coupling}"))]
            }
            OscilloscopeRun => vec![write(":ACQ:STOPA RUNSTOP"), write(":ACQ:STATE RUN")],
            OscilloscopeStop => vec![write(":ACQ:STATE STOP")],
            OscilloscopeSingle => vec![write(":ACQ:STOPA SEQ"), write(":ACQ:STATE RUN")],
            OscilloscopeMeasureVpp { channel } => self.measure(*channel, false)?,
            OscilloscopeMeasureFrequency { channel } => self.measure(*channel, true)?,
            _ => {
                return Err(error(
                    ErrorKind::UnsupportedOperation,
                    "Unsupported TDS1002 operation",
                ))
            }
        };
        Ok(acquisition::checked(actions, true))
    }
    fn first_mutation(&mut self, request: &CatalogRequest) {
        self.begin_extended(request);
    }
    fn commit(&mut self, request: &CatalogRequest) {
        self.commit_extended(request);
        if matches!(request, CatalogRequest::Reset | CatalogRequest::DeviceClear) {
            self.invalidate();
        }
        if matches!(
            request,
            CatalogRequest::OscilloscopeSetDelayedTimebaseScale { .. }
        ) {
            self.state.lock().unwrap().delayed_owned = true;
        }
    }
    fn invalidate(&mut self) {
        *self.state.lock().unwrap() = acquisition::State::default();
    }
    fn requirements(&self, op: CatalogOperation) -> instrument_scpi::MessageCapabilities {
        if op == CatalogOperation::OscilloscopeCaptureWaveform {
            instrument_scpi::MessageCapabilities {
                max_body_bytes: 12500,
                bounded_queries: true,
                raw_messages: true,
                end_of_message: true,
                exclusive_session: true,
                ..Default::default()
            }
        } else {
            instrument_scpi::MessageCapabilities {
                max_body_bytes: if op == CatalogOperation::DeviceClear {
                    0
                } else {
                    256
                },
                addressed_clear: op == CatalogOperation::DeviceClear,
                exclusive_session: true,
                ..Default::default()
            }
        }
    }
    fn should_run(&self, c: &Check) -> Result<bool> {
        match c {
            Check::Horizontal(c) => self.horizontal_condition(c),
            Check::Extra(c) => self.conditional(c),
            _ => Err(error(
                ErrorKind::DriverContractViolation,
                "Invalid scope predicate",
            )),
        }
    }
    fn decode_bytes(&self, check: Check, bytes: &[u8]) -> Result<Option<CatalogReply>> {
        if !matches!(&check, Check::Extra(acquisition::Check::Curve(_)))
            || bytes.len() < 2
            || bytes.len() > 12500
            || !bytes.ends_with(b"\n")
            || bytes[bytes.len() - 2] == b'\r'
            || !bytes.is_ascii()
        {
            return Err(parse());
        }
        let body = std::str::from_utf8(&bytes[..bytes.len() - 1]).map_err(|_| parse())?;
        self.decode(check, body)
    }
    fn decode(&self, check: Check, body: &str) -> Result<Option<CatalogReply>> {
        match check {
            Check::Header(path, check) => {
                return self.decode(*check, &horizontal::scalar(&path, body)?)
            }
            Check::Horizontal(c) => return self.decode_horizontal(c, body),
            Check::Extra(extra) => return self.decode_extended(extra, body),
            Check::Mask | Check::Esr => {
                let expected = if matches!(check, Check::Mask) { 255 } else { 0 };
                if integer(body, 255)? != expected {
                    return Err(device());
                }
            }
            Check::Token(expected, known) => {
                if body != expected {
                    return Err(if known.contains(&body) {
                        device()
                    } else {
                        parse()
                    });
                }
            }
            Check::Probe(expected) => {
                let value = integer(body, 1000)?;
                if ![1, 10, 100, 1000].contains(&value) {
                    return Err(parse());
                }
                if value != expected {
                    return Err(device());
                }
            }
            Check::Opc => {
                if body != "1" {
                    return Err(parse());
                }
            }
            Check::State => {
                if body != "0" {
                    return Err(if body == "1" { device() } else { parse() });
                }
            }
            Check::Count => {
                if integer(body, 2147483647)? != 1 {
                    return Err(device());
                }
            }
            Check::Timebase => {
                let value = nr3(body, false)?;
                if !TIMEBASES.contains(&value) {
                    return Err(device());
                }
                return Ok(Some(CatalogReply::Quantity(Quantity {
                    value,
                    unit: Unit::Second,
                    status: MeasurementStatus::Valid,
                })));
            }
            Check::Value(unit) => {
                let value = nr3(body, true)?;
                if value < 0.0 || (unit == Unit::Hertz && value <= 0.0) {
                    return Err(device());
                }
                return Ok(Some(CatalogReply::Quantity(Quantity {
                    value,
                    unit,
                    status: MeasurementStatus::Valid,
                })));
            }
        }
        Ok(None)
    }
}

#[path = "tds1002_horizontal.rs"]
mod horizontal;
