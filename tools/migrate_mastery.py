"""Upgrade an existing plain-text mod selection. A fresh install stays disabled."""
import json, os, re, sys, tempfile
from pathlib import Path

def migrate(root):
    mods = root / 'mods'
    active = mods / 'active.txt'
    target = mods / 'arsenal-mastery-2016'
    manifest = target / 'omni-mod.json'
    if (mods / 'plugins.json').exists() or not (active.is_file() and manifest.is_file()):
        return
    if any(p.is_symlink() for p in (mods, active, target, manifest)):
        return
    info = json.loads(manifest.read_text(encoding='utf-8-sig'))
    if info.get('id') != target.name or not re.fullmatch(r'\d+\.\d+\.\d+', info.get('version','')):
        return
    if tuple(map(int,info['version'].split('.'))) < (0,8,1):
        return
    original = active.read_bytes()
    lines = original.decode('utf-8-sig').splitlines()
    off = any(re.fullmatch(r'\s*#\s*Load mods:\s*off\s*', s, re.I) for s in lines)
    prefix = r'\s*#\s*' if off else r'\s*'
    def match(s, name):
        return re.fullmatch(prefix + name + r'\s*(#.*)?', s, re.I)
    if not any(match(s, 'arsenal-mastery') for s in lines):
        return
    result = []
    replaced = False
    for line in lines:
        if match(line, 'arsenal-mastery(?:-2016)?'):
            if not replaced:
                result.append(('# ' if off else '') + target.name)
            replaced = True
        else:
            result.append(line)
    with tempfile.NamedTemporaryFile(dir=mods, prefix='active.txt.',delete=False) as f:
        f.write(('\n'.join(result)+'\n').encode())
    with open(f.name+'.before-mastery','xb') as backup:
        backup.write(original)
    if active.read_bytes() == original:
        os.replace(f.name,active)
        print('Arsenal Mastery upgraded. Previous mod list saved next to active.txt.')

if __name__ == '__main__':
    migrate(Path(sys.argv[1]))
