# TDS1002 acquisition — development revision 6

This document describes development source. It is not a published-package or hardware-validation claim. Use the exact non-B **TDS1002**, with a commissioned TDS2CM/TDS2CMA/TDS2CMAX GPIB module and frozen, physically matched voltage-probe factors per channel. TDS2MEM does not provide GPIB. TDS1002A/B/C and TPS behavior are not inferred. Exact TEKTRONIX and TDS1002/TDS 1002 identities remain passive hints. Open/close never probe or actuate.

Primary references: [programmer guide 071-1075-04](https://download.tek.com/manual/071107504.pdf), pp. 2-8,2-29–37,2-64–67,2-151,2-223–229,2-249–252 and waveform-preamble chapter; [user manual 071-1064-00](https://download.tek.com/manual/071106400.pdf), pp. 102–103; [service manual071-1076-02](https://download.tek.com/manual/071107602.pdf). AUTOSet EXECute is printed2-55 of071-1075-04. The later [077-0444-01](https://download.tek.com/manual/077044401.pdf) AppendixC supplies the ACLINE reserved-word spelling. Native query spellings without an exact captured reply remain synthetic manual-derived compatibility choices, not hardware observations.

Original TDS2CM compatibility is now resolved by the exact-model [Extension Module Installation table063-2644-02](https://download.tek.com/manual/063264402.pdf#page=2), released2003-09-08: page2 explicitly marks TDS2CM compatible with TDS1002. Tektronix qualifies the pairing as discontinued and does not guarantee EMI specifications. This is functional installation/protocol evidence, not physical validation or an EMI claim. The programmer guide071-1075-04 cover, convention, Table1-2 and Table2-1 corroborate GPIB; its Table1-1 port summary omits CM but does not prohibit it. All three CM/CMA/CMAX values are admitted under the existing explicit qualified GPIB commissioning; Unknown, MEM and undefined enum values remain rejected. No new firmware minimum is inferred: the legacy FV≥1.09/CMV≥1.04 restrictions apply to TDS210/220, not TDS1002. Module choice follows the physical label/commissioned configuration, never the ambiguous CM token in ID?/*IDN? replies. See [the module decision record](models/TDS1002-MODULE-COMPATIBILITY.md).

## Framing and state ownership

All guarded operations send HEAD OFF and VERB ON, check DESE=255 and a clean event register, then verify final ESR. These writes establish framing; even a later well-formed live-setting refusal is a postwrite failure requiring recovery. A structurally invalid request is rejected before these writes. Reading ESR consumes it. The host must enforce finite deadlines; unsuitable normal triggers may never arrive.

Single, WaitSingle and CaptureWaveform require ExclusiveSession across operations. Capture additionally requires native END, raw bytes and enforceable bounded queries. An independently created host must assert and enforce unique physical ownership; the standard shared GPIB coordinator does so across aliases. Settings, scalar acquisitions, autoset, stop, errors and addressed clear invalidate capture freshness. Configuration changes outside the owned session invalidate commissioning assumptions.

| API | Native sequence and postcondition |
|---|---|
| Single | Guard MAIN/YT/EDGE/NORMAL, legal timebase, acquisition mode/count and displayed channels; STOP; STOPA SEQ; verify SEQUENCE; RUN. Starts an owned pending epoch, without waiting. |
| WaitSingle | Require an owned pending epoch; bounded OPC=1, STATE=0, STOPA=SEQUENCE, unchanged mode and NUMACQ=1 or requested averaging count, clean ESR. Produces a completed capture epoch. |
| PollSingle, AbortAcquisition, ConfigurePulseWidthTrigger | Need `GpibPollAndPulseTriggerPreview` commissioning. See [polling, abort and pulse width](poll-and-pulse.md). |
| CaptureWaveform(channel) | Require an owned completed epoch and displayed source; recheck frame state/timebase/probe, configure ASC/width1/start1/stop2500, verify source/bounds/preamble, read full CURVE and recheck stopped acquisition/count/ESR. |
| SetAcquisitionMode | SAMPLE, AVERAGE or PEAKDETECT. Peak requires timebase≥5 µs/div; faster timebases fall back to SAMPLE and are rejected. |
| SetAverageCount | Exactly4,16,64,128; verify native NUMAVG. |
| Autoset(settle_seconds) | AUTOSET EXECUTE (documented AUTOS EXEC abbreviation); caller-selected .001–60 s cancellation-aware settle, then status proof. No undocumented OPC completion guarantee. Autoset changes trigger/channel/acquisition settings. |
| Run/Stop | Explicit native control. Neither is an electrical safe-shutdown operation. |

Scalar Vpp/frequency measurements remain separate fresh acquisitions: stop, select SAMPLE/SEQUENCE, acquire, wait, verify, and read the immediate measurement. They do not reuse a completed waveform epoch or claim coherence with a separately captured record.

## Full calibrated record

CURVE is exactly2500 signed int8 ASCII codes, with no binary block/header or extra records. Maximum raw message is12500 bytes including the final LF. The non-B programmer guide explicitly specifies LF+EOI over GPIB; CRLF is rejected for this command. Raw EOI preserves bytes independently of the host's text terminator handling.

Read and validate BYT_NR=1, BIT_NR=8, ENCDG=ASC, NR_PT=2500, PT_OFF=0, matching quoted XUNIT s and YUNIT Volts, finite XINCR>0, XZERO, YMULT≠0, YOFF and YZERO. Probe scaling is already included by the device and is not multiplied again. Calibration is `t=XZERO+XINCR*(index−PT_OFF)` and `v=(code−YOFF)*YMULT+YZERO`.

SAMPLE and AVERAGE return2500 time/voltage pairs. PEAKDETECT requires PT_FMT=ENV and returns1250 interval starts,one shared bin duration of2*XINCR applying to all 1250 bins, and2500 ordered min/max voltages. Extrema share an interval; no within-bin temporal order is invented. Negative YMULT is handled by ordering physical extrema after conversion. Arrays are owned and bounded. No wall-clock origin, analog input protection, physical accuracy or cross-instrument coherence is inferred.

## Trigger and channel controls

Trigger mode supports AUTO/NORMAL; trigger type for these controls is EDGE. Source supports CH1,CH2,EXT,EXT5 and AC LINE. The setter uses the primary non-B manual's spaced AC LINE. Read guards accept AC LINE/ACLINE because later manual reserved-word spelling differs; bare LINE/ACL replies have not been verified. The local API LINE token maps to the documented write spelling.

Slope supports positive/negative. Coupling supports AC,DC,HFREJ,LFREJ and NOISEREJ. NOISEREJ is low-sensitivity DC hysteresis, not exclusively a channel trigger option. AC Line fixes coupling DC and level0, so these mutable edge-setting operations refuse that source rather than claiming that a requested change took effect.

Trigger-level programming checks EDGE and live source first. CH1/CH2 query only the selected channel's probe, scale, position and inversion. The qualified subset requires a centered, noninverted internal source and permits ±8 displayed divisions; it never consults an unrelated channel. EXT permits±1.6 V, EXT5±8 V without channel queries. Readback must equal the requested numeric setting as well as lie in range. Undocumented rounding is not assigned a fabricated tolerance; an unequal realized setting is a failed exact setter, not success.

Per-channel position uses displayed divisions, actual scale and declared probe factor. BNC scale2–200 mV/div gives a±2 V native position range; above200 mV through5 V/div gives±50 V. Read and write validation uses this scale-dependent range. SetPosition verifies requested readback; ReadPosition returns observed divisions. Existing scale setter uses the documented coarse scale table; position can read an actual fine scale. Inversion uses ON/OFF. Channel display, AC/DC/GND coupling, full/20 MHz bandwidth and timebase controls remain explicit. SetTimebase rejects a peak-detect fallback. Native rounding mismatches and malformed text are distinguished consistently in Rust/C#.

## Recovery, exclusions and executable evidence

DeviceClear is explicit addressed recovery and invalidates epochs. ClearStatus discards event/status state but is not stream recovery. Generic Recover does not infer addressed clear or reset. Close preserves instrument outputs/settings and only releases ownership/resources.

Adjacent delayed-window/XY, MATH/REF, cursor/screen-image transfer, binary waveform transfer, video trigger families are excluded until their own complete frame/state contracts are qualified. The main-channel sample and peak-envelope APIs do not claim support for those modes. Firmware and communication-module applicability remain commissioning assertions, not automatic discovery.

Independent scalar/control cases are in cases.json and their original manual-derived oracle shards. Full-frame, acquisition/trigger, malformed records, calibration boundaries and stale-setting cases are in validation/extended-cases.json. Generated fixtures contain static source for Native AOT. The same registered sync/native/worker corpus and per-exchange injected timeouts run from source and packed validation consumers. Core coordinator tests separately prove alias/board concurrency and cancellation. Matching-revision Linux/Windows x64 .NET8/10 source and packed Native AOT runs, generator drift checks and Council acceptance remain delivery gates. No test in this package establishes physical bench evidence.

## Trigger holdoff extension

`OscilloscopeSetTriggerHoldoff(seconds)` and `OscilloscopeReadTriggerHoldoff` use `:TRIG:MAIN:HOLD:VAL` / `?`, qualified by 071-1075-04 printed2-227. Bounds are500 ns–10 s inclusive. Set validates bounds and exact round-trip through the SDK12-significant-digit NR3 wire subset before any traffic, then writes that value, and requires exact observed readback; quantization or collateral mismatch is not accepted as an exact setting. Read returns a Second quantity and rejects malformed, nonfinite, underflowed or out-of-range native values. These are setting readbacks, not measured timing accuracy. Set invalidates pending/completed acquisition epochs; read preserves a completed owned epoch, and is refused while a single acquisition is pending. Both retain normal status/framing checks. Shared cases cover both endpoints, neighboring refusals, malformed/native bounds, mismatch, epoch preservation/invalidation and all exchange-timeout boundaries.

Trigger-level readback accepts the documented plain decimal example as well as exponent notation, but a nonzero lexical mantissa that underflows to positive or negative zero is Parse and requires recovery. A true zero mantissa with an extreme exponent remains zero.

The existing exact trigger-level and channel-position setters use the same checked12-significant-digit wire formatter as holdoff. Values that would lose information in SDK serialization fail InvalidArgument before framing writes or live queries, preserving a usable handle. Live bounds and native realized-setting mismatch checks remain in force; this is an explicit SDK wire subset, not an inferred device quantum. Same-handle follow-up proofs cover positive/negative and adjacent-double refusals in all four frontends.
