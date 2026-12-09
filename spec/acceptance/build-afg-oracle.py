"""Generate shared fixture transcripts from the qualified AFG contract."""
import argparse
import json
from pathlib import Path

TARGET = Path(__file__).with_name('afg.catalog-cases.json')
cases = []


def q(message, response):
    return {'kind': 'query', 'message': message, 'response': response}


def w(message):
    return {'kind': 'write', 'message': message}


def quantity(value, unit):
    return {'kind': 'quantity', 'value': value, 'unit': unit}


def amplitude(value, unit):
    return {'kind': 'amplitude', 'value': value, 'amplitudeUnit': unit}


def fixture(model, channel):
    source = f':SOUR{channel}:'
    output = f':OUTP{channel}:'
    modern = model == 'AFG31022'
    identity = q('*IDN?', f'TEKTRONIX,{model},C012345,1.0')
    begin = [identity] + ([q(':SEQC:STAT?', '0')] if modern else [])
    continuous = begin + ([q(source + 'RMOD?', 'CONT')] if modern else [
        q(source + 'FREQ:MODE?', 'CW'),
        *[q(source + mode + ':STAT?', '0') for mode in ('BURS', 'AM', 'FM', 'PM', 'FSK', 'PWM')],
    ])
    configure = continuous + [
        q(output + 'STAT?', '0'),
        q(':SOUR1:FREQ:CONC:STAT?', '0'), q(':SOUR1:VOLT:CONC:STAT?', '0'),
        q(':SOUR2:FREQ:CONC:STAT?', '0'), q(':SOUR2:VOLT:CONC:STAT?', '0'),
    ]
    vpp = q(source + 'VOLT:UNIT?', 'VPP')
    sine = q(source + 'FUNC:SHAP?', 'SIN')
    ramp = q(source + 'FUNC:SHAP?', 'RAMP')
    oscillator = q(source + 'FREQ:FIX?', '1000')
    live_load = q(output + 'IMP?', '50.0')
    live_amplitude = q(source + 'VOLT:AMPL?', '2.0')
    live_offset = q(source + 'VOLT:OFFS?', '0.5')
    limits = [q(source + 'VOLT:LIM:LOW?', '-5.0'), q(source + 'VOLT:LIM:HIGH?', '+5.0')]

    def add(name, steps, args=None, *, result=None, error=None, label=None):
        call = {'operation': name if name == 'QueryIdentity' else 'FunctionGenerator' + name,
                'arguments': args or {}}
        expected = {'expectedError': error} if error else {'expected': result or {'kind': 'unit'}}
        cases.append({'id': f'tektronix.{model.lower()}|C{channel}|{label or name}',
                      'calls': [call], 'script': [*steps, {'kind': 'close'}], **expected})

    def confirmed(command, reply, value):
        return [w(command), q('*OPC?', '1'), q(reply, value)]

    add('QueryIdentity', [identity], result={
        'kind': 'identity', 'manufacturer': 'TEKTRONIX', 'model': model,
        'serial': 'C012345', 'revision': '1.0',
    })
    add('SetWaveform', configure + [vpp, sine, oscillator] +
        confirmed(source + 'FUNC:SHAP RAMP', source + 'FUNC:SHAP?', 'RAMP') + [oscillator],
        {'waveform': 'Ramp'})
    add('ReadFrequency', continuous + [oscillator], result=quantity(1000, 'Hertz'))
    square_limit = 20_000_000 if modern else 12_500_000
    square_limit_text = '2.00000000000E+07' if modern else '1.25000000000E+07'
    square = q(source + 'FUNC:SHAP?', 'SQU')
    add('SetFrequency', configure + [square] +
        confirmed(source + 'FREQ:FIX ' + square_limit_text, source + 'FREQ:FIX?', str(square_limit)),
        {'hz': square_limit})
    add('SetFrequency', configure + [square], {'hz': square_limit + 1},
        error='UnsupportedOperation', label='SquareFrequencyOutsideModelLimit')
    add('ReadAmplitude', begin + [q(source + 'VOLT:UNIT?', 'VRMS'), q(source + 'VOLT:AMPL?', '1.25')],
        result=amplitude(1.25, 'Vrms'))
    add('ReadAmplitude', begin + [q(source + 'VOLT:UNIT?', 'DBM'), q(source + 'VOLT:AMPL?', '-4.25')],
        result=amplitude(-4.25, 'Dbm'), label='ReadDbm')
    add('SetAmplitude', configure + [sine, vpp, live_load, live_offset] + limits +
        confirmed(source + 'VOLT:AMPL 2.00000000000E+00', source + 'VOLT:AMPL?', '2.0'),
        {'vpp': 2})
    add('ProgramAmplitude', configure + [sine, vpp, live_load, live_offset] + limits +
        confirmed(source + 'VOLT:AMPL 2.00000000000E+00', source + 'VOLT:AMPL?', '2.0'),
        {'value': 2, 'amplitude_unit': 'Vpp', 'maximum_error': 0}, result=amplitude(2, 'Vpp'))
    add('SetAmplitudeUnit', configure +
        confirmed(source + 'VOLT:UNIT VPP', source + 'VOLT:UNIT?', 'VPP'), {'amplitude_unit': 'Vpp'})
    add('ReadOffset', begin + [live_offset], result=quantity(0.5, 'Volt'))
    add('SetOffset', configure + [sine, vpp, live_load, live_amplitude] + limits +
        confirmed(source + 'VOLT:OFFS -5.00000000000E-01', source + 'VOLT:OFFS?', '-0.5'),
        {'volts': -0.5})
    add('SetLoad', configure + [vpp] +
        confirmed(output + 'IMP INF', output + 'IMP?', '9.9E+37'), {'ohms': 9.9e37})
    add('SetLoad', configure + [vpp] +
        confirmed(output + 'IMP 50', output + 'IMP?', '50.00'), {'ohms': 50}, label='Set50Ohms')
    add('SetOutputInverted', configure +
        confirmed(output + 'POL INV', output + 'POL?', 'INV'), {'inverted': True})
    add('SetOutputInverted', configure +
        confirmed(output + 'POL NORM', output + 'POL?', 'NORM'), {'inverted': False}, label='SetNormalPolarity')
    add('ReadRampSymmetry', continuous + [ramp, q(source + 'FUNC:RAMP:SYMM?', '42.3')],
        result=quantity(42.3, 'Percent'))
    add('SetRampSymmetry', configure + [ramp] +
        confirmed(source + 'FUNC:RAMP:SYMM 4.23000000000E+01', source + 'FUNC:RAMP:SYMM?', '42.3'),
        {'percent': 42.3})
    enable_check = continuous + [sine, oscillator, q(source + 'COMB:FEED?', '""')]
    add('OutputEnable', enable_check + [vpp, live_load, live_amplitude, live_offset] + limits +
        confirmed(output + 'STAT ON', output + 'STAT?', '1'), {'enabled': True})
    add('OutputEnable', begin + confirmed(output + 'STAT OFF', output + 'STAT?', '0'),
        {'enabled': False}, label='DisableOutput')
    add('OutputEnable', continuous + [sine, oscillator, q(source + 'COMB:FEED?', '"NOIS"')],
        {'enabled': True}, error='UnsupportedOperation', label='AddedSignalPreventsEnable')
    add('OutputEnable', enable_check + [vpp, live_load, q(source + 'VOLT:AMPL?', '10.0'), live_offset] +
        limits, {'enabled': True}, error='UnsupportedOperation', label='PeakEnvelopePreventsEnable')
    add('SetLoad', [], {'ohms': 75}, error='InvalidArgument', label='UnsupportedOhmsNoTraffic')
    add('SetRampSymmetry', [], {'percent': 42.32},
        error='InvalidArgument', label='InvalidRampGridNoTraffic')
    add('SetFrequency', [], {'hz': 0}, error='InvalidArgument', label='InvalidFrequencyNoTraffic')
    add('SetFrequency', continuous + [q(output + 'STAT?', '1')], {'hz': 1000},
        error='UnsupportedOperation', label='LiveOutputPreventsConfiguration')
    add('SetFrequency', configure[:-1] + [q(':SOUR2:VOLT:CONC:STAT?', '1')], {'hz': 1000},
        error='UnsupportedOperation', label='PeerCouplingPreventsConfiguration')
    add('SetFrequency', [q('*IDN?', 'TEKTRONIX,AFG31022B,C012345,1.0')], {'hz': 1000},
        error='UnsupportedOperation', label='UnverifiedIdentityPreventsConfiguration')
    add('SetFrequency', [q('*IDN?', 'TEKTRONIX,AFG31022')], {'hz': 1000},
        error='Parse', label='MalformedIdentityPreventsConfiguration')
    add('OutputEnable', begin + confirmed(output + 'STAT OFF', output + 'STAT?', '1'),
        {'enabled': False}, error='Device', label='UnexpectedStateAfterDisable')
    add('OutputEnable', begin + [w(output + 'STAT OFF'), q('*OPC?', '0')],
        {'enabled': False}, error='Device', label='CompletionRefusalDoesNotReadBack')
    if modern:
        add('SetFrequency', [identity, q(':SEQC:STAT?', '1')], {'hz': 1000},
            error='UnsupportedOperation', label='AdvancedModePreventsBasicConfiguration')
    else:
        add('SetFrequency', [identity, q(source + 'FREQ:MODE?', 'CW'), q(source + 'BURS:STAT?', '1')],
            {'hz': 1000}, error='UnsupportedOperation', label='BurstPreventsContinuousConfiguration')


for name in ('AFG3022B', 'AFG31022'):
    for output_channel in (1, 2):
        fixture(name, output_channel)

parser = argparse.ArgumentParser()
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
content = json.dumps({'cases': cases}, indent=2) + '\n'
if args.check:
    assert TARGET.read_text() == content, 'AFG acceptance shard drift'
else:
    TARGET.write_text(content)
print(f'PASS {len(cases)} independent exact-wire AFG catalog cases')
