import assert from 'node:assert/strict';
import {
  mkdtempSync, mkdirSync, writeFileSync, readFileSync, readdirSync, rmSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { test } from 'node:test';

const root = process.env.RUSTBASE_AGENT_PROJECT
  ? resolve(process.env.RUSTBASE_AGENT_PROJECT)
  : resolve(import.meta.dirname, '..');

// Mock tools keep hook tests offline and prevent changes to the real index.
function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'rustbase-hooks-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const bin = join(dir, 'bin');
  mkdirSync(bin);
  const log = join(dir, 'cargo.log');
  writeFileSync(join(bin, 'git'), `#!/usr/bin/env bash
if [[ "$1" == rev-parse ]]; then
  printf '%s\\n' "$TEST_ROOT"
elif [[ "$1" == submodule && "$2" == status ]]; then
  printf '%s\\n' "$TEST_PIN_STATUS"
elif [[ "$1" == diff && "$TEST_CHANGED" == yes ]]; then
  printf 'crates/example/src/lib.rs\\n'
fi
`, { mode: 0o755 });
  writeFileSync(join(bin, 'cargo'), `#!/usr/bin/env bash
printf '%s\\n' "$*" >> "$TEST_LOG"
if [[ "$*" == "$TEST_FAIL" ]]; then
  printf 'deliberate test failure\\n' >&2
  exit 1
fi
`, { mode: 0o755 });
  return {
    run(input, {
      changed = 'yes', fail = '', codex = false, pinStatus = ' abc .rustbase',
    } = {}) {
      const config = codex ? '.codex/hooks.json' : '.claude/settings.json';
      const hookConfig = JSON.parse(readFileSync(join(root, config), 'utf8'));
      const { command } = hookConfig.hooks.Stop[0].hooks[0];
      const result = spawnSync('bash', ['-c', command], {
        cwd: dir,
        input: JSON.stringify(input),
        encoding: 'utf8',
        timeout: 5000,
        env: { ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}`,
          CLAUDE_PROJECT_DIR: root,
          TEST_ROOT: root, TEST_CHANGED: changed, TEST_LOG: log,
          TEST_PIN_STATUS: pinStatus,
          TEST_FAIL: fail },
      });
      assert.ifError(result.error);
      const calls = (() => {
        try { return readFileSync(log, 'utf8').trim().split('\n'); }
        catch (error) { if (error.code === 'ENOENT') return []; throw error; }
      })();
      return { ...result, calls };
    },
  };
}

test('false stop_hook_active runs all four quality stages', (t) => {
  const result = fixture(t).run({ stop_hook_active: false });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(result.calls, [
    'fmt --all -- --check', 'xtask clippy', 'xtask doc', 'xtask test',
  ]);
});

test('an active continuation skips recursive checks', (t) => {
  const result = fixture(t).run({ stop_hook_active: true });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(result.calls, []);
});

test('no Rust changes skips checks', (t) => {
  const result = fixture(t).run({}, { changed: 'no' });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(result.calls, []);
});

for (const stage of ['fmt --all -- --check', 'xtask clippy', 'xtask doc',
  'xtask test']) {
  test(`Codex blocks with the failure details from ${stage}`, (t) => {
    const result = fixture(t).run({ stop_hook_active: false }, {
      fail: stage, codex: true,
    });
    assert.equal(result.status, 2);
    assert.match(result.stderr, /deliberate test failure/);
    assert.equal(result.stdout, '');
    assert.equal(result.calls.at(-1), stage);
  });
}

test('Codex returns JSON after checking from outside the root', (t) => {
  const result = fixture(t).run({ stop_hook_active: false }, { codex: true });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(JSON.parse(result.stdout), {});
  assert.equal(result.calls.length, 4);
});

test('Codex returns JSON when no checks are needed', (t) => {
  const result = fixture(t).run({}, { changed: 'no', codex: true });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(JSON.parse(result.stdout), {});
  assert.deepEqual(result.calls, []);
});

test('every shared command and domain skill has a matching adapter', () => {
  const commands = readdirSync(join(root, '.claude/commands'))
    .filter((name) => name.endsWith('.md'));
  const domains = readdirSync(join(root, '.claude/skills'));
  const sources = [
    ...commands.map((name) => [name.slice(0, -3), `.claude/commands/${name}`]),
    ...domains.map((name) => [name, `.claude/skills/${name}/SKILL.md`]),
  ];
  const installed = readdirSync(join(root, '.agents/skills'));
  const downstream = !!process.env.RUSTBASE_AGENT_PROJECT;
  if (!downstream) {
    assert.deepEqual(installed.toSorted(), [
      ...sources.map(([name]) => name), 'claude-to-codex',
    ].sort());
  }
  for (const [name, source] of sources) {
    // Consumers choose which commands to expose and their invocation policy.
    if (downstream && !installed.includes(name)) continue;
    const dir = join(root, '.agents/skills', name);
    const adapter = readFileSync(join(dir, 'SKILL.md'), 'utf8');
    assert.ok(adapter.startsWith(`---\nname: ${name}\n`));
    assert.match(adapter, /\ndescription: .+\n---\n/);
    assert.ok(adapter.includes(source));
    assert.ok(readFileSync(join(root, source), 'utf8').length > 0);
    if (!downstream && source.startsWith('.claude/commands/')) {
      assert.equal(readFileSync(join(dir, 'agents/openai.yaml'), 'utf8'),
        'policy:\n  allow_implicit_invocation: false\n');
    }
  }
});

test('Codex-only migration skill can find the shared adoption workflow', {
  skip: !!process.env.RUSTBASE_AGENT_PROJECT,
}, () => {
  const skill = readFileSync(join(root,
    '.agents/skills/claude-to-codex/SKILL.md'), 'utf8');
  assert.match(skill, /^---\nname: claude-to-codex\n/);
  const target = '.claude/commands/rustbase-adopt.md';
  assert.ok(skill.includes(`\`${target}\``));
  assert.match(readFileSync(join(root, target), 'utf8'), /^---\n/);
});

test('every shared reviewer has a Codex role pointing to its brief', () => {
  const names = readdirSync(join(root, '.claude/agents'))
    .filter((name) => name.endsWith('.md')).map((name) => name.slice(0, -3));
  const roles = readdirSync(join(root, '.codex/agents'))
    .filter((name) => name.endsWith('.toml'));
  const downstream = !!process.env.RUSTBASE_AGENT_PROJECT;
  if (!downstream) {
    assert.deepEqual(roles.toSorted(), names.map((name) => `${name}.toml`).sort());
  }
  for (const name of names) {
    if (downstream && !roles.includes(`${name}.toml`)) continue;
    const role = readFileSync(join(root, '.codex/agents', `${name}.toml`),
      'utf8');
    assert.ok(role.startsWith(`name = "${name}"\n`));
    assert.ok(role.includes(`.claude/agents/${name}.md`));
    assert.match(role, /developer_instructions = """/);
    assert.match(role, /do not edit files, commit, or push/);
  }
});

test('pinned consumer entry points resolve to shared instructions', {
  skip: !process.env.RUSTBASE_AGENT_PROJECT,
}, () => {
  let count = 0;
  for (const dir of ['.claude/commands', '.claude/agents']) {
    for (const name of readdirSync(join(root, dir))) {
      if (!name.endsWith('.md')) continue;
      const source = readFileSync(join(root, dir, name), 'utf8');
      const pinned = `.rustbase/${dir}/${name}`;
      const hasPinnedSource = source.split('\n').some((line) =>
        line.startsWith('Read ') && line.includes('`.rustbase/'));
      if (!hasPinnedSource) continue;
      assert.ok(
        source.includes(`\`${pinned}\``),
        `expected ${pinned} in ${dir}/${name}`,
      );
      assert.match(readFileSync(join(root, pinned), 'utf8'), /^---\n/);
      count += 1;
    }
  }
  assert.ok(count > 0, 'expected at least one pinned command or reviewer');
});

test('pinned consumer hooks refuse an uninitialized or mismatched pin', {
  skip: !process.env.RUSTBASE_AGENT_PROJECT,
}, (t) => {
  for (const codex of [false, true]) {
    for (const pinStatus of ['-abc .rustbase', '+abc .rustbase']) {
      const result = fixture(t).run({}, { codex, pinStatus });
      assert.equal(result.status, 2, result.stderr);
      assert.match(result.stderr, /git submodule update --init \.rustbase/);
      assert.deepEqual(result.calls, []);
      assert.equal(result.stdout, '');
    }
  }
});
