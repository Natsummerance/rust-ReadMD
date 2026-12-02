import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { configuration, verifyPackage, stageFonts, fetchPinned, sha256 } from '../stage-mobile-publication-fonts.mjs';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const parent = path.join(repo, '.readmd-local'); fs.mkdirSync(parent, { recursive: true });
const work = fs.mkdtempSync(path.join(parent, 'mobile-font-staging-qa-'));
const generated = path.join(work, 'generated'); fs.mkdirSync(generated);
fs.writeFileSync(path.join(work, '.owned-mobile-font-staging'), 'synthetic staging fixtures only\n');
const config = configuration(), input = process.env.READMD_MOBILE_FONT_PACK || config.cache;
const hasInput = fs.existsSync(input);
const summary = { input_provided: hasInput, network_used: false, mobile_app_built: false, device_tested: false,
  package_sha256: config.entry.sha256, source_assets_fonts_absent: !fs.existsSync(path.join(repo, 'assets/publication-fonts')) };
const command = (...args) => spawnSync(process.execPath, [path.join(repo, 'tools/stage-mobile-publication-fonts.mjs'), ...args],
  { encoding: 'utf8', timeout: 30000, env: { ...process.env, READMD_MOBILE_FONT_PACK: input } });

test('mobile fonts metadata has one public pinned package and seven nonexecutable files', () => {
  assert.equal(config.lock.files.length, 7); assert.equal(config.entry.installedBytes, 50899313);
  assert.equal(config.entry.downloadBytes, 39944763);
  assert.equal(config.entry.sha256, '037e01665e90fde0fc81adb8cda2093e5862c491794dcbe95544660479f07a69');
  assert.ok(config.entry.url.startsWith('https://github.com/Natsummerance/tool-ReadMD/releases/download/'));
});
test('offline missing input fails before creating output and explains separate preparation', () => {
  const output = path.join(generated, 'missing-output');
  assert.throws(() => stageFonts(path.join(generated, 'missing.readmd-pack'), output), /Prepare separately/);
  assert.equal(fs.existsSync(output), false);
});
test('generated fonts cannot be written into repository source assets', () => {
  assert.throws(() => stageFonts(input, path.join(repo, 'assets')), /source assets/);
  assert.throws(() => stageFonts(input, path.join(repo, 'assets/never-generated')), /source assets/);
});
test('CLI defaults to offline and rejects ambiguous fetch/output modes before work', () => {
  const output = path.join(generated, 'ambiguous');
  const result = command('--fetch', '--output', output);
  assert.equal(result.status, 1); assert.match(result.stderr, /exactly one/); assert.equal(fs.existsSync(output), false);
});
test('actual reviewed cache is verified without network and expanded into exactly seven files', { skip: !hasInput }, async () => {
  const original = sha256(fs.readFileSync(input)); assert.equal(original, config.entry.sha256);
  const verified = verifyPackage(input); assert.equal(verified.materialized.size, 7);
  const cached = await fetchPinned(input); assert.equal(cached.cached, true);
  const output = path.join(generated, '构建 assets'), result = stageFonts(input, output);
  assert.equal(result.reused, false); assert.equal(result.bytes, config.entry.installedBytes);
  const root = path.join(output, 'publication-fonts', config.entry.version);
  const before = {};
  for (const entry of config.lock.files) {
    const file = path.join(root, entry.path), bytes = fs.readFileSync(file), stat = fs.statSync(file);
    assert.equal(bytes.length, entry.size); assert.equal(sha256(bytes), entry.sha256);
    before[entry.path] = { inode: stat.ino, modified: stat.mtimeMs };
  }
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(output, 'publication-fonts.receipt.json'))).files, config.lock.files);
  assert.equal(stageFonts(input, output).reused, true);
  for (const entry of config.lock.files) {
    const stat = fs.statSync(path.join(root, entry.path)); assert.deepEqual({ inode: stat.ino, modified: stat.mtimeMs }, before[entry.path]);
  }
  const sentinel = path.join(root, 'unknown-user-note'); fs.writeFileSync(sentinel, 'retain this synthetic sentinel');
  assert.throws(() => stageFonts(input, output), /unknown files/);
  assert.equal(fs.readFileSync(sentinel, 'utf8'), 'retain this synthetic sentinel'); fs.unlinkSync(sentinel);
  const font = path.join(root, config.lock.files[0].path); fs.chmodSync(font, 0o644);
  const changed = fs.readFileSync(font); changed[changed.length - 1] ^= 1; fs.writeFileSync(font, changed);
  assert.throws(() => stageFonts(input, output), /differs from the lock/); assert.deepEqual(fs.readFileSync(font), changed);
  assert.equal(sha256(fs.readFileSync(input)), original, 'single source package is never changed');
  summary.real_package_verified = true; summary.idempotent_stage_verified = true;
  summary.corruption_and_unknown_files_preserved = true;
});
test('same-length corrupt package never creates a usable font staging tree', { skip: !hasInput }, () => {
  const bad = path.join(generated, 'corrupt.readmd-pack'); fs.copyFileSync(input, bad);
  const fd = fs.openSync(bad, 'r+'); try { fs.writeSync(fd, Buffer.from([0]), 0, 1, 0); } finally { fs.closeSync(fd); }
  const output = path.join(generated, 'corrupt-output');
  assert.throws(() => stageFonts(bad, output), /SHA-256/); assert.equal(fs.existsSync(output), false);
});
test('symlink input and output ancestors are refused', { skip: !hasInput || process.platform === 'win32' }, () => {
  const alias = path.join(generated, 'alias.readmd-pack'); fs.symlinkSync(input, alias);
  assert.throws(() => verifyPackage(alias), /non-symlink/);
  const actual = path.join(generated, 'actual'); fs.mkdirSync(actual);
  const redirected = path.join(generated, 'redirected'); fs.symlinkSync(actual, redirected);
  assert.throws(() => stageFonts(input, path.join(redirected, 'output')), /non-symlink/);
  assert.deepEqual(fs.readdirSync(actual), []);
});
test('actual CLI verifies the locked cache offline', { skip: !hasInput }, () => {
  const result = command('--check'); assert.equal(result.status, 0, result.stderr);
  const data = JSON.parse(result.stdout); assert.equal(data.verified, true); assert.equal(data.package_sha256, config.entry.sha256);
});
test('atomic target claim preserves concurrent empty/unknown directories and leaf symlinks', { skip: !hasInput || process.platform === 'win32' }, () => {
  for (const kind of ['empty', 'unknown', 'symlink']) {
    const output = path.join(generated, 'concurrent-' + kind), target = path.join(output, 'publication-fonts', config.entry.version);
    const original = fs.mkdirSync, external = path.join(generated, 'external-' + kind); original(external);
    let injected = false, inode;
    fs.mkdirSync = function (file, ...args) {
      if (file === target && !injected) {
        injected = true;
        if (kind === 'symlink') fs.symlinkSync(external, target);
        else { original(target); if (kind === 'unknown') fs.writeFileSync(path.join(target, 'user-note'), 'retain unknown concurrent file'); }
        inode = fs.lstatSync(target).ino;
      }
      return original(file, ...args);
    };
    try { assert.throws(() => stageFonts(input, output)); } finally { fs.mkdirSync = original; }
    assert.equal(injected, true); assert.equal(fs.lstatSync(target).ino, inode);
    if (kind === 'unknown') assert.equal(fs.readFileSync(path.join(target, 'user-note'), 'utf8'), 'retain unknown concurrent file');
    if (kind === 'symlink') { assert.equal(fs.readlinkSync(target), external); assert.deepEqual(fs.readdirSync(external), []); }
    assert.equal(fs.existsSync(path.join(output, 'publication-fonts.receipt.json')), false);
  }
});
test('failed payload write retains unknown injected entries and publishes no complete receipt', { skip: !hasInput }, () => {
  const output = path.join(generated, 'failed-write'), target = path.join(output, 'publication-fonts', config.entry.version);
  const original = fs.writeFileSync; let injected = false;
  fs.writeFileSync = function (file, data, ...args) {
    if (!injected && typeof file === 'number' && Buffer.isBuffer(data)) {
      injected = true; original(path.join(target, 'unknown-note'), 'keep injected unknown bytes'); throw Error('controlled ENOSPC');
    }
    return original(file, data, ...args);
  };
  try { assert.throws(() => stageFonts(input, output), /incomplete font staging retained/); } finally { fs.writeFileSync = original; }
  assert.equal(injected, true); assert.equal(fs.readFileSync(path.join(target, 'unknown-note'), 'utf8'), 'keep injected unknown bytes');
  assert.equal(fs.existsSync(path.join(output, 'publication-fonts.receipt.json')), false);
});
test('interrupted explicit fetch removes only its own single-link temporary inode and can retry', async () => {
  const cache = path.join(generated, 'download-cache', 'fonts.readmd-pack'), original = globalThis.fetch;
  globalThis.fetch = async () => { throw Error('controlled interrupted request'); };
  try { await assert.rejects(fetchPinned(cache), /controlled interrupted/); } finally { globalThis.fetch = original; }
  assert.equal(fs.existsSync(cache), false); assert.deepEqual(fs.readdirSync(path.dirname(cache)), []);
});
test('both mobile build paths stage fonts after common assets without source copies', () => {
  const android = fs.readFileSync(path.join(repo, 'packages/mobile/android/build-debug.sh'), 'utf8');
  const ios = fs.readFileSync(path.join(repo, 'packages/mobile/ios/ReadMD.xcodeproj/project.pbxproj'), 'utf8');
  assert.ok(android.includes('stage-mobile-publication-fonts.mjs" --check'));
  assert.ok(android.indexOf('stage-web-assets.mjs') < android.indexOf('stage-mobile-publication-fonts.mjs" --output'));
  assert.ok(ios.includes('Stage locked publication fonts offline')); assert.ok(ios.includes('$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/assets'));
});
after(() => {
  if (fs.existsSync(path.join(work, '.owned-mobile-font-staging')) && path.dirname(generated) === work) fs.rmSync(generated, { recursive: true });
  summary.own_generated_fonts_removed = !fs.existsSync(generated);
  fs.writeFileSync(path.join(work, 'report.json'), JSON.stringify(summary, null, 2) + '\n');
  console.log('Mobile font staging evidence: ' + work);
});
