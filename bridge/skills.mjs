import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

/** Visible direct subfolders, sorted like Acrux's `subfolders`. */
function subfolders(dir) {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
  const dirs = [];
  for (const entry of entries) {
    if (entry.name.startsWith('.')) continue;
    const full = path.join(dir, entry.name);
    try {
      // stat follows a visible symlink to a directory, as Rust's Path::is_dir does.
      if (fs.statSync(full).isDirectory()) dirs.push(full);
    } catch {}
  }
  return dirs.sort(compareText);
}

function compareText(a, b) {
  return Buffer.compare(Buffer.from(a), Buffer.from(b));
}

/** Skill folder roots in precedence order: project first, then user. */
function roots(backend, home, cwd) {
  let project;
  let user;
  switch (backend) {
    case 'claude':
      project = ['.claude/skills'];
      user = ['.claude/skills'];
      break;
    case 'codex':
      project = ['.codex/skills', '.agents/skills'];
      user = ['.codex/skills', '.agents/skills', '.codex/skills/.system'];
      break;
    case 'agy':
      project = ['.agents/skills', '.agent/skills'];
      user = [
        '.gemini/config/skills',
        '.gemini/antigravity-cli/skills',
        '.gemini/antigravity-cli/builtin/skills',
      ];
      break;
    case 'kimi':
    case 'local':
    default:
      return [];
  }
  const out = [
    ...project.map((root) => ({ root: path.join(cwd, root), project: true })),
    ...user.map((root) => ({ root: path.join(home, root), project: false })),
  ];
  if (backend === 'agy') {
    for (const plugin of subfolders(path.join(home, '.gemini/config/plugins'))) {
      out.push({ root: path.join(plugin, 'skills'), project: false });
    }
  }
  return out;
}

/** A front matter value: plain, quoted, or continued on indented lines (`>`, `|`). */
function field(text, key) {
  const lines = String(text).replace(/^\uFEFF+/, '').split('\n');
  if (lines.length === 0 || lines[0].trim() !== '---') return null;
  let end = 1;
  while (end < lines.length && lines[end].trim() !== '---') end++;
  const front = lines.slice(1, end);
  const at = front.findIndex((line) => line.startsWith(key) && line[key.length] === ':');
  if (at < 0) return null;
  const first = front[at].slice(key.length + 1).trim();
  let value = first.startsWith('>') || first.startsWith('|') ? '' : first;
  for (let i = at + 1; i < front.length && (front[i].startsWith(' ') || front[i].startsWith('\t')); i++) {
    value += ` ${front[i].trim()}`;
  }
  value = value.trim().replace(/^["']+|["']+$/g, '');
  return value ? value : null;
}

/** The skills `backend` has in `cwd`, using the bridge user's home. */
export function discoverSkills(backend, cwd) {
  return discoverSkillsIn(backend, os.homedir(), cwd);
}

/** Dependency-injected form for tests and embedders, mirroring Acrux's discover_in. */
export function discoverSkillsIn(backend, home, cwd) {
  const skills = [];
  const seen = new Set();
  for (const { root, project } of roots(backend, home, cwd)) {
    for (const dir of subfolders(root)) {
      const file = path.join(dir, 'SKILL.md');
      let text;
      try {
        text = fs.readFileSync(file, 'utf8');
      } catch {
        continue;
      }
      const name = field(text, 'name') || path.basename(dir);
      if (seen.has(name)) continue;
      seen.add(name);
      skills.push({
        name,
        description: field(text, 'description') || '',
        path: file,
        project,
      });
    }
  }
  return skills.sort((a, b) => compareText(a.name, b.name));
}
