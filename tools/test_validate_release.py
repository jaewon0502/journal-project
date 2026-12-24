"""Public URL/session regression checks; fixtures use invented non-secret markers."""
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import unittest
from validate_release import PATTERNS, ROOT, check

class SessionURLTests(unittest.TestCase):
    def test_reject_session_carriers(self):
        pattern = PATTERNS['session_url']
        for url in (
            'https://example.org/path;' + 'jsessionid=fixture?fileId=3',
            'https://example.org/path%3B' + 'JSESSIONID%3Dfixture?fileId=3',
            'https://example.org/path?access_' + 'token=fixture',
            'https://example.org/path?fileId=3&' + 'PHPSESSID=fixture',
        ):
            with self.subTest(url=url):
                self.assertIsNotNone(pattern.search(url))

    def test_preserve_source_identifiers(self):
        pattern = PATTERNS['session_url']
        for url in ('https://example.org/path?fileId=3&fileSeq=2',
                    'https://example.org/paper?doi=10.1234/example',
                    'https://example.org/path?session_title=public'):
            with self.subTest(url=url):
                self.assertIsNone(pattern.search(url))

# Made up, and put together here so that this file holds neither a key nor a path.
KEY = '0123456789' * 4
NAME = 'DART_API_' + 'KEY'
MAC = '/Us' + 'ers/sample/Desktop/raw.txt'

class PublishedFileTests(unittest.TestCase):
    def findings(self, files, tracked=(), git=True):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            for name in ('.gitignore', 'env.example'):
                shutil.copy(ROOT / name, root / name)
            for name, content in files.items():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_bytes(content if isinstance(content, bytes) else content.encode())
            if git:
                subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
                subprocess.run(['git', 'add', '-f', '.gitignore', 'env.example', *tracked], cwd=root, check=True)
            return check(root)[1]

    def test_keys_and_home_paths_are_named_by_place_without_their_value(self):
        note = '\n'.join(['첫 줄', MAC, 'DART_API_' + 'KEY=' + KEY, 'ECOS_API_' + 'KEY = "made up"', '끝'])
        self.assertEqual(self.findings({'docs/probe.md': note}),
                         ['docs/probe.md:2: home_path', 'docs/probe.md:3: api_key', 'docs/probe.md:4: api_key'])
        for kind, texts in {
            'home_path': ('file://' + MAC, '자료는' + MAC + '에', '자료는C:\\Us' + 'ers\\sample', '/ho' + 'me/sample/raw.txt', 'C:\\Us' + 'ers\\sample', 'c:\\\\Us' + 'ers\\\\sample',
                          '/Volumes/Macintosh HD' + MAC, 'cd /mnt/c' + MAC, MAC.replace('/', '%2F'), 'file%3A%2F%2F' + MAC.replace('/', '%2f')),
            'api_key': ('{"KOSIS_API_' + 'KEY": "' + KEY + '"}', '키는 DATA_GO_KR_API_' + 'KEY=' + KEY + '.', 'ASSEMBLY_API_' + 'KEY=x',
                        'https://apis.example/list?service' + 'Key=' + KEY, 'https://dart.example/list.json?crtfc' + '_key=' + KEY,
                        f'터미널에서 {NAME}={KEY}로 실행하세요.', f'.env에 {NAME}={KEY}를 적었다.', f'{NAME}=x로 바꾼다.', f'{NAME}={KEY}(테스트)', f'{NAME}={KEY}.json',
                        f"os.environ['{NAME}'] = '{KEY}'", f'os.environ.get("{NAME}", "{KEY}")', f"process.env.{NAME} || '{KEY}'", f'| {NAME} | {KEY} |',
                        f'{NAME}는 {KEY}입니다.'),
            'api_key_in_address': ('https://kosis.example/data.do?method=list&api' + 'Key=' + KEY,
                                   'https://ecos.bok.or' + '.kr/api/StatisticSearch/' + KEY + '/json/kr/1/10',
                                   'https://open.assembly.go' + '.kr/portal/openapi/list?KEY=' + KEY)}.items():
            for text in texts:
                found = self.findings({'docs/probe.md': text})
                self.assertEqual(found, ['docs/probe.md:1: ' + kind], text)
                self.assertNotIn(KEY, ''.join(found))

    def test_names_without_a_key_and_web_folders_are_no_findings(self):
        self.assertEqual(self.findings({'docs/guide.md': '\n'.join([
            'DART_API_KEY=', '# 다음 줄', 'DART_API_KEY=발급받은키', 'key = os.environ["DART_API_KEY"]', 'ECOS_API_KEY = os.environ.get("ECOS_API_KEY")',
            'ECOS_API_KEY: str = None', 'DART_API_KEY=None이면 멈춘다.', 'DART_API_KEY와 ECOS_API_KEY를 적는다.', 'DART_API_KEY = read_the_key_from_environment()',
            'DART_API_KEY | 2024년 12월 25일 발급', '?crtfc_key=&corp_code=00126380&bgn_de=20240101', 'KOSIS_API_KEY=$KOSIS_API_KEY', '?serviceKey=&page=1', 'https://ecos.bok.or.kr/api/StatisticSearch/sample/json',
            '{serviceKey: serviceKey, pageNo: 1}', 'params = {"serviceKey": service_key}', 'fetch(serviceKey=service_key, crtfc_key=key)',
            'https://news.example/home/page/1', 'https://news.example/mnt/c/Users/sample', 'https%3A%2F%2Fapi.example%2FUsers%2Fsample', '/Users/<이름>/자료', 'https://api.example/users/sample/'])}), [])

    def test_a_link_is_judged_by_its_target(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            shutil.copy(ROOT / 'env.example', root / 'env.example')
            for name, target in {'mac': MAC.rsplit('/', 1)[0], 'linux': '/ho' + 'me/sample', 'inside': 'env.example', 'gone': '../elsewhere'}.items():
                os.symlink(target, root / name)
            subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
            subprocess.run(['git', 'add', '-A'], cwd=root, check=True)
            self.assertEqual(check(root)[1], ['linux:1: home_path', 'mac:1: home_path'])

    def test_only_files_that_git_would_publish_are_read(self):
        local = {'.env': 'DART_API_' + 'KEY=' + KEY, '.DS_Store': b'\x00\xff', 'docs/.DS_Store': b'\x00\xff', 'local-sources/a.pdf': b'%PDF-\xff'}
        self.assertEqual(self.findings(local), [])
        self.assertEqual(self.findings(local, tracked=['.env']), ['.env: excluded public artifact type'])
        # Not yet added, but nothing keeps it from being added.
        self.assertEqual(self.findings({'a.pdf': b'%PDF-\xff'}), ['a.pdf: excluded public artifact type'])
        self.assertEqual(len(self.findings(local, git=False)), 4)

if __name__ == '__main__':
    unittest.main()
