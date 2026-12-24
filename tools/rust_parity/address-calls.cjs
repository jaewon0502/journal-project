// Print awkward addresses for the url crate and the functions that use it: address-calls.cjs [variations] [seed]
'use strict';
const [count = '4000', seed = '1'] = process.argv.slice(2);
const {random, pick, chance} = require('./variations.cjs')(seed);
const {domainToUnicode} = require('node:url');
// Node accepts a host with a broken international label such as xn--a. The url crate refuses it,
// as the URL standard does. No such host can be registered, so these calls are left out.
const broken = text => [...text.matchAll(/xn--[^.:/\\?#@"\s]*/giu)].some(([label]) => /^xn--/iu.test(domainToUnicode(label)));
// The url crate also writes three addresses differently that are not web addresses: a space before
// ? or # in mailto:a ?b, .. or an empty first folder in file:////a/../b, and a first \ in \a that
// belongs to a page at custom://. No source can have them.
const offWeb = text => /"\s*(?!https?:)[a-z]+:(?!\/)[^"?#]* [?#]/iu.test(text) || /"\s*file:(?:[^"?#]*\.\.|\/\/[^"?#/]*(?:\/|\\\\){2})/iu.test(text)
  || /"args":\["\s*\\\\[^"]*","\s*custom:/iu.test(text);
const left = {host: 0, offWeb: 0};
const call = (module, fn, ...args) => {
  const line = JSON.stringify({module, fn, args});
  // Address parsers drop tabs and line breaks, even inside a host.
  const read = line.replace(/\\[tnr]/g, '');
  if (broken(read)) left.host++; else if (offWeb(read)) left.offWeb++; else process.stdout.write(line + '\n');
};
const hosts = ['a.example', 'A.Example', 'a.example.', '한글.example', 'xn--bj0bj06e.example', 'ＡＢＣ.example', 'a。b.example', 'faß.example', 'ǆ.example', '☃.example', 'a_b.example', '-a-.example', 'a--b.example', 'xn--a.example', 'xn--.example', 'a\u00adb.example', 'a\u200db.example', '\u200b.example',
  'x.invalid', 'X.INVALID.', 'invalid', 'invalid..', 'x.invalid.example', '127.0.0.1', '127.1', '0x7f.1', '2130706433', '256.1.1.1', '1.2.3.4.5', '1.2.3.08', '[::1]', '[::FFFF:1.2.3.4]', '[1:2:0:0:5:0:0:0]', '[::1', 'a b.example', 'a%20b.example', 'a%2eb.example', '%ED%95%9C.example', 'a<b.example', 'a^b.example', 'a|b.example', '', '.', '..', 'a..b', 'a'.repeat(64) + '.example', 'é.example', 'e\u0301.example', '1.example', 'example.1'];
const schemes = ['https://', 'http://', 'HTTPS://', 'https:/', 'https:', 'https:\\\\', 'http:///', ' https://', '\thttps://', 'ht\ntps://', 'ftp://', 'file://', 'file:///', 'javascript:', 'data:text/plain,', 'mailto:', 'about:', 'blob:https://', 'custom://', '//', ''];
const users = ['', '', '', '', '', 'user@', 'user:pw@', ':pw@', '@', ':@', 'a@b@', 'us%65r:p@', '한@'];
const ports = ['', '', '', '', ':80', ':443', ':8080', ':', ':0', ':65536', ':00443', ':x', ': 80'];
const paths = ['', '/', '/record.pdf', '/a/../b/./c', '/a/%2e%2E/b', '/a//b', '/한글/자료.pdf', '/%ED%95%9C', '/%zz', '/a b', '/a"b<c>d`e{f}', '/a\\b', '/a|b^c', "/it's", '/a;b=c', '/x.html', '/x.PDF', '/x.xlsx', '/😀', '/a\tb\nc', '/..', '/.', '/a/..', '/view', '/~user/[1]'];
const queries = ['', '', '?', '?id=7', '?b=2&a=1&b=1', '?a=%ED%95%9C', '?a=한', "?a='\"<>", '?a+b=c+d', '?a=%2B%20', '?=x&&=', '?utm_source=x&id=1', '?page=3&no=4', '?file=/record.pdf', '?file=https%3A%2F%2Fb.example%2Fx.pdf%3Futm_a%3D1', '?file=../x.pdf', '?FILE=x.pdf', '?file=A', '?pdfUrl=ftp://b.example/x.pdf', '?file=https://b.example/v?file=https://c.example/v?file=d.pdf',
  '?X-Amz-Signature=1&k=2', '?token=1&Expires=2', '?a=%zz&b=%', '?a=\u{1F600}', '?a=%FF', '?😀=1&ﬀ=2', '?key=a#b'];
const hashes = ['', '', '#', '#page=3', '#page=3&zoom=100', '#page=03', '#page=3&page=4', '#page=9007199254740993', '#nameddest=x&page=3', '#/file/9', '#!/file/9?tab=1&id=2', '#!doc', '#/', '#!/?docId=5', '#!/?utm_a=1', '#section=1&docId=4', '#?docId=5', '#a b', '#한', '#a"<>`', '#view=FitH&page=2', '#file=/x.pdf', '#file=/x.pdf&page=2', '#a=1#b', '#/a/?utm_x=1', '#%', '#page=３'];
const at = text => chance(.05) ? text.slice(0, Math.floor(random() * text.length)) + pick([' ', '\t', '\\', '%', '#', '?', '@', ':', '/', '\u0000', '\u00a0', '한', '.', '\u007f', '[']) + text.slice(Math.floor(random() * text.length)) : text;
const address = () => at(pick(chance(.75) ? schemes.slice(0, 2) : schemes) + pick(chance(.8) ? ['', 'user@'].slice(0, chance(.95) ? 1 : 2) : users) + pick(chance(.6) ? hosts.slice(0, 5) : hosts) + pick(ports) + pick(paths) + pick(queries) + pick(hashes));
const locators = ['PDF 3쪽', 'PDF 뷰어 2~4쪽', 'PDF파일 2 – 4 페이지', 'ＰＤＦ ３쪽', 'pdf 3 쪽, PDF 7쪽', '3쪽', 'PDF 03쪽', 'PDF 99999999999999999999쪽', 'PDF 4-2쪽', 'PDF 2∼4쪽', 'PDF', ''];
const source = (id, more) => ({id, title: id, url: address(), locator: pick(locators), excerpt: `${id} 발췌`, version: '확정본', ...(chance(.4) ? {originUrl: address()} : {}), ...(chance(.4) ? {pdfPage: pick(['1', '3', '0', '', '03', '9007199254740991', '9007199254740992', ' 3', '３'])} : {}), ...(chance(.1) ? {pdfSha256: pick(['a', 'b']).repeat(64)} : {}), ...more});
for (const host of hosts) for (const scheme of ['https://', 'custom://']) call('url', 'parse', scheme + host + '/x');
for (const list of [schemes, users, ports, paths, queries, hashes]) for (const part of list) call('url', 'parse', (list === schemes ? part : 'https://') + (list === users ? part : '') + 'a.example' + (list === ports ? part : '') + (list === paths || list === queries || list === hashes ? part : ''));
for (const query of queries) { call('url', 'query', query); call('url', 'query', query.slice(1)); }
for (const locator of locators) for (const page of ['1', '3', '03', '99999999999999999999', '']) call('factcheck-engine', 'pdfPageInLocator', locator, page);
for (let i = 0; i < Number(count); i++) {
  const url = address();
  call('url', 'parse', url);
  if (chance(.4)) call('url', 'parse', pick([address(), pick(paths) + pick(queries) + pick(hashes), pick(paths).slice(1) + pick(queries)]), url);
  if (chance(.3)) call('url', 'setHash', url, pick([...hashes, 'page=3', '', ' a', 'a\nb', 'zoom=1%2C2']));
  if (chance(.3)) call('url', 'writeQuery', Array.from({length: Math.floor(random() * 4)}, () => [pick(['a', 'b', '한', '😀', 'ﬀ', 'a b', '']), pick(["it's *-._~!()", '한 글', 'a+b&c=d', '😀', '%20', ''])]));
  const one = source('a'), two = source('b', chance(.3) ? {url: one.originUrl ?? one.url} : {}), three = source('c', chance(.3) ? {originUrl: two.url} : {});
  call('factcheck-engine', 'sourceTarget', one);
  call('factcheck-engine', 'isMock', one);
  call('factcheck-engine', 'sameSourceDocument', [one, two, three], one, pick([two, three]));
  call('workspace-snapshot', 'sourceDefaults', two);
  call('workspace-snapshot', 'sourceIdentity', three);
  call('field-citation', 'fromSource', two);
  if (chance(.3)) call('factcheck-engine', 'prepare', '참여자는 50명이다.', [one, two].slice(0, 1 + Math.floor(random() * 2)), []);
}
console.error(`left out: ${left.host} calls with a broken international host name, ${left.offWeb} with a mailto:, file: or custom: address that the url crate writes differently`);
