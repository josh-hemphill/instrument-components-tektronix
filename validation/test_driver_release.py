"""Offline declaration fixtures. No SDK download, tag creation or package delivery."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / 'validation/driver_release.py'
CONFIG = 'driver-package.json'
COHORT = 'validation/sdk-cohort.json'
PROJECT = json.loads((ROOT/CONFIG).read_bytes())['dotnetProject']
PREVIEW = '0.4.0-alpha.4'
STABLE = '0.4.0'
TAG = 'driver-v' + STABLE
FLAG = '--stable-candidate'
APPROVAL = 'approval.json'


class DriverRelease(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.fixture()

    def fixture(self, version=STABLE):
        for path in (CONFIG, PROJECT, 'Cargo.toml', COHORT):
            target = self.root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes((ROOT/path).read_bytes().replace(PREVIEW.encode(), version.encode()))
        self.producer()

    def producer(self, **changes):
        path = self.root / COHORT
        data = json.loads((ROOT/COHORT).read_bytes())
        data['sourceCommit'] = 'a' * 40
        data.update(changes)
        path.write_bytes(json.dumps(data).encode())
        approval = dict(version=STABLE, sourceCommit=data['sourceCommit'],
                        cohortSha256=hashlib.sha256(path.read_bytes()).hexdigest())
        (self.root/APPROVAL).write_text(json.dumps(approval))

    def check(self, *args, error=None, live=False):
        result = subprocess.run([sys.executable, CLI, *args], cwd=ROOT if live else self.root,
                                capture_output=True, text=True)
        if error:
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, '')
            self.assertNotIn('Traceback', result.stderr)
            self.assertIn(error, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, (PREVIEW if live else STABLE) + '\n')

    def candidate(self, error=None):
        self.check('--tag', TAG, FLAG, APPROVAL, error=error)

    def test_channels(self):
        preview = 'driver-v' + PREVIEW
        self.check('--tag', preview, live=True)
        self.candidate()
        self.check('--tag', TAG, error='locked alpha')
        self.check('--tag', preview, FLAG, APPROVAL, live=True, error='stable version')
        self.check('--tag', TAG, '--stable', APPROVAL, error='unrecognized arguments')
        self.check('--tag', TAG, '--tag', TAG, error='repeated option')
        self.check('--tag', TAG, FLAG, APPROVAL, FLAG, APPROVAL, error='repeated option')
        for tag in ('v0.4.0', TAG + ' ', 'driver-v0.3.0'):
            self.check('--tag', tag, FLAG, APPROVAL, error='tag mismatch')
        for version in ('0.04.0', '0.4.０', '0.4.0+meta', '0.4.0-rc.1'):
            self.fixture(version)
            self.check('--tag', 'driver-v' + version, FLAG, APPROVAL, error='stable version')

    def test_declarations(self):
        for path, before, after, reason in [
            (CONFIG, '"schemaVersion": 1', '"schemaVersion": true', 'driver identity'),
            (CONFIG, '"schemaVersion": 1', '"schemaVersion": 1, "extra": true', 'metadata keys'),
            (CONFIG, '"hardwareValidated": false', '"hardwareValidated": 0', 'hardware policy'),
            (CONFIG, '"schemaVersion": 1', '"schemaVersion": 1, "schemaVersion": 1', 'duplicate key'),
            ('Cargo.toml', 'name = "instrument-driver-', 'name = "other-', 'Cargo identity'),
            ('Cargo.toml', 'version = "0.4.0"', 'version = "0.3.0"', 'Cargo identity'),
            ('Cargo.toml', '=0.4.0', '^0.4.0', 'Cargo SDK pin'),
            ('Cargo.toml', 'instrument-runtime =', '# instrument-runtime =', 'Cargo edge'),
            (PROJECT, '<Version>', '<PackageID>Other</PackageID><Version>', 'packageid'),
            (PROJECT, '<Version>', '<packageVersion>0.3.0</packageVersion><Version>', 'packageversion'),
            (PROJECT, '[0.4.0]', '[0.4.0-alpha.4]', 'packagereference'),
            (PROJECT, ' != ', ' == ', 'projectreference'),
        ]:
            with self.subTest(field=before):
                self.fixture()
                target = self.root / path
                text = target.read_text(encoding='utf-8')
                self.assertIn(before, text)
                target.write_text(text.replace(before, after), encoding='utf-8')
                self.candidate(reason)

    def test_extra_dependency_tables(self):
        for version in (PREVIEW, STABLE):
            for table in ('build-dependencies', 'build_dependencies', 'dev_dependencies'):
                with self.subTest(version=version, table=table):
                    self.fixture(version)
                    if version == PREVIEW:
                        (self.root/COHORT).write_bytes((ROOT/COHORT).read_bytes())
                    with (self.root/'Cargo.toml').open('a', encoding='utf-8') as manifest:
                        manifest.write(f'\n[{table}]\ninstrument-extra = "={version}"\n')
                    reason = 'Cargo edge mismatch: ' + table
                    if version == PREVIEW:
                        self.check('--tag', 'driver-v' + version, error=reason)
                    else:
                        self.candidate(reason)

    def test_approval(self):
        path = self.root / COHORT
        path.write_bytes(path.read_bytes() + b' ')
        self.candidate('stable approval mismatch')
        preview = json.loads((ROOT/COHORT).read_bytes())
        self.producer(sourceCommit=preview['sourceCommit'])
        self.candidate('new SDK source')
        path.write_bytes((ROOT/COHORT).read_bytes())
        self.candidate('new SDK source')
        self.producer()
        approval = self.root / APPROVAL
        data = json.loads(approval.read_bytes())
        for change in (dict(version=PREVIEW), dict(sourceCommit='b' * 40), dict(extra=True)):
            approval.write_text(json.dumps({**data, **change}))
            self.candidate('stable approval mismatch')

        for name in (APPROVAL, COHORT):
            self.producer()
            target = self.root / name
            target.write_bytes(b'{"sourceCommit":"duplicate",' + target.read_bytes()[1:])
            self.candidate('duplicate key')

    def test_producer_with_matching_digest(self):
        for change in [dict(repository='other/repo'), dict(jobConclusion='failure'),
                       dict(runConclusionAtVerification='failure'), dict(runStatusAtVerification='queued')]:
            with self.subTest(change=change):
                self.producer(**change)
                self.candidate('unsuccessful or foreign')


if __name__ == '__main__':
    unittest.main()
