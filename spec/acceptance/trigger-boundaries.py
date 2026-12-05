#!/usr/bin/env python3
"""Independent rational model of the own-model trigger envelope.

Own-model user manual 071-1064-00 printed157/PDF175 specifies +/-8 vertical
divisions from center. Programmer 071-1075-04 printed2-228 defines trigger
level in volts; printed2-67 defines channel position in divisions. Combining
these yields (-8-position)*scale .. (8-position)*scale; this equation is our
derivation, not a literal equation in those command entries. Python Fraction is
independent of both driver implementations' BigInt decimal arithmetic. Test
each exact endpoint, the nearest outside request on the 12-digit wire grid,
and an unencodable adjacent f64 outside it; no epsilon
or driver import participates in admission or in the generated wire tape.
The outside-wire guards consume SESR through *ESR?; they promise no setting
writes, not nonconsumptive status reads. Unencodable requests have zero I/O.
"""
import argparse
from fractions import Fraction
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PREFIX = 'tektronix.tds1002|Q|rational-trigger-'


def build():
    cases = []
    for scale in ['0.002', '0.02', '0.2', '1.2', '5']:
        for position in ['-4', '-0.1', '0.1', '4']:
            s, p = Fraction(scale), Fraction(position)
            for side, limit in [('lower', (-8-p)*s), ('upper', (8-p)*s)]:
                endpoint = float(limit)
                assert Fraction(str(endpoint)) == limit, 'Selected endpoint needs exact canonical decimal'
                outside = math.nextafter(endpoint, -math.inf if side == 'lower' else math.inf)
                quantum = Fraction(10) ** (math.floor(math.log10(abs(endpoint))) - 11)
                wire_outside = float(limit + (-quantum if side == 'lower' else quantum))
                for label, value in [('endpoint', endpoint), ('outside-wire', wire_outside), ('outside-ulp-unencodable', outside)]:
                    admitted = (-8-p)*s <= Fraction(str(value)) <= (8-p)*s
                    assert admitted == (label == 'endpoint')
                    def query(message, response): return dict(kind='query', message=message, response=response)
                    script = [query(':DESE?', '255'), query('*ESR?', '0'),
                              query(':TRIG:MAIN:TYPE?', 'EDGE'), query(':TRIG:MAIN:EDGE:SOU?', 'CH2'),
                              query(':CH2:PRO?', '1'), query(':CH2:SCA?', f'{float(s):.11E}'),
                              query(':CH2:POS?', f'{float(p):.11E}'), query(':CH2:INV?', 'OFF'), query('*ESR?', '0')]
                    precise = float(f'{value:.11E}') == value
                    assert precise == (label != 'outside-ulp-unencodable')
                    if not precise:
                        script = []  # SDK wire-precision admission must refuse before bus access.
                    if admitted:
                        script.extend([dict(kind='write', message=':HEAD OFF'), dict(kind='write', message=':VERB ON'),
                                       dict(kind='write', message=f':TRIG:MAIN:LEV {value:.11E}'),
                                       query(':TRIG:MAIN:LEV?', f'{value:.11E}'), query('*ESR?', '0')])
                    script.append(dict(kind='close'))
                    case = dict(id=f'{PREFIX}{scale}-{position}-{side}-{label}',
                                calls=[dict(operation='OscilloscopeSetTriggerLevel', arguments=dict(volts=value))], script=script)
                    case.update(dict(expected=dict(kind='unit')) if admitted else dict(expectedError='InvalidArgument'))
                    cases.append(case)
    assert len(cases) == 120 and len({c['id'] for c in cases}) == 120
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    path = ROOT / 'validation/procedure-cases.json'
    doc = json.loads(path.read_text())
    model = build()
    if args.check:
        assert [c for c in doc['cases'] if c['id'].startswith(PREFIX)] == model, 'Independent rational boundary drift'
    else:
        doc['cases'] = [c for c in doc['cases'] if not c['id'].startswith(PREFIX)] + model
        path.write_text(json.dumps(doc, indent=2) + '\n')
    print('PASS 120 Fraction-derived endpoint/wire-outside/unencodable-ULP trigger cases; no hardware claim')


if __name__ == '__main__':
    main()
