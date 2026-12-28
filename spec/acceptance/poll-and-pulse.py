#!/usr/bin/env python3
"""Independent TDS1002 transcripts for nonblocking polling, abort and pulse-width triggering.

Commands come from programmer manual 071-1075-04: BUSY? on printed 2-57/2-58 with
the polling loop on 3-13, ACQuire state and count on 2-47 to 2-51, pulse trigger
settings on 2-229 to 2-234 and trigger level on 2-228. User manual 071-1064-00
printed 105/106 gives the comparison choices and the 5% equality band. Replies are
synthetic. No driver is imported and no hardware behavior is claimed.

Successful flows go to the extended corpus, whose harness also injects a timeout at
every exchange. Refusals and faults go to the procedure corpus, whose harness checks
that a faulted session refuses further traffic. Waveform capture reuses the reviewed
EDGE capture tape so that only the trigger proof differs.
"""
import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ENABLED = 'tektronix.tds1002|L|poll-pulse-'
BASE = 'tektronix.tds1002|B|poll-pulse-'
PREFIXES = (ENABLED, BASE)
UNIT = {'kind': 'unit'}


def q(message, response): return dict(kind='query', message=message, response=response)
def w(message): return dict(kind='write', message=message)
def call(name, **arguments): return dict(operation='Oscilloscope' + name, arguments=arguments)
def boolean(value): return dict(kind='boolean', value=value)
def seconds(value): return dict(kind='quantity', value=value, unit='Second', status='Valid')


SINGLE, WAIT, POLL, ABORT = (call(n) for n in ('Single', 'WaitSingle', 'PollSingle', 'AbortAcquisition'))
CAPTURE = call('CaptureWaveform', channel=1)
HEADERS_OFF = [w(':HEAD OFF'), w(':VERB ON')]
PRE = [q(':DESE?', '255'), q('*ESR?', '0')]
CLEAN = [q('*ESR?', '0')]


def nr3(value): return f'{value:.11E}'


class Pulse:
    """One requested pulse trigger and the settings the scope reports back."""

    def __init__(self, source='Channel1', polarity='Positive', condition='LongerThan', width=5e-3,
                 level=0.5, error=1e-4, actual='5.0E-3', probe='1', scale='1.0E0', position='0.0E0', wire=None):
        self.arguments = dict(source=source, polarity=polarity, condition=condition,
                              width_seconds=width, level_volts=level, maximum_error_seconds=error)
        self.source = dict(Channel1='CH1', Channel2='CH2', External='EXT', External5='EXT5')[source]
        self.polarity = polarity.upper()
        self.when = dict(LongerThan='OUTSIDE', ShorterThan='INSIDE', Equal='EQUAL', NotEqual='NOTEQUAL')[condition]
        self.width, self.level, self.actual = width, level, actual
        self.probe, self.scale, self.position, self.wire = probe, scale, position, wire

    def call(self): return call('ConfigurePulseWidthTrigger', **self.arguments)

    def vertical(self):
        if not self.source.startswith('CH'):
            return []
        ch = self.source
        return [q(f':{ch}:PRO?', self.probe), q(f':{ch}:SCA?', self.scale), q(f':{ch}:POS?', self.position), q(f':{ch}:INV?', 'OFF')]

    def predicate(self):
        return [q(':TRIG:MAIN:PUL:SOU?', self.source), q(':TRIG:MAIN:PUL:WID:POL?', self.polarity),
                q(':TRIG:MAIN:PUL:WID:WHEN?', self.when), q(':TRIG:MAIN:PUL:WID:WID?', self.actual)]

    def read_level(self): return [q(':TRIG:MAIN:LEV?', repr(float(self.level)))]

    def configure(self):
        return PRE + self.vertical() + CLEAN + HEADERS_OFF + [
            w(':TRIG:MAIN:TYPE PULSE'), w(':TRIG:MAIN:MODE NORMAL'), w(':TRIG:MAIN:PUL:SOU ' + self.source),
            w(':TRIG:MAIN:PUL:WID:POL ' + self.polarity), w(':TRIG:MAIN:PUL:WID:WHEN ' + self.when),
            w(':TRIG:MAIN:PUL:WID:WID ' + nr3(self.width)), w(':TRIG:MAIN:LEV ' + nr3(self.level)),
            q(':TRIG:MAIN:TYPE?', 'PULSE'), q(':TRIG:MAIN:MODE?', 'NORMAL')] + self.predicate() + self.read_level() + CLEAN

    def arm(self): return [q(':TRIG:MAIN:TYPE?', 'PULSE'), q(':TRIG:MAIN:MODE?', 'NORMAL')] + self.predicate() + self.vertical() + self.read_level()

    owned = arm


EDGE = [q(':TRIG:MAIN:TYPE?', 'EDGE'), q(':TRIG:MAIN:MODE?', 'NORMAL')]


def trigger(pulse): return pulse.arm() if pulse else EDGE


GEOMETRY = [q(':HOR:MAIN:SCA?', '5.0E-6'), q(':HOR:DEL:SCA?', '2.5E-6'), q(':HOR:MAIN:POS?', '0.0E0'), q(':HOR:DEL:POS?', '0.0E0')]


def visible(probe): return [q(':SEL:CH1?', '1'), q(':SEL:CH2?', '0'), q(':CH1:PRO?', probe)]


def arm(pulse=None, mode='SAMPLE', probe='1'):
    return PRE + [q(':HOR:VIEW?', 'MAIN'), q(':DISP:FORM?', 'YT')] + trigger(pulse) + GEOMETRY + [
        q(':ACQ:MODE?', mode), q(':ACQ:NUMAVG?', '16')] + visible(probe) + HEADERS_OFF + [
        w(':ACQ:STATE STOP'), w(':ACQ:STOPA SEQ'), q(':ACQ:STOPA?', 'SEQUENCE'), w(':ACQ:STATE RUN')] + CLEAN


def stopped(mode, count): return [q(':ACQ:STATE?', '0'), q(':ACQ:STOPA?', 'SEQUENCE'), q(':ACQ:MODE?', mode), q(':ACQ:NUMACQ?', count)]


BUSY = [q(':BUSY?', '1')] + CLEAN


def complete(pulse=None, mode='SAMPLE', count='1', probe='1'):
    return [q(':BUSY?', '0')] + CLEAN + [q(':DESE?', '255')] + stopped(mode, count) + [q(':HOR:VIEW?', 'MAIN')] + GEOMETRY + visible(probe) + trigger(pulse) + CLEAN


def wait(pulse):
    return PRE + [q('*OPC?', '1')] + stopped('SAMPLE', '1') + [q(':HOR:VIEW?', 'MAIN')] + GEOMETRY + visible('1') + pulse.owned() + CLEAN


STOP = [w(':ACQ:STATE STOP'), q(':ACQ:STATE?', '0'), q(':BUSY?', '0'), q(':ACQ:STOPA?', 'SEQUENCE'), q(':DESE?', '255')] + CLEAN


def separate(script):
    """Shared step fragments must not alias, or changing one reply would change them all."""
    return [dict(step) for step in script]


def case(name, calls, script, expected=None, error=None, prefix=ENABLED):
    row = dict(id=prefix + name, calls=calls, script=separate(script) + [dict(kind='close')])
    row['expectedError' if error else 'expected'] = error or expected
    return row


def replaced(script, message, response, occurrence=-1):
    """Cut the tape at one reply and change it, because the driver must stop there."""
    at = [i for i, step in enumerate(script) if step.get('message') == message][occurrence]
    changed = separate(script[:at + 1])
    changed[at]['response'] = response
    return changed


def failed(script, index, error='Transport'):
    step = {k: v for k, v in script[index].items() if k != 'response'}
    return separate(script[:index]) + [step | dict(error=error)]


def successful(tape, waveform):
    def capture(pulse=None):
        script = []
        for step in tape:
            if step.get('message') == ':TRIG:MAIN:TYPE?':
                script += trigger(pulse)
            elif step.get('message') != ':TRIG:MAIN:MODE?':
                script.append(step)
        return script

    rows = []
    add = lambda *a, **k: rows.append(case(*a, **k))
    header = Pulse()
    # Polling keeps the EDGE default and authorizes capture only once complete.
    add('pending', [SINGLE, POLL], arm() + BUSY, boolean(False))
    add('pending-then-capture', [SINGLE, POLL, POLL, POLL, CAPTURE], arm() + BUSY * 2 + complete() + capture(), waveform)
    add('complete-on-first-poll', [SINGLE, POLL], arm() + complete(), boolean(True))
    add('average-needs-full-count', [SINGLE, POLL, POLL], arm(mode='AVERAGE') + BUSY + complete(mode='AVERAGE', count='16'), boolean(True))
    add('pending-then-blocking-wait', [SINGLE, POLL, WAIT],
        arm() + BUSY + PRE + [q('*OPC?', '1')] + stopped('SAMPLE', '1') + [q(':HOR:VIEW?', 'MAIN')] + GEOMETRY + visible('1') + CLEAN, UNIT)
    # Abort before and after a poll, then fresh ownership.
    add('abort-unpolled', [SINGLE, ABORT], arm() + STOP, UNIT)
    add('abort-then-rearm', [SINGLE, POLL, ABORT, SINGLE, POLL], arm() + BUSY + STOP + arm() + complete(), boolean(True))
    # Every source, polarity and qualified comparison.
    add('longer-than', [header.call()], header.configure(), seconds(5e-3))
    for name, pulse, actual in [
            ('shorter-than-negative-ch2', Pulse('Channel2', 'Negative', 'ShorterThan', 1e-6, -1.25, 5e-8, '1.02E-6', position='1.0E0'), 1.02e-6),
            ('external', Pulse('External', level=1.6), 5e-3),
            ('external5', Pulse('External5', level=-8.0), 5e-3),
            ('minimum-width', Pulse(width=33e-9, error=0.0, actual='3.3E-8'), 33e-9),
            ('maximum-width', Pulse(width=10.0, error=0.0, actual='1.0E1'), 10.0),
            ('quantized-at-tolerance', Pulse(width=1.0, error=0.25, actual='1.25E0'), 1.25),
            ('rounded-wire-within-tolerance', Pulse(width=1 / 300, error=1e-5, actual='3.33E-3'), 3.33e-3)]:
        add(name, [pulse.call()], pulse.configure(), seconds(actual))
    # Owned pulse sequences through both completion paths.
    add('pulse-poll-capture', [header.call(), SINGLE, POLL, POLL, CAPTURE],
        header.configure() + arm(header) + BUSY + complete(header) + capture(header), waveform)
    add('pulse-wait', [header.call(), SINGLE, WAIT], header.configure() + arm(header) + wait(header), UNIT)
    external = Pulse('External', level=0.25)
    add('external-poll', [external.call(), SINGLE, POLL], external.configure() + arm(external) + complete(external), boolean(True))
    add('pulse-survives-abort', [header.call(), SINGLE, ABORT, SINGLE, POLL],
        header.configure() + arm(header) + STOP + arm(header) + complete(header), boolean(True))
    # A new vertical scale is legitimate while the unchanged level still fits it.
    scaled = Pulse(scale='5.0E-1')
    add('rescaled-before-arming', [header.call(), call('SetChannelScale', channel=1, volts_per_div=0.5), SINGLE, POLL],
        header.configure() + PRE + [q(':CH1:PRO?', '1')] + HEADERS_OFF + [w(':CH1:SCA ' + nr3(0.5))] + CLEAN + arm(scaled) + complete(scaled), boolean(True))
    # An explicit EDGE operation is the only way back to EDGE.
    add('explicit-edge-replaces-pulse', [header.call(), call('SetTriggerMode', mode='Normal'), SINGLE, POLL],
        header.configure() + PRE + HEADERS_OFF + [w(':TRIG:MAIN:TYPE EDGE'), w(':TRIG:MAIN:MODE NORMAL')] + CLEAN + arm() + complete(), boolean(True))
    return rows


def refused():
    rows = []
    add = lambda *a, **k: rows.append(case(*a, **k))
    header = Pulse(probe='10')
    armed = arm(probe='10')
    done = complete(probe='10')
    # Ownership. None of these may reach the bus.
    add('poll-without-single', [POLL], [], error='InvalidArgument')
    add('abort-without-single', [ABORT], [], error='InvalidArgument')
    for name, extra, tape in [('pending-poll', [POLL], BUSY), ('abort', [ABORT], STOP)]:
        add('capture-after-' + name, [SINGLE] + extra + [CAPTURE], armed + tape, error='InvalidArgument')
    add('poll-after-abort', [SINGLE, ABORT, POLL], armed + STOP, error='InvalidArgument')
    add('poll-after-complete', [SINGLE, POLL, POLL], armed + done, error='InvalidArgument')
    add('abort-after-complete', [SINGLE, POLL, ABORT], armed + done, error='InvalidArgument')
    add('configure-while-pending', [SINGLE, header.call()], armed, error='InvalidArgument')
    # Pending never hides a fault, and idle alone never completes.
    for name, message, response, error in [
            ('busy-out-of-range', ':BUSY?', '2', 'Parse'), ('busy-text', ':BUSY?', 'ON', 'Parse'), ('busy-real', ':BUSY?', '1.0E0', 'Parse'),
            ('pending-power-cycle', '*ESR?', '128', 'Device'), ('pending-command-error', '*ESR?', '32', 'Device')]:
        add(name, [SINGLE, POLL], armed + replaced(BUSY, message, response), error=error)
    for name, message, response, error in [
            ('status-mask-changed', ':DESE?', '0', 'Device'), ('idle-but-running', ':ACQ:STATE?', '1', 'Device'),
            ('front-panel-stop', ':ACQ:NUMACQ?', '0', 'Device'), ('extra-acquisition', ':ACQ:NUMACQ?', '2', 'Device'),
            ('continuous-run', ':ACQ:STOPA?', 'RUNSTOP', 'Device'), ('mode-changed', ':ACQ:MODE?', 'AVERAGE', 'Device'),
            ('view-changed', ':HOR:VIEW?', 'WINDOW', 'Device'), ('timebase-changed', ':HOR:MAIN:SCA?', '1.0E-5', 'Device'),
            ('channel-hidden', ':SEL:CH1?', '0', 'Device'), ('probe-changed', ':CH1:PRO?', '1', 'Device'),
            ('edge-replaced-by-pulse', ':TRIG:MAIN:TYPE?', 'PULSE', 'Device'), ('auto-trigger', ':TRIG:MAIN:MODE?', 'AUTO', 'Device'),
            ('late-status-event', '*ESR?', '16', 'Device')]:
        add('completion-' + name, [SINGLE, POLL], armed + replaced(done, message, response), error=error)
    for index in range(len(BUSY)):
        for error in ('Timeout', 'Transport'):
            add(f'poll-{error}-{index}', [SINGLE, POLL], armed + failed(BUSY, index, error), error=error)
    # An unverified stop is a fault, not an abort.
    for name, message, response in [('still-running', ':ACQ:STATE?', '1'), ('still-busy', ':BUSY?', '1'), ('continuous', ':ACQ:STOPA?', 'RUNSTOP'),
                                    ('status-mask', ':DESE?', '0'), ('status-event', '*ESR?', '16')]:
        add('stop-' + name, [SINGLE, ABORT], armed + replaced(STOP, message, response), error='Device')
    for index in range(len(STOP)):
        add(f'stop-transport-{index}', [SINGLE, ABORT], armed + failed(STOP, index), error='Transport')
    # Pulse admission that needs no device reply sends nothing.
    for condition in ('Equal', 'NotEqual'):
        add('unqualified-' + condition, [Pulse(condition=condition).call()], [], error='UnsupportedOperation')
    for name, changes in [('too-narrow', dict(width=32.9e-9)), ('too-wide', dict(width=10.001)), ('zero-width', dict(width=0.0)),
                          ('negative-tolerance', dict(error=-1e-9)), ('tolerance-below-wire-precision', dict(width=1 / 300, error=0.0)),
                          ('level-below-wire-precision', dict(level=0.001234567890123)), ('huge-level', dict(level=90001.0))]:
        add(name, [Pulse(**changes).call()], [], error='InvalidArgument')
    # Level admission reads the source channel but changes no setting.
    guard = lambda p: PRE + p.vertical() + CLEAN
    for name, pulse in [('level-above-channel', Pulse(level=8.1, probe='10')), ('level-below-channel', Pulse(level=-9.1, position='1.0E0', probe='10')),
                        ('level-above-external', Pulse('External', level=1.61)), ('level-below-external5', Pulse('External5', level=-8.01))]:
        add(name, [pulse.call()], guard(pulse), error='InvalidArgument')
    add('inverted-source', [header.call()], [s if s.get('message') != ':CH1:INV?' else q(':CH1:INV?', 'ON') for s in guard(header)], error='UnsupportedOperation')
    add('stale-event-before-configure', [header.call()], replaced(guard(header), '*ESR?', '16'), error='Device')
    add('wrong-probe', [header.call()], replaced(guard(header), ':CH1:PRO?', '1'), error='Device')
    # Every setting must read back.
    for name, message, response, error in [
            ('type', ':TRIG:MAIN:TYPE?', 'EDGE', 'Device'), ('mode', ':TRIG:MAIN:MODE?', 'AUTO', 'Device'),
            ('source', ':TRIG:MAIN:PUL:SOU?', 'CH2', 'Device'), ('source-unavailable', ':TRIG:MAIN:PUL:SOU?', 'EXT10', 'Parse'),
            ('polarity', ':TRIG:MAIN:PUL:WID:POL?', 'NEGATIVE', 'Device'), ('condition', ':TRIG:MAIN:PUL:WID:WHEN?', 'INSIDE', 'Device'),
            ('condition-spelling', ':TRIG:MAIN:PUL:WID:WHEN?', 'MORETHAN', 'Parse'), ('width-above-tolerance', ':TRIG:MAIN:PUL:WID:WID?', '5.11E-3', 'Device'),
            ('width-below-tolerance', ':TRIG:MAIN:PUL:WID:WID?', '4.89E-3', 'Device'), ('width-malformed', ':TRIG:MAIN:PUL:WID:WID?', '0.005', 'Parse'),
            ('level', ':TRIG:MAIN:LEV?', '0.48', 'Device'), ('status', '*ESR?', '16', 'Device')]:
        add('readback-' + name, [header.call()], replaced(header.configure(), message, response), error=error)
    narrow = Pulse(width=33e-9, error=1e-8, actual='3.2E-8', probe='10')
    add('readback-below-model-range', [narrow.call()], replaced(narrow.configure(), ':TRIG:MAIN:PUL:WID:WID?', '3.2E-8'), error='Device')
    for index in range(len(guard(header)) + len(HEADERS_OFF), len(header.configure())):
        add(f'configure-transport-{index}', [header.call()], failed(header.configure(), index), error='Transport')
    # The verified settings must still hold when arming, completing and capturing.
    start = arm(header, probe='10')
    changes = [('type', ':TRIG:MAIN:TYPE?', 'EDGE'), ('source', ':TRIG:MAIN:PUL:SOU?', 'EXT'), ('polarity', ':TRIG:MAIN:PUL:WID:POL?', 'NEGATIVE'),
               ('condition', ':TRIG:MAIN:PUL:WID:WHEN?', 'INSIDE'), ('width', ':TRIG:MAIN:PUL:WID:WID?', '5.01E-3'), ('level', ':TRIG:MAIN:LEV?', '0.6')]
    for name, message, response in changes:
        add('arm-changed-' + name, [header.call(), SINGLE], header.configure() + replaced(start, message, response), error='Device')
    finish = complete(header, probe='10')
    for name, message, response in changes + [('scale', ':CH1:SCA?', '2.0E0'), ('position', ':CH1:POS?', '1.0E0'), ('inverted', ':CH1:INV?', 'ON')]:
        add('completion-changed-' + name, [header.call(), SINGLE, POLL], header.configure() + start + replaced(finish, message, response), error='Device')
        view = PRE + [q(':HOR:VIEW?', 'MAIN'), q(':DISP:FORM?', 'YT')] + header.owned()
        add('capture-changed-' + name, [header.call(), SINGLE, POLL, CAPTURE], header.configure() + start + finish + replaced(view, message, response), error='Device')
    # A smaller scale can leave an unchanged level outside its envelope.
    shrunk = Pulse(probe='10', scale='5.0E-2')
    add('arm-level-outside-new-scale', [header.call(), SINGLE], header.configure() + replaced(arm(shrunk, probe='10'), ':TRIG:MAIN:LEV?', '0.5'), error='Device')
    add('level-setter-needs-edge', [header.call(), call('SetTriggerLevel', volts=0.5)], header.configure(), error='UnsupportedOperation')
    add('reset-forgets-pulse', [header.call(), dict(operation='Reset', arguments={}), SINGLE],
        header.configure() + [w('*RST'), q('*OPC?', '1'), q('*ESR?', '0')] + replaced(arm(), ':TRIG:MAIN:TYPE?', 'PULSE'), error='Device')
    # Normal-mode commissioning alone never enables these operations.
    for name, calls in [('poll', [POLL]), ('abort', [ABORT]), ('configure', [header.call()])]:
        add('not-commissioned-' + name, calls, [], error='UnsupportedOperation', prefix=BASE)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    extended = ROOT / 'validation/extended-cases.json'
    source = next(c for c in json.loads(extended.read_text())['cases'] if c['id'] == 'tektronix.tds1002|X|full-SAMPLE')
    # The capture transaction is everything after the arm and wait transactions.
    boundaries = [i for i, step in enumerate(source['script']) if step.get('message') == ':DESE?']
    assert len(boundaries) == 3
    tape = source['script'][boundaries[2]:-1]
    totals = []
    for path, model in [(extended, successful(tape, source['expected'])), (ROOT / 'validation/procedure-cases.json', refused())]:
        assert len({c['id'] for c in model}) == len(model)
        doc = json.loads(path.read_text())
        if args.check:
            assert [c for c in doc['cases'] if c['id'].startswith(PREFIXES)] == model, f'Poll and pulse drift in {path.name}'
        else:
            doc['cases'] = [c for c in doc['cases'] if not c['id'].startswith(PREFIXES)] + model
            path.write_text(json.dumps(doc, indent=2) + '\n')
        totals.append(len(model))
    print(f'PASS {totals[0]} successful flows and {totals[1]} refusals or faults for polling, abort and pulse width; no hardware claim')


if __name__ == '__main__':
    main()
