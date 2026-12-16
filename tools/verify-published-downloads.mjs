import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { setTimeout as delay } from 'node:timers/promises';
import { API_URL, REPOSITORY, publishedRelease } from '../website/public/assets/release-contract.mjs';
import { parseChecksums } from './publish-release.mjs';

const origin = 'https://rust.readmd.asia';
const { RELEASE_RUN, RELEASE_COMMIT, GITHUB_TOKEN } = process.env;
const api = async url => {
  const headers = { Accept: 'application/vnd.github+json' };
  if (GITHUB_TOKEN) headers.Authorization = 'Bearer ' + GITHUB_TOKEN;
  const res = await fetch(url, { headers, redirect: 'error', signal: AbortSignal.timeout(15000) });
  assert.equal(res.status, 200, 'GitHub API HTTP ' + res.status);
  return res.json();
};

async function verify() {
  const latest = await api(API_URL);
  const release = publishedRelease(latest);
  assert.ok(latest.target_commitish === RELEASE_COMMIT ||
    latest.body?.includes('https://github.com/' + REPOSITORY + '/tree/' + RELEASE_COMMIT + ')'),
    'The release has not switched to the expected build');
  const get = async url => {
    const res = await fetch(url, { cache: 'no-cache', signal: AbortSignal.timeout(15000) });
    assert.equal(res.status, 200, 'HTTP ' + res.status + ' for ' + url);
    return res.text();
  };
  const live = publishedRelease(JSON.parse(await get(origin + '/version.json')));
  assert.deepEqual(live, release, 'Public version manifest differs from the published packages');
  const expected = new Set(release.assets.map(a => a.url));
  for (const path of ['/download/', '/zh-cn/download/', '/zh-tw/download/', '/ja/download/']) {
    const html = await get(origin + path);
    const urls = [...html.matchAll(/href="(https:\/\/github\.com\/[^"]+\/releases\/download\/[^"]+)"/g)];
    assert.deepEqual(new Set(urls.map(match => match[1])), expected, 'Static links differ on ' + path);
  }
  const manifest = await get(release.checksumUrl);
  const hashes = parseChecksums(manifest);
  hashes.set('SHA256SUMS.txt', createHash('sha256').update(manifest).digest('hex'));
  for (const asset of release.assets) {
    const metadata = latest.assets.find(item => item.name === asset.name);
    assert.equal(metadata.digest, 'sha256:' + hashes.get(asset.name), 'Digest mismatch for ' + asset.name);
    if (asset.url === release.checksumUrl) continue;
    // Avoid downloading the desktop installers into a second CI job.
    const response = await fetch(asset.url, { headers: { Range: 'bytes=0-0' }, signal: AbortSignal.timeout(15000) });
    await response.body?.cancel();
    assert.equal(response.status, 206, 'Range request failed for ' + asset.name);
    assert.equal(response.headers.get('content-range'), 'bytes 0-0/' + asset.size, asset.name);
  }
  console.log('Verified', release.releaseTag, RELEASE_COMMIT, 'in four languages with', expected.size, 'public files');
}

assert.match(RELEASE_COMMIT || '', /^[0-9a-f]{40}$/);
if (RELEASE_RUN) {
  assert.match(RELEASE_RUN, /^\d+$/);
  const run = await api('https://api.github.com/repos/' + REPOSITORY + '/actions/runs/' + RELEASE_RUN + '/jobs?per_page=100');
  const publish = run.jobs.find(job => job.name === 'Publish GitHub Release');
  if (publish?.conclusion === 'skipped') {
    console.log('Build only. Publication was not requested.');
    process.exit(0);
  }
  assert.equal(publish?.conclusion, 'success');
}
// Allow the public edge and release API to converge after a same-tag refresh.
for (let attempt = 1; ; attempt++) {
  try { await verify(); break; }
  catch (error) {
    if (attempt === 4 || !RELEASE_RUN) throw error;
    console.warn(error.message.split('\n')[0]);
    await delay(15000);
  }
}
