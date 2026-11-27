// Headless smoke test for the Orbit micro WASM engine.
// Usage: node micro-wasm/test/smoke.mjs [path/to/micro.wasm]
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import vm from 'node:vm';

const here = path.dirname(fileURLToPath(import.meta.url));
const pub = path.resolve(here, '../../web/public/micro');
const wasmPath = process.argv[2] || path.join(pub, 'micro.wasm');
vm.runInThisContext(readFileSync(path.join(pub, 'wasm_exec.js'), 'utf8'));

const go = new globalThis.Go();
const ready = new Promise((r) => (globalThis.__orbitMicroReady = r));
const { instance } = await WebAssembly.instantiate(readFileSync(wasmPath), go.importObject);
go.run(instance);
await ready;
const M = globalThis.OrbitMicro;
let failed = 0;
const check = (ok, msg) => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${msg}`);
  if (!ok) failed++;
};

const samples = {
  'a.go': ['go', 'package main\n\nfunc main() {\n\t// hi\n\tprintln("x")\n}\n'],
  'a.py': ['python', 'def f(x):\n    return "s"  # c\n'],
  'a.js': ['javascript', 'const a = "s"; // c\nfunction f() { return 1; }\n'],
  'README.md': ['markdown', '# Title\n\n*em* `code`\n'],
  'notes.txt': ['unknown', 'plain text\n'],
  'Makefile': ['makefile', 'all:\n\techo hi\n'],
  script: ['shell', '#!/bin/bash\necho "hi" # c\n'],
};
for (const [name, [ft, text]] of Object.entries(samples)) {
  const st = JSON.parse(M.open(name, text));
  check(st.filetype === ft, `${name} -> ${st.filetype} (want ${ft})`);
  if (ft !== 'unknown' && ft !== 'makefile' && ft !== 'markdown') {
    const toks = JSON.parse(M.tokenize(0, 100));
    const groups = new Set(toks.flatMap((l) => l.tokens.map((t) => t.group)));
    check([...groups].some((g) => g !== 'default'), `${name} groups: ${[...groups].join(',')}`);
    const joined = toks.map((l) => l.tokens.map((t) => t.text).join('')).join('\n');
    check(joined === text.replace(/\r/g, ''), `${name} tokens reassemble the text`);
  }
}
check(M.detectFiletype('x.rs', '') === 'rust', 'detectFiletype x.rs');
check(M.detectFiletype('noext', '#!/usr/bin/env python3') === 'python', 'detectFiletype shebang python');
check(JSON.parse(M.listFiletypes()).length > 100, 'listFiletypes > 100');

// edit / undo / redo
M.open('b.go', 'package main\n');
JSON.parse(M.applyEdit('package main\n/* open comment\n'));
let toks = JSON.parse(M.tokenize(0, 10));
check(toks[1].tokens.some((t) => t.group.startsWith('comment')), 'unterminated block comment highlighted');
M.applyEdit('package main\n/* open comment\nstill comment */\nfunc x() {}\n');
toks = JSON.parse(M.tokenize(0, 10));
check(toks[2].tokens.some((t) => t.group.startsWith('comment')), 'multi-line comment state carried');
check(!toks[3].tokens.some((t) => t.group.startsWith('comment')) && toks[3].tokens.some((t) => t.group !== 'default'), `code after comment is code again ${JSON.stringify(toks[3])}`);
let st = JSON.parse(M.getState());
check(st.dirty && st.canUndo, 'dirty + canUndo after edit');
let u = JSON.parse(M.undo());
check(u.changed && u.content === 'package main\n/* open comment\n', 'undo restores');
u = JSON.parse(M.undo());
check(u.content === 'package main\n' && !u.state.dirty, 'undo to saved state is clean');
u = JSON.parse(M.redo());
check(u.content === 'package main\n/* open comment\n', 'redo re-applies');
M.markSaved();
check(!JSON.parse(M.getState()).dirty, 'markSaved clears dirty');

// find / bracket
M.open('c.js', 'foo bar\nbar baz foo\n');
const f = JSON.parse(M.find('foo', 0, 1));
check(f.found && f.startLine === 1 && f.startCol === 8 && f.totalMatches === 2, `find next foo ${JSON.stringify(f)}`);
M.open('d.js', 'f(a[1], {b})\n');
const b = JSON.parse(M.matchBracket(0, 1));
check(b.matched && b.matchCol === 11, `bracket match ${JSON.stringify(b)}`);

// stateless highlight for chat code blocks: fence aliases, detection, editor doc untouched
const before = M.getContent();
const hl = JSON.parse(M.highlight('ts', 'const x: number = 1; // hi'));
check(hl.filetype === 'typescript' && hl.lines[0].tokens.some((t) => t.group.startsWith('comment')), 'highlight ts alias ' + JSON.stringify(hl).slice(0, 160));
const hs = JSON.parse(M.highlight('', '#!/bin/bash\necho hi'));
check(hs.filetype === 'shell', 'highlight detects shebang ' + hs.filetype);
const hr = JSON.parse(M.highlight('rust', 'fn main() {}'));
check(hr.filetype === 'rust' && hr.lines.length === 1, 'highlight rust');
check(M.getContent() === before, 'highlight leaves the editor document alone');

console.log(failed ? `\n${failed} check(s) failed` : '\nall checks passed');
process.exit(failed ? 1 : 0);
