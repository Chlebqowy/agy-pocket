import assert from 'node:assert/strict';
import {
  DEFAULT_TITLE_PROMPT,
  effectiveTitlePrompt,
  buildTitleInstruction,
  promptInstructions,
  cleanGeneratedTitle,
  createTitleFilter,
} from '../bridge/title.mjs';

function test(name, fn) {
  fn();
  console.log(`ok - ${name}`);
}

test('effectiveTitlePrompt falls back to default when blank', () => {
  assert.equal(effectiveTitlePrompt(''), DEFAULT_TITLE_PROMPT);
  assert.equal(effectiveTitlePrompt('   '), DEFAULT_TITLE_PROMPT);
  assert.equal(effectiveTitlePrompt('  3 words max  '), '3 words max');
  assert.ok(buildTitleInstruction('3 words max').includes('3 words max'));
  assert.ok(buildTitleInstruction('').includes('<conversation-title>'));
});

test('cleanGeneratedTitle trims quotes, markdown, whitespace and length', () => {
  assert.equal(cleanGeneratedTitle('  "Fix   sidebar\nlayout"  '), 'Fix sidebar layout');
  assert.equal(cleanGeneratedTitle('**# Build pipeline**'), 'Build pipeline');
  assert.equal(Array.from(cleanGeneratedTitle('a'.repeat(120))).length, 80);
});

test('createTitleFilter extracts title streamed across tiny chunks', () => {
  const f = createTitleFilter();
  const chunks = [
    '\n',
    '<conv',
    'ersation-title>',
    'Naprawa ',
    'błędu 🚀',
    '</conver',
    'sation-title>',
    '\n',
    '\n',
    'Cześć, ',
    'zaczynajmy.',
  ];
  let out = '';
  let title = null;
  for (const c of chunks) {
    const res = f.push(c);
    out += res.text;
    if (res.title) {
      assert.equal(title, null);
      title = res.title;
    }
  }
  out += f.finish();
  assert.equal(title, 'Naprawa błędu 🚀');
  assert.equal(out, 'Cześć, zaczynajmy.');
});

test('createTitleFilter passes normal replies through immediately', () => {
  const f = createTitleFilter();
  const first = f.push('Sure!');
  assert.equal(first.title, null);
  assert.equal(first.text, 'Sure!');
  const second = f.push(' <conversation-title>Not a title</conversation-title>');
  assert.equal(second.title, null);
  assert.equal(second.text, ' <conversation-title>Not a title</conversation-title>');
});

test('createTitleFilter flushes unclosed tag cleanly', () => {
  const f = createTitleFilter();
  assert.equal(f.push('<conversation-title>Halfway').text, '');
  assert.equal(f.finish(), '<conversation-title>Halfway');

  const f2 = createTitleFilter();
  const res = f2.push('<conversation-title>Forgot close\n\nBody text');
  assert.equal(res.title, null);
  assert.equal(res.text, '<conversation-title>Forgot close\n\nBody text');
});

test('custom instructions apply only on the first turn and independently of titles', () => {
  const opts = { customInstructions: '  Be brief.  ' };
  assert.equal(promptInstructions([], true, {}), buildTitleInstruction());
  assert.equal(promptInstructions([], false, { customInstructions: '  ' }), '');
  assert.equal(promptInstructions([], false, opts), 'Be brief.');
  assert.equal(promptInstructions([], true, opts), buildTitleInstruction() + '\n\nBe brief.');
  assert.equal(promptInstructions([{ update: { sessionUpdate: 'user_message' } }], false, opts), '');
});
