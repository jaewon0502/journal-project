"""Prepare an offline, page-aligned Journal source from a PDF using Poppler."""

import argparse
from bisect import bisect
from hashlib import sha256
from html import unescape
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import NamedTemporaryFile

BOX = re.compile(r'<word xMin="(.+?)" yMin="(.+?)" xMax="(.+?)" yMax="(.+?)">(.*?)</word>')
MARK = re.compile(r'[-+−=(),]*[0-9][-+−=(),0-9]*')
# 5만 is a figure too: with note 3 it would read as 5만3.
FIGURE = re.compile('[0-9][십백천만억조]*$')
# The Hangul document reader writes raised characters the same way.
SMALL = str.maketrans('0123456789+-−=()', '⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁼⁽⁾')


def poppler(data, layout):
    try:
        extraction = subprocess.run(
            ['pdftotext', layout, '-enc', 'UTF-8', '-eol', 'unix', '-', '-'],
            input=data, capture_output=True, env={**os.environ, 'LC_ALL': 'C'})
    except FileNotFoundError:
        raise ValueError('Poppler의 pdftotext를 설치한 뒤 다시 실행하세요. '
                         'Rust가 있으면 Poppler 없이 cargo run --release -p journal-pdf -- "원본.pdf" --builtin으로 만들 수 있습니다.') from None
    if extraction.returncode or b'Syntax Error' in extraction.stderr:
        raise ValueError('PDF를 읽지 못했습니다. 암호 설정이나 파일 손상 여부를 확인하세요.')
    return extraction.stdout.decode('utf-8')


def is_raised(mark, figure):
    """Whether a word is printed smaller and higher than the figure beside it.

    A box ends at the descent of its font. A smaller word on the same baseline therefore ends
    higher too, by up to 0.35 of the difference in height."""
    height = figure[3] - figure[1]
    share = (mark[3] - mark[1]) / height if height > 0 else 1
    return 0.45 < share < 0.9 and figure[3] - mark[3] > (0.35 * (1 - share) + 0.02) * height


def gap(left, right):
    """The space between two words in a line, as a share of their height."""
    return (right[0] - left[2]) / max(left[3] - left[1], right[3] - right[1], 0.01)


def touch(left, right):
    return abs(gap(left, right)) < 0.15


def small_marks(words):
    """The texts of the words of a printed line, with raised digits that touch a figure as ¹²³."""
    # The run is what stands before a word without a gap: 5 and 만 may differ in size.
    texts, figure, run = [], None, ''
    for i, word in enumerate(words):
        close = i > 0 and touch(words[i - 1], word)
        after = close and FIGURE.search(run) and is_raised(word, figure)
        before = re.search('[0-9]$', word[4]) and i + 1 < len(words) and re.match('[0-9]', words[i + 1][4]) and \
            touch(word, words[i + 1]) and is_raised(word, words[i + 1])
        raised = MARK.fullmatch(word[4]) and (after or before)
        texts.append(word[4].translate(SMALL) if raised else word[4])
        if not raised or not figure:
            figure, run = word, run + word[4] if close else word[4]
    return texts


def join(words, texts):
    """The text of a printed line, with a space only where there is one."""
    return ''.join(text if i == 0 or gap(words[i - 1], words[i]) < 0.15 else ' ' + text for i, text in enumerate(texts))


def places(text, words):
    """Where words follow each other in a line of text: the start of each word, for places that overlap too.

    Poppler puts at most one space between words that touch. The cells 7 and 2 are not the figure 72."""
    line = ''.join(('' if i == 0 else ' ?' if gap(words[i - 1], word) < 0.15 else ' +') + f'({re.escape(word[4])})'
                   for i, word in enumerate(words))
    return [[found.start(group + 1) for group in range(len(words))]
            for found in re.finditer(rf'(?<!\S)(?={line}(?!\S))', text)]


def parted_marks(lines, page):
    """Raised digits that touch a figure on the paper but stand in another line of the boxes, as the page joins them."""
    words = sorted((word[3], number, word) for number, (line, _, _) in enumerate(lines) for word in line)
    bottoms, found = [bottom for bottom, _, _ in words], []
    for number, (line, plain, small) in enumerate(lines):
        for mark, text in zip(line, small):
            if text != mark[4] or not MARK.fullmatch(text):
                continue
            # The figure ends lower than its mark, by less than its height. See is_raised.
            reach = mark[3] + (mark[3] - mark[1]) / 0.45
            for _, other, figure in words[bisect(bottoms, mark[3]):bisect(bottoms, reach)]:
                if other == number or figure[1] >= mark[3] or not is_raised(mark, figure):
                    continue
                if FIGURE.search(figure[4]) and touch(figure, mark):
                    found.append(figure[4] + text)
                elif re.match('[0-9]', figure[4]) and re.search('[0-9]$', text) and touch(mark, figure):
                    found.append(text + figure[4])
    return sorted({figure for figure in found if re.search(f'(?<![0-9]){re.escape(figure)}(?![0-9])', page)})


def mark_figures(page, boxes):
    """Write raised digits that touch a figure as ¹²³ in the text of a page.

    The text puts a note number right behind its figure, so 7 with note 3 would read as 73. Return
    the text and the figures that may hold a note number."""
    lines = []
    for line in boxes.split('<line ')[1:]:
        words = [(*map(float, box[:4]), unescape(box[4])) for box in BOX.findall(line)]
        lines.append((words, [word[4] for word in words], small_marks(words)))
    rows, unsure = page.split('\n'), parted_marks(lines, page)
    marked = [list(row) for row in rows]
    for words, plain, small in lines:
        if plain == small:
            continue
        printed = [[text[at:at + len(word)] for at, word in zip(place, plain)]
                   for others, texts, marks in lines for text in [join(others, marks)]
                   for place in places(join(others, texts), words)]
        found = [(row, place) for row, text in zip(marked, rows) for place in places(text, words)]
        if len(found) == len(printed) and all(texts == small for texts in printed):
            for row, place in found:
                for at, word in zip(place, small):
                    row[at:at + len(word)] = word
            continue
        for i in range(len(words)):
            if plain[i] != small[i]:
                near = range(max(i - 1, 0), min(i + 2, len(words)))
                unsure.append(''.join(plain[j] for j in near if j == i or touch(words[min(i, j)], words[max(i, j)])))
    return '\n'.join(map(''.join, marked)), unsure


def mark_pages(data, pages):
    """Mark the raised digits of all pages. Return the pages and what the editor has to check."""
    try:
        boxes = poppler(data, '-bbox-layout').split('<page ')[1:]
    except ValueError:
        boxes = []
    if len(boxes) != len(pages):
        return pages, ['숫자에 각주 번호가 섞였는지 확인하지 못했습니다. 원본 PDF와 대조하세요.']
    texts, notes = [], []
    for number, page in enumerate(pages, start=1):
        text, unsure = mark_figures(page, boxes[number - 1])
        texts.append(text)
        if unsure:
            figures = ', '.join(f'‘{figure}’' for figure in dict.fromkeys(unsure))
            notes.append(f'{number}쪽 {figures}에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.')
    return texts, notes


def prepare(pdf, output):
    data = pdf.read_bytes()
    if not data.startswith(b'%PDF-') or not data.rstrip(b'\x00\t\n\f\r ').endswith(b'%%EOF'):
        raise ValueError('PDF의 시작 또는 끝이 잘못되었습니다. 원본 PDF를 확인하세요.')
    pages = poppler(data, '-layout').removesuffix('\f').split('\f')
    if not any(page.strip() for page in pages):
        raise ValueError('추출할 텍스트가 없습니다. 스캔본은 텍스트가 포함된 PDF가 필요합니다.')
    texts, notes = mark_pages(data, pages)
    source = {'format': 'journal-pdf-text-v1', 'pdfName': pdf.name,
              'pdfSha256': sha256(data).hexdigest(), 'pages': texts}
    if notes:
        source['notes'] = notes
    # A hard link publishes the finished file only if the output name is still free.
    temporary = None
    try:
        with NamedTemporaryFile('w', dir=output.parent, encoding='utf-8', delete=False) as stream:
            temporary = Path(stream.name)
            json.dump(source, stream, ensure_ascii=False)
            stream.write('\n')
        try:
            os.link(temporary, output)
        except FileExistsError:
            raise ValueError(f'출력 파일이 이미 있습니다. 다른 경로를 지정하세요. {output}') from None
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
    return len(pages)


def main():
    parser = argparse.ArgumentParser(description='PDF의 물리 페이지별 원문과 SHA-256을 JSON 파일로 저장합니다.')
    parser.add_argument('pdf', type=Path, help='원본 PDF')
    parser.add_argument('-o', '--output', type=Path, help='출력 경로 (기본값은 PDF 옆의 *.journal-source.json)')
    args = parser.parse_args()
    output = args.output or args.pdf.with_suffix('.journal-source.json')
    try:
        count = prepare(args.pdf, output)
    except (OSError, ValueError) as error:
        parser.exit(1, f'{error}\n')
    print(f'{output} ({count}쪽)')


if __name__ == '__main__':
    main()
