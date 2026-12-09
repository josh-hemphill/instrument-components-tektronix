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

The caller explicitly commissions Basic, continuous output programming
and owns the actual external load, route, permissible output and independent
station safety. Commission CH1 Trigger Out independently or leave it disconnected.
Tektronix ties that connector to CH1 waveform and frequency on both families.
A frequency change can affect the phase relationship between the main outputs. Factory registration and model selection are passive. QueryIdentity is an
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
| SetWaveform | `SOURn:FUNC:SHAP` set and query | Sine, square and ramp. Continuous, selected output off, Vpp, concurrent controls off, current frequency within the target range. Verify shape and unchanged frequency. |
| ReadFrequency / SetFrequency | `SOURn:FREQ:FIX` query / set with readback | Continuous. Setting requires selected output off and waveform-specific limits. |
| ReadAmplitude | `SOURn:VOLT:UNIT?` and `SOURn:VOLT:AMPL?` | Returns the reported Vpp, Vrms or dBm setting. |
| SetAmplitude / ProgramAmplitude | `SOURn:VOLT:AMPL` set and query | Vpp mode, selected output off, configured load and combined peak limits. ProgramAmplitude accepts Vpp and uses the caller's maximum error. |
| SetAmplitudeUnit | `SOURn:VOLT:UNIT VPP` and query | Explicit transition to Vpp with the selected output off, other channel uncoupled. |
| ReadOffset / SetOffset | `SOURn:VOLT:OFFS` query / set with readback | Volts. Setting requires Vpp, selected output off, configured load and combined peak limits. |
| SetLoad | `OUTPn:IMP` set and query | 50 Ω or the driver-specific finite sentinel `9.9e37`, which sends `INF`. This is voltage scaling for the expected external load. |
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

| Point of failure | Wire behavior | Subsequent use |
| --- | --- | --- |
| Invalid local argument, known conflicting metadata or missing permission | Refuse before a query or setting. | Existing successfully opened session remains usable. |
| Recognized live mismatch or unsupported state | Read-only guards may run. No state-changing command is sent. | Session remains usable after a complete reply. |
| Malformed reply or ambiguous transport operation | Stop at the first failure. No follow-up reset or write. | Shared SDK quarantines this handle and reports recovery required. |
| Write attempt, readback rejection or post-write failure | The state may already have changed. Stop immediately. | Follow the station recovery process and reopen only once actual transport release and state are verified. |
| Close or cancellation | Owned connection releases once after active host work drains. Borrowed connection remains host-owned. | No implied output shutoff or recovery. |

## Evidence and acceptance

Manual inventory and exclusions are tracked separately from the supported
catalog surface. Arbitrary memory transfers, waveform uploads, advanced
sequences and options, pulse geometry, sweep/modulation/burst, global
trigger routing, filesystem, diagnostics, event drains and reset need
separate contracts. This prevents legacy generic aliases from granting
new privileges.

The independent acceptance oracle exercises each supported request in
both languages and is executed in default Rust, async Rust and the four
.NET frontends. Planned fixtures cover both models and channels, exact
query order, zero traffic for invalid input, live conflict without
mutation, mismatch and ambiguous write, borrowed/owned close,
cancellation and no implicit reset/output setting. The package gate
must execute freshly built Linux and Windows x64 .NET 8 and .NET 10
Native AOT consumers and Rust default/async for the reviewed revision.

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
    endpoint,
    channel: Channel::Ch1,
    commissioning: Commissioning::BasicContinuousOutputProgrammingAuthorized,
}], connector)?;
let registry = DriverRegistry::new(vec![Arc::new(factory) as Arc<dyn instrument_api::DriverFactory>])?;
```

Use `Model::Afg31022` for the newer model. Enabling the Rust `async`
feature and attaching a genuine `AsyncConnector` with
`with_native_connector` adds native async dispatch. SDK worker dispatch
uses the synchronous connector.

In C#, this factory is independently registered with the same SDK contract.

```csharp
using InstrumentComponents.Drivers;
using InstrumentComponents.Drivers.Tektronix;
using InstrumentComponents.Runtime;

var endpoint = new Endpoint("scpi", "generator-a");
var binding = new AfgBinding(endpoint, AfgChannel.Ch1,
    AfgCommissioning.BasicContinuousOutputProgrammingAuthorized);
var factory = new AfgFactory(AfgModel.Afg3022B, [binding], connector);
var registry = new DriverRegistry([factory]);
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
The build checks the census and duplicates with `python3 spec/afg/check-audit.py`.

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
