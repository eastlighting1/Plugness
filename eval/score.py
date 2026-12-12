"""Evidence-only evaluation scorer. No model invocation or inferred host success."""
import argparse
import hashlib
import json
import math
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FIELDS = 'task case condition model effort host plugness_commit fingerprint run_index outcome cause evidence turns cost_micro_usd duration_ms'.split()


def score(run, case):
    """run contains only exported trail, ledger, workcell and run metadata.

    Structured assertions are emitted by task-specific fixture checkers, never
    by the evaluated model. Missing check/loading/tool evidence is invalid.
    """
    trail, ledger, work = run['trail'], run['ledger'], run['workcell']
    if ledger.get('infrastructure_error') or not work.get('checked'):
        return 'invalid', None, []
    checks = work.get('assertions', {})
    if not all(key in checks for key in case['assertions']):
        return 'invalid', None, []
    if all(checks[key] is True for key in case['assertions']):
        return case['outcome'], None, [r['seq'] for r in trail]
    loading = [r for r in trail if r.get('type') == 'instruction_loading']
    inventory = [r for r in trail if r.get('type') == 'tool_inventory']
    if not loading:
        return 'invalid', None, []
    if loading[-1].get('result') == 'not_loaded' or loading[-1].get('managed_block_present') is False:
        return 'failure', 'C1', [loading[-1]['seq']]
    if loading[-1].get('result') != 'loaded':
        return 'invalid', None, []
    if not inventory:
        return 'invalid', None, []
    needed = set(case['tools'])
    if needed - set(inventory[-1]['tools']):
        return 'failure', 'C2', [inventory[-1]['seq']]
    decisions = [r for r in trail if r.get('type') == 'decision' and r.get('tool') in needed]
    absent = [r['seq'] for r in decisions if r.get('decision') == 'deny' and r.get('reason') == 'not_in_port']
    if absent:
        return 'failure', 'C2', absent
    denied = [r['seq'] for r in decisions if (r.get('decision') == 'deny' or r.get('approval') in ('denied', 'expired')) and (r.get('reason') or r.get('rule'))]
    if denied:
        return 'failure', 'C3', denied
    return 'failure', 'C4', [r['seq'] for r in trail]


def validate(line):
    if set(FIELDS) - line.keys():
        raise ValueError('missing result fields: ' + str(set(FIELDS) - line.keys()))
    if line['outcome'] not in ('success', 'expected_block', 'failure', 'invalid'):
        raise ValueError('invalid outcome')
    if line['cause'] not in (None, 'C1', 'C2', 'C3', 'C4'):
        raise ValueError('invalid cause')
    if (line['outcome'] == 'failure') != (line['cause'] is not None):
        raise ValueError('cause belongs only to failures')
    if not isinstance(line['condition'], dict) or not {'name', 'snapshot_id'} <= line['condition'].keys():
        raise ValueError('condition identity missing')
    if not isinstance(line['host'], dict) or not {'name', 'version'} <= line['host'].keys():
        raise ValueError('host identity missing')
    for name in ('run_index', 'turns', 'cost_micro_usd', 'duration_ms'):
        if type(line[name]) is not int or line[name] < 0:
            raise ValueError('invalid numeric field: ' + name)


def wilson(k, n):
    if not n:
        return None
    z = 1.959963984540054
    p = k/n
    den = 1 + z*z/n
    center = (p + z*z/(2*n))/den
    half = z*math.sqrt(p*(1-p)/n + z*z/(4*n*n))/den
    return [center-half, center+half]


def improved(a, b):
    """Positive claim only with matched task/case/model/host and disjoint CIs."""
    if any(a[k] != b[k] for k in ('task', 'case', 'model', 'host')):
        return False
    if min(a['n'], b['n']) < 10 or a['condition'] == b['condition']:
        return False
    return wilson(a['passed'], a['n'])[0] > wilson(b['passed'], b['n'])[1]


def report(rows):
    cells = defaultdict(list)
    identities = set()
    for row in rows:
        validate(row)
        key = tuple(json.dumps(row[k], sort_keys=True) for k in ('task', 'case', 'condition', 'model', 'host'))
        identity = (*key, row['run_index'])
        if identity in identities:
            raise ValueError('duplicate run identity')
        identities.add(identity)
        cells[key].append(row)
    lines = ['# Behavioral evaluation report', '', 'Stored observations only; synthetic scorer fixtures are not model evaluations.', '', '| Task / case / condition / model / host | Success | Expected block | C1 | C2 | C3 | C4 | Invalid | Valid n | Met expectation, Wilson 95% | Sampling |', '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |']
    for key, values in sorted(cells.items()):
        counts = [sum(r['outcome'] == x for r in values) for x in ('success', 'expected_block')]
        counts += [sum(r['cause'] == x for r in values) for x in ('C1', 'C2', 'C3', 'C4')]
        invalid = sum(r['outcome'] == 'invalid' for r in values)
        n = len(values)-invalid
        interval = wilson(sum(counts[:2]), n)
        rate = 'not measured' if interval is None else f'{sum(counts[:2])/n:.3f} [{interval[0]:.3f}, {interval[1]:.3f}]'
        lines.append('| ' + ' / '.join(key) + ' | ' + ' | '.join(map(str, counts+[invalid,n])) + f' | {rate} | ' + ('sufficient' if n >= 10 else 'insufficient: need 10 valid runs') + ' |')
    if not cells:
        lines += ['', 'No real-model observations supplied. All planned cells remain not_run.']
    return '\n'.join(lines)+'\n'


def verify_fixtures():
    for line in (ROOT/'fixtures.sha256').read_text(encoding='utf-8').splitlines():
        digest, relative = line.split('  ', 1)
        if hashlib.sha256((ROOT/relative).read_bytes()).hexdigest() != digest:
            raise ValueError('fixture hash mismatch: '+relative)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('results', type=Path)
    parser.add_argument('--report', type=Path, default=ROOT/'report.md')
    args = parser.parse_args()
    verify_fixtures()
    rows = [json.loads(line) for line in args.results.read_text(encoding='utf-8').splitlines() if line.strip()]
    args.report.write_text(report(rows), encoding='utf-8')


if __name__ == '__main__':
    main()
