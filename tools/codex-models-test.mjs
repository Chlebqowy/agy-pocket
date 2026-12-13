// The bridge serves Codex's own model catalog and passes the chosen effort to `codex exec`.
//   node tools/codex-models-test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const source = fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'bridge', 'server.mjs'), 'utf8');
const cut = (name) => {
  const start = source.indexOf(`function ${name}(`);
  assert.ok(start >= 0, name);
  return source.slice(start, source.indexOf('\n}\n', start) + 3);
};
const { parseCodexCatalog, codexEffortArgs } = new Function(`
  ${cut('parseCodexCatalog')}
  ${cut('codexEffortArgs')}
  const codexModelList = () => [{ id: 'listed', efforts: ['low', 'high'] }];
  return { parseCodexCatalog, codexEffortArgs };
`)();

const models = parseCodexCatalog(JSON.stringify({ models: [
  { slug: 'a', display_name: 'A', description: 'd', visibility: 'list', supported_reasoning_levels: [{ effort: 'low' }, { effort: 'max' }] },
  { slug: 'b', visibility: 'hide' },
] }));
assert.deepEqual(models, [{ id: 'a', name: 'A', description: 'd', efforts: ['low', 'max'] }]);
assert.throws(() => parseCodexCatalog('{}'));
console.log('ok   only listed models, with their efforts');

assert.deepEqual(codexEffortArgs('listed', 'high'), ['-c', 'model_reasoning_effort="high"']);
assert.deepEqual(codexEffortArgs('listed', 'medium'), []);
assert.deepEqual(codexEffortArgs('default', 'medium'), []);
assert.deepEqual(codexEffortArgs('default', 'xhigh'), ['-c', 'model_reasoning_effort="xhigh"']);
assert.deepEqual(codexEffortArgs('default', 'a" x'), []);
console.log('ok   effort arguments');
console.log('all passed');
