# Qualified Tektronix AFG generation

The exact models are **AFG3022B** and **AFG31022**. Tektronix enumerates
AFG31022 in the 31000 programmer manual and in its `*IDN?` response
grammar. AFG31022B remains an unresolved designation. It is not accepted
as an identity. Evidence is manufacturer documentation and software
qualification. Physical instrument verification is pending.

## Scope and commissioning

Each binding selects one physical channel, CH1 or CH2, at an exact SCPI
endpoint. A dual-output station can use either channel. This SDK catalog's
function generator requests have no channel parameter, so the driver
does not expose two simultaneous handles to one physical instrument.
The connector owns the resolved physical instrument, including aliases,
and serializes the whole query/guard/write/readback transaction. The
host must exclude front-panel changes, concurrent external controllers,
and alternate interface use while the session operates. No transport
address scheme, VISA vendor, or USB identifier establishes that authority.

The commissioning value authorizes Basic continuous output programming,
including the documented effects on CH1 Trigger Out and the phase
relationship between CH1 and CH2. The caller owns the actual external
load, route, permissible output and independent station safety. Commission
CH1 Trigger Out independently or leave it disconnected. Tektronix ties
that connector to CH1 waveform and frequency on both families. The driver
requires both main outputs off before changing either waveform or
frequency. The caller reestablishes any required phase relationship before
use. Factory registration and model selection are passive. QueryIdentity is an
explicit command on an opened session. Opening a connector and closing the
handle sends no SCPI command. Closing releases resources according to
ownership and does not change output state. The driver sends live `*IDN?` before each operation under the same physical
transaction lease. An exact serial supplied by the caller must also match. Newer devices also
require the host's Basic commissioning and a matching live Basic response
(`SEQControl:STATe? = 0`). The return definition on 077-1488-03 p. 69
distinguishes Basic from Advanced. That entry's example conflates mode with
sequence start/stop, which is independently reported by `SEQControl:RSTATe?` on p. 70. Short/full SCPI
abbreviations on the wire below are explicit selected forms. The driver
does not write a mode transition.

## Typed production operations

| Neutral operation | Native used form and result | Restriction |
| --- | --- | --- |
| QueryIdentity | `*IDN?`, exact manufacturer/model plus serial and firmware fields | Exact TEKTRONIX model after ASCII case normalization. Prefix and suffix variants fail. |
| SetWaveform | `SOURn:FUNC:SHAP` set and query | Sine, square and ramp. Continuous, both outputs off, Vpp, concurrent controls off, current frequency within the target range. Verify shape and unchanged frequency. |
| ReadFrequency / SetFrequency | `SOURn:FREQ:FIX` query / set with readback | Continuous. Setting requires both outputs off and waveform-specific limits. |
| ReadAmplitude | `SOURn:VOLT:UNIT?` and `SOURn:VOLT:AMPL?` | Returns the reported Vpp, Vrms or dBm setting. |
| SetAmplitude / ProgramAmplitude | `SOURn:VOLT:AMPL` set and query | Vpp mode, selected output off, configured load and combined peak limits. ProgramAmplitude accepts Vpp and uses the caller's maximum error. |
| SetAmplitudeUnit | `SOURn:VOLT:UNIT VPP` and query | Explicit transition to Vpp with the selected output off, other channel uncoupled. |
| ReadOffset / SetOffset | `SOURn:VOLT:OFFS` query / set with readback | Volts. Setting requires Vpp, selected output off, configured load and combined peak limits. |
| SetLoad | `OUTPn:IMP` set and query | Requires live Vpp mode and the selected output off. Choose 50 Ω or the driver-specific finite sentinel `9.9e37`, which sends `INF`. Reading the selection back verifies scaling for the expected external load. The instrument may rescale amplitude, offset, and high/low settings. Both manuals document this effect. Read or reprogram levels after changing load as needed. Output enable requalifies the current settings and limits. |
| SetOutputInverted | `OUTPn:POL` set and query | Explicit normal/inverted polarity change with selected output off. |
| SetRampSymmetry / ReadRampSymmetry | `SOURn:FUNC:RAMP:SYMM` set and query | Continuous ramp, setting 0 to 100% in 0.1% increments with selected output off. |
| OutputEnable | `OUTPn:STAT` set and query | Explicit selected-output transition. Enable requires continuous supported waveform, verified load, Vpp and level envelope. Disable is permitted with the exact identified instrument in Basic mode, regardless of those waveform and level checks. |

The driver requires a bounded complete-message host with capacity at least
256 bytes and exclusive physical-device sessions. The actual host's
operation gate remains authoritative. Setters use a checked `*OPC?`
followed by a typed property readback. Results confirm the final reported
state even when the property already had the requested value. The engine does not read or clear
the global error queue, send reset, retry a partial write, or restore
settings. Verification concerns instrument-reported state. It does not
measure delivered voltage or demonstrate external electrical isolation.

Continuous sine range is 1 µHz to 25 MHz for each model. Square limits are
12.5 MHz on AFG3022B and 20 MHz on AFG31022. Ramp limits are 250 kHz and
500 kHz respectively, both starting at 1 µHz. The qualified voltage
intersection uses 20 mVpp through 10 Vpp at 50 Ω and 40 mVpp through
20 Vpp at high impedance. It enforces `abs(offset)+Vpp/2 <= 5 V` or
`<= 10 V` respectively, plus live programmed high/low limits. The
manufacturer documents wider amplitude ranges at the low end. Only
these two load selections are exposed initially. Programmable
intermediate load scaling stays deferred. AFG31022 must be in Basic mode
even if a separate Advanced sequence also uses the word “Continuous.”

For changes that could propagate between channels, the driver checks
frequency and voltage concurrent settings on both channels and refuses
an enabled relationship. Continuous mode is verified with
`SOURn:RMOD?` on AFG31022 and the fixed frequency, burst, AM, FM, PM,
FSK and PWM query states on AFG3022B. Added signal mixing must be off
before output enable. All configuration operations require selected
output off. They never turn it off implicitly.

### Setting verification

Scalar replies are bounded complete ASCII bodies. Numeric settings consume
bare decimal/integer or exponential values using `.` as the decimal
separator, optional sign and exponent. Unit-bearing replies, NaN,
infinity and extra text fail parsing. The amplifier unit comes from its
own query, which accepts `VPP`, `VRMS`, or `DBM`. Status, completion and
mode-switch bits use `0` and `1`. Modulation, polarity, and waveform
tokens use the documented abbreviations. A recognized unsupported waveform
or mode is a live refusal. Bench confirmation of actual response framing
and unit behavior is pending.

Numeric setters emit 12 significant decimal digits in scientific
notation. These are software comparison limits for instrument-reported
settings. Electrical tolerance and calibration require measurements.
Ordinary checked settings use an inclusive interval around the requested
value. Expand each binary64 endpoint outward by one adjacent
representable value to accommodate arithmetic rounding at that endpoint.
`ProgramAmplitude` uses the pinned SDK's binary64
absolute-difference rule and returns the actual reported value. A decimal
difference that appears equal to the requested tolerance can exceed it in
binary64. For example, a reported 2.1 Vpp does not satisfy a 0.1 Vpp
tolerance around a 2.0 Vpp request. The voltage envelope instead compares
the exact decimal values on the wire, including for computed upper and
lower waveform peaks. A valid peak at a programmed limit qualifies.

| Checked setting | Local inputs and live check | Success |
| --- | --- | --- |
| Waveform | Sine, square, ramp. Both outputs off, Vpp, supported present waveform and frequency within the target's range. | Requested named shape and numerically unchanged frequency. |
| Frequency | 1 µHz–25 MHz locally. After querying the current supported shape, apply its model-specific maximum. | Absolute error at most max(0.5 µHz, requested frequency × 5 × 10⁻¹²). |
| Amplitude | 0.02–20 Vpp locally. Current unit, scaling, offset and programmed high/low limits must admit the request. | Absolute error at most max(50 µV, requested Vpp × 0.0005). |
| ProgramAmplitude | Same Vpp policy; maximum error 0–20 Vpp. Check value, unit, error bound, then encoding. Refuse locally if encoding already exceeds that error. | Absolute error is at most the caller's tolerance. Return the reported Vpp. |
| Offset | −10 to +10 V locally. Check current unit, scaling, amplitude and high/low limits against the request. | Absolute error at most max(0.5 mV, absolute requested offset × 0.0005). |
| Ramp symmetry | 0–100% in steps of 0.1; continuous ramp. | Absolute error at most 10⁻¹⁰ percentage points. |
| Load, unit, polarity, output | Supported enumerator or named load. See live checks above. | Exact setting readback after `*OPC? = 1`. |

Numeric quantities and confirmed states describe the selected setting,
including when a requested value was already set. Instrument-reported
amplitude can depend on duty cycle and load. Enable rechecks actual
reported level and limits immediately before issuing a state change.

| Point of failure | Wire behavior | Subsequent use |
| --- | --- | --- |
| Invalid local argument, known conflicting metadata or missing permission | Refuse before a query or setting. | Existing successfully opened session remains usable. |
| Recognized live mismatch or unsupported state | Read-only guards may run. No state-changing command is sent. | Session remains usable after a complete reply. |
| Cancellation before any wire dispatch | Refuse without instrument traffic. | Existing session remains usable. The physical reservation stays held by the live handle. |
| Malformed, ambiguous or canceled dispatched query before a write | Stop the operation. No follow-up reset or write. | Shared SDK quarantines this handle because response framing may be uncertain. |
| Failed write attempt, completion/readback failure or cancellation after mutation | The state may already have changed. Stop immediately. | The handle stays quarantined until explicit close. Return the physical resource to command service only after the host verifies release, recovery and actual state. |
| Close | Drain active host work before terminal release. Release the owned connection once. The borrowed resource remains host-owned. | No implied output shutoff or recovery. The host keeps competing aliases blocked during active ownership. A failed release remains a fenced condition until the host establishes actual closure and safe state. |

For GPIB, compose the SDK's shared `BusCoordinator` and coordinated
connector so aliases resolve to the same board and primary/secondary
address. The coordinator holds the board from identity through readback
and keeps a poisoned device fenced across handle reopen. A coordinator
can create a resource wrapper after terminal release while the device is
fenced. Attempts to transfer commands through that wrapper fail until
the host completes its recovery procedure. The AFG catalog has no
recovery or reset operation. The host
must implement equivalent authority for non-GPIB aliases and fail if
exclusive ownership cannot be confirmed. Do not reuse a borrowed
connection through another code path before the owning host verifies
the transport state.

## Evidence and acceptance

Manual inventory and exclusions are tracked separately from the supported
catalog surface. Arbitrary memory transfers, waveform uploads, advanced
sequences and options, pulse geometry, sweep/modulation/burst, global
trigger routing, filesystem, diagnostics, event drains and reset need
separate contracts. This prevents legacy generic aliases from granting
new privileges.

The [acceptance map](../../validation/afg-coverage.md) traces individual
forms, guard refusals, resource ownership and wire ambiguity. It also
specifies the external package and Native AOT matrix and its reproducible
inputs.

- [AFG3000 Programmer Manual 077-0743-02](https://download.tek.com/manual/AFG3000-Arbitrary-FunctionGenerator-Programmer-Manual-077074302.pdf)
- [AFG3000/AFG3000C performance verification 077-0691-03](https://download.tek.com/manual/077069103_July_2019.pdf)
- [AFG31000 Programmer Manual 077-1488-03](https://www.tek.com/-/media/documents/077148803_afg31000_series_programmersmanual_nov2020.pdf)
- [AFG31000 datasheet 75W-61444-6](https://download.tek.com/datasheet/AFG31000_75W-61444-6_Datasheet_Jun2026.pdf)
- [AFG3000 quick-start manual 077-0957-02, Trigger Out and phase](https://download.tek.com/manual/077095702_July_2019.pdf#page=75)
- [AFG31000 user manual 077-1473-03, Trigger Out and phase](https://download.tek.com/manual/077147303_AFG31000_Series_User_Manual_EN_Nov2020.pdf)

## Application registration

In Rust, add the factory to the application's existing registry. Here
`connector` is an `Arc<dyn instrument_scpi::Connector>` whose sessions
meet the complete-message and exclusive ownership contract.

```rust
use instrument_api::Endpoint;
use instrument_driver_tektronix::afg::{Binding, Channel, Commissioning, Factory, Model};
use instrument_runtime::DriverRegistry;
use std::sync::Arc;

let endpoint = Endpoint { scheme: "scpi".into(), address: "generator-a".into() };
let factory = Factory::new(Model::Afg3022B, vec![Binding {
    endpoint: endpoint.clone(),
    channel: Channel::Ch1,
    commissioning: Commissioning::BasicContinuousOutputProgrammingAuthorized,
}], connector)?;
let registry = DriverRegistry::new(vec![Arc::new(factory) as Arc<dyn instrument_api::DriverFactory>])?;

use instrument_api::{catalog::CatalogRequest, Candidate, ConnectionOwnership, ExecutionMode, Selection};

let candidate = Candidate { endpoint: endpoint.clone(), identity: Default::default() };
let selection = Selection { driver_id: Some("tektronix.afg3022b".into()), ..Default::default() };
let handle = registry.open(&candidate, &selection, &Default::default(),
    ExecutionMode::Sync, ConnectionOwnership::Owned)?;
let _ = handle.invoke(CatalogRequest::QueryIdentity)?;
let _ = handle.invoke(CatalogRequest::FunctionGeneratorOutputEnable { enabled: false })?;
let _ = handle.invoke(CatalogRequest::FunctionGeneratorSetFrequency { hz: 1_000.0 })?;
handle.close(false)?;
```

Use `Model::Afg31022` for the newer model. Enabling the Rust `async`
feature and attaching a genuine `AsyncConnector` with
`with_native_connector` adds native async dispatch. SDK worker dispatch
uses the synchronous connector.

In C#, this factory is independently registered with the same SDK contract.

```csharp
using InstrumentComponents.Drivers;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Drivers.Tektronix;
using InstrumentComponents.Runtime;

var endpoint = new Endpoint("scpi", "generator-a");
var binding = new AfgBinding(endpoint, AfgChannel.Ch1,
    AfgCommissioning.BasicContinuousOutputProgrammingAuthorized);
var factory = new AfgFactory(AfgModel.Afg3022B, [binding], connector);
var registry = new DriverRegistry([factory]);
using var handle = registry.Open(new DeviceCandidate(endpoint, new()),
    new DriverSelection(DriverId: "tektronix.afg3022b"));
_ = handle.Invoke(new QueryIdentityRequest());
_ = handle.Invoke(new FunctionGeneratorOutputEnableRequest(false));
_ = handle.Invoke(new FunctionGeneratorSetFrequencyRequest(1_000));
```

Use `AfgModel.Afg31022` for the newer model. Supply an
`IAsyncScpiConnector` as `nativeConnector` for native async dispatch.
Both languages can explicitly select `tektronix.afg3022b` or
`tektronix.afg31022`. Use the same exact endpoint at open, including its
connector-resolved resource address. The address above is a host-defined
example. Use `HIGH_IMPEDANCE_LOAD_OHMS` (Rust) or
`AfgFactory.HighImpedanceLoadOhms` (C#) as the request's load selection
for High Z. Scope the gate across Basic mode checking and all model,
state, and write verification steps. Supply actual host I/O deadlines.

## Command census

Each linked CSV contains every exact-model programmer-manual entry,
including family-only entries whose exclusion must be retained in the
audit. Columns list separate write and query dispositions, source page
numbers, documented syntax, and significant interpretation constraints.
An empty form means that the detailed manual documents no such form.
Internal completion and safety guards are independently identified.
The build checks the census, annotations and duplicates with
`python3 spec/afg/check-audit.py`. To reproduce the detailed, group and
appendix heading reconciliation against the pinned PDFs, run
`python3 spec/afg/check-audit.py --manuals AFG3022B.pdf AFG31022.pdf`
with Poppler's `pdftotext` installed. The script checks both SHA-256
digests before processing the sources.

| Model | Detailed headings | Documented forms | Model-applicable forms | Used forms |
| --- | ---: | ---: | ---: | ---: |
| [AFG3022B](afg3022b-commands.csv) | 144 | 241 | 238 | 32 |
| [AFG31022](afg31022-commands.csv) | 189 | 307 | 307 | 27 |

Read the [AFG3022B evidence](afg3022b-evidence.md) and
[AFG31022 evidence](afg31022-evidence.md) for source revisions,
reconciled index entries, and documented parameter and reply caveats.

The published manuals include topics outside Basic generation. The
deferred areas include coupled pulse timing, output trigger routing and
phase synchronization, burst, sweep, modulation, arbitrary waveform
files and transfers, display, status and individual event registers,
calibration, setup storage, and instrument administration. AFG31022
also documents Advanced sequencing and optional memory and sequence
features. Adding the relevant API requires explicit run-mode,
binary-transfer, capability, or state contracts as documented in the
individual model audits. Queries such as event-register reads and
license removal have instrument side effects.
