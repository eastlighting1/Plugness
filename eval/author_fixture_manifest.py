"""Author fixture identities after an intentional source change; no test verdict."""
import hashlib
from pathlib import Path

ROOT=Path(__file__).resolve().parent


def main():
    names=[p.relative_to(ROOT).as_posix() for p in sorted((ROOT/'tasks').glob('EV-*/*')) if p.is_file()]
    names+=['scorer-fixtures.json','budget.json','fixture-specs.json','trusted_checker.py','case_plan.py','fixture_services.py',
            '../docs/design/SRS-Annexes/F-verification-specification.md']
    lines=[hashlib.sha256((ROOT/name).read_bytes()).hexdigest()+'  '+name for name in names]
    (ROOT/'fixtures.sha256').write_text('\n'.join(lines)+'\n',encoding='utf-8')
    print('Authored fixture identities only; review and verification remain pending.')


if __name__=='__main__':main()
