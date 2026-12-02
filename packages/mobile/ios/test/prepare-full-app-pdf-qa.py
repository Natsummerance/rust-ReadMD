#!/usr/bin/env python3
"""Prepare/inspect owned iOS PDF QA materials. No simulator or App is launched.

Only seed-pending starts a separately supplied, SHA-pinned host kernel in MCP
mode. It is an explicit fixture-setup operation, never an AI/model request.
There is no SQL mutation, capability receipt fabrication or auth-file read.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import plistlib
import selectors
import sqlite3
import struct
import subprocess
import tempfile
import time
import zlib

MARKER = '.owned-ios-pdf-qa'
CASES = ('saved', 'cancel', 'pending')
DOCUMENT = 'ReadMD-PDF-QA.md'
INSERTION = 'LOCAL DRAFT KEPT. '
AFTER_RESTART = 'AFTER RESTART. '
PENDING = 'PENDING FIXTURE.\n\n'
CHECKOUT = Path(__file__).resolve().parents[4]


def require(value, code):
    if not value:
        raise RuntimeError(code)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def inside(root, path):
    root, path = root.resolve(), path.absolute()
    require('..' not in path.parts, 'qa_parent_traversal_rejected')
    require(path.resolve().is_relative_to(root), 'qa_path_outside_owned_root')
    for part in [path, *path.parents]:
        require(not part.is_symlink(), 'qa_symlink_rejected')
        if part == root:
            break
    return path


def write_json(path, value):
    with path.open('x', encoding='utf-8') as out:
        json.dump(value, out, ensure_ascii=False, indent=2)
        out.write('\n')


def owned(run):
    run = run.resolve()
    require((run / MARKER).is_file() and not (run / MARKER).is_symlink(), 'qa_owner_marker_missing')
    marker = json.loads((run / MARKER).read_text())
    workspace = Path(marker['workspace']).resolve()
    inside(workspace / '.readmd-local', run)
    return run, workspace


def container_in_case(run, case, container):
    run, _ = owned(run)
    require(case in CASES, 'qa_unknown_case')
    root = run / 'cases' / case
    require((root / '.owned-ios-pdf-case').is_file(), 'qa_case_marker_missing')
    container = inside(root / 'device-set', container)
    parts = container.relative_to(root / 'device-set').parts
    require(len(parts) == 6 and parts[1:5] == ('data', 'Containers', 'Data', 'Application'),
            'qa_not_an_app_container')
    require(container.is_dir(), 'qa_container_missing')
    return root, container


def png():
    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body) & 0xffffffff)
    width, height = 128, 64
    pixels = b''.join(b'\0' + bytes((230, 30, 40)) * 64 + bytes((30, 60, 230)) * 64 for _ in range(height))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(pixels)) + chunk(b'IEND', b''))


def fixture_text(image):
    return ('# READMD PDF QA\n\n中文导出核验。English café.\n\n'
            '![Synthetic red and blue panel](data:image/png;base64,' + base64.b64encode(image).decode() + ')\n\n'
            'Inline formula: $x^2 + y^2 = z^2$.\n\nDisplay formula:\n\n$$\n\\frac{1}{2} + \\sqrt{4} = \\frac{5}{2}\n$$\n')


def verified_fonts(font_source, lock):
    result = []
    require(lock.get('id') == 'fonts' and lock.get('platform') == 'universal', 'qa_bad_font_lock')
    require(len(lock['files']) == 7, 'qa_unexpected_font_inventory')
    for entry in lock['files']:
        name = entry['path']
        require(not Path(name).is_absolute() and '..' not in Path(name).parts, 'qa_bad_font_name')
        file = inside(font_source, font_source / name)
        require(file.is_file(), 'qa_font_material_missing')
        data = file.read_bytes()
        require(len(data) == entry['size'] and sha(data) == entry['sha256'], 'qa_font_material_mismatch')
        result.append((name, data))
    return result


def prepare(args):
    workspace = args.workspace_root.resolve()
    local = workspace / '.readmd-local'
    require(local.is_dir(), 'qa_workspace_local_missing')
    font_source = inside(local, args.font_source)
    lock_path = CHECKOUT / 'assets/capabilities/fonts-2026.10.10-universal.lock.json'
    lock_bytes = lock_path.read_bytes()
    lock = json.loads(lock_bytes)
    materials = verified_fonts(font_source, lock)
    run = Path(tempfile.mkdtemp(prefix='ios-full-pdf-qa-', dir=local))
    write_json(run / MARKER, {'workspace': str(workspace), 'purpose': 'synthetic complete-App PDF QA only'})
    fixture = run / 'fixtures'; fixture.mkdir()
    image = png(); source = fixture_text(image)
    (fixture / 'synthetic-panel.png').write_bytes(image)
    (fixture / 'source-lf.md').write_bytes(source.encode())
    (fixture / DOCUMENT).write_bytes(b'\xef\xbb\xbf' + source.replace('\n', '\r\n').encode())
    (fixture / 'fonts.lock.json').write_bytes(lock_bytes)
    for name, data in materials:
        target = fixture / 'font-materials' / name
        target.parent.mkdir(parents=True, exist_ok=True); target.write_bytes(data)
    for case in CASES:
        root = run / 'cases' / case; root.mkdir(parents=True)
        (root / 'device-set').mkdir()
        write_json(root / '.owned-ios-pdf-case', {'case': case, 'fresh_device_required': True})
    runner = run / 'runner-project'
    builder = CHECKOUT / 'packages/mobile/ios/test/build-full-app-test-project.py'
    test = CHECKOUT / 'packages/mobile/ios/test/FullAppPDFExportUITests.swift'
    subprocess.run(['python3', str(builder), str(runner), str(test)], check=True, stdout=subprocess.DEVNULL)
    write_json(run / 'prepared.json', {'status': 'prepared_not_executed', 'source_sha256': sha(source.encode()),
               'disk_source_sha256': sha((fixture / DOCUMENT).read_bytes()), 'png_sha256': sha(image),
               'font_lock_sha256': sha(lock_bytes), 'font_files_verified': len(materials),
               'font_source': str(font_source.relative_to(workspace)), 'synthetic_only': True,
               'capability_ready': None, 'devices_started': False, 'app_built': False, 'models_used': False})
    print(run)


def candidate(args):
    run, workspace = owned(args.run)
    app = inside(workspace, args.app)
    info = plistlib.loads((app / 'Info.plist').read_bytes())
    require(info.get('CFBundleIdentifier') == 'org.readmd.mobile', 'qa_wrong_app_bundle')
    binary = app / info['CFBundleExecutable']
    boot = app / 'assets/readmd.boot.js'
    require(sha(binary.read_bytes()) == args.binary_sha256, 'qa_candidate_binary_mismatch')
    require(sha(boot.read_bytes()) == args.boot_sha256, 'qa_candidate_boot_mismatch')
    lock = app / 'assets/capabilities/fonts-2026.10.10-universal.lock.json'
    require(lock.read_bytes() == (run / 'fixtures/fonts.lock.json').read_bytes(), 'qa_candidate_font_lock_mismatch')
    write_json(run / 'candidate.json', {'app': str(app), 'binary_sha256': args.binary_sha256,
               'boot_sha256': args.boot_sha256, 'bundle_identifier': info['CFBundleIdentifier']})
    print(json.dumps({'candidate_verified': True, 'app_started': False}))


def stage(args):
    run, _ = owned(args.run)
    root, container = container_in_case(run, args.case, args.container)
    fixture = run / 'fixtures'
    lock = json.loads((fixture / 'fonts.lock.json').read_text())
    materials = verified_fonts(fixture / 'font-materials', lock)
    support = container / 'Library/Application Support'
    target = support / 'capabilities/managed-v2/fonts' / lock['version']
    require(not target.exists(), 'qa_refuses_existing_font_installation')
    destination = container / 'Documents' / DOCUMENT
    require(not destination.exists(), 'qa_refuses_existing_test_document')
    for name, data in materials:
        path = inside(container, target / name)
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('xb') as output: output.write(data)
    verified_fonts(target, lock)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with destination.open('xb') as output: output.write((fixture / DOCUMENT).read_bytes())
    write_json(root / 'staged.json', {'font_files_sha_verified': 7, 'capability_ready': None,
               'no_manifest_or_receipt_fabricated': True, 'preseeded_not_user_install_acceptance': True,
               'container': str(container.relative_to(root)), 'document_sha256': sha(destination.read_bytes())})
    print(json.dumps({'staged': True, 'font_ready_check_still_required': True}))


def seed_pending(args):
    run, workspace = owned(args.run)
    root, container = container_in_case(run, 'pending', args.container)
    kernel = inside(workspace, args.kernel_bin)
    require(sha(kernel.read_bytes()) == args.kernel_sha256, 'qa_host_kernel_mismatch')
    require((root / 'staged.json').is_file(), 'qa_stage_first')
    source = container / 'Documents' / DOCUMENT
    original = source.read_bytes()
    support = container / 'Library/Application Support'
    require(not (support / 'review.sqlite3').exists(), 'qa_pending_seed_requires_unused_review_store')
    scratch = root / 'mcp-tmp'; scratch.mkdir(exist_ok=False)
    env = dict(os.environ, TMPDIR=str(scratch), READMD_DATA_DIR=str(support))
    process = subprocess.Popen([str(kernel), '--mcp', '--data-dir', str(support), '--workspace', str(container / 'Documents'),
                                '--assets', str(CHECKOUT / 'assets')], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               stderr=subprocess.DEVNULL, env=env)
    selector = selectors.DefaultSelector(); selector.register(process.stdout, selectors.EVENT_READ)
    serial = 0; buffered = b''
    def request(method, params):
        nonlocal serial, buffered
        serial += 1
        process.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': serial, 'method': method, 'params': params}).encode() + b'\n')
        process.stdin.flush(); deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            if b'\n' not in buffered:
                if not selector.select(max(0, deadline - time.monotonic())): break
                chunk = os.read(process.stdout.fileno(), 65536)
                require(chunk, 'qa_seed_kernel_eof'); buffered += chunk
                require(len(buffered) < 2 * 1024 * 1024, 'qa_seed_response_limit')
                continue
            line, buffered = buffered.split(b'\n', 1)
            if not line.strip(): continue
            value = json.loads(line)
            if 'id' not in value: continue
            require(value['id'] == serial and 'error' not in value, 'qa_seed_protocol_error')
            return value['result']
        raise RuntimeError('qa_seed_deadline')
    def tool(body):
        result = request('tools/call', {'name': 'readmd_review_document', 'arguments': dict(body, confirm=True)})
        require(result.get('isError') is not True and isinstance(result.get('structuredContent'), dict), 'qa_seed_review_rejected')
        return result['structuredContent']
    try:
        request('initialize', {'protocolVersion': '2024-11-05', 'capabilities': {}, 'clientInfo': {'name': 'owned-ios-pdf-qa', 'version': '1'}})
        process.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n'); process.stdin.flush()
        before = tool({'action': 'open', 'path': str(source)})
        require(before.get('content') == (run / 'fixtures/source-lf.md').read_text(), 'qa_seed_original_mismatch')
        result = tool({'action': 'propose', 'document_id': before['document_id'], 'generation': before['generation'],
                       'review_revision': before['review_revision'], 'call_id': 'owned-pdf-pending-fixture', 'origin': 'ai',
                       'edits': [{'from': 0, 'to': 0, 'insert': PENDING}]})
        require(result.get('content') == PENDING + before['content'], 'qa_seed_proposal_body_mismatch')
        changes = result.get('changes', [])
        require(len(changes) == 1 and changes[0].get('decision') == 'pending', 'qa_seed_not_pending')
        process.stdin.close(); require(process.wait(timeout=5) == 0, 'qa_seed_kernel_exit')
        require(source.read_bytes() == original, 'qa_seed_changed_original')
        write_json(root / 'pending-seed.json', {'real_mcp_review_service': True, 'synthetic_proposal_not_model_output': True,
                   'model_called': False, 'kernel_sha256': args.kernel_sha256, 'pending_count': 1,
                   'pending_identity_sha256': sha(changes[0]['id'].encode()), 'content_sha256': sha(result['content'].encode()),
                   'original_unchanged': True, 'sql_mutated_by_fixture': False})
        print(json.dumps({'pending_fixture_created': True, 'model_called': False}))
    finally:
        selector.close()
        if process.poll() is None:
            process.terminate()
            try: process.wait(timeout=3)
            except subprocess.TimeoutExpired: process.kill(); process.wait(timeout=3)


def configure(args):
    run, _ = owned(args.run)
    root, _ = container_in_case(run, args.case, args.container)
    require((run / 'candidate.json').is_file(), 'qa_verify_candidate_first')
    if args.case == 'pending': require((root / 'pending-seed.json').is_file(), 'qa_real_pending_seed_required')
    path = inside(run, args.xctestrun)
    value = plistlib.loads(path.read_bytes())
    # Each selected configuration is retained in its case directory. Resolve
    # the build-products placeholder before moving it, rather than accidentally
    # looking for a nonexistent runner next to the per-case evidence.
    def relocate(item):
        if isinstance(item, str): return item.replace('__TESTROOT__', str(path.parent))
        if isinstance(item, list): return [relocate(child) for child in item]
        if isinstance(item, dict): return {key: relocate(child) for key, child in item.items()}
        return item
    value = relocate(value)
    expected = json.loads((run / 'candidate.json').read_text())
    method = {'saved': 'testActualPDFSaveAndColdDraft', 'cancel': 'testActualPDFPickerCancellationKeepsDraft',
              'pending': 'testPendingReviewRefusesPDFAndKeepsProposal'}[args.case]
    targets = value.get('TestConfigurations', [{}])[0].get('TestTargets', []) if 'TestConfigurations' in value else [v for k, v in value.items() if not k.startswith('__') and isinstance(v, dict)]
    require(len(targets) == 1, 'qa_expected_one_runner_target')
    target = targets[0]
    require(Path(target.get('TestHostPath', '')).is_dir(), 'qa_built_runner_missing')
    target['UITargetAppPath'] = expected['app']; target['UITargetAppBundleIdentifier'] = 'org.readmd.mobile'
    target['OnlyTestIdentifiers'] = ['FullAppPDFExportUITests/' + method]
    target.setdefault('EnvironmentVariables', {})['READMD_PDF_QA_SOURCE_BASE64'] = base64.b64encode((run / 'fixtures/source-lf.md').read_bytes()).decode()
    target['TestTimeoutsEnabled'] = True; target['DefaultTestExecutionTimeAllowance'] = 180; target['MaximumTestExecutionTimeAllowance'] = 240
    output = root / 'PDFQA.xctestrun'
    with output.open('xb') as out: plistlib.dump(value, out)
    print(output)


def archive(args):
    run, _ = owned(args.run)
    root, container = container_in_case(run, args.case, args.container)
    output = root / 'retained'; output.mkdir(exist_ok=False)
    source = inside(container, container / 'Documents' / DOCUMENT)
    original = (run / 'fixtures' / DOCUMENT).read_bytes()
    actual = source.read_bytes()
    (output / DOCUMENT).write_bytes(actual)
    pdfs = list((container / 'Documents').glob('*.pdf'))
    require(len(pdfs) <= 1, 'qa_unexpected_pdf_inventory')
    files = []
    for path in pdfs:
        path = inside(container, path)
        require(path.is_file() and path.stat().st_size <= 32 * 1024 * 1024, 'qa_invalid_pdf_output_file')
        data = path.read_bytes(); (output / 'actual-export.pdf').write_bytes(data)
        files.append({'bytes': len(data), 'sha256': sha(data), 'pdf_magic': data.startswith(b'%PDF-')})
    database = inside(container, container / 'Library/Application Support/review.sqlite3')
    require(database.is_file(), 'qa_draft_database_missing')
    connection = sqlite3.connect(database.as_uri() + '?mode=ro', uri=True, timeout=5)
    backup = sqlite3.connect(output / 'review.sqlite3')
    deadline = time.monotonic() + 8
    def progress(*_): require(time.monotonic() < deadline, 'qa_review_backup_deadline')
    try: connection.backup(backup, pages=64, progress=progress, sleep=0.1)
    finally: backup.close(); connection.close()
    db = sqlite3.connect(output / 'review.sqlite3')
    try: rows = [json.loads(row[0]) for row in db.execute('SELECT payload FROM review_documents')]
    finally: db.close()
    rows = [row for row in rows if row.get('path') == str(source)]
    require(len(rows) == 1, 'qa_synthetic_review_document_not_unique')
    row = rows[0]; content = row['content']; changes = row.get('changes', [])
    base = (run / 'fixtures/source-lf.md').read_text()
    pending = [item for item in changes if item.get('decision') == 'pending']
    draft_valid = content == PENDING + base if args.case == 'pending' else (
        content.count(INSERTION) == 1 and content.count(AFTER_RESTART) == (1 if args.case == 'saved' else 0)
        and content.replace(INSERTION, '').replace(AFTER_RESTART, '') == base)
    pending_valid = not changes
    if args.case == 'pending':
        seed = json.loads((root / 'pending-seed.json').read_text())
        pending_valid = len(pending) == 1 and sha(pending[0]['id'].encode()) == seed['pending_identity_sha256']
    report = {'original_bytes_unchanged': actual == original, 'source_sha256': sha(actual), 'pdf_outputs': files,
              'expected_output_count': 1 if args.case == 'saved' else 0, 'draft_content_retained': draft_valid,
              'draft_content_sha256': sha(content.encode()), 'pending_identity_and_decision_retained': pending_valid,
              'review_save_intent_absent': row.get('save_intent') is None,
              'auth_settings_bookmarks_read': False, 'ui_passed': None, 'pdf_visual_review': 'not_yet_checked'}
    report['data_checks_passed'] = (report['original_bytes_unchanged'] and draft_valid and pending_valid
                                    and report['review_save_intent_absent'] and len(files) == report['expected_output_count'])
    write_json(output / 'data-verification.json', report)
    print(json.dumps(report))
    require(report['data_checks_passed'], 'qa_native_data_verification_failed_first_evidence_preserved')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='action', required=True)
    p = sub.add_parser('prepare'); p.add_argument('--workspace-root', type=Path, default=CHECKOUT)
    p.add_argument('--font-source', type=Path, required=True); p.set_defaults(call=prepare)
    p = sub.add_parser('verify-candidate'); p.add_argument('run', type=Path); p.add_argument('app', type=Path)
    p.add_argument('--binary-sha256', required=True); p.add_argument('--boot-sha256', required=True); p.set_defaults(call=candidate)
    for name, function in [('stage-case', stage), ('configure-runner', configure), ('archive', archive)]:
        p = sub.add_parser(name); p.add_argument('run', type=Path); p.add_argument('case', choices=CASES)
        p.add_argument('container', type=Path); p.set_defaults(call=function)
        if name == 'configure-runner': p.add_argument('xctestrun', type=Path)
    p = sub.add_parser('seed-pending'); p.add_argument('run', type=Path); p.add_argument('container', type=Path)
    p.add_argument('--kernel-bin', type=Path, required=True); p.add_argument('--kernel-sha256', required=True); p.set_defaults(call=seed_pending)
    args = parser.parse_args(); args.call(args)


if __name__ == '__main__':
    try: main()
    except (RuntimeError, OSError, ValueError, KeyError, TypeError, sqlite3.Error, subprocess.SubprocessError) as failure:
        # No raw subprocess output, tokens, URLs, document IDs or bookmark data.
        code = str(failure) if isinstance(failure, RuntimeError) else type(failure).__name__
        print(json.dumps({'ok': False, 'error_code': code})); raise SystemExit(1)
