"""Build source-bound native harnesses and package one compatibility producer."""
import argparse
import hashlib
import importlib.util
from pathlib import Path
import subprocess
import sys


SMOKE = {
    'ET-BPT': {'target':'session_e2e', 'filter':'m4_managed_factory_dispatches_actual_codex_and_delivers'},
    'ET-POL': {'target':'pinned_decision', 'filter':'claude_hook_maps_payload_and_commits_before_allow_or_ask'},
    'ET-TRL': {'target':'trail_cli', 'filter':'executable_verifies_domains_pins_and_corruption_without_initializing_or_repairing'},
}


def main():
    parser=argparse.ArgumentParser()
    for name in ('source-archive','bundle','build-root','out'):
        parser.add_argument('--'+name,type=Path,required=True)
    parser.add_argument('--provenance',required=True)
    parser.add_argument('--online',action='store_true')
    args=parser.parse_args()
    spec=importlib.util.spec_from_file_location('compatibility_harness',Path(__file__).with_name('compatibility-harness.py'))
    harness=importlib.util.module_from_spec(spec);spec.loader.exec_module(harness)
    with args.source_archive.open('rb') as source:
        source_hash=hashlib.file_digest(source,'sha256').hexdigest()
    built=harness.build(args.source_archive,source_hash,args.build_root,SMOKE,online=args.online)
    command=[sys.executable,str(Path(__file__).with_name('package-compatibility.py')),
             '--bundle',str(args.bundle),'--source-archive',str(args.source_archive),
             '--out',str(args.out),'--provenance',args.provenance]
    for flag,key in [('rust-runner','rust_runner'),('validator','validator'),('runtime','runtime')]:
        command.extend(['--'+flag,built[key]])
    for name,value in built['smoke'].items():
        command.extend(['--smoke',name+'='+value['executable']+'::'+value['filter']])
    subprocess.run(command,check=True)


if __name__=='__main__':main()
