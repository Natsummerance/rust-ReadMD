#!/usr/bin/env python3
"""Archive synthetic originals and review state before deleting an owned device.

No auth tokens, native bookmarks, settings, credentials or unrelated files are
read. Both App containers must be inside the explicitly owned device set.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sqlite3
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('run', type=Path)
parser.add_argument('readmd_container', type=Path)
parser.add_argument('fixture_container', type=Path)
parser.add_argument('--workspace-root', type=Path, default=Path(__file__).resolve().parents[4],
                    help='Checkout whose .readmd-local owns the run; defaults to this script checkout. '
                         'Pass explicitly when a linked worktree uses the main checkout evidence directory.')
args = parser.parse_args()
root = args.run.resolve()
readmd = args.readmd_container.resolve()
fixture = args.fixture_container.resolve()
workspace = (args.workspace_root.resolve() / '.readmd-local').resolve()
assert root.is_relative_to(workspace)
assert (root / '.owned-original-provider-qa').is_file()
assert readmd.is_relative_to(root / 'device-set') and fixture.is_relative_to(root / 'device-set')
assert readmd != fixture and readmd.name and fixture.name
output = root / 'retained-original-evidence'
output.mkdir(exist_ok=False)
rows = []
for name in ['ReadMD-Original-BOM-CRLF.md', 'ReadMD-Original-Sentinel.txt']:
    source = fixture / 'Documents' / name
    assert not source.is_symlink() and source.resolve().is_relative_to(fixture)
    if source.is_file():
        data = source.read_bytes()
        (output / name).write_bytes(data)
        rows.append(dict(name=name, bytes=len(data), sha256=hashlib.sha256(data).hexdigest()))
for source in (fixture / 'Library/Caches/OriginalProviderQA').glob('fixture-records-*.json'):
    shutil.copy2(source, output / source.name)
review_databases = list((readmd / 'Library/Application Support').rglob('review.sqlite3'))
assert len(review_databases) <= 1
if review_databases:
    # A SQLite online backup preserves new provider tables/raw byte snapshots,
    # pending review, undo and resource identities as one consistent database.
    # review.sqlite3 is deliberately separate from the App's credential store.
    assert not review_databases[0].is_symlink() and review_databases[0].resolve().is_relative_to(readmd)
    original = sqlite3.connect(review_databases[0].as_uri() + '?mode=ro', uri=True, timeout=5)
    backup = sqlite3.connect(output / 'review.sqlite3')
    deadline = time.monotonic() + 8
    def progress(status, remaining, total):
        if time.monotonic() > deadline:
            raise RuntimeError('Review backup timed out; retain the dedicated device and draft evidence.')
    try:
        original.backup(backup, pages=64, progress=progress, sleep=0.1)
    finally:
        backup.close()
        original.close()
report = dict(scope='Owned synthetic fixture only', files=rows, review_database_preserved=bool(review_databases),
              native_bookmarks_or_auth_read=False, reset_or_retry_performed=False)
(output / 'manifest.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
print(json.dumps(report, ensure_ascii=False))
