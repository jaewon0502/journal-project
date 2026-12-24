// Join calls with oracle answers: answers.cjs <calls.jsonl> <oracle.jsonl>
'use strict';
const fs = require('node:fs');
const [calls, answers] = process.argv.slice(2).map(f => fs.readFileSync(f, 'utf8').split('\n').filter(Boolean).map(JSON.parse));
calls.forEach((call, i) => { const {module, fn, args, stored} = call; process.stdout.write(JSON.stringify({module, fn, args, stored, ...answers[i]}) + '\n'); });
