const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const runtime = require('../recap/runtime.cjs');

test('The renderer reuses a working canvas and an H.264 encoder in the local cache', async () => {
  const { ffmpeg } = await runtime.loadRuntime();
  assert(path.isAbsolute(ffmpeg));
  assert.match(execFileSync(ffmpeg, ['-hide_banner', '-encoders'], { encoding: 'utf8' }), /libx264\s/);
  const timestamp = fs.statSync(ffmpeg).mtimeMs;
  const image = runtime.canvas().createCanvas(5, 7);
  assert.equal(image.data().length, 5 * 7 * 4);
  assert.equal((await runtime.loadRuntime()).ffmpeg, ffmpeg);
  assert.equal(fs.statSync(ffmpeg).mtimeMs, timestamp);
});

test('Every tracked tool has artwork and both pets have distinct celebration poses', async () => {
  await runtime.loadRuntime();
  const { loadArt } = require('../recap/assets.cjs');
  const art = await loadArt();
  for (const id of ['claude-code', 'codex', 'copilot', 'antigravity', 'gemini',
    'qwen', 'opencode', 'pi-agent', 'grok', 'cline', 'default']) {
    const icon = art[id][0];
    assert.equal(icon.width, icon.height, id);
    const c = runtime.canvas().createCanvas(96, 96);
    const g = c.getContext('2d');
    g.drawImage(icon, 0, 0, 96, 96);
    assert.equal(c.data()[3], 0, id);
    assert(new Set(g.getImageData(8, 8, 80, 80).data).size > 6, id);
  }
  for (const id of ['claude-code','codex']) {
    assert.equal(new Set([0, 1, 3, 12, 13].map(i => art[id][i].toBuffer('image/png').toString('base64'))).size, 5);
  }
});

test('The packaged soundtrack is a complete AAC track', async () => {
  const { ffmpeg } = await runtime.loadRuntime();
  const pcm = execFileSync(ffmpeg, ['-v', 'error', '-i', path.join(__dirname, '../recap/score.m4a'),
    '-f', 's16le', '-ar', '48000', '-ac', '2', '-'], { maxBuffer: 4e6 });
  assert(Math.abs(pcm.length / (4 * 48000) - 15) < 0.03);
  assert(pcm.some(v => v !== 0));
});

test('The lockfile includes native canvas and FFmpeg packages for each supported target', () => {
  const { packages } = require('../recap/runtime-lock.json');
  for (const [target, libc] of [['win32-x64'], ['darwin-arm64'], ['darwin-x64'],
    ['linux-x64', 'gnu'], ['linux-x64', 'musl'], ['linux-arm64', 'gnu'], ['linux-arm64', 'musl']]) {
    const platform = runtime.platformPackages(target, libc);
    for (const name of [platform.canvas, platform.encoder]) {
      const entry = packages['node_modules/' + name];
      assert(entry && entry.integrity.startsWith('sha512-'), 'Missing pinned package ' + name);
    }
  }
});
