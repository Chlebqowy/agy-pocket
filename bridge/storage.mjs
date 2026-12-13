import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

function absoluteBase(variable, fallback) {
  const value = process.env[variable];
  return value && path.isAbsolute(value) ? value : fallback;
}

export function storagePaths(home = os.homedir()) {
  const library = path.join(home, 'Library', 'Application Support');
  const configBase = process.platform === 'win32'
    ? absoluteBase('APPDATA', path.join(home, 'AppData', 'Roaming'))
    : process.platform === 'darwin'
      ? library
      : absoluteBase('XDG_CONFIG_HOME', path.join(home, '.config'));
  const dataBase = process.platform === 'win32'
    ? absoluteBase('LOCALAPPDATA', path.join(home, 'AppData', 'Local'))
    : process.platform === 'darwin'
      ? library
      : absoluteBase('XDG_DATA_HOME', path.join(home, '.local', 'share'));
  const stateBase = process.platform === 'win32'
    ? dataBase
    : process.platform === 'darwin'
      ? path.join(library, 'State')
      : absoluteBase('XDG_STATE_HOME', path.join(home, '.local', 'state'));
  return {
    config: path.join(configBase, 'naron'),
    state: path.join(stateBase, 'naron'),
    cloud: path.join(dataBase, 'naron', 'cloud'),
    locations: path.join(dataBase, 'naron', 'cloud-locations'),
    launcher: path.join(home, '.naron'),
    configBase,
    dataBase,
    stateBase,
  };
}

function storageEntryExists(file) {
  return fs.lstatSync(file, { throwIfNoEntry: false }) !== undefined;
}

function moveStorageEntry(from, to) {
  if (from === to || !storageEntryExists(from)) return to;
  let backup;
  try {
    const parent = path.dirname(to);
    fs.mkdirSync(parent, { recursive: true, mode: 0o700 });
    if (storageEntryExists(to)) {
      if (fs.realpathSync(from) === fs.realpathSync(to)) return to;
      backup = fs.mkdtempSync(path.join(parent, 'legacy-backup-'));
    }
    const destination = backup ? path.join(backup, path.basename(from)) : to;
    fs.renameSync(from, destination);
    if (backup) console.warn(`Kept ${to} and moved the legacy copy to ${destination}`);
    return to;
  } catch (error) {
    if (backup) fs.rmdirSync(backup);
    if (!storageEntryExists(from)) return to; // Acrux or another bridge moved it.
    console.warn(`Could not move ${from} to ${to}: ${error.message}`);
    return storageEntryExists(to) ? to : from;
  }
}

function removeEmptyStorageDir(dir) {
  try {
    fs.rmdirSync(dir);
  } catch (error) {
    if (!['ENOENT', 'ENOTEMPTY', 'EEXIST'].includes(error.code)) throw error;
  }
}

export function migrateStorage(home = os.homedir()) {
  const storage = storagePaths(home);
  const legacyConfigs = [
    path.join(storage.configBase, 'agy-pocket'),
    path.join(home, '.config', 'agy-pocket'),
    path.join(home, '.config', 'naron'),
  ];
  for (const oldConfig of legacyConfigs) {
    if (oldConfig === storage.config) continue;
    for (const entry of storageEntryExists(oldConfig) ? fs.readdirSync(oldConfig) : []) {
      moveStorageEntry(path.join(oldConfig, entry), path.join(storage.config, entry));
    }
    removeEmptyStorageDir(oldConfig);
  }
  const legacyStates = [
    path.join(storage.stateBase, 'agy-pocket'),
    path.join(home, '.agy-pocket'),
  ];
  const state = {};
  for (const name of ['logs', 'sessions.json', 'usage-limits.json', 'tls-identity.json',
    'ORBIT_CAPABILITIES.md', 'setup.log', 'naron-shell.rc', 'bridge-update']) {
    for (const oldState of legacyStates) {
      if (oldState === storage.state) continue;
      moveStorageEntry(path.join(oldState, name), path.join(storage.state, name));
    }
    state[name] = moveStorageEntry(path.join(storage.launcher, name), path.join(storage.state, name));
  }
  for (const oldState of legacyStates) {
    moveStorageEntry(path.join(oldState, 'orbit-shell.rc'), path.join(storage.state, 'naron-shell.rc'));
    if (oldState !== storage.state) removeEmptyStorageDir(oldState);
  }
  // PC installations can shed the directory completely. Termux still needs its launcher.
  removeEmptyStorageDir(storage.launcher);
  moveStorageEntry(path.join(storage.dataBase, 'orbit', 'cloud'), storage.cloud);
  moveStorageEntry(path.join(storage.dataBase, 'orbit', 'cloud-locations'), storage.locations);
  removeEmptyStorageDir(path.join(storage.dataBase, 'orbit'));
  return {
    ...storage,
    files: state,
    cloud: moveStorageEntry(path.join(home, '.orbit-cloud'), storage.cloud),
    locations: moveStorageEntry(path.join(home, '.orbit-cloud-locations'), storage.locations),
  };
}
