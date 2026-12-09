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
    peer = f':OUTP{3 - channel}:STAT?'
    frequency_configure = configure + [q(peer, '0')]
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
    add('SetWaveform', frequency_configure + [vpp, sine, oscillator] +
        confirmed(source + 'FUNC:SHAP RAMP', source + 'FUNC:SHAP?', 'RAMP') + [oscillator],
        {'waveform': 'Ramp'})
    add('SetWaveform', frequency_configure + [vpp, ramp, oscillator] +
        confirmed(source + 'FUNC:SHAP SIN', source + 'FUNC:SHAP?', 'SIN') + [oscillator],
        {'waveform': 'Sine'}, label='SetSineWaveform')
    add('SetWaveform', frequency_configure + [vpp, sine, oscillator] +
        confirmed(source + 'FUNC:SHAP SQU', source + 'FUNC:SHAP?', 'SQU') + [oscillator],
        {'waveform': 'Square'}, label='SetSquareWaveform')
    add('SetWaveform', frequency_configure + [vpp, sine, q(source + 'FREQ:FIX?', '1000000')],
        {'waveform': 'Ramp'}, error='UnsupportedOperation', label='CurrentFrequencyPreventsTargetWaveform')
    add('SetWaveform', frequency_configure + [vpp, sine, oscillator] +
        confirmed(source + 'FUNC:SHAP RAMP', source + 'FUNC:SHAP?', 'RAMP') +
        [q(source + 'FREQ:FIX?', '1001')], {'waveform': 'Ramp'},
        error='Device', label='ShapeChangedFrequency')
    add('ReadFrequency', continuous + [oscillator], result=quantity(1000, 'Hertz'))
    square_limit = 20_000_000 if modern else 12_500_000
    square_limit_text = '2.00000000000E+07' if modern else '1.25000000000E+07'
    square = q(source + 'FUNC:SHAP?', 'SQU')
    add('SetFrequency', frequency_configure + [square] +
        confirmed(source + 'FREQ:FIX ' + square_limit_text, source + 'FREQ:FIX?', str(square_limit)),
        {'hz': square_limit})
    for label, response, error in [
        ('FrequencyAllowsLowerQuantizationBoundary', '1E-6', None),
        ('FrequencyAllowsUpperQuantizationBoundary', '2E-6', None),
        ('FrequencyRejectsBeyondQuantizationBoundary', '2.001E-6', 'Device'),
    ]:
        add('SetFrequency', frequency_configure + [sine] +
            confirmed(source + 'FREQ:FIX 1.50000000000E-06', source + 'FREQ:FIX?', response),
            {'hz': 0.0000015}, label=label, error=error)
    add('SetFrequency', frequency_configure + [square], {'hz': square_limit + 1},
        error='UnsupportedOperation', label='SquareFrequencyOutsideModelLimit')
    add('SetFrequency', configure + [q(peer, '1')], {'hz': 1000},
        error='UnsupportedOperation', label='PeerOutputPreventsFrequencyChange')
    add('SetFrequency', frequency_configure + [q(source + 'FUNC:SHAP?', 'HARV')], {'hz': 1000},
        error='UnsupportedOperation', label='DocumentedHaversineReply')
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
    add('ProgramAmplitude', [], {'value': 2.000000000000001, 'amplitude_unit': 'Vpp', 'maximum_error': 0},
        error='InvalidArgument', label='ProgramAmplitudeWireCannotMeetTolerance')
    add('ProgramAmplitude', [], {'value': 0, 'amplitude_unit': 'Vrms', 'maximum_error': 0},
        error='InvalidArgument', label='ProgramAmplitudeValuePrecedesUnitValidation')
    add('ProgramAmplitude', configure + [sine, vpp, live_load, live_offset] + limits +
        confirmed(source + 'VOLT:AMPL 2.00000000000E+00', source + 'VOLT:AMPL?', '2.125'),
        {'value': 2, 'amplitude_unit': 'Vpp', 'maximum_error': 0.125},
        result=amplitude(2.125, 'Vpp'), label='ProgramAmplitudeInclusiveReadbackTolerance')
    add('ProgramAmplitude', configure + [sine, vpp, live_load, live_offset] + limits +
        confirmed(source + 'VOLT:AMPL 2.00000000000E+00', source + 'VOLT:AMPL?', '2.126'),
        {'value': 2, 'amplitude_unit': 'Vpp', 'maximum_error': 0.125},
        error='Device', label='ProgramAmplitudeReadbackOutsideTolerance')
    add('ProgramAmplitude', configure + [sine, vpp, live_load, live_offset] + limits +
        confirmed(source + 'VOLT:AMPL 2.00000000000E+00', source + 'VOLT:AMPL?', '2.1'),
        {'value': 2, 'amplitude_unit': 'Vpp', 'maximum_error': 0.1},
        error='Device', label='ProgramAmplitudeUsesSdkBinaryTolerance')
    add('SetAmplitudeUnit', configure +
        confirmed(source + 'VOLT:UNIT VPP', source + 'VOLT:UNIT?', 'VPP'), {'amplitude_unit': 'Vpp'})
    add('ReadOffset', begin + [live_offset], result=quantity(0.5, 'Volt'))
    add('SetOffset', configure + [sine, vpp, live_load, live_amplitude] + limits +
        confirmed(source + 'VOLT:OFFS -5.00000000000E-01', source + 'VOLT:OFFS?', '-0.5'),
        {'volts': -0.5})
    add('SetOffset', configure + [sine, vpp, live_load, live_amplitude] + limits +
        confirmed(source + 'VOLT:OFFS 1.00500000000E-01', source + 'VOLT:OFFS?', '0.101'),
        {'volts': 0.1005}, label='OffsetIncludesRoundedReadbackBoundary')
    add('SetLoad', configure + [vpp] +
        confirmed(output + 'IMP INF', output + 'IMP?', '9.9E+37'), {'ohms': 9.9e37})
    add('SetLoad', configure + [vpp] +
        confirmed(output + 'IMP 50', output + 'IMP?', '50.00'), {'ohms': 50}, label='Set50Ohms')
    add('SetLoad', configure + [q(source + 'VOLT:UNIT?', 'DBM')], {'ohms': 50},
        error='UnsupportedOperation', label='LoadRequiresVpp')
    add('SetOutputInverted', configure +
        confirmed(output + 'POL INV', output + 'POL?', 'INV'), {'inverted': True})
    add('SetOutputInverted', configure +
        confirmed(output + 'POL NORM', output + 'POL?', 'NORM'), {'inverted': False}, label='SetNormalPolarity')
    add('ReadRampSymmetry', continuous + [ramp, q(source + 'FUNC:RAMP:SYMM?', '42.3')],
        result=quantity(42.3, 'Percent'))
    add('ReadRampSymmetry', continuous + [sine],
        error='UnsupportedOperation', label='SymmetryRequiresRamp')
    add('SetRampSymmetry', configure + [ramp] +
        confirmed(source + 'FUNC:RAMP:SYMM 4.23000000000E+01', source + 'FUNC:RAMP:SYMM?', '42.3'),
        {'percent': 42.3})
    enable_check = continuous + [sine, oscillator, q(source + 'COMB:FEED?', '""')]
    add('OutputEnable', enable_check + [vpp, live_load, live_amplitude, live_offset] + limits +
        confirmed(output + 'STAT ON', output + 'STAT?', '1'), {'enabled': True})
    high_z = q(output + 'IMP?', '9.9E+37')
    add('OutputEnable', enable_check + [vpp, high_z, q(source + 'VOLT:AMPL?', '15'),
        q(source + 'VOLT:OFFS?', '2'), q(source + 'VOLT:LIM:LOW?', '-10'),
        q(source + 'VOLT:LIM:HIGH?', '+10')] + confirmed(output + 'STAT ON', output + 'STAT?', '1'),
        {'enabled': True}, label='EnableQualifiedHighImpedance')
    add('OutputEnable', enable_check + [vpp, high_z, q(source + 'VOLT:AMPL?', '20'),
        q(source + 'VOLT:OFFS?', '0.001'), q(source + 'VOLT:LIM:LOW?', '-10'),
        q(source + 'VOLT:LIM:HIGH?', '+10')], {'enabled': True},
        error='UnsupportedOperation', label='HighImpedancePeakPreventsEnable')
    decimal_level = [vpp, live_load, q(source + 'VOLT:AMPL?', '+4E-1'), q(source + 'VOLT:OFFS?', '.3')]
    add('OutputEnable', enable_check + decimal_level +
        [q(source + 'VOLT:LIM:LOW?', '0.1'), q(source + 'VOLT:LIM:HIGH?', '.50')] +
        confirmed(output + 'STAT ON', output + 'STAT?', '1'),
        {'enabled': True}, label='EnableExactDecimalVoltageLimits')
    add('OutputEnable', enable_check + decimal_level +
        [q(source + 'VOLT:LIM:LOW?', '0.10000000000000001'), q(source + 'VOLT:LIM:HIGH?', '.50')],
        {'enabled': True}, error='UnsupportedOperation', label='EnableRefusesOutsideDecimalVoltageLimits')
    add('OutputEnable', continuous + [ramp, q(source + 'FREQ:FIX?', '1000000')],
        {'enabled': True}, error='UnsupportedOperation', label='CurrentFrequencyPreventsEnable')
    add('OutputEnable', begin + confirmed(output + 'STAT OFF', output + 'STAT?', '0'),
        {'enabled': False}, label='DisableOutput')
    add('OutputEnable', continuous + [sine, oscillator, q(source + 'COMB:FEED?', '"NOIS"')],
        {'enabled': True}, error='UnsupportedOperation', label='AddedSignalPreventsEnable')
    add('OutputEnable', enable_check + [vpp, live_load, q(source + 'VOLT:AMPL?', '10.0'), live_offset] +
        limits, {'enabled': True}, error='UnsupportedOperation', label='PeakEnvelopePreventsEnable')
    add('OutputEnable', enable_check + [vpp, live_load, live_amplitude, live_offset,
        q(source + 'VOLT:LIM:LOW?', '-0.4'), q(source + 'VOLT:LIM:HIGH?', '+1.4')],
        {'enabled': True}, error='UnsupportedOperation', label='TighterLiveLimitsPreventEnable')
    add('OutputEnable', enable_check + [q(source + 'VOLT:UNIT?', 'VRMS')],
        {'enabled': True}, error='UnsupportedOperation', label='ExplicitVppRequiredBeforeEnable')
    add('OutputEnable', enable_check + [vpp, q(output + 'IMP?', '75')],
        {'enabled': True}, error='UnsupportedOperation', label='UnsupportedLiveLoadPreventsEnable')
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
    add('OutputEnable', begin + confirmed(output + 'STAT OFF', output + 'STAT?', 'garbled'),
        {'enabled': False}, error='Parse', label='MalformedStateAfterDisable')
    add('OutputEnable', begin + [w(output + 'STAT OFF'), q('*OPC?', '0')],
        {'enabled': False}, error='Device', label='CompletionRefusalDoesNotReadBack')
    cases.append({
        'id': f'tektronix.{model.lower()}|C{channel}|ApplicationExample',
        'calls': [
            {'operation': 'QueryIdentity', 'arguments': {}},
            {'operation': 'FunctionGeneratorOutputEnable', 'arguments': {'enabled': False}},
            {'operation': 'FunctionGeneratorSetFrequency', 'arguments': {'hz': 1000}},
        ],
        'script': [
            identity, *begin, *confirmed(output + 'STAT OFF', output + 'STAT?', '0'),
            *frequency_configure, sine, *confirmed(source + 'FREQ:FIX 1.00000000000E+03',
                                                   source + 'FREQ:FIX?', '1000'),
            {'kind': 'close'},
        ],
        'expected': {'kind': 'unit'},
    })
    if modern:
        add('SetFrequency', [identity, q(':SEQC:STAT?', '1')], {'hz': 1000},
            error='UnsupportedOperation', label='AdvancedModePreventsBasicConfiguration')
        add('SetFrequency', begin + [q(source + 'RMOD?', 'MOD')], {'hz': 1000},
            error='UnsupportedOperation', label='BasicModulationPreventsContinuousConfiguration')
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
