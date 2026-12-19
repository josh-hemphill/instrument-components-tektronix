# Check the driver release declarations

Run from this repository's root with Python 3.12+ and an LF checkout.
The offline checks read the exact bytes of the SDK cohort file.

```sh
python3 validation/driver_release.py --tag driver-v0.4.0-alpha.4
python3 validation/test_driver_release.py -v
```

Expect `0.4.0-alpha.4` and four passing tests. The preview workflow uses
this default mode. It accepts only the pinned alpha.4 declarations and
SDK cohort. The test suite also rehearses a coordinated 0.4.0 stable
candidate in temporary files with synthetic evidence.

## Stable rehearsal

In a trusted, separately prepared candidate checkout, align the package
settings, Cargo version, production and development SDK pins, .NET project
version and exact Scpi package reference. Obtain a new SDK producer record
in `validation/sdk-cohort.json`. The SDK reviewer must supply an independent
JSON file containing exactly the following fields.

```json
{
  "version": "0.4.0",
  "sourceCommit": "<40 lowercase hex characters>",
  "cohortSha256": "<64 lowercase hex characters>"
}
```

Use the coordinated SDK and driver version, SDK source commit and SHA-256
of the entire reviewed cohort file. Keep the approval separate from the
checkout. Never generate approval from the inputs under test.

```sh
python3 validation/driver_release.py --tag driver-v0.4.0 --stable-candidate /path/to/approval.json
```

Require exit zero and exactly `0.4.0` on stdout. This fails against the
current preview. The check trusts the approval and inspects literal direct
dependencies and producer status. It does not verify signatures, artifact
origin, expiry, target-specific dependencies, resolved builds or hardware.

Before any release, independently verify the producer and artifacts, update
the pinned reusable workflow and validation references, rebuild package
proofs on both platforms and frameworks, and refresh all-five composition
locks. Review the new pins together. Stable publication requires a separate
workflow change and release approval. Neither command publishes or tags.
