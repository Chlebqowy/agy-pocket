// Test the Orbit skills (bridge/orbit-skills/*.md and the "orbit skills" block in server.mjs):
// every guide parses, the install writes a Claude plugin stamped with the version, drops stale
// skills, and every client command the runtime note names is documented.
//   node tools/orbit-skills-test.mjs
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const bridge = path.join(here, '..', 'bridge');
const src = fs.readFileSync(path.join(bridge, 'server.mjs'), 'utf8');
const a = src.indexOf('// --- orbit skills ---');
const b = src.indexOf('// --- end orbit skills ---');
assert.ok(a > 0 && b > a, 'orbit skills markers not found');
const { readOrbitSkillSources, parseOrbitSkill, installOrbitSkills, orbitRuntimeNote } = new Function(
  'fs', 'path',
  `${src.slice(a, b)}\nreturn { readOrbitSkillSources, parseOrbitSkill, installOrbitSkills, orbitRuntimeNote };`,
)(fs, path);

let failures = 0;
const step = (name, fn) => {
  try { fn(); console.log(`ok   ${name}`); }
  catch (e) { failures++; console.log(`FAIL ${name}\n     ${e.stack || e.message}`); }
};

const sources = readOrbitSkillSources(path.join(bridge, 'orbit-skills'));
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'orbit-skills-'));
try {
  step('the guides parse, named after their files', () => {
    assert.ok(Object.keys(sources).length >= 3, 'expected several skills');
    for (const [name, text] of Object.entries(sources)) {
      const skill = parseOrbitSkill(text);
      assert.ok(skill, `${name}: no frontmatter`);
      assert.equal(skill.name, name, `${name}: frontmatter name differs`);
      assert.ok(skill.description.length > 20 && skill.description.length <= 250, `${name}: description length`);
      assert.ok(skill.body.trim().length > 200, `${name}: body too short`);
    }
  });

  step('install writes a stamped Claude plugin and drops stale skills', () => {
    fs.mkdirSync(path.join(root, 'skills', 'gone'), { recursive: true });
    const skills = installOrbitSkills(sources, root, '9.8.7');
    assert.equal(skills.length, Object.keys(sources).length);
    assert.ok(!fs.existsSync(path.join(root, 'skills', 'gone')));
    const plugin = JSON.parse(fs.readFileSync(path.join(root, '.claude-plugin', 'plugin.json'), 'utf8'));
    assert.equal(plugin.name, 'orbit');
    assert.equal(plugin.version, '9.8.7');
    for (const s of skills) {
      const text = fs.readFileSync(s.file, 'utf8');
      assert.match(text, /^---\nname: /);
      assert.ok(text.includes('_Written for Orbit 9.8.7._'), `${s.name}: no version stamp`);
    }
  });

  step('the runtime note names every skill and its folder', () => {
    const note = orbitRuntimeNote(installOrbitSkills(sources, root, '1.0.0'), root);
    for (const name of Object.keys(sources)) assert.ok(note.includes(`${name}: `), name);
    assert.ok(note.includes(path.join(root, 'skills')));
    assert.ok(!orbitRuntimeNote([], root).includes('Orbit skills'));
  });

  step('every client command in the runtime note is documented', () => {
    const note = orbitRuntimeNote([], root);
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
