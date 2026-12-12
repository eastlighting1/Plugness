"""Resolve hash-checked harness paths from each supplied artifact set."""
import argparse
import hashlib
import json
import os
import importlib.util
from pathlib import Path


def resolve(root,relative,hashes):
    path=(root/relative).resolve(strict=True)
    if not path.is_relative_to(root) or not path.is_file():raise ValueError('artifact path escaped')
    h=hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):h.update(chunk)
    if h.hexdigest()!=hashes[relative]:raise ValueError('artifact hash mismatch: '+relative)
    return str(path)


def main():
    p=argparse.ArgumentParser();p.add_argument('--matrix',type=Path,required=True);p.add_argument('--row',action='append',required=True,help='ID=artifact-root');p.add_argument('--out',type=Path,required=True);p.add_argument('--build-root',type=Path,required=True);p.add_argument('--online',action='store_true');a=p.parse_args()
    spec=importlib.util.spec_from_file_location('compatibility_harness',Path(__file__).with_name('compatibility-harness.py'));harness=importlib.util.module_from_spec(spec);spec.loader.exec_module(harness)
    matrix=json.loads(a.matrix.read_text(encoding='utf-8-sig'))
    roots={}
    for item in a.row:
        key,value=item.split('=',1)
        if key in roots:raise ValueError('duplicate row')
        roots[key]=Path(value).resolve(strict=True)
    if set(roots)!={r['id'] for r in matrix['rows']}:raise ValueError('all matrix rows required')
    rows={}
    for key,root in roots.items():
        d=json.loads((root/'compatibility-artifact.json').read_text(encoding='utf-8-sig'))
        hashes=d['files'];bundle=(root/d['bundle']).resolve(strict=True)
        if not bundle.is_relative_to(root):raise ValueError('bundle escaped')
        suffix='.exe' if os.name=='nt' else ''
        for name in ('plugness'+suffix,'plugness-frontend-yaml'+suffix,'plugness-frontend-onto'+suffix,'frontends.lock'):
            relative=(bundle/name).relative_to(root).as_posix()
            resolve(root,relative,hashes)
        archive=Path(resolve(root,d['source_archive'],hashes))
        if hashes[d['source_archive']]!=d['source_sha256']:raise ValueError('source archive identity mismatch')
        for relative in hashes:resolve(root,relative,hashes)
        rows[key]={k:d[k] for k in ('protocol','irVersion','conformance','source_sha256','smoke_source_sha256','provenance')}
        rows[key]['bundle']=str(bundle)
        # Packaged binaries remain provenance evidence, but execute only freshly
        # compiled harnesses whose embedded fixture paths belong to this checkout.
        for name in ('rust_runner','validator','runtime'):resolve(root,d[name],hashes)
        rows[key].update(harness.build(archive,d['source_sha256'],a.build_root/key,d['smoke'],online=a.online))
    a.out.parent.mkdir(parents=True,exist_ok=True)
    with a.out.open('x',encoding='utf-8') as f:json.dump({'schema':1,'rows':rows},f,indent=2)

if __name__=='__main__':main()
