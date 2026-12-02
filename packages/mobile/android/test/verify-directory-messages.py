#!/usr/bin/env python3
"""Compile the real Android Java and execute only its pure static error mapper.
No Activity, native library, kernel server, Cargo, device or model is started.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--android-sdk', required=True, type=Path)
    parser.add_argument('--java-home', type=Path)
    parser.add_argument('--work-parent', type=Path)
    args = parser.parse_args()
    project = Path(__file__).resolve().parents[1]
    repo = project.parents[2]
    sdk = args.android_sdk.resolve(strict=True)
    android = sdk / 'platforms/android-35/android.jar'
    lambda_stubs = sdk / 'build-tools/35.0.0/core-lambda-stubs.jar'
    if not android.is_file() or not lambda_stubs.is_file():
        parser.error('existing API35/build-tools35 SDK required')
    java_home = args.java_home or (Path(os.environ['JAVA_HOME']) if os.environ.get('JAVA_HOME') else None)
    javac = str(java_home / 'bin/javac') if java_home else 'javac'
    java = str(java_home / 'bin/java') if java_home else 'java'
    parent = (args.work_parent or repo / '.readmd-local').resolve()
    parent.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix='android-directory-message-qa-', dir=parent)).resolve()
    marker = work / '.owned-message-qa'
    marker.write_text('only host compilation and static error text mapping\n')
    classes = work / 'classes'
    classes.mkdir()
    rust_codes = repo / 'rust/readmd-kernel/src/mobile_import_resources.rs'
    codes = re.findall(r'Self::\w+\s*=>\s*"(directory_import_[a-z_]+)"', rust_codes.read_text())
    sources = sorted((project / 'src').rglob('*.java')) + [project / 'test/DirectoryMessageCheck.java']
    report = {'status': 'preparing', 'rust_error_codes': codes, 'android_ui_run': False, 'native_kernel_loaded': False, 'cargo_run': False,
              'source_sha256': {str(path.relative_to(repo)): hashlib.sha256(path.read_bytes()).hexdigest() for path in sources}}
    result = 1
    try:
        command = [javac, '-encoding', 'UTF-8', '-source', '8', '-target', '8', '-bootclasspath', str(lambda_stubs) + os.pathsep + str(android), '-d', str(classes)] + [str(path) for path in sources]
        compiled = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=60)
        (work / 'javac.log').write_text(compiled.stdout)
        report['javac_exit_code'] = compiled.returncode
        if compiled.returncode:
            report['status'] = 'first_compile_failure'
        else:
            ran = subprocess.run([java, '-cp', str(classes) + os.pathsep + str(android), 'org.readmd.mobile.DirectoryMessageCheck'] + codes,
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=30)
            (work / 'java.log').write_text(ran.stdout)
            report['java_exit_code'] = ran.returncode
            report['status'] = 'passed' if ran.returncode == 0 else 'first_runtime_failure'
            result = ran.returncode
    except (subprocess.TimeoutExpired, OSError) as failure:
        report['status'] = 'harness_failure'
        report['error_type'] = type(failure).__name__
    finally:
        if marker.is_file() and work.parent == parent and classes.parent == work:
            shutil.rmtree(classes)
        report['own_classes_removed'] = not classes.exists()
        (work / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
        print(json.dumps({'status': report['status'], 'evidence': str(work), 'exit_code': result}, ensure_ascii=False))
    return result


if __name__ == '__main__':
    raise SystemExit(main())
