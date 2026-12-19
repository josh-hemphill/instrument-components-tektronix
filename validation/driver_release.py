"""Check literal driver declarations and a pinned SDK cohort without publishing."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import tomllib
import xml.etree.ElementTree as ET

VENDOR = 'tektronix'
RUST = 'instrument-driver-' + VENDOR
NUGET = 'InstrumentComponents.Drivers.' + VENDOR.capitalize()
PROJECT = f'dotnet/{NUGET}/{NUGET}.csproj'
PREVIEW = '0.4.0-alpha.4'
SOURCE = '9c521157b8123ddf421f328e7bf4dbbee6ae8338'
DIGEST = 'c37b221fda96046f7c977cb948aaeed8554603329197fd39e54a3daf09e2f445'


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def unique(pairs):
    obj = {}
    for key, value in pairs:
        require(key not in obj, 'duplicate key: ' + key)
        obj[key] = value
    return obj


def invalid_constant(value):
    raise ValueError('invalid JSON constant: ' + value)


def read(data):
    obj = json.loads(data.decode('utf-8'), object_pairs_hook=unique, parse_constant=invalid_constant)
    require(isinstance(obj, dict), 'expected JSON object')
    return obj


def check_cargo(version):
    cargo = tomllib.loads(Path('Cargo.toml').read_text(encoding='utf-8'))
    require(cargo['package']['name'] == RUST and cargo['package']['version'] == version,
            'Cargo identity mismatch')
    for table, expected in [
        ('dependencies', {'instrument-api', 'instrument-scpi'}),
        ('dev-dependencies', {'instrument-runtime', 'instrument-testkit'}),
        ('build-dependencies', set()),
        # Edition 2021 also recognizes legacy underscore tables.
        ('build_dependencies', set()),
        ('dev_dependencies', set()),
    ]:
        found = set()
        for name, spec in cargo.get(table, {}).items():
            if isinstance(spec, str):
                spec = {'version': spec}
            package = spec.get('package', name)
            if name.startswith('instrument-') or package.startswith('instrument-'):
                require(package == name and set(spec) <= {'version', 'features'}
                        and spec.get('version') == '=' + version, 'Cargo SDK pin: ' + name)
                if table == 'dev-dependencies' and VENDOR in {'keysight', 'tektronix'}:
                    require(spec.get('features') == ['async'], 'expected async dev dependency')
                found.add(name)
        require(found == expected, 'Cargo edge mismatch: ' + table)


def check_project(version):
    project = ET.parse(PROJECT).getroot()
    for node in project.iter():
        node.tag = node.tag.casefold()
    for key, value in [('version', version), ('targetframework', 'net8.0'), ('isaotcompatible', 'true')]:
        require([x.text for x in project.iter(key)] == [value], 'project mismatch: ' + key)
    for key, value in [('packageid', NUGET), ('assemblyname', NUGET), ('packageversion', version)]:
        require(all(x.text == value for x in project.iter(key)), 'project mismatch: ' + key)
    for key, attributes in [
        ('packagereference', dict(Include='InstrumentComponents.Scpi', Version=f'[{version}]',
                                  Condition="'$(InstrumentComponentsSourceRoot)' == ''")),
        ('projectreference', dict(Include='$(InstrumentComponentsSourceRoot)/dotnet/src/InstrumentComponents.Scpi/InstrumentComponents.Scpi.csproj',
                                  Condition="'$(InstrumentComponentsSourceRoot)' != ''")),
    ]:
        refs = list(project.iter(key))
        require(len(refs) == 1 and refs[0].attrib == attributes and len(refs[0]) == 0,
                'unexpected ' + key)


def check_cohort(version, approval):
    data = Path('validation/sdk-cohort.json').read_bytes()
    cohort = read(data)
    digest = hashlib.sha256(data).hexdigest()
    source = cohort['sourceCommit']
    if approval is None:
        require(source == SOURCE and digest == DIGEST, 'preview cohort mismatch')
    else:
        require(re.fullmatch('[0-9a-f]{40}', source) and source != SOURCE and digest != DIGEST,
                'expected new SDK source and cohort')
        require(read(approval.read_bytes()) == dict(version=version, sourceCommit=source, cohortSha256=digest),
                'stable approval mismatch')
    require(cohort['repository'] == 'josh-hemphill/instrument-components'
            and cohort['runStatusAtVerification'] == 'completed'
            and cohort['runConclusionAtVerification'] == cohort['jobConclusion'] == 'success',
            'unsuccessful or foreign SDK producer')


def validate(tag, approval):
    settings = read(Path('driver-package.json').read_bytes())
    require(set(settings) == {'schemaVersion', 'rustPackage', 'nugetPackage', 'dotnetProject',
                              'version', 'hardwareValidated'}, 'driver metadata keys')
    version = settings['version']
    require(type(settings['schemaVersion']) is int and settings['schemaVersion'] == 1
            and settings['hardwareValidated'] is False and settings['rustPackage'] == RUST
            and settings['nugetPackage'] == NUGET and settings['dotnetProject'] == PROJECT,
            'driver identity or hardware policy mismatch')
    if approval is None:
        require(version == PREVIEW, 'expected locked alpha preview')
    else:
        require(re.fullmatch(r'(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}', version),
                'expected stable version')
    require(tag == 'driver-v' + version, 'driver tag mismatch')
    check_cargo(version)
    check_project(version)
    check_cohort(version, approval)
    return version


class Once(argparse.Action):
    def __call__(self, parser, namespace, values, option_string=None):
        if getattr(namespace, self.dest) is not None:
            parser.error('repeated option: ' + option_string)
        setattr(namespace, self.dest, values)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument('--tag', action=Once, required=True)
    parser.add_argument('--stable-candidate', action=Once, type=Path)
    args = parser.parse_args()
    try:
        print(validate(args.tag, args.stable_candidate))
    except (ValueError, KeyError, TypeError, OSError, ET.ParseError) as error:
        parser.exit(1, f'{error}\n')
