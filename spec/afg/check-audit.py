"""Check the exact-model command census and per-form dispositions."""
import csv
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent
EXPECTED = {
    'afg3022b': (144, 241, 142, 238),
    'afg31022': (189, 307, 189, 307),
}
IMPLEMENTED = {'Catalog or internal verification', 'Internal guard or completion only'}
EXCLUDED = 'Excluded by model'


def check(model):
    with ROOT.joinpath(f'{model}-commands.csv').open(newline='') as stream:
        rows = list(csv.DictReader(stream))
    commands = Counter()
    applicable = 0
    for row in rows:
        commands[row['command'].casefold()] += 1
        assert row['manual_page'] and row['functional_group'] and row['manual_syntax'], row
        assert int(row['pdf_page']) > 0, row
        forms = [row[key] for key in ('write_disposition', 'query_disposition') if row[key]]
        assert forms, row
        assert all(value in IMPLEMENTED or value == EXCLUDED or value.startswith('Deferred — ')
                   for value in forms), row
        assert EXCLUDED not in forms or all(value == EXCLUDED for value in forms), row
        assert not row['query_side_effect'] or row['query_disposition'], row
        applicable += EXCLUDED not in forms
    assert commands and max(commands.values()) == 1
    counts = Counter(row[key] for row in rows for key in ('write_disposition', 'query_disposition') if row[key])
    all_forms = counts.total()
    implemented = sum(counts[key] for key in IMPLEMENTED)
    census = len(rows), all_forms, applicable, all_forms - counts[EXCLUDED]
    assert census == EXPECTED[model], (model, census)
    # Native query paths include internal-only live guards and readbacks.
    assert 0 < implemented < census[3]
    assert counts['Catalog or internal verification'] == 19
    print(f'PASS {model}: {census[2]} applicable headings and {census[3]} forms; {implemented} used forms')


for exact_model in EXPECTED:
    check(exact_model)
