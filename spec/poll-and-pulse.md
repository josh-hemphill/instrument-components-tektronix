# TDS1002 polling, abort and pulse-width triggering

Set the scope's commissioning to `GpibPollAndPulseTriggerPreview` to use these operations.
Applications can select it now, including for first bring-up on a real scope. It includes
everything in `QualifiedGpibNormalModeConfirmed`. That older value does not advertise the
new operations and refuses them without bus traffic, so existing applications are unaffected.

The evidence here is manufacturer manuals and synthetic transcripts. No physical scope has
been tested, so treat the first bench session as the test. Please
[report](https://github.com/josh-hemphill/instrument-components-tektronix/issues) anything
that differs from this page, with the bus transcript if you have one.

They need SDK `0.4.0-alpha.5` or later.

## Polling and abort

| Operation | Exchange | Result |
| --- | --- | --- |
| `OscilloscopePollSingle`, still running | `:BUSY?` returns 1, `*ESR?` returns 0 | `false`. The acquisition stays pending. |
| `OscilloscopePollSingle`, idle | `:BUSY?` returns 0, then the completion proof below | `true`. Capture is allowed. |
| `OscilloscopeAbortAcquisition` | `:ACQ:STATE STOP`, then state 0, not busy, SEQUENCE, DESE 255, clean ESR | The acquisition is discarded. Capture is refused. |

`BUSY?` answers while a sequence is running, so a poll does not hold the bus the way
`*OPC?` does. Idle alone is not completion, because the front-panel STOP button also
makes the scope idle. The proof therefore checks acquisition count, mode, geometry,
visible channels, probes, trigger settings and status. Any mismatch, malformed reply
or transport timeout is a fault. It is never reported as pending.

A pending result followed by an abort does not prove that no trigger occurred. The scope
can trigger between the last poll and the stop.

## Pulse-width trigger

`OscilloscopeConfigurePulseWidthTrigger` sets PULSE type and NORMAL mode, then the source,
polarity, comparison, width and level. It reads every setting back.

| Argument | Accepted |
| --- | --- |
| Source | CH1, CH2, EXT, EXT5 |
| Condition | `LongerThan` (`OUTSIDE`) and `ShorterThan` (`INSIDE`) |
| Width | 33 ns to 10 s. The scope picks the nearest width it supports, and the driver returns that value. |
| Level | The same limits as the EDGE level setter. An inverted source channel is refused. |

- `Equal` and `NotEqual` are refused before any traffic. The user manual gives them a 5%
  band that has not been qualified.
- `LongerThan` is a time-out trigger. It fires once the pulse has lasted for the set width,
  not at its trailing edge. Allow for that when placing the record.
- The manuals list a pulse trigger coupling menu but no remote command for it. The driver
  cannot set or check it. Check it on the front panel, because AC coupling distorts
  millisecond pulses.

`OscilloscopeSingle` uses the pulse trigger once it has been configured and checks the
settings again before arming. The driver never falls back to EDGE. To return to EDGE,
call a trigger mode, source, slope or coupling setter. Reset, autoset and device clear
also drop the pulse configuration. To change the level, configure the pulse trigger again.

## Bench checks to run at bring-up

Record the operator, date, firmware, module, probe, controller and the bus transcript.

1. With no signal, arm and poll. Confirm `:BUSY?` returns 1 promptly every time.
2. Abort that acquisition. Confirm the scope shows stopped, then arm again and capture.
3. Apply one trigger while polling. Confirm the first `true` matches the captured pulse.
4. Trigger as close as possible to the abort. Confirm the driver reports an abort or a fault, never stale data.
5. Press front-panel STOP while pending. Confirm a fault, not completion.
6. Configure `LongerThan` with a width between 2 ms and 10 ms. With a 50 ms record, confirm it
   triggers on a header above 10 ms and ignores 1–2 ms data bits.
7. Read back widths near 33 ns, 5 ms and 10 s to learn the real step size.
8. Repeat step 6 with the opposite polarity and with `ShorterThan`.

## Sources

[Programmer manual 071-1075-04](https://download.tek.com/manual/071107504.pdf), printed pages
2-47 to 2-51, 2-57 to 2-58, 2-170, 2-228 to 2-234 and 3-13.
[User manual 071-1064-00](https://download.tek.com/manual/071106400.pdf), printed pages 105 and 106.
Hashes are in `provenance/tds1002-manual-sources.json`. Run
`python3 spec/acceptance/poll-and-pulse.py --check` to check the transcripts.
