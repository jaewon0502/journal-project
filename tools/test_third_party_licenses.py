"""The licence texts stay with every copy of the script that holds the code of other packages."""
from io import BytesIO
from pathlib import Path
import re
import sys
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_editor_study_pack import packet_bytes as editor_kit
from build_facilitator_pack import packet_bytes as facilitator_kit
from build_field_participant_packs import READER, ROOT, packet_pair

LICENSES = READER / 'third-party-licenses.txt'


class ThirdPartyLicenses(unittest.TestCase):
    def test_every_package_of_the_notice_and_the_lock_file_has_a_section(self):
        page = LICENSES.read_text(encoding='utf-8-sig')
        packages, library, *texts = page.split('=' * 80 + '\n')[1:]
        sections = re.findall(r'^(\S+ \d\S*)\n  라이선스: (.+)\n  주소: https://\S+\n  전문: (.+)$', packages, re.M)
        names = [name for name, _, _ in sections]
        listed = re.search(r'들어가는 패키지 (\d+)개:\n\n(.*?)\n\n', (ROOT / 'NOTICE.md').read_text(encoding='utf-8'), re.S)
        self.assertEqual(sorted(re.findall(r'[\w-]+ \d+\.\d+\.\d+', listed[2])), sorted(names))
        self.assertEqual(int(listed[1]), len(names))
        self.assertIn(f'패키지 {len(names)}개\n', packages)
        # A package that moves on in the lock file needs a new `cargo xtask core`.
        locked = re.findall(r'^name = "(.+)"\nversion = "(.+)"$', (ROOT / 'Cargo.lock').read_text(encoding='utf-8'), re.M)
        self.assertLessEqual(set(names), {f'{name} {version}' for name, version in locked})
        self.assertRegex(library, r'(?m)^Rust 표준 라이브러리 ' + re.escape(re.search(
            r'channel = "(.+)"', (ROOT / 'rust-toolchain.toml').read_text(encoding='utf-8'))[1]) + '$')
        # Each number in a section leads to a text.
        self.assertEqual([text.split('\n', 1)[0] for text in texts], [f'[{i}]' for i in range(1, len(texts) + 1)])
        used = {int(number) for number in re.findall(r'\[(\d+)\]', packages + library)}
        self.assertEqual(used, set(range(1, len(texts) + 1)))
        for phrase in ('Permission is hereby granted', 'Apache License', 'UNICODE LICENSE V3', 'WITHOUT WARRANTY OF ANY KIND'):
            self.assertIn(phrase, page)

    def test_every_archive_with_the_script_holds_the_texts(self):
        def archives(name, data):
            with ZipFile(BytesIO(data)) as archive:
                yield name, archive
                for inner in archive.namelist():
                    if inner.endswith('.zip'):
                        yield from archives(f'{name}/{inner}', archive.read(inner))

        with_script = []
        kits = {'진행자': facilitator_kit(), '편집자': editor_kit(), **packet_pair()}
        for kit, data in kits.items():
            for name, archive in archives(kit, data):
                with self.subTest(archive=name):
                    files = archive.namelist()
                    self.assertEqual('journal-core.js' in files, LICENSES.name in files)
                    if LICENSES.name in files:
                        self.assertEqual(archive.read(LICENSES.name), LICENSES.read_bytes())
                        with_script.append(name)
        self.assertGreaterEqual(len(with_script), 7, with_script)
        self.assertNotIn('manual', with_script)

    def test_the_page_links_the_texts(self):
        self.assertIn(f'href="{LICENSES.name}"', (READER / 'factcheck.html').read_text(encoding='utf-8'))
        self.assertIn(f'docs/reader/{LICENSES.name}', (ROOT / 'NOTICE.md').read_text(encoding='utf-8'))


if __name__ == '__main__':
    unittest.main()
