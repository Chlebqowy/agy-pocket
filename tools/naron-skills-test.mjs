// Test the Naron skills (bridge/naron-skills/*.md and the "naron skills" block in server.mjs):
// every guide parses, the install writes a Claude plugin stamped with the version, drops stale
// skills, and every client command the runtime note names is documented.
//   node tools/naron-skills-test.mjs
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const bridge = path.join(here, '..', 'bridge');
const src = fs.readFileSync(path.join(bridge, 'server.mjs'), 'utf8');
const a = src.indexOf('// --- naron skills ---');
const b = src.indexOf('// --- end naron skills ---');
assert.ok(a > 0 && b > a, 'naron skills markers not found');
const { readNaronSkillSources, parseNaronSkill, installNaronSkills, naronRuntimeNote } = new Function(
  'fs', 'path',
  `${src.slice(a, b)}\nreturn { readNaronSkillSources, parseNaronSkill, installNaronSkills, naronRuntimeNote };`,
)(fs, path);

let failures = 0;
const step = (name, fn) => {
  try { fn(); console.log(`ok   ${name}`); }
  catch (e) { failures++; console.log(`FAIL ${name}\n     ${e.stack || e.message}`); }
};

const sources = readNaronSkillSources(path.join(bridge, 'naron-skills'));
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-skills-'));
try {
  step('the guides parse, named after their files', () => {
    assert.ok(Object.keys(sources).length >= 3, 'expected several skills');
    for (const [name, text] of Object.entries(sources)) {
      const skill = parseNaronSkill(text);
      assert.ok(skill, `${name}: no frontmatter`);
      assert.equal(skill.name, name, `${name}: frontmatter name differs`);
      assert.ok(skill.description.length > 20 && skill.description.length <= 250, `${name}: description length`);
      assert.ok(skill.body.trim().length > 200, `${name}: body too short`);
    }
  });

  step('install writes a stamped Claude plugin and drops stale skills', () => {
    fs.mkdirSync(path.join(root, 'skills', 'gone'), { recursive: true });
    const skills = installNaronSkills(sources, root, '9.8.7');
    assert.equal(skills.length, Object.keys(sources).length);
    assert.ok(!fs.existsSync(path.join(root, 'skills', 'gone')));
    const plugin = JSON.parse(fs.readFileSync(path.join(root, '.claude-plugin', 'plugin.json'), 'utf8'));
    assert.equal(plugin.name, 'naron');
    assert.equal(plugin.version, '9.8.7');
    for (const s of skills) {
      const text = fs.readFileSync(s.file, 'utf8');
      assert.match(text, /^---\nname: /);
      assert.ok(text.includes('_Written for Naron 9.8.7._'), `${s.name}: no version stamp`);
    }
  });

  step('the runtime note names every skill and its folder', () => {
    const note = naronRuntimeNote(installNaronSkills(sources, root, '1.0.0'), root);
    for (const name of Object.keys(sources)) assert.ok(note.includes(`${name}: `), name);
    assert.ok(note.includes(path.join(root, 'skills')));
    assert.ok(!naronRuntimeNote([], root).includes('Naron skills'));
  });

  step('every client command in the runtime note is documented', () => {
    const note = naronRuntimeNote([], root).replace(/!\[.*?\]\(.*?\)/g, ''); // the image example is a path
    const all = Object.values(sources).join('\n');
    for (const [cmd] of note.matchAll(/\/[a-z][a-z-]+/g)) {
      assert.ok(all.includes(`\`${cmd}`), `${cmd} is not in any guide`);
    }
  });
} finally {
  fs.rmSync(root, { recursive: true, force: true });
}
if (failures) {
  console.log(`${failures} failed`);
  process.exit(1);
}
console.log('all passed');
