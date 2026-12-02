#!/usr/bin/env python3
"""Compile/run the actual byte[] JNI directory-import integration on a host JVM.

No Cargo, Android emulator, download, kernel server or user-document access.
Pass an existing Gson jar and the independently built libreadmd_mobile.dylib.
Example: python3 verify-native-directory-import.py --gson-jar /sdk/gson.jar \
    --jni-library /owned/libreadmd_mobile.dylib --expect-sha256 <sha256> \
    --work-parent /workspace/.readmd-local
--prepare-only compiles the harness without loading any native library.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--gson-jar', required=True, type=Path)
    parser.add_argument('--jni-library', type=Path)
    parser.add_argument('--expect-sha256')
    parser.add_argument('--work-parent', type=Path)
    parser.add_argument('--java-home', type=Path)
    parser.add_argument('--prepare-only', action='store_true')
    args = parser.parse_args()
    project = Path(__file__).resolve().parents[1]
    repo = project.parents[2]
    gson = args.gson_jar.resolve(strict=True)
    if not gson.is_file() or gson.suffix != '.jar':
        parser.error('--gson-jar must be an existing runtime jar')
    library = None
    if not args.prepare_only:
        if args.jni_library is None:
            parser.error('--jni-library is required unless --prepare-only')
        library = args.jni_library.resolve(strict=True)
        if not library.is_file() or library.name not in ('libreadmd_mobile.dylib', 'libreadmd_mobile.so'):
            parser.error('JNI library must use the production readmd_mobile library name')
        if args.expect_sha256 and sha256(library) != args.expect_sha256.lower():
            parser.error('JNI library SHA-256 does not match the frozen candidate')
    parent = (args.work_parent or repo / '.readmd-local').resolve()
    parent.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix='android-native-directory-qa-', dir=parent)).resolve()
    marker = work / '.owned-native-directory-import'
    marker.write_text('only synthetic host native directory-import fixtures\n')
    classes = work / 'classes'
    classes.mkdir()
    source_names = ['NativeKernel', 'DirectoryImport', 'ImportStore', 'OriginRegistry', 'ExportStore']
    sources = [project / 'src/org/readmd/mobile' / (name + '.java') for name in source_names]
    sources.append(project / 'test/NativeDirectoryImportCheck.java')
    java_home = args.java_home or (Path(os.environ['JAVA_HOME']) if os.environ.get('JAVA_HOME') else None)
    javac = str(java_home / 'bin/javac') if java_home else 'javac'
    java = str(java_home / 'bin/java') if java_home else 'java'
    report = {
        'status': 'preparing', 'android_device_run': False, 'cargo_run': False,
        'real_rust_jni_executed': False, 'provider_tree': 'controlled synthetic host files',
        'readmdapp_json_adapter_tested': False, 'android_uri_grants_tested': False,
        'app_review_database_tested': False, 'gson_sha256': sha256(gson),
        'source_sha256': {str(path.relative_to(repo)): sha256(path) for path in sources},
    }
    if library:
        report['jni_library_sha256_before'] = sha256(library)
    (work / 'source').mkdir()
    for source in sources:
        shutil.copyfile(source, work / 'source' / source.name)
    result_code = 1
    try:
        compile_args = [javac, '-encoding', 'UTF-8', '-source', '8', '-target', '8', '-cp', str(gson), '-d', str(classes)] + [str(path) for path in sources]
        compiled = subprocess.run(compile_args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=60)
        (work / 'javac.log').write_text(compiled.stdout)
        report['javac_exit_code'] = compiled.returncode
        if compiled.returncode:
            report['status'] = 'first_compile_failure'
            return_code = compiled.returncode
        elif args.prepare_only:
            report['status'] = 'prepared_not_executed'
            return_code = 0
        else:
            run_args = [java, '-Xmx384m', '-Djava.awt.headless=true', '-Djava.library.path=' + str(library.parent), '-cp', str(classes) + os.pathsep + str(gson), 'org.readmd.mobile.NativeDirectoryImportCheck', str(work)]
            ran = subprocess.run(run_args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=120)
            (work / 'java.log').write_text(ran.stdout)
            report['java_exit_code'] = ran.returncode
            report['jni_library_sha256_after'] = sha256(library)
            if report['jni_library_sha256_before'] != report['jni_library_sha256_after']:
                report['status'] = 'candidate_changed_during_test'
                return_code = 1
            else:
                report['status'] = 'passed' if ran.returncode == 0 else 'first_runtime_failure'
                return_code = ran.returncode
            if (work / 'java-result.json').is_file():
                report['java_result'] = json.loads((work / 'java-result.json').read_text())
                report['real_rust_jni_executed'] = report['java_result'].get('real_c_jni_and_production_nativekernel') is True
        result_code = return_code
    except subprocess.TimeoutExpired as failure:
        report['status'] = 'first_timeout'
        output = failure.stdout or b''
        if isinstance(output, bytes):
            output = output.decode('utf-8', errors='replace')
        (work / 'first-timeout.log').write_text(output)
        report['timeout_seconds'] = failure.timeout
    except Exception as failure:
        report['status'] = 'harness_failure'
        report['error_type'] = type(failure).__name__
        report['error_message'] = str(failure)
    finally:
        # Delete only regenerable classes owned by this exact invocation.
        if marker.is_file() and work.parent == parent and classes.parent == work and classes.is_dir():
            shutil.rmtree(classes)
        report['own_javac_classes_removed'] = not classes.exists()
        (work / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
        print(json.dumps({'status': report['status'], 'evidence': str(work), 'exit_code': result_code}, ensure_ascii=False))
    return result_code


if __name__ == '__main__':
    raise SystemExit(main())
