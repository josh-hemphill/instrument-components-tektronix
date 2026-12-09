# Qualified AFG acceptance

The shared oracle contains 238 scenarios across both models and both
commissioned channels. Its expected traffic derives from the two Tektronix
manuals and the commissioned subset in [the AFG guide](../spec/afg/README.md).
The following suffixes follow `tektronix.afg3022b|C1|`, `...|C2|`,
`tektronix.afg31022|C1|` or `...|C2|` unless a model is specified.

| Obligation | Shared exact-wire case or direct proof |
| --- | --- |
| Exact identity and passive admission | `QueryIdentity`, `UnverifiedIdentityPreventsConfiguration`, `MalformedIdentityPreventsConfiguration`; direct proofs for supplied serial, explicit selection, known conflicting metadata, duplicate endpoint, wrong/undefined binding, ownership, undeclared capabilities, max-body capacity, and usable sessions after complete guards. Both qualified models register alongside the legacy family in each runner's passive identity proof. |
| Basic and continuous | Modern `AdvancedModePreventsBasicConfiguration` and `BasicModulationPreventsContinuousConfiguration`. Legacy `BurstPreventsContinuousConfiguration`; all positive legacy transcripts exercise fixed frequency and the six modulation/burst checks. |
| Waveform and frequency | `SetWaveform`, `SetSineWaveform`, `SetSquareWaveform`, `CurrentFrequencyPreventsTargetWaveform`, `ShapeChangedFrequency`, `ReadFrequency`, `SetFrequency`, `SquareFrequencyOutsideModelLimit`, `FrequencyAllowsLowerQuantizationBoundary`, `FrequencyAllowsUpperQuantizationBoundary`, `FrequencyRejectsBeyondQuantizationBoundary`, `DocumentedHaversineReply`, `InvalidFrequencyNoTraffic`. Shape-change or readback failures send no recovery command. |
| Output gating and channel independence | `LiveOutputPreventsConfiguration`, `PeerOutputPreventsFrequencyChange`, `PeerCouplingPreventsConfiguration`; the shared setup checks both channels' voltage and frequency concurrency. |
| Units, amplitude, offset | `ReadAmplitude`, `ReadDbm`, `SetAmplitude`, `ProgramAmplitude`, `ProgramAmplitudeWireCannotMeetTolerance`, `ProgramAmplitudeValuePrecedesUnitValidation`, `ProgramAmplitudeInclusiveReadbackTolerance`, `ProgramAmplitudeReadbackOutsideTolerance`, `ProgramAmplitudeUsesSdkBinaryTolerance`, `SetAmplitudeUnit`, `ReadOffset`, `SetOffset`, `OffsetIncludesRoundedReadbackBoundary`. |
| Load, polarity and ramp | `SetLoad`, `Set50Ohms`, `LoadRequiresVpp`, `UnsupportedOhmsNoTraffic`, `SetOutputInverted`, `SetNormalPolarity`, `ReadRampSymmetry`, `SymmetryRequiresRamp`, `SetRampSymmetry`, `InvalidRampGridNoTraffic`. |
| Explicit output control and electrical guards | `OutputEnable`, `DisableOutput`, `AddedSignalPreventsEnable`, `PeakEnvelopePreventsEnable`, `TighterLiveLimitsPreventEnable`, `CurrentFrequencyPreventsEnable`, `EnableQualifiedHighImpedance`, `HighImpedancePeakPreventsEnable`, `EnableExactDecimalVoltageLimits`, `EnableRefusesOutsideDecimalVoltageLimits`, `ExplicitVppRequiredBeforeEnable`, `UnsupportedLiveLoadPreventsEnable`. These cases include the ideal combined peak envelope and the stricter programmed min/max comparison. |
| Post-write mismatch and ambiguity | `UnexpectedStateAfterDisable`, `MalformedStateAfterDisable`, `CompletionRefusalDoesNotReadBack`; direct tests isolate attempted write timeout, completion timeout, malformed identity, failed readback, and a subsequent quarantined operation without transfer. |
| Resource release and cancellation | Direct `afg_proof` / `AfgProof` tests for owned and borrowed close and for native pre-dispatch and pending post-write cancellation. Both proofs bind physical aliases and a neighboring address through the SDK coordinator. They exercise denial of alias ownership until release, ordering through a checkpoint held at completion, clean alias reopen, and failure fencing across reopen with the neighbor still operable. |
| Application path | `ApplicationExample` executes the guide's explicit model/channel registration, live identity, output disabled, frequency set with verified readback and resource-only close. The runner compiles and executes this path from both a source-generated and a packed external consumer. |
| Existing behavior | The original 118 generic cases run unchanged, including `tektronix.afg31000`. TDS1002's independent 346-case shard and the separate procedure and extended proofs are preserved. |

Checked close during active host work and failed physical release are
shared SDK behavior. The independently tested AFG adapters delegate to
the SDK's procedural devices and coordinated connectors without a
vendor close path. The pinned SDK Rust
`native_request_close_is_callback_free_and_retains_first_policy` and
`close_failure_retires_once_releases_alias_and_requires_addressed_recovery`
and C#
`DirectProceduralDisposeRemainsRetriableWhenNativeOperationIsActive`,
`ConcurrentCheckedClosersObserveTheFirstAcceptedIntentAndOutcome`, and
`QuiescentCloseFailureReleasesAliasReservationButPoisonsDevice`
exercise those transitions. The Rust provider test also checks release
failure handling for both async modes. The AFG pending-readback and
alias-reopen proofs exercise the same connector and runtime APIs.
[Rust runtime tests](https://github.com/josh-hemphill/instrument-components/blob/7d2d6e78b0935955bd066e9608f051cba1997f6d/crates/instrument-runtime/tests/provider_boundaries.rs) ·
[Rust coordinator tests](https://github.com/josh-hemphill/instrument-components/blob/7d2d6e78b0935955bd066e9608f051cba1997f6d/crates/instrument-scpi/tests/bus_coordination.rs) ·
[C# close tests](https://github.com/josh-hemphill/instrument-components/blob/7d2d6e78b0935955bd066e9608f051cba1997f6d/dotnet/tests/InstrumentComponents.Runtime.Tests/CheckedCloseRegressionTests.cs) ·
[C# coordinator tests](https://github.com/josh-hemphill/instrument-components/blob/7d2d6e78b0935955bd066e9608f051cba1997f6d/dotnet/tests/InstrumentComponents.Runtime.Tests/BusCoordinationTests.cs) ·
[Pinned SDK producer](https://github.com/josh-hemphill/instrument-components/actions/runs/47897466751)

## Reproduce and verify

1. Run `python3 spec/afg/check-audit.py` for the reviewed inventory and
   add `--manuals AFG3022B.pdf AFG31022.pdf` to verify the pinned manual
   digests plus the detailed, grouped and legacy appendix projections.
2. Run `python3 spec/acceptance/build-afg-oracle.py --check` and
   `python3 spec/acceptance/compose.py --check`. The SDK generator's
   `instrument-driver generate-tests --input cases.json --output-dir generated --check`
   verifies derived source. The [locked SDK cohort](sdk-cohort.json)
   identifies the exact producer and checksums for the generator and
   independent package proof.
3. The [package workflow](../.github/workflows/ci.yml) executes the
   generated and packed external consumers in Rust default and async
   modes. It compiles and runs Native AOT on Linux x64 and Windows x64
   for .NET 8 and .NET 10 with the sync, native async, worker async and
   worker sync dispatch paths. Require successful checks and attached
   package receipts at the reviewed commit, including the expected
   rejection of the trimming-warning probe.

These are software transcripts and simulated fault/transport tests.
Instrument firmware, electrical output and response framing still need
physical verification.
