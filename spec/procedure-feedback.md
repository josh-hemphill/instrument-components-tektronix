# TDS1002 procedure controls

The published `0.4.0-alpha.3` driver includes these additions for the original TDS1002 with commissioned TDS2CM, TDS2CMA or TDS2CMAX GPIB normal mode and declared physical probe factors. The evidence consists of manufacturer manuals and executable software fixtures. Hardware validation remains pending.

Trigger-level validation uses exact canonical decimal arithmetic against `(-8-position)*scale <= volts <= (8-position)*scale`, selected channel, actual scale/probe/position and non-inverted triggering. It admits exact documented endpoints, including shifted high-probe envelopes, and refuses the immediately outside representable request. Vertical-position bounds use actual BNC scale and exact products; both channels have independent position. Impossible/malformed live replies are typed failures, including very large NR3 values in .NET.

## Horizontal position by view

For the original TDS1002, `OscilloscopeSetHorizontalPosition` and
`OscilloscopeReadHorizontalPosition` use the instrument’s current view.
The driver reads the view before choosing the position. A position request
does not switch views.

| Current view | Position write and readback | Scale used for position limits | Acquisition timebase |
| --- | --- | --- | --- |
| Main | `:HOR:MAIN:POS` and `:HOR:MAIN:POS?` | Main | Main |
| Window | `:HOR:DEL:POS` and `:HOR:DEL:POS?` | Delayed | Delayed |
| Zone | `:HOR:DEL:POS` and `:HOR:DEL:POS?` | Delayed | Main |

**Porting a legacy procedure.** Use main position for a trigger offset in
Main view. If an existing procedure must change the delayed position while
keeping Main active, that operation is unsupported. Substituting an ordinary
position write would move the main trigger offset. If the procedure permits
a view change, use `OscilloscopeSetHorizontalView` to select Zone to keep
acquiring on the main timebase, or Window to acquire on the delayed timebase.
Then set the delayed position. Check the returned position in seconds. The
driver reports the instrument’s readback, which can differ from the requested
value. Returning to Main requires a separate view change.

`OscilloscopeSetDelayedTimebaseScale` changes seconds per division.
It cannot set a position in seconds. `OscilloscopeReadTimebaseScale` always
reads the main scale, and `OscilloscopeReadDelayedTimebaseScale` always
reads the delayed scale.

The minimum position is −4 times the editing scale. The maximum is 20 ms at
up to 10 ns/div, 50 ms above 10 ns/div through 100 µs/div, and 50 s above
100 µs/div. In AUTO trigger mode, the driver refuses position edits at an
acquisition timebase of 100 ms/div or slower. In Zone, check that condition
against the main scale even though the position limits use the delayed scale.

The delayed scale setter rejects a target above the main scale. When changing
the main scale, the driver checks that the delayed scale stays unchanged if
the driver owns it or the view is Window or Zone. This check covers the scale
only. In Main view, a factory default delayed scale can follow a faster main
scale. Peak Detect requires an acquisition timebase of at least 5 µs/div.

## Readback and acquisition checks

Read-only prospective guards precede HEAD/VERB normalization, preserving a completed epoch on benign refusal. Scalar decoding accepts exact matching short/full headers and documented arguments, including MAI in MAIN paths; it rejects wrong-channel/path headers, repeated colon/query markers and extra records. Settings and post-change collateral/view/mode checks remain explicit. Probe setters restore only the physically declared1/10/100/1000 factor; read reports actual valid display state. Reset uses *RST, *OPC? and error-bit-aware ESR proof, restores running/AUTO/EDGE/probe10 defaults, invalidates acquisition intent and does not repair an uncertain message stream.

Single/Wait/Capture retains an owned epoch with full view, both scales/positions, mode/average, visibility and commissioned probes. Single validates both observed positions against their corresponding scales and refuses WINDOW DEL>MAIN before framing writes. Wait and capture prove the geometry again; Capture also rechecks mode, geometry, visibility and probes after CURVE. Full2500-point calibrated time/voltage data preserves WFMPRE XZERO/XINCR, delayed origins and peak-envelope representation. It is not forced into a centered MAIN axis. Missing exclusive transport is rejected before acquisition.

Primary source: Tektronix TDS200/TDS1000/TDS2000 Series Digital Oscilloscope Programmer Manual, [071-1075-04](https://download.tek.com/manual/071107504.pdf), printed2-135–141 and2-248–259. Position bounds are corroborated by the own-model [user manual071-1064-00](https://download.tek.com/manual/071106400.pdf), printed76,90–92,154,156; [071-1858-01](https://download.tek.com/manual/071185801.pdf) is supplementary only. Applicable command entries include HORizontal:MAIn/DELay:SCAle/POSition, HORizontal:VIEW, ACQuire:MODe/STOPAfter, TRIGger:MAIn:MODe/TYPe and *RST; command abbreviations are model-specific. Existing manual hashes/provenance remain in `provenance` and the acceptance source records. No command borrowed from TDS1002B/TDS1002A is used to qualify this model.

`validation/procedure-cases.json` supplies shared independent success, boundary, malformed-header, impossible-readback, reset and mode-transition cases. Independent WINDOW sample/envelope tapes carry distinct MAIN/DEL scales and a 2.975ms origin, with same-epoch geometry/probe/mode drift negatives. Default-feature Rust builds execute the same shared procedure cases. Both languages execute actual factories in sync/native/worker modes, alongside the preserved base and extended suites and injected timeout paths. `spec/acceptance/reproduce-tds1002.py` reproduces the migrated base tape bytes. The package workflow uses the exact reviewed SDK commit for generated/packed .NET8/10 Linux/Windows x64 Native AOT checks; inspect current PR results before claiming qualification. Managed OpenTAP direct/save-reload/abort evidence belongs to the neutral SDK. Applications must update the SDK, driver and step packages together and follow the SDK application migration guide.

The Rust implementation uses exact-pinned num-bigint0.4.8 for local guard arithmetic; it adds no dependency to core production packages. Its dependency closure is included only in the SDK development cache feed for offline package proof.

The external package-only OpenTAP adoption lane now composes actual factories with the SDK step package: 28 direct/loaded sync/native scenarios per supported OS/framework cell, two loaded missing-capability refusals, ordered intermediate/final result assertions and exact fresh-feed/runtime receipts. See `validation/opentap/README.md`; this managed integration evidence complements the separate Native AOT driver proof.
