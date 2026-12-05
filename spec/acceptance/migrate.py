"""Replay the documented TDS1002 fixture migration against the alpha.2 inputs."""

import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path


BASE = "spec/acceptance/tds1002.catalog-cases.json"
FIXTURE = "spec/acceptance/tds1002-fixture.json"
EXTENDED = "validation/extended-cases.json"
INPUT_HASHES = {
    BASE: "ca298452b9147d4a1be8e6adb7d88b78efe79574f27271732f87a20988ed14fa",
    FIXTURE: "02b7d1231742b2adc55fff78e6358fd80541d085f2b2a6004f735e4480e78bd6",
    EXTENDED: "b5274bc71eab263b4922e2b1526ec35d34b2e1cd0805dad6d76cabb646cc557a",
}
PREFIX = (":HEAD OFF", ":VERB ON")
ESR = "*ESR?"
MAIN = ":HOR:MAIN:SCA?"
DELAY = ":HOR:DEL:SCA?"
VIEW = ":HOR:VIEW?"
MODE = ":ACQ:MODE?"
SELECTION = (":SEL:CH1?", ":SEL:CH2?")
WINDOW_MAIN_CASE = "tektronix.tds1002|E|timebase-read-reject-4-210"
WINDOW_MAIN_REPLY = {"kind": "quantity", "value": 2.5e-6, "unit": "Second", "status": "Valid"}
UNKNOWN_TOKEN_CASES = {
    "tektronix.tds1002|E|measure-guard-6-1": (":TRIG:MAIN:MODE?", "NORM", "NORMX"),
    "tektronix.tds1002|E|measure-guard-11-2": (":ACQ:MODE?", "SAM", "SAMX"),
    "tektronix.tds1002|E|measure-guard-13-1": (":ACQ:STOPA?", "SEQ", "SEQX"),
    "tektronix.tds1002|E|measure-guard-21-2": (":MEASU:IMM:TYP?", "PK2", "PK2X"),
}


def query(message, response):
    return {"kind": "query", "message": message, "response": response}


def commands(steps):
    return [step.get("message") for step in steps]


def index(steps, command):
    return commands(steps).index(command)


def normalize(steps, good_scalar=None):
    """Place the two header writes immediately before the first setting."""
    if not steps or steps[0].get("message") != PREFIX[0]:
        return steps
    headers, checks_and_actions = steps[:2], steps[2:]
    if any("error" in step for step in headers):
        # Alpha.2 faults in the two leading writes omitted the now-prior guards.
        assert good_scalar is not None
        assert "error" in steps[-1]
        return good_scalar[: index(good_scalar, PREFIX[0])] + steps
    assert commands(headers) == list(PREFIX)
    assert checks_and_actions[0]["message"] == ":DESE?"
    setting = next(
        (i for i, step in enumerate(checks_and_actions) if step["kind"] == "write"),
        None,
    )
    if setting is None:
        # A completed read or an early scalar refusal sends no header writes.
        return checks_and_actions
    return checks_and_actions[:setting] + headers + checks_and_actions[setting:]


def transactions(steps):
    """Each original staged call starts at DESE, optionally preceded by headers."""
    starts = [0]
    wire = commands(steps)
    admissions = [i for i, command in enumerate(wire) if command == ":DESE?"]
    for i in admissions[1:]:
        starts.append(i - 2 if wire[i - 2 : i] == list(PREFIX) else i)
    return [
        steps[beginning:end]
        for beginning, end in zip(starts, starts[1:] + [len(steps)])
    ]


def arm_geometry_suffix():
    return [
        query(DELAY, "2.5E-6"),
        query(":HOR:MAIN:POS?", "0.0E0"),
        query(":HOR:DEL:POS?", "0.0E0"),
    ]


def geometry_from_arm(arm, probes):
    """Derive subsequent observations from the fixture's independently set arm."""
    geometry = [arm[index(arm, VIEW)], *arm[index(arm, MAIN) : index(arm, MAIN) + 4]]
    visible = arm[index(arm, SELECTION[0]) : index(arm, SELECTION[1]) + 1]
    return geometry, visible + [
        query(f":CH{channel}:PRO?", probes[channel])
        for channel, observed in enumerate(visible, 1)
        if observed["response"] == "1"
    ]


def arm_single(steps, probes):
    result = []
    visible = []
    for step in steps:
        result.append(step)
        if "error" in step:
            break
        if step["message"] == MAIN:
            assert step["response"] == "5.0E-6"
            result.extend(arm_geometry_suffix())
        if step["message"] in SELECTION:
            visible.append(step["response"])
            if step["message"] == SELECTION[1]:
                assert len(visible) == 2 and "1" in visible
                result.extend(
                    query(f":CH{channel}:PRO?", probes[channel])
                    for channel, enabled in enumerate(visible, 1)
                    if enabled == "1"
                )
    return result


def wait_single(steps, arm, probes):
    geometry, channels = geometry_from_arm(arm, probes)
    assert commands(steps[-2:]) == [":ACQ:NUMACQ?", ESR]
    return steps[:-1] + geometry + channels + steps[-1:]


def new_base_wait(arm):
    return wait_single(
        [
            query(":DESE?", "255"),
            query(ESR, "0"),
            query("*OPC?", "1"),
            query(":ACQ:STATE?", "0"),
            query(":ACQ:STOPA?", "SEQUENCE"),
            query(MODE, "SAMPLE"),
            query(":ACQ:NUMACQ?", "1"),
            query(ESR, "0"),
        ],
        arm,
        {1: "10", 2: "1"},
    )


def capture(steps, arm, probes):
    geometry, channels = geometry_from_arm(arm, probes)
    main = index(steps, MAIN)
    assert steps[main] == geometry[1]
    steps = steps[: main + 1] + geometry[2:] + steps[main + 1 :]
    first_channel = index(steps, SELECTION[0])
    assert steps[first_channel : first_channel + 2] == [channels[0], channels[2]]
    steps = steps[:first_channel] + channels + steps[first_channel + 2 :]
    if commands(steps[-3:]) == [":ACQ:STATE?", ":ACQ:NUMACQ?", ESR]:
        steps = steps[:-1] + [query(MODE, arm[index(arm, MODE)]["response"])] + geometry + channels + steps[-1:]
    return steps


def main_scale(steps, seconds_per_div):
    result = []
    for step in steps:
        result.append(step)
        if "error" in step:
            break
        if step["message"] == VIEW:
            assert step["response"] == "MAIN"
            result.extend([query(MAIN, "5.0E-6"), query(DELAY, "2.5E-6")])
        elif step["message"].startswith(":HOR:MAIN:SCA "):
            exact = step["message"].split(" ", 1)[1]
            delay = exact if seconds_per_div < 2.5e-6 else "2.5E-6"
            result.extend(
                [query(MAIN, exact), query(DELAY, delay),
                 query(MODE, "SAMPLE"), query(VIEW, "MAIN")]
            )
    return result


def read_main_scale(steps, legacy_window_case):
    if VIEW not in commands(steps):
        return steps
    at = index(steps, VIEW)
    if legacy_window_case:
        assert steps[at:] == [query(VIEW, "WINDOW")]
        return steps[:at] + [query(MAIN, "2.5E-6"), query(ESR, "0")]
    assert steps[at] == query(VIEW, "MAIN")
    return steps[:at] + steps[at + 1 :]


def trigger_level(steps):
    write = next(
        i for i, step in enumerate(steps)
        if step["message"].startswith(":TRIG:MAIN:LEV ")
    )
    return steps[:write] + [query(ESR, "0")] + steps[write:]


def peak_mode(steps):
    main = index(steps, MAIN)
    assert steps[main]["response"] == "5.0E-6"
    steps = steps[:main] + [query(VIEW, "MAIN")] + steps[main:]
    return steps[:main + 2] + [query(DELAY, "2.5E-6"), query(MODE, "SAMPLE")] + steps[main + 2 :]


def corrected_negative_script(case):
    script = case["script"]
    if case["id"] not in UNKNOWN_TOKEN_CASES:
        return script
    command, previous, unknown = UNKNOWN_TOKEN_CASES[case["id"]]
    assert case["expectedError"] == "Parse"
    assert script[-2] == query(command, previous)
    return script[:-2] + [query(command, unknown), script[-1]]


def migrate_cases(document, base):
    old_cases = document["cases"]
    good_scalar = {}
    if base:
        for case in old_cases:
            if case["id"].endswith(("fresh-Vpp", "fresh-Frequency")):
                request = case["calls"][0]
                if request["arguments"]["channel"] == 1:
                    good_scalar[request["operation"]] = normalize(case["script"][:-1])
    new_cases = []
    probes = {1: "10" if base else "1", 2: "1"}
    for old in old_cases:
        case = dict(old)
        new_cases.append(case)
        calls = list(old["calls"])
        steps = corrected_negative_script(old)[:-1]
        if not steps:
            continue
        assert old["script"][-1] == {"kind": "close"}
        parts = transactions(steps)
        arm = None
        wire = []
        for request, part in zip(calls, parts):
            operation = request["operation"]
            if operation == "OscilloscopeSingle":
                part = arm_single(part, probes)
                arm = part
            elif operation == "OscilloscopeWaitSingle":
                part = wait_single(part, arm, probes)
            elif operation == "OscilloscopeCaptureWaveform":
                part = capture(part, arm, probes)
            elif operation == "OscilloscopeSetTimebaseScale":
                part = main_scale(part, request["arguments"]["seconds_per_div"])
            elif operation == "OscilloscopeReadTimebaseScale":
                part = read_main_scale(part, case["id"] == WINDOW_MAIN_CASE)
            elif operation == "OscilloscopeSetAcquisitionMode":
                part = peak_mode(part)
            elif operation == "OscilloscopeSetTriggerLevel":
                part = trigger_level(part)
            wire.extend(normalize(part, good_scalar.get(operation)))
            if case["id"].endswith("|single-is-start-only-then-fresh-restart") and arm is part:
                wire.extend(new_base_wait(arm))
        if case["id"].endswith("|single-is-start-only-then-fresh-restart"):
            calls.insert(1, {"operation": "OscilloscopeWaitSingle", "arguments": {}})
            case["calls"] = calls
        if "|line-no-noise-" in case["id"]:
            assert case["expectedError"] == "Device"
            case["expectedError"] = "InvalidArgument"
        if case["id"] == WINDOW_MAIN_CASE:
            assert case.pop("expectedError") == "Device"
            case["expected"] = WINDOW_MAIN_REPLY
        case["script"] = wire + [old["script"][-1]]
    return document | {"cases": new_cases}


def migrate_fixture(document):
    defaults = document["readbackDefaults"] | {
        "mainSecondsPerDiv": 5e-6,
        "delayedSecondsPerDiv": 2.5e-6,
        "mainPositionSeconds": 0,
        "delayedPositionSeconds": 0,
        "acquisitionMode": "SAMPLE",
        "averageCount": 16,
        "visibleChannels": [1],
    }
    return document | {"readbackDefaults": defaults}


def verify_migration(old, new):
    assert len(old["cases"]) == len(new["cases"])
    for before, after in zip(old["cases"], new["cases"]):
        assert before["id"] == after["id"]
        if before["id"].endswith("|single-is-start-only-then-fresh-restart"):
            assert before["calls"] == after["calls"][:1] + after["calls"][2:]
        else:
            assert before["calls"] == after["calls"]
        if before["id"] == WINDOW_MAIN_CASE:
            assert after["expected"] == WINDOW_MAIN_REPLY and "expectedError" not in after
        else:
            if "|line-no-noise-" not in before["id"]:
                assert before.get("expectedError") == after.get("expectedError")
            assert before.get("expected") == after.get("expected")
        skipped = PREFIX
        if before["calls"][0]["operation"] == "OscilloscopeReadTimebaseScale":
            skipped += (VIEW,)
        required = iter(
            step for step in after["script"] if step.get("message") not in skipped
        )
        for step in corrected_negative_script(before):
            if step.get("message") not in skipped:
                assert any(step == candidate for candidate in required), (before["id"], step)
        if len(before["script"]) > 1 and "error" in before["script"][-2]:
            assert before["script"][-2] == after["script"][-2]


def load(root, path):
    data = (root / path).read_bytes()
    assert sha256(data).hexdigest() == INPUT_HASHES[path], path
    return json.loads(data)


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("alpha2", type=Path, help="directory containing frozen alpha.2 inputs")
    args.add_argument("out", type=Path)
    options = args.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    for path in (BASE, EXTENDED):
        old = load(options.alpha2, path)
        migrated = migrate_cases(old, base=path == BASE)
        verify_migration(old, migrated)
        write(options.out / Path(path).name, migrated)
        print(f"{path}: {len(migrated['cases'])} preserved case IDs")
        if path == EXTENDED:
            cm = [case for case in migrated["cases"] if "|CM|" in case["id"]]
            counts = Counter(
                step["kind"]
                for case in cm
                if "expectedError" not in case
                for step in case["script"][:-1]
            )
            faults = sum(counts[kind] for kind in ("write", "query", "raw", "status", "clear"))
            print(f"TDS2CM four-path proof: {4 * (len(cm) + faults)} runs, {4 * faults} injected faults")
    write(options.out / Path(FIXTURE).name, migrate_fixture(load(options.alpha2, FIXTURE)))


if __name__ == "__main__":
    main()
