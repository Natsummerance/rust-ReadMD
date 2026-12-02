#!/usr/bin/env node
// Build input preparation only. No managed pack install or global font access.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash, randomUUID } from 'node:crypto';
import { gunzipSync } from 'node:zlib';
import { isDeepStrictEqual } from 'node:util';

const repository = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const fail = message => { throw Error(message); };
const plain = (file, directory = false) => {
  const stat = fs.lstatSync(file);
  if (stat.isSymbolicLink() || (directory ? !stat.isDirectory() : !stat.isFile())) fail('Only regular, non-symlink build inputs and directories are allowed');
  return stat;
};

export function configuration() {
  const catalog = JSON.parse(fs.readFileSync(path.join(repository, 'assets/capabilities/catalog.json')));
  const entries = [...catalog.packs, ...catalog.offlinePacks].filter(entry => entry.id === 'fonts' && entry.platform === 'universal');
  if (entries.length !== 1) fail('Expected one reviewed universal fonts package');
  const entry = entries[0];
  const lockBytes = fs.readFileSync(path.join(repository, `assets/capabilities/fonts-${entry.version}-universal.lock.json`));
  const lock = JSON.parse(lockBytes);
  const url = new URL(entry.url);
  if (catalog.repository !== 'Natsummerance/tool-ReadMD' || url.protocol !== 'https:' || url.host !== 'github.com' ||
      url.username || url.password || url.search || url.hash ||
      url.pathname !== `/Natsummerance/tool-ReadMD/releases/download/${catalog.release}/readmd-fonts-${entry.version}-universal.readmd-pack` ||
      !/^[a-zA-Z0-9][a-zA-Z0-9._-]{0,63}$/.test(entry.version) || lock.schema !== 1 || lock.id !== 'fonts' || lock.platform !== 'universal' || lock.version !== entry.version ||
      !/^[a-f0-9]{64}$/.test(entry.sha256) || !Number.isSafeInteger(entry.downloadBytes) || entry.downloadBytes < 1 || entry.downloadBytes > 128 * 1024 * 1024 ||
      !Number.isSafeInteger(entry.installedBytes) || entry.installedBytes > 64 * 1024 * 1024 || lock.files.length !== 7) fail('Invalid reviewed mobile fonts metadata');
  const names = new Set(['fonts/ReadMDSansSC-Regular.ttf', 'fonts/ReadMDSansSC-Bold.ttf', 'fonts/ReadMDSerifSC-Regular.ttf',
    'fonts/ReadMDSerifSC-Bold.ttf', 'licenses/NotoSansSC-OFL.txt', 'licenses/NotoSerifSC-OFL.txt', 'NOTICE']);
  for (const item of lock.files) {
    if (!names.delete(item.path) || item.executable === true || !Number.isSafeInteger(item.size) || item.size < 1 || item.size > 16 * 1024 * 1024 ||
        !/^[a-f0-9]{64}$/.test(item.sha256)) fail('Invalid locked publication-font inventory');
  }
  if (names.size || lock.files.reduce((total, item) => total + item.size, 0) !== entry.installedBytes) fail('Font inventory size mismatch');
  const cache = path.join(repository, '.readmd-local/offline-inputs', path.basename(url.pathname));
  return { entry, lock, cache, lock_sha256: sha256(lockBytes) };
}

export function verifyPackage(file, config = configuration()) {
  let before;
  try { before = plain(file); }
  catch (error) {
    if (error.code === 'ENOENT') fail('Locked fonts input is missing. Prepare separately: node tools/stage-mobile-publication-fonts.mjs --fetch; then build offline. Use READMD_MOBILE_FONT_PACK for an existing verified package.');
    throw error;
  }
  if (before.size !== config.entry.downloadBytes) fail('Font package byte length differs from the reviewed catalog');
  const raw = fs.readFileSync(file), after = plain(file);
  if (before.dev !== after.dev || before.ino !== after.ino || before.size !== after.size || before.mtimeMs !== after.mtimeMs ||
      sha256(raw) !== config.entry.sha256) fail('Font package identity or SHA-256 differs from the reviewed catalog');
  const pack = JSON.parse(raw);
  if (!isDeepStrictEqual(pack.manifest, config.lock) || !pack.payload ||
      !isDeepStrictEqual(Object.keys(pack.payload).sort(), config.lock.files.map(item => item.path).sort())) fail('Font package differs from the application lock');
  const materialized = new Map();
  for (const item of config.lock.files) {
    const payload = pack.payload[item.path];
    if (payload?.compression !== 'gzip' || typeof payload.data !== 'string') fail('Only the reviewed bounded gzip font payload is accepted');
    const encoded = Buffer.from(payload.data, 'base64');
    if (encoded.toString('base64') !== payload.data) fail('Noncanonical font payload encoding');
    const bytes = gunzipSync(encoded, { maxOutputLength: item.size + 1 });
    if (bytes.length !== item.size || sha256(bytes) !== item.sha256) fail('Expanded font payload differs from the application lock');
    materialized.set(item.path, bytes);
  }
  return { config, materialized };
}

function checkedDirectories(directory) {
  const absolute = path.resolve(directory), parents = [];
  let current = absolute;
  while (!fs.existsSync(current)) { parents.push(current); current = path.dirname(current); }
  // Reject redirected ancestors, including aliases in caller-controlled paths.
  for (let cursor = current;; cursor = path.dirname(cursor)) {
    plain(cursor, true); if (path.dirname(cursor) === cursor) break;
  }
  for (const next of parents.reverse()) { fs.mkdirSync(next); plain(next, true); }
  return absolute;
}
function inventory(directory, prefix = '') {
  const result = [];
  for (const name of fs.readdirSync(directory).sort()) {
    const relative = prefix + name, file = path.join(directory, name), metadata = fs.lstatSync(file);
    if (metadata.isSymbolicLink()) fail('A staged font resource cannot be a symlink');
    if (metadata.isDirectory()) result.push(...inventory(file, relative + '/'));
    else if (metadata.isFile()) result.push(relative);
    else fail('Unsupported staged font entry');
  }
  return result.sort();
}
function verifyStaged(directory, lock) {
  plain(directory, true);
  if (!isDeepStrictEqual(inventory(directory), lock.files.map(item => item.path).sort())) fail('Existing font staging contains missing or unknown files; use a new owned build directory');
  for (const item of lock.files) {
    const file = path.join(directory, item.path), stat = plain(file);
    if (stat.size !== item.size || sha256(fs.readFileSync(file)) !== item.sha256) fail('Existing font staging differs from the lock; use a new owned build directory');
  }
}

export function stageFonts(file, output, config = configuration()) {
  const absolute = path.resolve(output), source = path.join(repository, 'assets');
  if (absolute === source || absolute.startsWith(source + path.sep)) fail('Do not stage generated mobile fonts into source assets');
  const { materialized } = verifyPackage(file, config);
  const assets = checkedDirectories(absolute), parent = checkedDirectories(path.join(assets, 'publication-fonts'));
  const target = path.join(parent, config.entry.version);
  const receipt = { schema: 1, provider: 'readmd-bundled-publication-fonts-v1', id: 'fonts', version: config.entry.version,
    phase: 'complete', package_sha256: config.entry.sha256, lock_sha256: config.lock_sha256,
    bytes: config.entry.installedBytes, files: config.lock.files };
  try {
    // mkdir is the no-replace claim. A concurrent directory or leaf symlink
    // wins without being renamed away, followed or overwritten by this tool.
    fs.mkdirSync(target, { mode: 0o700 });
  } catch (error) {
    if (error.code !== 'EEXIST') throw error;
    verifyStaged(target, config.lock);
    const receiptFile = path.join(assets, 'publication-fonts.receipt.json'); plain(receiptFile);
    const existing = JSON.parse(fs.readFileSync(receiptFile));
    if (!isDeepStrictEqual(existing, receipt)) fail('Existing font staging receipt differs from the lock');
    return { ...receipt, reused: true };
  }
  const owner = plain(target, true), parentOwner = plain(parent, true), created = new Map();
  const stillNamed = () => {
    const now = plain(target, true), currentParent = plain(parent, true);
    if (now.dev !== owner.dev || now.ino !== owner.ino || currentParent.dev !== parentOwner.dev || currentParent.ino !== parentOwner.ino) fail('Owned font staging identity changed');
    for (const [directory, identity] of created) {
      const current = plain(directory, true);
      if (current.dev !== identity.dev || current.ino !== identity.ino) fail('Owned font staging parent changed');
    }
  };
  try {
    for (const name of ['fonts', 'licenses']) {
      stillNamed(); const directory = path.join(target, name); fs.mkdirSync(directory, { mode: 0o700 });
      created.set(directory, plain(directory, true)); stillNamed();
    }
    for (const [name, bytes] of materialized) {
      stillNamed();
      const destination = path.join(target, name);
      const descriptor = fs.openSync(destination, fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_EXCL | (fs.constants.O_NOFOLLOW || 0), 0o444);
      try {
        stillNamed(); fs.writeFileSync(descriptor, bytes); fs.fsyncSync(descriptor);
        const opened = fs.fstatSync(descriptor), named = plain(destination);
        if (opened.dev !== named.dev || opened.ino !== named.ino || opened.nlink !== 1) fail('Staged font file identity changed');
      } finally { fs.closeSync(descriptor); }
      stillNamed();
    }
    stillNamed(); verifyStaged(target, config.lock);
    const receiptFile = path.join(assets, 'publication-fonts.receipt.json');
    const descriptor = fs.openSync(receiptFile, fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_EXCL | (fs.constants.O_NOFOLLOW || 0), 0o444);
    try { stillNamed(); fs.writeFileSync(descriptor, JSON.stringify(receipt, null, 2) + '\n'); fs.fsyncSync(descriptor); }
    finally { fs.closeSync(descriptor); }
    stillNamed();
    verifyStaged(target, config.lock);
    return { ...receipt, reused: false };
  } catch (error) {
    // Node has no portable compare-and-unlink/openat primitive. An inode
    // observation is not permission to recursively delete a changing tree.
    // Leave partial payloads/unknown objects and make the build fail instead.
    throw Error(error.message + '; incomplete font staging retained, use a new dedicated build directory', { cause: error });
  }
}

export async function fetchPinned(file, config = configuration()) {
  if (fs.existsSync(file)) { verifyPackage(file, config); return { cached: true, sha256: config.entry.sha256 }; }
  const parent = checkedDirectories(path.dirname(file)), parentOwner = plain(parent, true);
  const temporary = path.join(parent, '.font-download-' + randomUUID());
  const output = fs.openSync(temporary, fs.constants.O_RDWR | fs.constants.O_CREAT | fs.constants.O_EXCL | (fs.constants.O_NOFOLLOW || 0), 0o600);
  const owner = fs.fstatSync(output);
  let total = 0, published = false, cleanupPending = false;
  const digest = createHash('sha256');
  try {
    const response = await fetch(config.entry.url, { signal: AbortSignal.timeout(120000), redirect: 'follow' });
    if (!response.ok || !response.body || !response.url.startsWith('https://')) fail('Public locked font package download failed');
    for await (const chunk of response.body) {
      total += chunk.length;
      if (total > config.entry.downloadBytes) fail('Font download exceeds the reviewed length');
      let offset = 0;
      while (offset < chunk.length) {
        const written = fs.writeSync(output, chunk, offset, chunk.length - offset);
        if (written === 0) fail('Font download write did not progress');
        offset += written;
      }
      digest.update(chunk);
    }
    if (total !== config.entry.downloadBytes || digest.digest('hex') !== config.entry.sha256) fail('Downloaded fonts differ from the reviewed catalog');
    fs.fsyncSync(output);
    const now = plain(temporary), nowParent = plain(parent, true);
    if (now.dev !== owner.dev || now.ino !== owner.ino || nowParent.dev !== parentOwner.dev || nowParent.ino !== parentOwner.ino) fail('Font download identity changed');
    verifyPackage(temporary, config);
    try { fs.linkSync(temporary, file); published = true; }
    catch (error) { if (error.code !== 'EEXIST') throw error; verifyPackage(file, config); }
    verifyPackage(file, config);
    return { cached: !published, sha256: config.entry.sha256, bytes: total };
  } catch (error) {
    throw Error(error.message + '; no unverified download is accepted as a cache', { cause: error });
  } finally {
    // Never delete a cache or walk a tree. Only this invocation's temporary
    // regular inode may be unlinked while its original FD remains open.
    try {
      if (fs.existsSync(temporary)) {
        const now = fs.lstatSync(temporary), opened = fs.fstatSync(output), currentParent = plain(parent, true);
        const owns = now.isFile() && !now.isSymbolicLink() && now.dev === owner.dev && now.ino === owner.ino &&
          opened.dev === owner.dev && opened.ino === owner.ino && now.nlink === opened.nlink &&
          currentParent.dev === parentOwner.dev && currentParent.ino === parentOwner.ino;
        let mayRemove = owns && opened.nlink === 1;
        if (owns && published && opened.nlink === 2) {
          const cache = plain(file); mayRemove = cache.dev === owner.dev && cache.ino === owner.ino;
        }
        if (mayRemove) fs.unlinkSync(temporary); else cleanupPending = true;
      }
    } catch { cleanupPending = true; }
    fs.closeSync(output);
    if (cleanupPending) console.error('Font download cleanup retained an identity-changed temporary entry; inspect only the owned build cache.');
  }
}

async function main() {
  const options = {};
  for (let at = 2; at < process.argv.length; at++) {
    const key = process.argv[at];
    if (!['--pack', '--output', '--fetch', '--check'].includes(key) || Object.hasOwn(options, key)) fail('Usage: stage-mobile-publication-fonts.mjs [--pack FILE] (--fetch | --check | --output ASSETS_DIR)');
    options[key] = ['--fetch', '--check'].includes(key) ? true : process.argv[++at];
    if (!options[key]) fail('Missing build-font option value');
  }
  if (['--fetch', '--check', '--output'].filter(key => options[key]).length !== 1) fail('Select exactly one of --fetch, --check or --output');
  const config = configuration(), pack = path.resolve(options['--pack'] || process.env.READMD_MOBILE_FONT_PACK || config.cache);
  if (options['--fetch']) console.log(JSON.stringify(await fetchPinned(pack, config)));
  else if (options['--check']) { verifyPackage(pack, config); console.log(JSON.stringify({ verified: true, package_sha256: config.entry.sha256, expanded_bytes: config.entry.installedBytes })); }
  else console.log(JSON.stringify(stageFonts(pack, options['--output'], config)));
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch(error => { console.error('Mobile publication fonts: ' + error.message); process.exitCode = 1; });
}
