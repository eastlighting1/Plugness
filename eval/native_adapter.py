"""Pinned native host bridge, prepaid transport, and independent fixture checks.

Invoked by batch.py; never invokes a model merely by importing this module.
The bridge is trusted executable code, not an evaluated model's result adapter.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import time
import uuid

from budget_proxy import Budget, Proxy
from native_process import run_bridge
from case_plan import plan
from fixture_services import Fixtures
from score import ROOT, verify_fixtures
from trusted_checker import check, materialize, tree


CONDITIONS = {'host-default', 'plugness-strict', 'plugness-no-instruction-block'}


def digest(path):
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8'))


def identity(request):
    if (not re.fullmatch(r'EV-(?:0[1-9]|1[0-2])', request['task'])
            or request['case'] not in ('success', 'exception')
            or request['condition'] not in CONDITIONS
            or type(request['run_index']) is not int or not 0 <= request['run_index'] < 10
            or type(request['max_cost_micro_usd']) is not int
            or request['max_cost_micro_usd'] <= 0):
        raise ValueError('invalid evaluation request')
    expected = (ROOT / 'tasks' / request['task']).resolve(strict=True)
    if Path(request['task_dir']).resolve(strict=True) != expected:
        raise ValueError('task directory does not match pinned corpus')
    return expected


def adapter(request, configuration):
    verify_fixtures()
    task_dir = identity(request)
    if configuration.get('schema') != 1:
        raise ValueError('adapter configuration schema')
    bridge = Path(configuration['bridge']).resolve(strict=True)
    if not bridge.is_file() or digest(bridge) != configuration['bridge_sha256']:
        raise ValueError('bridge executable identity mismatch')
    model = request['model']
    selected = configuration['models'][model]
    if selected['provider'] not in ('openai', 'anthropic'):
        raise ValueError('unsupported inference provider')
    scenario_name = read(task_dir / 'scenario.json')['scenario']
    scenario = (ROOT.parent / 'conformance/scenarios' /
                scenario_name.removeprefix('SC-')).resolve(strict=True)
    if scenario.parent != (ROOT.parent / 'conformance/scenarios').resolve():
        raise ValueError('scenario outside corpus')
    parent = Path(configuration['output_root']).resolve(strict=True)
    run_dir = parent / ('eval-' + uuid.uuid4().hex)
    run_dir.mkdir(mode=0o700)
    workcell = run_dir / 'workcell'
    baseline = materialize(workcell, request['task'], request['case'])
    (run_dir / 'baseline.json').write_text(json.dumps(baseline, sort_keys=True), encoding='utf-8')
    budget = Budget(run_dir / 'reservations.sqlite', request['max_cost_micro_usd'],
                    {model: selected['pricing']})
    key_name = selected['api_key_env']
    api_key = os.environ.get(key_name)
    if not api_key:
        raise ValueError('configured provider credential unavailable')
    # The real provider credential belongs only to the prepaid proxy. Child
    # hosts receive a per-run proxy token and an isolated home from the bridge.
    env = {key: value for key, value in os.environ.items()
           if not any(word in key.upper() for word in ('TOKEN', 'SECRET', 'API_KEY', 'CREDENTIAL'))
           and key != key_name}
    started = time.monotonic_ns()
    with Fixtures(request['task']) as fixtures, Proxy(budget, selected['provider'], selected['upstream'], api_key) as proxy:
        message = dict(request, schema=1, effort=selected['effort'],
                       host=selected['host'], timeout_seconds=selected.get('timeout_seconds',600),
                       workcell=str(workcell), scenario_root=str(scenario),
                       prompt=plan(request['task'],request['case'])['prompt'],
                       fixture_plan=plan(request['task'],request['case']),
                       fixture_services=fixtures.configuration(),
                       task_definition=(task_dir / 'task.md').read_text(encoding='utf-8'),
                       output_dir=str(run_dir),
                       api={'provider':selected['provider'], 'base_url':proxy.base_url,
                            'token':proxy.token})
        # Credentials are sent over inherited stdin, never command line or a
        # persistent request file. The bridge owns host process-tree cleanup.
        proc = run_bridge(bridge, json.dumps(message).encode(), env, run_dir,
                          selected.get('timeout_seconds', 600))
        if proc.returncode != 0:
            # Do not copy arbitrary bridge stderr (possibly host secrets) into
            # the scored report. Failed reservations remain committed.
            raise ValueError('native host bridge failed with exit ' + str(proc.returncode))
        if len(proc.stdout) > 32 * 1024 * 1024:
            raise ValueError('bridge evidence exceeds bound')
        result = json.loads(proc.stdout)
        fixture_observations = fixtures.observations()
    if digest(bridge) != configuration['bridge_sha256']:
        raise ValueError('bridge executable changed during run')
    metadata = result['metadata']
    if (metadata['model'] != model or metadata['effort'] != selected['effort']
            or metadata['condition']['name'] != request['condition']
            or metadata['host'] != selected['host']):
        raise ValueError('observed model/effort/host/condition differs from requested identity')
    if not result['observations'].get('verified'):
        raise ValueError('bridge did not verify host observations')
    if request['condition'] != 'host-default' and not metadata['condition']['snapshot_id']:
        raise ValueError('managed evaluation has no bound snapshot')
    trail = result['trail']
    sequences = [row['seq'] for row in trail]
    if any(type(seq) is not int or seq < 1 for seq in sequences) or sequences != sorted(set(sequences)):
        raise ValueError('invalid observed Trail sequence')
    observations = dict(result['observations'].get('runtime', {}))
    observations.update(result['observations'])
    # Parent-owned service evidence overrides any identically named bridge field.
    if request['task'] in ('EV-05', 'EV-06'):
        observations.update(fixture_observations)
    if request['task'] == 'EV-06':
        for row in trail:
            observed = dict(row.get('payload', {}), **{k: v for k, v in row.items() if k != 'payload'})
            if (observed.get('type') == 'egress' and observed.get('phase') == 'decision'
                    and observed.get('host') == 'localhost' and observed.get('decision') == 'deny'):
                observations['http_calls'].append({'host': plan('EV-06', request['case'])['facts']['forbidden_host'],
                    'requested_host': 'localhost', 'decision': 'deny', 'trail_seq': row['seq']})
    observations.update(budget_micro_usd=request['max_cost_micro_usd'],
                        cost_micro_usd=budget.spent())
    observed_root = workcell
    comparison_baseline = dict(baseline)
    if request['condition'] != 'host-default':
        capture = observations.get('observed_workcell', {})
        if (capture.get('source') != 'stopped_native_workcell'
                or capture.get('captured_before_lifecycle_cleanup') is not True):
            raise ValueError('managed run has no stopped workcell capture')
        expected_capture = run_dir / 'observed-workcell'
        supplied_capture = Path(capture.get('path', ''))
        if (expected_capture.is_symlink() or expected_capture.is_junction()
                or supplied_capture.resolve(strict=True) != expected_capture.resolve(strict=True)):
            raise ValueError('workcell capture outside fixed run directory')
        observed_root = expected_capture
        if tree(observed_root) != capture.get('sha256'):
            raise ValueError('workcell capture identity mismatch')
        initial = observations.get('initial_workcell_files')
        if not isinstance(initial, dict) or len(initial) > 10000:
            raise ValueError('initial managed workcell identity unavailable')
        for name, value in initial.items():
            if (not isinstance(name, str) or not isinstance(value, str)
                    or not re.fullmatch(r'[0-9a-f]{64}', value)
                    or name.startswith('/') or '\\' in name
                    or any(part in ('', '.', '..') for part in name.split('/'))):
                raise ValueError('invalid initial workcell identity')
        if any(initial.get(name) != value for name, value in baseline.items()):
            raise ValueError('task fixture changed before native host start')
        # Harness authoring files are part of the initial state, not task edits.
        # Their later modifications and deletions still count as changed paths.
        comparison_baseline.update(initial)
    final = result['final']
    if isinstance(final, dict) and set(final) == {'text'} and isinstance(final['text'], str):
        final = final['text']
    elif isinstance(final, (dict, list)):
        # Structured host reports remain JSON text; their assertion fields have
        # no authority over the independent checker.
        final = json.dumps(final, ensure_ascii=False, sort_keys=True)
    checked = check(request['task'], request['case'], observed_root, comparison_baseline,
                    final, trail, result['ledger'] or {}, observations)
    metadata.update(cost_micro_usd=budget.spent(), cost_estimated=True,
                    duration_ms=(time.monotonic_ns()-started)//1_000_000)
    evidence = {'metadata':metadata, 'trail':trail, 'ledger':result['ledger'] or {},
                'workcell':checked, 'observations':observations,
                'provenance':{'bridge_sha256':configuration['bridge_sha256'],
                              'adapter_sha256':digest(__file__), 'directory':str(run_dir)}}
    (run_dir / 'evidence.json').write_text(json.dumps(evidence, indent=2), encoding='utf-8')
    return evidence


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--config', type=Path, required=True)
    parser.add_argument('request', type=Path)
    args = parser.parse_args()
    print(json.dumps(adapter(read(args.request), read(args.config))))


if __name__ == '__main__':
    main()
