"""Join the independent instrument oracles without reading production backends."""
import argparse
import json
from pathlib import Path

root = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser()
parser.add_argument('--check', action='store_true')
args = parser.parse_args()

path = root / 'cases.json'
original = json.loads(path.read_text())
prefixes = ('tektronix.tds1002|', 'tektronix.afg3022b|', 'tektronix.afg31022|')
baseline = [case for case in original['cases'] if not case['id'].startswith(prefixes)]
assert len(baseline) == 118

shards = [baseline]
for name, size in [('tds1002', 346), ('afg', 178)]:
    shard = root / 'spec/acceptance' / f'{name}.catalog-cases.json'
    cases = json.loads(shard.read_text())['cases']
    assert len(cases) == size
    shards.append(cases)
combined = [case for shard in shards for case in shard]
assert len(combined) == len({case['id'] for case in combined})
if args.check:
    assert original['cases'] == combined, 'Acceptance shard drift'
else:
    path.write_text(json.dumps({**original, 'cases': combined}, indent=2) + '\n')
print(f'PASS composed {len(combined)} cases from the baseline, TDS1002 and qualified AFG oracles')
