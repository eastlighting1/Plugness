#!/usr/bin/env node
import {spawnSync} from 'node:child_process';
import {mkdtempSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {prepareRuntime} from './runtime.mjs';

const directory = mkdtempSync(join(tmpdir(), 'plugness-cli-'));
try {
  const result = spawnSync(prepareRuntime(directory), process.argv.slice(2), {stdio: 'inherit', windowsHide: true});
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
} finally {
  rmSync(directory, {recursive: true, force: true, maxRetries: 3});
}
