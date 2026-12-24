"""Offline checks for the explicitly curated public tree; not a secret-proof guarantee."""
from pathlib import Path
import re
import hashlib
import os
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
# Code hands these two on under the name of a variable, which has no digit: {serviceKey: service_key}.
KEY_NAMES = '|'.join([r'(?i:serviceKey|crtfc_key)(?!["\']?[ \t]*[:=][ \t]*[A-Za-z_]{1,30}(?![\w+/%=-]))'] +
                     re.findall(r'^([A-Z][A-Z0-9_]*)=', (ROOT / 'env.example').read_text(encoding='utf-8'), re.M))
PATTERNS = {
    'environment_path': re.compile(r'/(?:work' + r'space|tmp|home/agent)/'),
    # A web address may have a folder of the same name, so the path has to start here. In both patterns only
    # ASCII letters belong to a word, because Korean ones stand beside a path or a key without a space.
    # A disk of another computer, /Volumes/<disk> or /mnt/c, holds home folders too.
    'home_path': re.compile(r'(?<![\w.~%-])/(?:(?:Volumes/[^/\n"\'`<>{}$*|]+/|mnt/[A-Za-z]/)?Users/[^/\s"\'`<>{}$*|]|home/[^/\s"\'`<>{}$*|]+/)'
                            r'|(?:(?<![\w.~%-])|(?<=%[0-9A-Fa-f]{2}))%2[Ff]Users%2[Ff][^\s"\'`<>{}$*|]|\b[A-Za-z]:(?:\\{1,2}|/)Users(?:\\|/)', re.A),
    # Any value counts after an equals sign. A type or a word after a colon is shorter than a key, and code
    # that reads a key goes on with a dot or a bracket. A run of 16 letters and digits is a key whatever
    # signs or Korean words stand between: os.environ['NAME'] = , or the next cell of a table.
    'api_key': re.compile(rf'(?:{KEY_NAMES})(?:["\']?[ \t]*(?:(?:=|%3D)[ \t]*["\'`]?(?!(?:None|null|undefined)\b)[A-Za-z0-9+/%][A-Za-z0-9+/%=_-]*'
                          r'|:[ \t]*["\'`]?[A-Za-z0-9+/%=_-]{8,})(?![\w(\[]|[.]\w)'
                          r'|[^A-Za-z0-9\n]*(?=[A-Za-z+/%]*[0-9])[A-Za-z0-9+/%]{16,})', re.A),
    'api_key_in_address': re.compile(r'[?&]apiKey=[A-Za-z0-9+/%]|open[.]assembly[.]go[.]kr/[^\s"\'<>]*[?&]KEY=[A-Za-z0-9]'
                                     r'|ecos[.]bok[.]or[.]kr/api/\w+/(?!sample/)[A-Za-z0-9]+/', re.I),
    'private_library_identity': re.compile(r'libfile' + r'_[0-9a-f]+|file_' + r'0000[0-9a-f]+'),
    'private_resource': re.compile(r'(?:sediment|oai-library)://|chatgpt[.]com/space/|chatgpt[.]com/api/' + r'library/'),
    'internal_orchestration': re.compile(r'codex_' + r'delegation|source_thread_' + r'id|<multi_agent_' + r'role>|collaboration[.]spawn_' + r'agent|fork_' + r'turns'),
    'session_url': re.compile(r'(?:;|%3[bB])(?:j' + r'sessionid|PHPSESSID)(?:=|%3[dD])|[?&](?:access_' + r'token|auth_token|sessionid|PHPSESSID)=', re.I),
    'credential': re.compile(r'gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,}|(?<![A-Za-z0-9])sk-[A-Za-z0-9_-]{24,}|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----'),
}
FORBIDDEN_SUFFIXES = {'.pdf', '.docx', '.har', '.pem', '.key', '.p12', '.zip'}

def published_files(root):
    """The files git has or would add: an ignored .env stays on this computer. A copy without git is read whole."""
    if (root / '.git').exists():
        try:
            listed = subprocess.run(['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard'],
                                    cwd=root, stdout=subprocess.PIPE, check=True).stdout
            return sorted({root / name for name in os.fsdecode(listed).split('\0') if name})
        except (OSError, subprocess.CalledProcessError):
            pass
    local = {'.git', '__pycache__', '.pytest_cache', '.venv', 'node_modules'}
    # Cargo builds into the top folder target. crates/ has a source folder of that name.
    return sorted(path for path in root.rglob('*') if not local.intersection(path.relative_to(root).parts)
                  and path.relative_to(root).parts[0] != 'target')

def check(root):
    errors = []
    checked = 0
    for path in published_files(root):
        if not path.is_file() and not path.is_symlink():
            continue
        rel = path.relative_to(root).as_posix()
        if path.suffix.lower() in FORBIDDEN_SUFFIXES or path.name.startswith('.env') or 'prompts' in path.relative_to(root).parts:
            errors.append(f'{rel}: excluded public artifact type')
            continue
        try:
            # Git stores the target of a link, not what it leads to.
            text = os.readlink(path) + '/' if path.is_symlink() else path.read_text(encoding='utf-8')
        except UnicodeError:
            errors.append(f'{rel}: unreviewed binary')
            continue
        checked += 1
        # Name the place and the kind only. The text itself may be a key.
        for label, pattern in PATTERNS.items():
            for line in dict.fromkeys(text.count('\n', 0, found.start()) + 1 for found in pattern.finditer(text)):
                errors.append(f'{rel}:{line}: {label}')
    for manifest in sorted((root / 'experiments').rglob('SHA256SUMS')):
        for line in manifest.read_text().splitlines():
            expected, name = line.split('  ', 1)
            target = (manifest.parent / name).resolve()
            if not target.is_relative_to(root) or not target.is_file():
                errors.append(f'{manifest.relative_to(root)}: invalid manifest target')
            elif hashlib.sha256(target.read_bytes()).hexdigest() != expected:
                errors.append(f'{target.relative_to(root)}: digest mismatch')
    return checked, errors


def main():
    checked, errors = check(ROOT)
    for error in errors:
        print(error)
    print(f'Public content checks: {checked} text files; {len(errors)} findings')
    return bool(errors)

if __name__ == '__main__':
    sys.exit(main())
