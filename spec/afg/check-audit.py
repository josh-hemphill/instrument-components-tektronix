"""Check the exact-model census, optionally reconciling the pinned Tektronix PDFs."""
import argparse
import csv
import hashlib
import re
import subprocess
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent
EXPECTED = {
    'afg3022b': (144, 241, 142, 238),
    'afg31022': (189, 307, 189, 307),
}
IMPLEMENTED = {'Catalog or internal verification', 'Internal guard or completion only'}
EXCLUDED = 'Excluded by model'
SOURCE_DIGEST = {
    'afg3022b': '3437d1422ba673d3c26f6529815d71085308f9b00666f14e1bcd076344e6b8a1',
    'afg31022': '8887b8681bc62a7397e2039bc9fd1786b72b370bd24723e07f10f1e35b9f0707',
}


def normalize(heading):
    heading = re.sub(r'\s*\((?:no query form|query only)\)$', '', heading, flags=re.I)
    return re.sub(r'\s+', '', heading).casefold()


def read_manual(model, path):
    assert hashlib.sha256(path.read_bytes()).hexdigest() == SOURCE_DIGEST[model], path
    text = subprocess.check_output(['pdftotext', '-layout', str(path), '-'], text=True)
    return tuple(page.splitlines() for page in text.split('\f'))


def detail_index(model, pages):
    if model == 'afg3022b':
        headings = re.compile(r'^(?!AFG3000 Series|Command Descriptions)[*\[A-Z]\S*'
                              r'(?: \((?:No Query Form|Query Only)\))?$')
        return [(normalize(line), f'2-{index - 20}', index)
                for index in range(39, 126) for line in pages[index - 1]
                if headings.fullmatch(line)]

    # The modern manual repeats every detailed heading in its contents.
    # Join those rows to actual unindented detailed headings at the source page.
    entries = []
    for heading, page in re.findall(r'^ {10,}(\S.*?) *\.{4,} +(\d+)$',
                                   '\n'.join(line for page in pages[:38] for line in page), flags=re.M):
        printed = int(page)
        if heading == 'Manual conventions' or not 27 <= printed <= 176:
            continue
        pdf_page = printed + 12
        actual = [normalize(line) for line in pages[pdf_page - 1]
                  if line and not line[0].isspace()]
        name = normalize(heading)
        assert actual.count(name) == 1, (printed, heading, actual)
        entries.append((name, page, pdf_page))
    return entries


def legacy_groups(pages):
    names = []
    for lines in pages[30:37]:
        start = stop = None
        for index, line in enumerate(lines):
            if header := re.fullmatch(r'(\s+)Header(\s+)Description\s*', line):
                start, stop = header.end(1), header.end(2)
            elif not line.strip():
                start = stop = None
            elif start is not None and line[stop:].strip():
                name = line[start:stop].strip()
                if ':' in name or name.startswith('*') or name == 'ABORt':
                    if name.endswith(':'):
                        name += lines[index + 1][start:stop].strip()
                    names.append(normalize(name))
    return Counter(names)


def legacy_appendix(pages):
    names = []
    nodes = []
    for lines in pages[156:161]:
        for line in lines:
            if '√' not in line:
                continue
            cells = [cell for cell in re.split(r'\s{2,}', line.split('√')[0].strip()) if cell]
            column = len(line) - len(line.lstrip())
            # The printed table indents inherited SCPI nodes into five columns.
            depth = sum(column >= boundary for boundary in (15, 31, 46, 64))
            nodes = nodes[:depth] + cells
            name = ':'.join(nodes).replace('(?)', '').replace(':[:', '[:')
            name = re.sub(r':(\[(?!SOUR)[^\]]+)', r'\1', name)
            name = re.sub(r'\[(?!SOUR)([A-Za-z]+)(\||\])', r'[:\1\2', name)
            name = name.replace('[:CW|FIXed]', '[:CW|:FIXed]').replace('[[:', '[[')
            names.append(normalize(name).replace('output[1|2]:trigger:', 'output:trigger:'))
    return Counter(names)


def modern_groups(pages):
    repairs = {
        'display[:window]:text[:data': 'display[:window]:text[:data]',
        '[source[1|2]:phase:concurrent[:state]': '[source[1|2]]:phase:concurrent[:state]',
        '(source[1|2]]:pm:internal:function': '[source[1|2]]:pm:internal:function',
        'seqcontrol:reset': 'seqcontrol:reset[:immediate]',
        'seqcontrol:rstate': 'seqcontrol:rstate?',
    }
    names = []
    for lines in pages[27:38]:
        in_table = False
        for index, line in enumerate(lines):
            row = re.match(r'^ {11,12}(\S.*)', line)
            if not row:
                continue
            data = row[1]
            if re.fullmatch(r'Header\s+Description', data):
                in_table = True
                continue
            token = data.split()[0]
            may_be_header = token in {'ABORt', 'Display:BRIGhtness'} or token.startswith('*') or (
                ':' in token and re.match(r'(?:\[|\()?\w*[A-Z]{2,}', token))
            if not in_table or not may_be_header:
                continue
            cell = re.split(r'\s{2,}', data)[0]
            name = re.split(r'\s*\(on(?: page)?\b| (?:Set|Disable)\b', cell)[0]
            locator = re.search(r'\(on page (\d+)\)', data)
            if not locator:
                continuation = re.match(r'^ {13,20}(\S.*?)\s*(?:\s{2,}.*)?$', lines[index + 1])
                assert continuation, data
                if '(on' not in data:
                    name += re.split(r'\s*\(on page', continuation[1])[0]
            canonical = normalize(name)
            names.append(repairs.get(canonical, canonical))
    return Counter(names)


def check_indexes(model, rows, pdf):
    pages = read_manual(model, pdf)
    locators = [(normalize(row['command']), row['manual_page'], int(row['pdf_page'])) for row in rows]
    assert locators == detail_index(model, pages), f'Detailed heading/source drift for {model}'
    details = Counter(name for name, _, _ in locators)
    if model == 'afg3022b':
        assert legacy_groups(pages) == details - Counter({'display:brightness': 1, 'trace|data:copy': 1})
        assert legacy_appendix(pages) == details - Counter({'display:brightness': 1})
    else:
        expected = details - Counter({'sequence:elem[n]:twait[:state]': 1})
        expected += Counter({'[source]:roscillator:source': 1, 'license:install': 1})
        assert modern_groups(pages) == expected


def check(model, pdf=None):
    with ROOT.joinpath(f'{model}-commands.csv').open(newline='') as stream:
        rows = list(csv.DictReader(stream))
    commands = Counter()
    applicable = 0
    for row in rows:
        commands[normalize(row['command'])] += 1
        assert row['manual_page'] and row['functional_group'] and row['manual_syntax'], row
        assert int(row['pdf_page']) > 0, row
        forms = [row[key] for key in ('write_disposition', 'query_disposition') if row[key]]
        assert forms, row
        assert all(value in IMPLEMENTED or value == EXCLUDED or value.startswith('Deferred — ')
                   for value in forms), row
        for prefix in ('write', 'query'):
            assert bool(row[f'{prefix}_disposition']) == bool(row[f'{prefix}_semantics']), row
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
    if pdf:
        check_indexes(model, rows, pdf)
    print(f'PASS {model}: {census[2]} applicable headings and {census[3]} forms; {implemented} used forms')


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--manuals', nargs=2, type=Path, metavar=('AFG3022B_PDF', 'AFG31022_PDF'))
args = parser.parse_args()
for exact_model, manual in zip(EXPECTED, args.manuals or [None, None], strict=True):
    check(exact_model, manual)
