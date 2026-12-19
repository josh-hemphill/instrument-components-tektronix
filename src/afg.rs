//! Explicit, one-output commissioning for the AFG3022B and AFG31022.
use crate::message_backend::{self as tx, error, Engine, Step};
use instrument_api::{catalog::*, *};
use instrument_scpi::{
    Connector, MessageCapabilities, NumericChannelInventory, ScpiFactoryInspection,
};
use num_bigint::BigInt;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

/// Finite catalog argument that selects Tektronix load scaling for >10 kΩ.
pub const HIGH_IMPEDANCE_LOAD_OHMS: f64 = 9.9e37;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Afg3022B,
    Afg31022,
}
impl Model {
    fn name(self) -> &'static str {
        match self {
            Self::Afg3022B => "AFG3022B",
            Self::Afg31022 => "AFG31022",
        }
    }
    fn id(self) -> &'static str {
        match self {
            Self::Afg3022B => "tektronix.afg3022b",
            Self::Afg31022 => "tektronix.afg31022",
        }
    }
    fn max_frequency(self, shape: Shape) -> f64 {
        match (self, shape) {
            (_, Shape::Sine) => 25_000_000.,
            (Self::Afg3022B, Shape::Square) => 12_500_000.,
            (Self::Afg31022, Shape::Square) => 20_000_000.,
            (Self::Afg3022B, Shape::Ramp) => 250_000.,
            (Self::Afg31022, Shape::Ramp) => 500_000.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Ch1 = 1,
    Ch2 = 2,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commissioning {
    Unknown,
    BasicContinuousOutputProgrammingAuthorized,
}
#[derive(Clone, Debug)]
pub struct Binding {
    pub endpoint: Endpoint,
    pub channel: Channel,
    pub commissioning: Commissioning,
}

pub struct Factory {
    model: Model,
    routes: BTreeMap<String, Channel>,
    connector: Arc<dyn Connector>,
    #[cfg(feature = "async")]
    native: Option<Arc<dyn instrument_scpi::AsyncConnector>>,
}

fn invalid(message: &str) -> DriverError {
    error(ErrorKind::InvalidArgument, message)
}
fn unsupported(message: &str) -> DriverError {
    error(ErrorKind::UnsupportedOperation, message)
}
fn parse() -> DriverError {
    error(ErrorKind::Parse, "Malformed Tektronix AFG reply")
}
fn mismatch() -> DriverError {
    error(
        ErrorKind::Device,
        "Tektronix AFG did not confirm the requested setting",
    )
}
fn validate_endpoint(endpoint: &Endpoint) -> Result<()> {
    let address = &endpoint.address;
    if !endpoint.scheme.eq_ignore_ascii_case("scpi")
        || address.is_empty()
        || address.len() > 256
        || address.trim() != address
        || !address.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
    {
        return Err(invalid("Expected an exact printable SCPI endpoint"));
    }
    Ok(())
}

fn operations() -> BTreeSet<Operation> {
    use CatalogOperation::*;
    [
        QueryIdentity,
        FunctionGeneratorSetWaveform,
        FunctionGeneratorReadFrequency,
        FunctionGeneratorSetFrequency,
        FunctionGeneratorReadAmplitude,
        FunctionGeneratorSetAmplitude,
        FunctionGeneratorProgramAmplitude,
        FunctionGeneratorSetAmplitudeUnit,
        FunctionGeneratorReadOffset,
        FunctionGeneratorSetOffset,
        FunctionGeneratorSetLoad,
        FunctionGeneratorSetOutputInverted,
        FunctionGeneratorReadRampSymmetry,
        FunctionGeneratorSetRampSymmetry,
        FunctionGeneratorOutputEnable,
    ]
    .into_iter()
    .map(Operation::Catalog)
    .collect()
}

impl Factory {
    pub fn new(
        model: Model,
        bindings: Vec<Binding>,
        connector: Arc<dyn Connector>,
    ) -> Result<Self> {
        if bindings.is_empty() || bindings.len() > 4096 {
            return Err(invalid("Expected 1 to 4096 exact AFG endpoint bindings"));
        }
        let mut routes = BTreeMap::new();
        for binding in bindings {
            validate_endpoint(&binding.endpoint)?;
            if binding.commissioning != Commissioning::BasicContinuousOutputProgrammingAuthorized {
                return Err(invalid("AFG output programming commissioning is required"));
            }
            if routes
                .insert(binding.endpoint.address, binding.channel)
                .is_some()
            {
                return Err(invalid("One channel may be bound per physical endpoint"));
            }
        }
        Ok(Self {
            model,
            routes,
            connector,
            #[cfg(feature = "async")]
            native: None,
        })
    }

    #[cfg(feature = "async")]
    pub fn with_native_connector(
        mut self,
        native: Arc<dyn instrument_scpi::AsyncConnector>,
    ) -> Self {
        self.native = Some(native);
        self
    }

    fn selected(&self, context: &OpenContext<'_>) -> Result<Core> {
        let candidate = context.candidate;
        validate_endpoint(&candidate.endpoint)?;
        let channel = *self
            .routes
            .get(&candidate.endpoint.address)
            .ok_or_else(|| invalid("AFG endpoint has no commissioned channel"))?;
        let identity = &candidate.identity;
        if identity
            .manufacturer
            .as_ref()
            .is_some_and(|s| !s.eq_ignore_ascii_case("TEKTRONIX"))
            || identity
                .model
                .as_ref()
                .is_some_and(|s| !s.eq_ignore_ascii_case(self.model.name()))
        {
            return Err(invalid(
                "Candidate identity contradicts the commissioned AFG model",
            ));
        }
        if !context.required.is_subset(&operations()) {
            return Err(unsupported(
                "Required operation is outside the qualified AFG surface",
            ));
        }
        Ok(Core {
            model: self.model,
            channel,
            serial: identity.serial.clone(),
        })
    }
}

impl ScpiFactoryInspection for Factory {
    fn inspect_operations(
        &self,
        context: &OpenContext<'_>,
        declared: MessageCapabilities,
    ) -> Result<BTreeSet<Operation>> {
        instrument_scpi::procedural::inspect_operations(
            &self.selected(context)?,
            declared,
            context.required,
        )
    }

    fn inspect_numeric_channels(
        &self,
        context: &OpenContext<'_>,
        declared: MessageCapabilities,
    ) -> Result<Option<NumericChannelInventory>> {
        let core = self.selected(context)?;
        instrument_scpi::procedural::inspect_operations(&core, declared, context.required)?;
        NumericChannelInventory::new([core.channel as u32]).map(Some)
    }
}

impl DriverFactory for Factory {
    fn descriptor(&self) -> DriverDescriptor {
        DriverDescriptor {
            id: self.model.id().into(),
            contract_major: CONTRACT_MAJOR,
            rules: vec![MatchRule::ExactIdentity {
                scheme: "scpi".into(),
                manufacturer: "TEKTRONIX".into(),
                model: self.model.name().into(),
            }],
            operations: operations(),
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
            let connector = self.native.as_ref().ok_or_else(|| {
                error(
                    ErrorKind::UnsupportedExecutionMode,
                    "AFG native connector is not configured",
                )
            })?;
            Ok(Box::new(tx::AsyncDevice::new(
                core,
                connector.open(context).await?,
                context.ownership,
            )) as Box<dyn AsyncDeviceBackend>)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Sine,
    Square,
    Ramp,
}
impl Shape {
    fn wire(self) -> &'static str {
        match self {
            Self::Sine => "SIN",
            Self::Square => "SQU",
            Self::Ramp => "RAMP",
        }
    }
    fn read(body: &str) -> Result<Self> {
        match body {
            "SIN" | "SINUSOID" => Ok(Self::Sine),
            "SQU" | "SQUARE" => Ok(Self::Square),
            "RAMP" => Ok(Self::Ramp),
            "PULS" | "PULSE" | "PRN" | "PRNOISE" | "DC" | "SINC" | "GAUS" | "GAUSSIAN" | "LOR"
            | "LORENTZ" | "ERIS" | "ERISE" | "EDEC" | "EDECAY" | "HAV" | "HARV" | "HAVERSINE"
            | "USER" | "USER1" | "USER2" | "USER3" | "USER4" | "EMEM" | "EMEM1" | "EMEM2"
            | "EMEMORY" | "EMEMORY1" | "EMEMORY2" | "EFIL" | "EFILE" => Err(unsupported(
                "AFG waveform is outside the qualified continuous subset",
            )),
            _ => Err(parse()),
        }
    }
}

type Check = Box<dyn FnOnce(&str) -> Result<Option<CatalogReply>> + Send>;
type Plan = Vec<Step<Check>>;

fn query(
    plan: &mut Plan,
    path: String,
    decode: impl FnOnce(&str) -> Result<Option<CatalogReply>> + Send + 'static,
) {
    plan.push(Step::Query(path, Box::new(decode)));
}
fn guard(plan: &mut Plan, path: String, check: impl FnOnce(&str) -> Result<()> + Send + 'static) {
    query(plan, path, move |body| {
        check(body)?;
        Ok(None)
    });
}
fn required(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(unsupported(message))
    }
}
fn confirm(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(mismatch())
    }
}
fn in_range(value: f64, min: f64, max: f64) -> Result<()> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(invalid("Value outside the qualified AFG range"))
    }
}
fn number(body: &str) -> Result<f64> {
    if !body
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.Ee".contains(&b))
    {
        return Err(parse());
    }
    body.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(parse)
}

// Compare voltage settings as decimal values. The common scale covers all
// finite f64 request exponents and documented instrument voltage replies.
fn voltage(body: &str) -> Result<BigInt> {
    const SCALE: i32 = 650;
    number(body)?;
    let (mantissa, exponent) = match body.split_once(['E', 'e']) {
        Some((text, exponent)) => (text, exponent.parse::<i32>().map_err(|_| parse())?),
        None => (body, 0),
    };
    let digits = mantissa
        .replace('.', "")
        .parse::<BigInt>()
        .map_err(|_| parse())?;
    if digits == BigInt::ZERO {
        return Ok(digits);
    }
    let fraction = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len() as i32);
    let power = exponent.checked_add(SCALE - fraction).ok_or_else(parse)?;
    if !(0..=1000).contains(&power) {
        return Err(parse());
    }
    Ok(digits * BigInt::from(10u8).pow(power as u32))
}
fn bit(body: &str) -> Result<bool> {
    match body {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(parse()),
    }
}
fn unit(body: &str) -> Result<AmplitudeUnit> {
    match body {
        "VPP" => Ok(AmplitudeUnit::Vpp),
        "VRMS" => Ok(AmplitudeUnit::Vrms),
        "DBM" => Ok(AmplitudeUnit::Dbm),
        _ => Err(parse()),
    }
}
// Equivalent to f64::next_up on Rust 1.85. IEEE 754 encodings increase
// with magnitude, so the step reverses for negative values.
fn next_higher(value: f64) -> f64 {
    if value.is_nan() || value == f64::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f64::from_bits(1);
    }
    let bits = value.to_bits();
    f64::from_bits(if value > 0.0 { bits + 1 } else { bits - 1 })
}

fn readback_bounds(value: f64, tolerance: f64) -> std::ops::RangeInclusive<f64> {
    // The next value below x is the reflection of the next value above -x.
    -next_higher(-(value - tolerance))..=next_higher(value + tolerance)
}

fn real(value: f64) -> String {
    let number = format!("{value:.11E}");
    let (mantissa, exponent) = number
        .split_once('E')
        .expect("finite number formatted with exponent");
    let exponent = exponent.parse::<i32>().expect("generated numeric exponent");
    format!("{mantissa}E{exponent:+03}")
}
fn complete(plan: &mut Plan, command: String) {
    plan.push(Step::Write(command));
    guard(plan, "*OPC?".into(), |body| confirm(bit(body)?));
}
fn quantity(value: f64, unit: Unit) -> Option<CatalogReply> {
    Some(CatalogReply::Quantity(Quantity {
        value,
        unit,
        status: MeasurementStatus::Valid,
    }))
}

struct Core {
    model: Model,
    channel: Channel,
    serial: Option<String>,
}

#[derive(Default)]
struct Envelope {
    peak: BigInt,
    min_amp: BigInt,
    amplitude: BigInt,
    offset: BigInt,
    low_limit: BigInt,
}

impl Core {
    fn source(&self, suffix: &str) -> String {
        format!(":SOUR{}:{suffix}", self.channel as u32)
    }
    fn output(&self, suffix: &str) -> String {
        format!(":OUTP{}:{suffix}", self.channel as u32)
    }

    fn identity(&self, plan: &mut Plan, return_identity: bool) {
        let model = self.model;
        let serial = self.serial.clone();
        query(plan, "*IDN?".into(), move |body| {
            let text: Vec<_> = body.split(',').map(str::trim).collect();
            let [manufacturer, actual_model, actual_serial, revision] = text.as_slice() else {
                return Err(parse());
            };
            if text.iter().any(|field| field.is_empty()) {
                return Err(parse());
            }
            required(
                manufacturer.eq_ignore_ascii_case("TEKTRONIX")
                    && actual_model.eq_ignore_ascii_case(model.name())
                    && serial.as_ref().is_none_or(|value| value == actual_serial),
                "Live identity does not match the commissioned Tektronix AFG",
            )?;
            Ok(return_identity.then(|| {
                CatalogReply::Identity(DeviceIdentity {
                    manufacturer: (*manufacturer).into(),
                    model: (*actual_model).into(),
                    serial: (*actual_serial).into(),
                    revision: (*revision).into(),
                })
            }))
        });
    }

    fn continuous(&self, plan: &mut Plan) {
        if self.model == Model::Afg31022 {
            guard(plan, self.source("RMOD?"), |body| match body {
                "CONT" => Ok(()),
                "MOD" | "SWE" | "BURS" => Err(unsupported("Require continuous AFG operation")),
                _ => Err(parse()),
            });
        } else {
            guard(plan, self.source("FREQ:MODE?"), |body| match body {
                "CW" | "FIX" | "FIXED" => Ok(()),
                "SWE" | "SWEEP" => Err(unsupported("Require fixed AFG frequency mode")),
                _ => Err(parse()),
            });
            for mode in ["BURS", "AM", "FM", "PM", "FSK", "PWM"] {
                guard(plan, self.source(&format!("{mode}:STAT?")), |body| {
                    required(!bit(body)?, "Require burst and modulation disabled")
                });
            }
        }
    }

    fn setup(&self, plan: &mut Plan) {
        self.continuous(plan);
        guard(plan, self.output("STAT?"), |body| {
            required(
                !bit(body)?,
                "Explicitly disable the selected output before changing settings",
            )
        });
        for channel in [1, 2] {
            for parameter in ["FREQ", "VOLT"] {
                guard(
                    plan,
                    format!(":SOUR{channel}:{parameter}:CONC:STAT?"),
                    |body| required(!bit(body)?, "Concurrent channel updates are active"),
                );
            }
        }
    }

    fn peer_off(&self, plan: &mut Plan) {
        let peer = match self.channel {
            Channel::Ch1 => 2,
            Channel::Ch2 => 1,
        };
        guard(plan, format!(":OUTP{peer}:STAT?"), |body| {
            required(
                !bit(body)?,
                "Disable the peer output before changing waveform or frequency",
            )
        });
    }

    fn vpp(&self, plan: &mut Plan) {
        guard(plan, self.source("VOLT:UNIT?"), |body| {
            required(
                unit(body)? == AmplitudeUnit::Vpp,
                "Select Vpp before programming the voltage envelope",
            )
        });
    }

    fn envelope(&self, plan: &mut Plan, amplitude: Option<f64>, offset: Option<f64>) -> Result<()> {
        self.vpp(plan);
        let values = Arc::new(Mutex::new(Envelope {
            amplitude: voltage(&real(amplitude.unwrap_or_default()))?,
            offset: voltage(&real(offset.unwrap_or_default()))?,
            ..Envelope::default()
        }));
        let v = values.clone();
        guard(plan, self.output("IMP?"), move |body| {
            let mut v = v.lock().unwrap();
            (v.peak, v.min_amp) = match number(body)? {
                50.0 => (voltage("5")?, voltage("0.02")?),
                n if n == HIGH_IMPEDANCE_LOAD_OHMS => (voltage("10")?, voltage("0.04")?),
                _ => {
                    return Err(unsupported(
                        "Require confirmed 50 ohm or high-impedance load scaling",
                    ))
                }
            };
            Ok(())
        });
        if amplitude.is_none() {
            let v = values.clone();
            guard(plan, self.source("VOLT:AMPL?"), move |body| {
                v.lock().unwrap().amplitude = voltage(body)?;
                Ok(())
            });
        }
        if offset.is_none() {
            let v = values.clone();
            guard(plan, self.source("VOLT:OFFS?"), move |body| {
                v.lock().unwrap().offset = voltage(body)?;
                Ok(())
            });
        }
        let v = values.clone();
        guard(plan, self.source("VOLT:LIM:LOW?"), move |body| {
            v.lock().unwrap().low_limit = voltage(body)?;
            Ok(())
        });
        guard(plan, self.source("VOLT:LIM:HIGH?"), move |body| {
            let high_limit = voltage(body)?;
            let v = values.lock().unwrap();
            let offset = &v.offset * 2u8;
            let peak = &v.peak * 2u8;
            let lower = &offset - &v.amplitude;
            let upper = &offset + &v.amplitude;
            required(
                v.amplitude >= v.min_amp
                    && upper <= peak
                    && lower >= -peak
                    && lower >= &v.low_limit * 2u8
                    && upper <= high_limit * 2u8,
                "Requested or current voltage exceeds the configured AFG envelope",
            )
        });
        Ok(())
    }

    fn set_number(&self, plan: &mut Plan, path: String, value: f64, tolerance: f64, reply: bool) {
        let wire = real(value);
        complete(plan, format!("{path} {wire}"));
        query(plan, format!("{path}?"), move |body| {
            let received = number(body)?;
            if reply {
                confirm((received - value).abs() <= tolerance)?;
            } else {
                confirm(readback_bounds(value, tolerance).contains(&received))?;
            }
            Ok(reply.then_some(CatalogReply::Amplitude(AmplitudeReading {
                value: received,
                unit: AmplitudeUnit::Vpp,
            })))
        });
    }
}

impl Engine for Core {
    type Check = Check;
    fn operations(&self) -> BTreeSet<Operation> {
        operations()
    }
    fn requirements(&self, _: CatalogOperation) -> MessageCapabilities {
        MessageCapabilities {
            max_body_bytes: 256,
            bounded_queries: true,
            exclusive_session: true,
            ..Default::default()
        }
    }
    fn can_recover(&self) -> bool {
        false
    }

    fn prepare(&self, request: &CatalogRequest) -> Result<Plan> {
        use CatalogRequest::*;
        let mut plan = Vec::new();
        self.identity(&mut plan, matches!(request, QueryIdentity));
        if matches!(request, QueryIdentity) {
            return Ok(plan);
        }
        if self.model == Model::Afg31022 {
            guard(&mut plan, ":SEQC:STAT?".into(), |body| {
                required(!bit(body)?, "Require the AFG31022 Basic mode")
            });
        }
        let model = self.model;
        let shape = self.source("FUNC:SHAP?");
        let frequency = self.source("FREQ:FIX?");
        let ramp = self.source("FUNC:RAMP:SYMM");
        match *request {
            FunctionGeneratorReadFrequency => {
                self.continuous(&mut plan);
                query(&mut plan, frequency, |body| {
                    let value = number(body)?;
                    if value <= 0. {
                        return Err(parse());
                    }
                    Ok(quantity(value, Unit::Hertz))
                });
            }
            FunctionGeneratorReadOffset => {
                query(&mut plan, self.source("VOLT:OFFS?"), |body| {
                    Ok(quantity(number(body)?, Unit::Volt))
                });
            }
            FunctionGeneratorReadAmplitude => {
                let selected = Arc::new(Mutex::new(AmplitudeUnit::Vpp));
                let writer = selected.clone();
                guard(&mut plan, self.source("VOLT:UNIT?"), move |body| {
                    *writer.lock().unwrap() = unit(body)?;
                    Ok(())
                });
                query(&mut plan, self.source("VOLT:AMPL?"), move |body| {
                    Ok(Some(CatalogReply::Amplitude(AmplitudeReading {
                        value: number(body)?,
                        unit: *selected.lock().unwrap(),
                    })))
                });
            }
            FunctionGeneratorReadRampSymmetry => {
                self.continuous(&mut plan);
                guard(&mut plan, shape, |body| {
                    required(
                        Shape::read(body)? == Shape::Ramp,
                        "Select a ramp before reading symmetry",
                    )
                });
                query(&mut plan, format!("{ramp}?"), |body| {
                    let value = number(body)?;
                    if !(0. ..=100.).contains(&value) {
                        return Err(parse());
                    }
                    Ok(quantity(value, Unit::Percent))
                });
            }
            FunctionGeneratorSetWaveform { waveform } => {
                let desired = match waveform {
                    Waveform::Sine => Shape::Sine,
                    Waveform::Square => Shape::Square,
                    Waveform::Ramp => Shape::Ramp,
                    _ => return Err(unsupported("Qualified waveforms are sine, square and ramp")),
                };
                self.setup(&mut plan);
                self.peer_off(&mut plan);
                self.vpp(&mut plan);
                guard(&mut plan, shape.clone(), |body| {
                    Shape::read(body)?;
                    Ok(())
                });
                let previous = Arc::new(Mutex::new(0.));
                let writer = previous.clone();
                guard(&mut plan, frequency.clone(), move |body| {
                    let value = number(body)?;
                    required(
                        (1e-6..=model.max_frequency(desired)).contains(&value),
                        "Current frequency is outside the requested AFG waveform range",
                    )?;
                    *writer.lock().unwrap() = value;
                    Ok(())
                });
                complete(
                    &mut plan,
                    format!("{} {}", self.source("FUNC:SHAP"), desired.wire()),
                );
                guard(&mut plan, shape, move |body| match Shape::read(body) {
                    Ok(observed) => confirm(observed == desired),
                    Err(error) if error.kind == ErrorKind::UnsupportedOperation => Err(mismatch()),
                    Err(error) => Err(error),
                });
                guard(&mut plan, frequency, move |body| {
                    confirm(number(body)? == *previous.lock().unwrap())
                });
            }
            FunctionGeneratorSetFrequency { hz } => {
                in_range(hz, 1e-6, model.max_frequency(Shape::Sine))?;
                self.setup(&mut plan);
                self.peer_off(&mut plan);
                guard(&mut plan, shape, move |body| {
                    required(
                        hz <= model.max_frequency(Shape::read(body)?),
                        "Frequency exceeds the selected AFG waveform range",
                    )
                });
                self.set_number(
                    &mut plan,
                    self.source("FREQ:FIX"),
                    hz,
                    5e-7_f64.max(hz * 5e-12),
                    false,
                );
            }
            FunctionGeneratorSetAmplitude { vpp }
            | FunctionGeneratorProgramAmplitude { value: vpp, .. } => {
                in_range(vpp, 0.02, 20.)?;
                let (tolerance, reply) = match *request {
                    FunctionGeneratorProgramAmplitude {
                        amplitude_unit,
                        maximum_error,
                        ..
                    } => {
                        required(
                            amplitude_unit == AmplitudeUnit::Vpp,
                            "Qualified programming uses Vpp",
                        )?;
                        in_range(maximum_error, 0., 20.)?;
                        if (number(&real(vpp))? - vpp).abs() > maximum_error {
                            return Err(invalid(
                                "AFG wire precision exceeds the requested amplitude error",
                            ));
                        }
                        (maximum_error, true)
                    }
                    _ => (0.00005_f64.max(vpp * 0.0005), false),
                };
                self.setup(&mut plan);
                guard(&mut plan, shape, |body| {
                    Shape::read(body)?;
                    Ok(())
                });
                self.envelope(&mut plan, Some(vpp), None)?;
                self.set_number(&mut plan, self.source("VOLT:AMPL"), vpp, tolerance, reply);
            }
            FunctionGeneratorSetAmplitudeUnit { amplitude_unit } => {
                required(
                    amplitude_unit == AmplitudeUnit::Vpp,
                    "Qualified amplitude unit selection is Vpp",
                )?;
                self.setup(&mut plan);
                complete(&mut plan, format!("{} VPP", self.source("VOLT:UNIT")));
                guard(&mut plan, self.source("VOLT:UNIT?"), |body| {
                    confirm(unit(body)? == AmplitudeUnit::Vpp)
                });
            }
            FunctionGeneratorSetOffset { volts } => {
                in_range(volts, -10., 10.)?;
                self.setup(&mut plan);
                guard(&mut plan, shape, |body| {
                    Shape::read(body)?;
                    Ok(())
                });
                self.envelope(&mut plan, None, Some(volts))?;
                self.set_number(
                    &mut plan,
                    self.source("VOLT:OFFS"),
                    volts,
                    0.0005_f64.max(volts.abs() * 0.0005),
                    false,
                );
            }
            FunctionGeneratorSetLoad { ohms } => {
                let wire = match ohms {
                    50.0 => "50",
                    n if n == HIGH_IMPEDANCE_LOAD_OHMS => "INF",
                    _ => {
                        return Err(invalid(
                            "Qualified load scaling is 50 ohms or high impedance",
                        ))
                    }
                };
                self.setup(&mut plan);
                self.vpp(&mut plan);
                complete(&mut plan, format!("{} {wire}", self.output("IMP")));
                guard(&mut plan, self.output("IMP?"), move |body| {
                    confirm(number(body)? == ohms)
                });
            }
            FunctionGeneratorSetOutputInverted { inverted } => {
                self.setup(&mut plan);
                let expected = if inverted { "INV" } else { "NORM" };
                complete(&mut plan, format!("{} {expected}", self.output("POL")));
                guard(&mut plan, self.output("POL?"), move |body| match body {
                    "INV" | "NORM" => confirm(body == expected),
                    _ => Err(parse()),
                });
            }
            FunctionGeneratorSetRampSymmetry { percent } => {
                in_range(percent, 0., 100.)?;
                if percent != (percent * 10.).round() / 10. {
                    return Err(invalid(
                        "AFG ramp symmetry must lie on the 0.1 percent grid",
                    ));
                }
                self.setup(&mut plan);
                guard(&mut plan, shape, |body| {
                    required(
                        Shape::read(body)? == Shape::Ramp,
                        "Select a ramp before setting symmetry",
                    )
                });
                self.set_number(&mut plan, ramp, percent, 1e-10, false);
            }
            FunctionGeneratorOutputEnable { enabled } => {
                if enabled {
                    self.continuous(&mut plan);
                    let observed = Arc::new(Mutex::new(Shape::Sine));
                    let writer = observed.clone();
                    guard(&mut plan, shape, move |body| {
                        *writer.lock().unwrap() = Shape::read(body)?;
                        Ok(())
                    });
                    guard(&mut plan, frequency, move |body| {
                        required(
                            (1e-6..=model.max_frequency(*observed.lock().unwrap()))
                                .contains(&number(body)?),
                            "Current waveform frequency exceeds the qualified AFG range",
                        )
                    });
                    guard(&mut plan, self.source("COMB:FEED?"), |body| match body {
                        "\"\"" => Ok(()),
                        "\"NOIS\"" | "\"EXT\"" | "\"BOTH\"" => Err(unsupported(
                            "Disable added signals before enabling AFG output",
                        )),
                        _ => Err(parse()),
                    });
                    self.envelope(&mut plan, None, None)?;
                }
                let state = if enabled { "ON" } else { "OFF" };
                complete(&mut plan, format!("{} {state}", self.output("STAT")));
                guard(&mut plan, self.output("STAT?"), move |body| {
                    confirm(bit(body)? == enabled)
                });
            }
            _ => {
                return Err(unsupported(
                    "Operation is outside the qualified AFG surface",
                ))
            }
        }
        Ok(plan)
    }

    fn decode(&self, check: Check, body: &str) -> Result<Option<CatalogReply>> {
        check(body.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::{next_higher, readback_bounds};

    #[test]
    fn readback_accepts_only_one_extra_step_at_each_end() {
        let tiny = f64::from_bits(1);
        let bounds = readback_bounds(0.5, 0.5);
        assert!(bounds.contains(&-tiny));
        assert!(!bounds.contains(&(-2.0 * tiny)));
        assert!(bounds.contains(&(1.0 + f64::EPSILON)));
        assert!(!bounds.contains(&(1.0 + 2.0 * f64::EPSILON)));
        assert!(!bounds.contains(&f64::NAN));
    }

    #[test]
    fn adjacent_bounds_preserve_signed_zero_and_extremes() {
        let tiny = f64::from_bits(1);
        for (value, higher) in [
            (f64::NEG_INFINITY, f64::MIN),
            (-1.0, -1.0 + f64::EPSILON / 2.0),
            (-tiny, -0.0),
            (-0.0, tiny),
            (0.0, tiny),
            (tiny, tiny * 2.0),
            (1.0, 1.0 + f64::EPSILON),
            (f64::MAX, f64::INFINITY),
            (f64::INFINITY, f64::INFINITY),
        ] {
            assert_eq!(next_higher(value).to_bits(), higher.to_bits());
        }
        assert!(next_higher(f64::NAN).is_nan());
    }
}
