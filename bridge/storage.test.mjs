import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { migrateStorage, storagePaths } from './storage.mjs';

test('moves old settings, session state and complete cloud checkouts once', (t) => {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'orbit-storage-'));
  t.after(() => fs.rmSync(home, { recursive: true, force: true }));
  const base = (name) => path.join(home, name);
  const win = process.platform === 'win32';
  const previous = { ...process.env };
  t.after(() => {
    for (const key of ['APPDATA', 'LOCALAPPDATA', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME']) {
      if (previous[key] === undefined) delete process.env[key];
      else process.env[key] = previous[key];
    }
  });
  process.env.APPDATA = base('roaming');
  process.env.LOCALAPPDATA = base('local');
  process.env.XDG_CONFIG_HOME = base('config');
  process.env.XDG_DATA_HOME = base('data');
  process.env.XDG_STATE_HOME = base('state');

  function put(file, content) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content);
  }

  const paths = storagePaths(home);
  assert.equal(paths.cloud, path.join(base(win ? 'local' : process.platform === 'darwin'
    ? 'Library/Application Support' : 'data'), 'orbit', 'cloud'));
  put(base('.config/agy-pocket/config.json'), 'old settings');
  put(path.join(paths.config, 'config.json'), 'current settings');
  put(base('.config/agy-pocket/theme.css'), 'theme');
  put(base('.agy-pocket/sessions.json'), 'sessions');
  put(base('.agy-pocket/tls-identity.json'), 'identity');
  put(base('.orbit-cloud/.git/HEAD'), 'primary');
  put(base('.orbit-cloud-locations/second/.git/HEAD'), 'secondary');

  const result = migrateStorage(home);
  assert.equal(fs.readFileSync(path.join(result.config, 'config.json'), 'utf8'), 'current settings');
  const backup = fs.readdirSync(result.config).find((name) => name.startsWith('legacy-backup-'));
  assert.ok(backup);
  assert.equal(fs.readFileSync(path.join(result.config, backup, 'config.json'), 'utf8'), 'old settings');
  assert.equal(fs.readFileSync(path.join(result.config, 'theme.css'), 'utf8'), 'theme');
  assert.equal(fs.readFileSync(result.files['sessions.json'], 'utf8'), 'sessions');
  assert.equal(fs.readFileSync(result.files['tls-identity.json'], 'utf8'), 'identity');
  assert.equal(fs.readFileSync(path.join(result.cloud, '.git/HEAD'), 'utf8'), 'primary');
  assert.equal(fs.readFileSync(path.join(result.locations, 'second/.git/HEAD'), 'utf8'), 'secondary');
  assert.equal(fs.existsSync(base('.orbit-cloud')), false);
  assert.equal(fs.existsSync(base('.orbit-cloud-locations')), false);
  assert.deepEqual(migrateStorage(home), result);
});
