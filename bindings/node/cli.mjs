#!/usr/bin/env node
import {spawnSync} from 'node:child_process';
import {prepareRuntime} from './runtime.mjs';

const result = spawnSync(prepareRuntime(), process.argv.slice(2), {stdio: 'inherit', windowsHide: true});
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
