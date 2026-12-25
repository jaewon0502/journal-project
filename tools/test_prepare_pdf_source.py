from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from prepare_pdf_source import prepare

COMMAND = Path(__file__).with_name('prepare_pdf_source.py')
# CI sets REQUIRE_POPPLER=1, so that a missing Poppler fails there and is no quiet skip.
POPPLER = shutil.which('pdftotext') or os.environ.get('REQUIRE_POPPLER') == '1'


def stream(content):
    return f'<< /Length {len(content)} >>\nstream\n'.encode() + content + b'\nendstream'


def make_pdf(page_text):
    """Build a real PDF with page objects, content streams and a cross-reference table.

    A page is one line of text or, starting with BT, its content. /F2 shows A, B, C and D as 명, 대, 다 and 만."""
    kids = ' '.join(f'{4 + index * 2} 0 R' for index in range(len(page_text)))
    objects = [b'<< /Type /Catalog /Pages 2 0 R >>',
               f'<< /Type /Pages /Kids [{kids}] /Count {len(page_text)} >>'.encode(),
               b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>']
    last = 4 + len(page_text) * 2
    for index, text in enumerate(page_text):
        objects.append(f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] '
                       f'/Resources << /Font << /F1 3 0 R /F2 {last} 0 R >> >> /Contents {5 + index * 2} 0 R >>'.encode())
        content = f'BT /F1 12 Tf 40 720 Td ({text}) Tj ET'.encode() if text else b'0 0 60 60 re f'
        if text and text.startswith('BT'):
            content = text.encode()
        objects.append(stream(content))
    objects += [f'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode {last + 1} 0 R >>'.encode(),
                stream(b'/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Test def '
                       b'/CMapType 2 def 1 begincodespacerange <00> <FF> endcodespacerange '
                       b'4 beginbfchar <41> <BA85> <42> <B300> <43> <B2E4> <44> <B9CC> endbfchar endcmap end end')]
    data = bytearray(b'%PDF-1.4\n')
    offsets = []
    for number, obj in enumerate(objects, start=1):
        offsets.append(len(data))
        data.extend(f'{number} 0 obj\n'.encode() + obj + b'\nendobj\n')
    xref = len(data)
    data.extend(f'xref\n0 {len(objects) + 1}\n0000000000 65535 f \n'.encode())
    for offset in offsets:
        data.extend(f'{offset:010d} 00000 n \n'.encode())
    data.extend(f'trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n'.encode())
    return bytes(data)


def figure(y, before, mark, after, size=8, rise=5, x=40, amount=''):
    """A line with a smaller, raised mark between a figure and a unit."""
    return (f'BT /F1 14 Tf {x} {y} Td ({before}) Tj /F2 14 Tf ({amount}) Tj /F1 {size} Tf {rise} Ts ({mark}) Tj 0 Ts '
            f'/F2 14 Tf ({after}) Tj ET\n')


def cell(x, y, text, size=14):
    return f'BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET\n'


class PreparePdfSource(unittest.TestCase):
    @unittest.skipUnless(POPPLER, 'Poppler pdftotext required for PDF integration')
    def test_cli_page_text_hash_and_no_clobber(self):
        with TemporaryDirectory() as folder:
            pdf = Path(folder, '원본 자료.pdf')
            data = make_pdf(['First page', None, 'Third page', None])
            pdf.write_bytes(data)
            result = subprocess.run([sys.executable, COMMAND, pdf], capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            output = pdf.with_suffix('.journal-source.json')
            self.assertEqual(json.loads(output.read_bytes()), {
                'format': 'journal-pdf-text-v1', 'pdfName': pdf.name, 'pdfSha256': sha256(data).hexdigest(),
                'pages': ['First page\n', '', 'Third page\n', '']})
            existing = Path(folder, 'existing.json')
            existing.write_bytes(b'keep me')
            result = subprocess.run([sys.executable, COMMAND, pdf, '--output', existing], capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(existing.read_bytes(), b'keep me')
            self.assertEqual(set(pdf.parent.iterdir()), {pdf, output, existing})

    @unittest.skipUnless(POPPLER, 'Poppler pdftotext required for PDF integration')
    def test_raised_digits_stay_apart_from_their_figure(self):
        def read(*pages):
            with TemporaryDirectory() as folder:
                pdf, output = Path(folder, 'source.pdf'), Path(folder, 'source.json')
                pdf.write_bytes(make_pdf(pages))
                prepare(pdf, output)
                source = json.loads(output.read_bytes())
                return [' '.join(page.split()) for page in source['pages']], source.get('notes')

        noted = figure(700, '310', '1\\)', 'A') + figure(660, '7', '3', 'BC') + figure(620, '61.4', '2', 'A')
        plain = 'BT /F1 14 Tf 40 700 Td (73) Tj /F2 14 Tf (BC) Tj ET\n'
        # The page before keeps its number, and another page with a true 73 is left alone.
        self.assertEqual(read(None, noted, plain), (['', '310¹⁾명 7³대다 61.4²명', '73대다'], None))
        self.assertEqual(read(figure(700, '10', '-6', 'A') + figure(660, '9', '1\\),2\\)', 'A')),
                         (['10⁻⁶명 9¹⁾,²⁾명'], None))
        # A true 73 on the same page is told apart by the words around the figure.
        self.assertEqual(read(plain + figure(660, 'Now 7', '3', 'BC')), (['73대다 Now 7³대다'], None))
        # Two equal lines cannot be told apart, so the editor has to look.
        self.assertEqual(read(None, plain + figure(660, '7', '3', 'BC')), (
            ['', '73대다 73대다'], ['2쪽 ‘73대다’에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.']))
        # An amount word belongs to its figure.
        self.assertEqual(read(figure(700, '5', '3', 'A', amount='D')), (['5만³명'], None))
        # Cells with a gap between them are not the figure, and a noted cell is told apart from a sentence.
        self.assertEqual(read(figure(700, '7', '2', '', x=200) + cell(320, 700, '14') + cell(200, 670, '7') +
                              cell(320, 670, '2') + figure(640, '7', '2', 'BC')), (['7² 14 7 2 7²대다'], None))
        self.assertEqual(read(figure(700, '310', '1\\)', '', x=200) + cell(320, 700, '14') + figure(670, '310', '1\\)', 'BC')),
                         (['310¹⁾ 14 310¹⁾대다'], None))
        # The true 52 before a noted one is not taken for it.
        self.assertEqual(read(cell(40, 700, '52') + figure(700, '5', '2', '', x=110) + cell(134, 700, '52')), (
            ['52 52 52'], ['1쪽 ‘52’에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.']))
        # Beside the cell above, Poppler lists 36 and its note as two lines. Another version may not.
        parted = cell(205, 676, '15,113', 10) + cell(130, 660, '36', 10) + 'BT /F1 5.5 Tf 141.12 663 Td (2\\)) Tj ET\n'
        self.assertIn(read(parted), [(['15,113 36²⁾'], None), (
            ['15,113 362)'], ['1쪽 ‘362)’에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.'])])
        # Beside 125 in text that runs up the page, 12 looks raised. 12512 is only a part of another figure.
        upward = ''.join(f'BT /F1 14 Tf 0 1 -1 0 {x} {y} Tm ({text}) Tj ET\n' for x, y, text in ((200, 300, '125'), (213, 305, '12')))
        self.assertIsNone(read(cell(40, 700, '125125') + upward)[1])
        # Smaller digits on the line, below it or in the same size are no marks.
        for size, rise in ((8, 0), (8, -3), (14, 0)):
            self.assertEqual(read(figure(700, '7', '3', 'BC', size, rise)), (['73대다'], None), (size, rise))

    @unittest.skipUnless(POPPLER, 'Poppler pdftotext required for PDF integration')
    def test_no_text_and_malformed_inputs_never_publish(self):
        for data in [make_pdf([None, None]), b'', b'not PDF', b'%PDF-1.4\nbroken\n%%EOF\n',
                     make_pdf(['Recoverable text']).split(b'%%EOF')[0]]:
            with self.subTest(length=len(data)), TemporaryDirectory() as folder:
                pdf = Path(folder, 'source.pdf')
                pdf.write_bytes(data)
                output = Path(folder, 'requested.json')
                result = subprocess.run([sys.executable, COMMAND, pdf, '-o', output], capture_output=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(output.exists())
                self.assertEqual(list(pdf.parent.iterdir()), [pdf])

    def test_a_missing_poppler_names_the_way_without_it(self):
        with TemporaryDirectory() as folder:
            pdf = Path(folder, 'source.pdf')
            pdf.write_bytes(make_pdf(['Original file']))
            result = subprocess.run([sys.executable, COMMAND, pdf], capture_output=True, env={'PATH': folder, 'PYTHONIOENCODING': 'utf-8'})
            self.assertEqual(result.returncode, 1)
            self.assertEqual(list(pdf.parent.iterdir()), [pdf])
        # The Rust test of the built-in reader runs this command. The page and the manual give it too.
        command = 'cargo run --release -p journal-pdf -- "원본.pdf" --builtin'
        root = COMMAND.parent.parent
        for text in [result.stderr.decode('utf-8'), *(Path(root, name).read_text(encoding='utf-8')
                     for name in ['docs/verification-reader.md', 'docs/reader/document-file.js'])]:
            self.assertIn(command, text)

    def test_extracted_text_and_hash_share_one_snapshot(self):
        data = make_pdf(['Original file'])
        with TemporaryDirectory() as folder:
            pdf = Path(folder, 'source.pdf')
            pdf.write_bytes(data)
            output = Path(folder, 'explicit destination.json')

            def change_during_extraction(command, *, input, **kwargs):
                self.assertEqual(input, data)
                pdf.write_bytes(make_pdf(['Changed file']))
                if '-bbox-layout' in command:
                    return subprocess.CompletedProcess(command, 99, b'', b'an old Poppler has no such option')
                self.assertEqual(command, ['pdftotext', '-layout', '-enc', 'UTF-8', '-eol', 'unix', '-', '-'])
                return subprocess.CompletedProcess(command, 0, b'  Original file  \n\n\f', b'')

            with patch('prepare_pdf_source.subprocess.run', side_effect=change_during_extraction):
                self.assertEqual(prepare(pdf, output), 1)
            source = json.loads(output.read_bytes())
            self.assertEqual(source['pdfSha256'], sha256(data).hexdigest())
            self.assertEqual(source['pages'], ['  Original file  \n\n'])
            self.assertEqual(source['notes'], ['숫자에 각주 번호가 섞였는지 확인하지 못했습니다. 원본 PDF와 대조하세요.'])


if __name__ == '__main__':
    unittest.main()
