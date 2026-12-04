// Test the Claude -> Gemini rules mirror (split rule files under Antigravity's 24000-byte limit,
// GEMINI.md as a pointer, no .trash skills) against an isolated temp HOME.
//   node tools/gemini-mirror-test.mjs
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const src = fs.readFileSync(path.join(here, '..', 'bridge', 'server.mjs'), 'utf8');
const startMarker = '// --- gemini rules mirror ---';
const endMarker = '// --- end gemini rules mirror ---';
const a = src.indexOf(startMarker);
const b = src.indexOf(endMarker);
assert.ok(a > 0 && b > a, 'gemini rules mirror markers not found');
const body = src.slice(a, b);

function instantiate(homeDir) {
  const fakeOs = { ...os, homedir: () => homeDir };
  return new Function(
    'fs', 'path', 'os',
    `${body}\nreturn { mirrorClaudeToGemini, readGeminiRules, splitRulesBySection };`,
  )(fs, path, fakeOs);
}

const write = (p, t) => { fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, t, 'utf8'); };

const home = fs.mkdtempSync(path.join(os.tmpdir(), 'orbit-gemini-mirror-'));
let failures = 0;
const step = (name, fn) => {
  try { fn(); console.log(`ok   ${name}`); }
  catch (e) { failures++; console.log(`FAIL ${name}\n     ${e.stack || e.message}`); }
};

try {
  const claude = path.join(home, '.claude');
  const gemini = path.join(home, '.gemini');
  const rules = path.join(gemini, 'config', 'plugins', 'claude-setup', 'rules');

  // ~30 KB CLAUDE.md: 12 sections, one with a fenced block holding a '# ' line that must not split.
  const filler = 'x'.repeat(2400);
  let md = '';
  for (let i = 1; i <= 12; i++) {
    md += `# Section ${i}\n- rule ${i} ${filler}\n`;
    if (i === 5) md += '```\n# not a heading\n```\n';
    if (i === 6) md += 'See `~/.claude/CLAUDE.md` and `~/.claude/skills/handoff/SKILL.md`.\n';
    md += '\n';
  }
  write(path.join(claude, 'CLAUDE.md'), md);
  write(path.join(claude, 'skills', 'handoff', 'SKILL.md'), '---\nname: handoff\n---\nbody\n');
  write(path.join(claude, 'skills', '.trash', '123-abc', 'old', 'SKILL.md'), 'trash\n');
  write(path.join(claude, 'agents', 'web-ui.md'), '---\nname: web-ui\n---\nRead ~/.claude/CLAUDE.md\n');
  // Leftovers from the old layout must disappear.
  write(path.join(rules, 'AGENTS.md'), 'old full copy\n');
  write(path.join(gemini, 'GEMINI.md'), 'old full copy\n');

  const mod = instantiate(home);
  mod.mirrorClaudeToGemini();
  const ruleFiles = fs.readdirSync(rules).sort();

  step('one claude-NN.md file per top-level section, old AGENTS.md removed', () => {
    assert.equal(ruleFiles.length, 12, String(ruleFiles));
    assert.ok(ruleFiles.every((n) => /^claude-\d\d\.md$/.test(n)), String(ruleFiles));
  });
  step('every rule file is under the 24000-byte limit', () => {
    for (const n of ruleFiles) {
      const size = fs.statSync(path.join(rules, n)).size;
      assert.ok(size < 24000, `${n} is ${size} bytes`);
    }
  });
  step('splits only at top-level headings outside code fences', () => {
    for (const n of ruleFiles) {
      const t = fs.readFileSync(path.join(rules, n), 'utf8').replace(/^<!--.*?-->\s*/s, '');
      assert.ok(t.startsWith('# Section '), `${n} starts mid-section`);
    }
    const all = ruleFiles.map((n) => fs.readFileSync(path.join(rules, n), 'utf8')).join('');
    assert.ok(all.includes('```\n# not a heading\n```'), 'fenced block was split or lost');
  });
  step('GEMINI.md is a short pointer, not a second copy', () => {
    const g = fs.readFileSync(path.join(gemini, 'GEMINI.md'), 'utf8');
    assert.ok(g.length < 600, `GEMINI.md is ${g.length} bytes`);
    assert.ok(g.includes('config/plugins/claude-setup/rules/'));
  });
  step('CLAUDE.md and skills paths are rewritten for Gemini', () => {
    // The header comment names ~/.claude/CLAUDE.md as the source on purpose; check the bodies.
    const all = ruleFiles
      .map((n) => fs.readFileSync(path.join(rules, n), 'utf8').replace(/^<!--.*?-->\s*/s, ''))
      .join('');
    assert.ok(all.includes('`~/.gemini/config/plugins/claude-setup/rules/`'), 'CLAUDE.md path not rewritten');
    assert.ok(all.includes('~/.gemini/config/plugins/claude-setup/skills/handoff/SKILL.md'));
    assert.ok(!all.includes('~/.claude/'), 'a ~/.claude path survived');
  });
  step('.trash is not copied as a skill; real skills are', () => {
    const skills = fs.readdirSync(path.join(gemini, 'config', 'plugins', 'claude-setup', 'skills'));
    assert.deepEqual(skills.sort(), ['handoff']);
  });
  step('readGeminiRules returns every section once (Gemini as the base agent)', () => {
    const t = mod.readGeminiRules(gemini);
    for (let i = 1; i <= 12; i++) {
      assert.equal(t.split(`# Section ${i}\n`).length - 1, 1, `Section ${i}`);
    }
    assert.ok(!t.includes('<!-- Auto-'), 'header comments leaked');
  });
  step('re-running is idempotent', () => {
    mod.mirrorClaudeToGemini();
    assert.deepEqual(fs.readdirSync(rules).sort(), ruleFiles);
  });
  step('a small CLAUDE.md is still split, one file per section', () => {
    const files = mod.splitRulesBySection('# A\nshort\n\n# B\nshort\n');
    assert.equal(files.length, 2);
    assert.ok(files[0].includes('# A') && files[1].includes('# B'));
  });
  step('text before the first heading stays with the first section', () => {
    const files = mod.splitRulesBySection('<!-- profile -->\n\n# A\nx\n# B\ny\n');
    assert.equal(files.length, 2);
    assert.ok(files[0].includes('<!-- profile -->') && files[0].includes('# A'));
  });
  step('an oversized section splits at ## headings, then lines, every file under the limit', () => {
    const big = '# Big\n' + Array.from({ length: 6 }, (_, i) => `## Part ${i}\n${'y'.repeat(9000)}\n`).join('') +
      '## Huge\n' + Array.from({ length: 40 }, () => 'z'.repeat(1000)).join('\n') + '\n';
    const files = mod.splitRulesBySection(big);
    assert.ok(files.length >= 4, `only ${files.length} files`);
    for (const f of files) assert.ok(Buffer.byteLength(f) < 24000, `${Buffer.byteLength(f)} bytes`);
    const joined = files.map((f) => f.replace(/^<!--.*?-->\s*/s, '')).join('');
    assert.equal((joined.match(/z{1000}/g) || []).length, 40, 'lines lost while splitting');
  });
} finally {
  fs.rmSync(home, { recursive: true, force: true });
}

console.log(failures ? `\n${failures} failed` : '\nall passed');
process.exit(failures ? 1 : 0);
