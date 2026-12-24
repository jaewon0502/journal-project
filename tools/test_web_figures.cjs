// How raised, lowered and struck figures of a saved web page read in the text of the source.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const path = require('node:path');
const {JSDOM} = require('jsdom');
const engine = require('../docs/reader/factcheck-engine.js');

function reader(query = '') {
  const w = new JSDOM('', {runScripts:'outside-only', url:'https://journal.example/factcheck.html' + query}).window;
  w.eval(readFileSync(path.join(__dirname, '../docs/reader/web-document.js'), 'utf8'));
  return inside => w.JournalWebDocument.parse('<title>자료실 이용 늘어</title><main><article><h1>자료실 이용 늘어</h1>' + inside + '</article></main>');
}
const read = reader();
const text = (inside, parse = read) => parse('<p>' + inside + '</p>').text.split('\n').slice(1).join('\n');

const RAISED = 'style="font-size:8pt;vertical-align:super"', LOWERED = 'style="vertical-align: sub;"';
const TABLE = {
  '올리거나 내려 적은 소수와 천 단위는 앞 숫자에 붙은 한 수치다': [
    ['코스피 <strong>2,650<sup>.31</sup></strong> 마감', '코스피 2,650.31 마감'],
    ['기준금리 2<sup>.75</sup>%', '기준금리 2.75%'],
    ['환율 1,382<sup>.50</sup>원', '환율 1,382.50원'],
    ['실업률 <b>3<sup>.2</sup></b>%', '실업률 3.2%'],
    ['물가 2<sub>.4</sub>%', '물가 2.4%'],
    ['물가 2<sup>.4%</sup>', '물가 2.4%'],
    ['기온 27<sup>.5℃</sup>', '기온 27.5℃'],
    ['기온 27<sup>.5도</sup>', '기온 27.5도'],
    ['누적 12<sup>,345</sup>명', '누적 12,345명'],
    ['누적 31<sub>,207</sub>명', '누적 31,207명'],
    ['누적 1<sup>,234,567</sup>명', '누적 1,234,567명'],
    ['물가 2.<sup>4</sup>%', '물가 2.4%'],
    ['물가 2.<sup>4%</sup>', '물가 2.4%'],
    ['기온 27.<sup>5도</sup>', '기온 27.5도'],
    ['코스닥 842.<sup>07</sup> 마감', '코스닥 842.07 마감'],
    ['누적 31,<sub>207</sub>명', '누적 31,207명'],
    ['누적 31,<sup>207</sup>명', '누적 31,207명'],
    ['누적 1,<sup>234</sup>,567명', '누적 1,234,567명'],
    ['코스닥 742.<sup>18</sup>로 마감', '코스닥 742.18로 마감'],
    ['가격 5.<sup>40</sup>€', '가격 5.40€'],
    ['물가 2.<sup>4</sup>~3.<sup>1</sup>%', '물가 2.4~3.1%'],
    ['코스피 2,650<sup>.</sup><sup>31</sup>로', '코스피 2,650.31로'],
    ['코스피 2,650<span ' + RAISED + '>.31</span>', '코스피 2,650.31']
  ],
  // Behind the end of a sentence or a clause. Only a unit, % or a letter that follows at once makes a figure of it.
  '마침표나 쉼표로 끝난 수치 뒤의 번호는 각주다': [
    ['Cases rose to 540 in 2019.<sup>4</sup> Deaths fell.', 'Cases rose to 540 in 2019.⁴ Deaths fell.'],
    ['Cases rose to 540 in 2019.<sup><a href="#r4">4</a></sup> Deaths fell.', 'Cases rose to 540 in 2019.⁴ Deaths fell.'],
    ['Visitors numbered 1,250.<span ' + RAISED + '>12</span> Loans fell.', 'Visitors numbered 1,250.¹² Loans fell.'],
    ['Visitors numbered 540.<sup>4,5</sup> Loans fell.', 'Visitors numbered 540.⁴,⁵ Loans fell.'],
    ['Visitors numbered 540.<sup>4–6</sup> Loans fell.', 'Visitors numbered 540.⁴⁻⁶ Loans fell.'],
    ['이용자는 모두 540.<sup>1</sup> 지난해보다 늘었다.', '이용자는 모두 540.¹ 지난해보다 늘었다.'],
    ['이용자는 모두 540.<sup>3</sup>', '이용자는 모두 540.³'],
    ['이용자는 모두 540.<sup>4~6</sup> 이어', '이용자는 모두 540.⁴~⁶ 이어'],
    ['이용자는 모두 540.<sup>2024년 기준</sup>', '이용자는 모두 540. 2024년 기준'],
    ['표 2.<sup>1</sup> 지역별 이용자', '표 2.¹ 지역별 이용자'],
    ['Of the 540,<sup>112</sup> most were men.', 'Of the 540,¹¹² most were men.'],
    ['By 2024,<sup>112</sup> cases had doubled.', 'By 2024,¹¹² cases had doubled.'],
    ['By 2024,<sup>112</sup>cases had doubled.', 'By 2024,¹¹²cases had doubled.']
  ],
  '올리고 내려 적은 분수는 보통 숫자로 읽는다': [
    ['주민의 <sup>2</sup>/<sub>3</sub>가', '주민의 2/3가'],
    ['주민의 <sup>2</sup>&frasl;<sub>3</sub>가', '주민의 2/3가'],
    ['주민의<sup>2</sup>/<sub>3</sub>가', '주민의 2/3가'],
    ['길이는 2<sup>1</sup>/<sub>2</sub>인치', '길이는 2 1/2인치'],
    ['주민의 <sup>2</sup>/3가', '주민의 2/3가'],
    ['주민의 2/<sub>3</sub>가', '주민의 2/3가'],
    ['주민의 <span ' + RAISED + '>2</span>/<span ' + LOWERED + '>3</span>가', '주민의 2/3가']
  ],
  '홀로 서거나 세는 말 앞에 있는 수치는 보통 숫자로 둔다': [
    ['찬성 <sup>171</sup>표, 반대 <sub>112</sub>표', '찬성 171표, 반대 112표'],
    ['찬성<sup>171</sup>표, 반대<sub>112</sub>표', '찬성 171표, 반대 112표'],
    ['<sup>6</sup>월 <sup>11</sup>일', '6월 11일'],
    ['전년 <sub>612</sub>억 달러', '전년 612억 달러'],
    ['찬성률 <sup>57</sup>%', '찬성률 57%'],
    ['찬성률<sup>57</sup>%', '찬성률 57%'],
    ['대상<sup>12</sup>가구', '대상 12가구'],
    ['표결(<sup>171</sup>표)', '표결(171표)'],
    ['찬성:<sup>171</sup>표', '찬성:171표'],
    ['매일 <sup>3</sup>~<sup>5</sup>명', '매일 3~5명'],
    ['<sup>2</sup>38개국 대상', '2 38개국 대상'],
    ['<sup>1)</sup>1,250명 기준', '1) 1,250명 기준'],
    ['<sup>1)</sup> 2024년 기준', '1) 2024년 기준'],
    ['<sup>2</sup>.4% 증가', '2.4% 증가'],
    ['세슘 <sup>137</sup>Cs', '세슘 137Cs']
  ],
  '늘고 준 수치는 보통 숫자로 두고 다른 수치와 띄운다': [
    ['신입생 418명<sup>(+23)</sup>', '신입생 418명(+23)'],
    ['신입생 418명<sub>(23↑)</sub>', '신입생 418명(23↑)'],
    ['합격자 495명<sup>(-12)</sup>', '합격자 495명(-12)'],
    ['확진 1,250<sup>(+23)</sup>명', '확진 1,250(+23)명'],
    ['확진 10<sup>(-12)</sup>명', '확진 10(-12)명'],
    ['확진 1,250<sub>+312</sub>명', '확진 1,250 +312명'],
    ['확진 1,250<sub>312↑</sub>명', '확진 1,250 312↑명'],
    ['확진 1,250<sup>-12</sup>명', '확진 1,250 -12명'],
    ['지지율 <b>38</b><sub>▲2</sub>%', '지지율 38 ▲2%'],
    ['지지율 10<sub>-2</sub>%', '지지율 10 -2%'],
    ['매출이 늘었다<sup>(+3.2%)</sup>.', '매출이 늘었다(+3.2%).'],
    ['증감 310<sup>-0.5</sup>', '증감 310 -0.5']
  ],
  '수치나 낱말 끝에 바로 붙은 각주 번호는 작은 숫자로 적는다': [
    ['버스 7<sup>3</sup>대', '버스 7³대'],
    ['예산 38<sup>2</sup>억 원', '예산 38²억 원'],
    ['상담원 310<sup><a href="#n1">1)</a></sup>명', '상담원 310¹⁾명'],
    ['상담원 310<sup>(1)</sup>명', '상담원 310⁽¹⁾명'],
    ['상담원 310<sup>[3]</sup>명', '상담원 310[³]명'],
    ['상담원 310<sup>*1</sup>명', '상담원 310*¹명'],
    ['상담원 310<sup>*</sup>명', '상담원 310*명'],
    ['상담원 310<sup>1,2</sup>명', '상담원 310¹,²명'],
    ['상담원 310<sup>3, 4</sup>명', '상담원 310³, ⁴명'],
    ['상담원 310<sup>2-3</sup>명', '상담원 310²⁻³명'],
    ['상담원 310<sup>1)</sup> <sup>2)</sup>명', '상담원 310¹⁾ ²⁾명'],
    ['상담원 310<sup>１）</sup>명', '상담원 310¹⁾명'],
    ['상담원 310<sub>1</sub>명', '상담원 310₁명'],
    ['상담원 310<span ' + RAISED + '>1)</span>명', '상담원 310¹⁾명'],
    ['실업률 3.2%<sup>1</sup>로', '실업률 3.2%¹로'],
    ['3만<sup>1</sup>가구', '3만¹가구'],
    ['656조<sup>1</sup> 9,000억<sup>2</sup>원', '656조¹ 9,000억²원'],
    ['2019년<sup>2</sup> 도입', '2019년² 도입'],
    ['한국은행<sup>1</sup>은', '한국은행¹은'],
    ['통계표<sup>10)</sup>명단', '통계표¹⁰⁾명단'],
    ['위원<sup>2</sup>38명', '위원²38명'],
    ['예산(잠정)<sup>3</sup>은', '예산(잠정)³은'],
    ['늘었다.<sup>2</sup> 이어', '늘었다.² 이어'],
    ['2024. 3. 14.<sup>2</sup> 발표', '2024. 3. 14.² 발표'],
    ['684<sup>주1)</sup>억 달러', '684주1)억 달러']
  ],
  '지수와 단위는 작은 숫자로 적는다': [
    ['터 10<sup>3</sup>㎡', '터 10³㎡'],
    ['3×10<sup>8</sup>개', '3×10⁸개'],
    ['6.02 × 10 <sup>23</sup>개', '6.02 × 10 ²³개'],
    ['오차 10<sup>-6</sup>', '오차 10⁻⁶'],
    ['오차 10<sup>−3</sup>', '오차 10⁻³'],
    ['10<span ' + RAISED + '>8</span>개', '10⁸개'],
    ['경우의 수 2<sup>10</sup>가지', '경우의 수 2¹⁰가지'],
    ['면적 42m<sup>2</sup>다', '면적 42m²다'],
    ['면적 42 m <sup>2</sup>', '면적 42 m ²'],
    ['면적 42m<sup>2</sup><sup>3)</sup>', '면적 42m²³⁾'],
    ['전류 20 mA cm<sup>-2</sup>', '전류 20 mA cm⁻²'],
    ['CO<sub>2</sub>를', 'CO₂를'],
    ['PM<sub>10</sub> 농도', 'PM₁₀ 농도'],
    ['Ca<sup>2+</sup>', 'Ca²⁺'],
    ['SO<sub>4</sub><sup>2-</sup>', 'SO₄²⁻']
  ],
  '작은 글씨로 적은 말과 긴 수치는 그대로 둔다': [
    ['고용률 61.4%<sub>3%</sub>', '고용률 61.4% 3%'],
    ['가격은 <sup>1,234</sup>원', '가격은 1,234원'],
    ['1,300<sub>2025년 기준</sub>권', '1,300 2025년 기준권'],
    ['1,300억 원<sub>(2024)</sub>', '1,300억 원(2024)'],
    ['310<sup>2024.12.25</sup>', '310 2024.12.25'],
    ['PM<sub>2.5</sub> 농도', 'PM 2.5 농도'],
    ['15<sup>th</sup>', '15th'],
    ['할인율 35<sup>%</sup>', '할인율 35%'],
    ['684<sub>억 달러</sub>', '684억 달러']
  ],
  '줄을 그어 지운 수치는 뒤 수치와 띄운다': [
    ['주민은 <s>45명</s>54명', '주민은 45명 54명'],
    ['<span style="text-decoration:line-through">2,300</span>2,150명', '2,300 2,150명'],
    ['<span style="color:red;text-decoration-line: line-through">2,300</span>2,150명', '2,300 2,150명']
  ]
};

for (const [name, cases] of Object.entries(TABLE)) test(name, () => {
  for (const [marked, plain] of cases) assert.equal(text(marked), plain, marked);
});

test('표의 문장으로 기사 수치를 대조하면 맞는 수치만 찾는다', () => {
  const missing = (sentence, marked) => engine.unsupportedNumbers(sentence, [text(marked)]).map(found => found.text);
  for (const [marked, right, wrong] of [
    ['코스피 2,650<sup>.31</sup> 마감', '코스피는 2,650.31로 마감했다.', '코스피는 2,651.31로 마감했다.'],
    ['기준금리 2<sup>.75</sup>%', '기준금리는 2.75%다.', '기준금리는 2%다.'],
    ['누적 31<sub>,207</sub>명', '누적 31,207명이다.', '누적 31명이다.'],
    ['주민의 <sup>2</sup>/<sub>3</sub>가 찬성했다.', '주민의 3분의 2가 찬성했다.', '주민의 3분의 1이 찬성했다.'],
    ['찬성 <sup>171</sup>표', '찬성은 171표다.', '찬성은 17표다.'],
    ['신입생 418명<sup>(+23)</sup>', '신입생은 418명으로 23명 늘었다.', '신입생은 418명으로 32명 늘었다.'],
    ['확진 1,250<sub>+312</sub>명', '확진자는 1,250명이다.', '확진자는 1,250,312명이다.'],
    ['상담원 310<sup>1)</sup>명', '상담원은 310명이다.', '상담원은 3,101명이다.'],
    ['이용자 540<span ' + RAISED + '>2)</span>명', '이용자는 540명이다.', '이용자는 5402명이다.'],
    ['Visitors numbered 540.<sup>6</sup> Loans fell.', '이용자는 540명이다.', '이용자는 540.6명이다.'],
    ['Of the 540,<sup>112</sup> most were men.', '이용자는 540명이다.', '이용자는 540,112명이다.'],
    ['<span ' + RAISED + '>1,234<br>5,678</span>', '이용자는 1,234명이다.', '이용자는 12,345명이다.'],
    ['학생 <span style="text-decoration:line-through">2,300</span>2,150명', '학생은 2,150명이다.', '학생은 2,152명이다.']]) {
    assert.deepEqual(missing(right, marked), [], marked);
    assert.equal(missing(wrong, marked).length, 1, marked);
  }
});

test('모양을 태그와 스타일로 겹쳐 적어도 한 번만 읽고 지운 글은 한 곳으로 센다', () => {
  assert.equal(text('상담원 310<span ' + RAISED + '><sup>1)</sup></span>명'), '상담원 310¹⁾명');
  assert.equal(read('<p><del><span style="text-decoration:line-through">2,300</span></del>2,150명</p>').web.struck, 1);
  // Only what stands in the line is raised. A box, and a picture with its words, keep their text.
  assert.equal(text('사진 <span ' + LOWERED + '><img alt="">3월 1일 자료실</span>'), '사진 3월 1일 자료실');
  assert.equal(read('<div ' + RAISED + '>310</div><p>명</p>').text.split('\n').slice(1).join('|'), '310|명');
});

test('줄이 바뀌는 작은 글씨는 보통 글처럼 줄을 나눠 읽는다', () => {
  for (const [marked, lines] of [
    ['<span ' + RAISED + '>540<br>300</span>', ['540', '300']], ['<span ' + LOWERED + '>1,250<br>980</span>', ['1,250', '980']],
    ['<sup>1) 540<br>2) 300</sup>', ['1) 540', '2) 300']], ['<sup>540<div>300</div></sup>', ['540', '300']],
    // A figure before it stays apart.
    ['이용자 540<sup>1<br></sup>300명은 학생이다.', ['이용자 540 1', '300명은 학생이다.']]])
    assert.deepEqual(text(marked).split('\n'), lines, marked);
});

test('측정 중인 화면은 올리거나 지운 수치를 예전대로 읽는다', () => {
  for (const query of ['?field=1', '?study=1']) {
    const old = reader(query);
    for (const [marked, plain] of [['2,650<sup>.31</sup>', '2,650.31'], ['7<sup>3</sup>대', '73대'], ['<sup>2</sup>&frasl;<sub>3</sub>', '2⁄3'], ['418<sup>▲23</sup>', '418▲23'],
      ['310<span ' + RAISED + '>1)</span>명', '3101)명'], ['<s>45명</s>54명', '45명54명'], ['<span style="text-decoration:line-through">2,300</span>2,150명', '2,3002,150명']])
      assert.equal(text(marked, old), plain);
  }
});
