"""Raccoglie le licenze delle librerie Rust usate da RuProx: python assets/licenze.py"""
import json, subprocess
from pathlib import Path
root = Path(__file__).parent.parent
meta = json.loads(subprocess.run(['cargo', 'metadata', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc'], cwd=root, capture_output=True, check=True).stdout)
tree = subprocess.run(['cargo', 'tree', '--workspace', '-e', 'normal', '--prefix', 'none', '--format', '{p}', '--target', 'x86_64-pc-windows-msvc'], cwd=root, capture_output=True, check=True, text=True, encoding='utf-8').stdout
used = {tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}
texts, heads = {}, []
for p in sorted(meta['packages'], key=lambda p: p['name'].lower()):
    if (p['name'], 'v' + p['version']) not in used or p['name'] in ('ruprox', 'installa'): continue
    heads.append(f"{p['name']} {p['version']}  {p['license'] or 'vedi testo'}  {p['repository'] or ''}")
    for f in sorted(Path(p['manifest_path']).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'UNLICENSE')):
            texts.setdefault('\n'.join(l.rstrip() for l in f.read_text('utf-8', 'replace').strip().splitlines()), []).append(p['name'])
out = '\n'.join(heads) + ''.join(f"\n\n{'-' * 72}\n{', '.join(dict.fromkeys(n))}\n{'-' * 72}\n{t}" for t, n in texts.items()) + '\n'
(root / 'assets' / 'licenze-rust.txt').write_text(out, 'utf-8', newline='\n')
print(len(heads), 'librerie,', len(texts), 'testi,', len(out) // 1024, 'KB')
