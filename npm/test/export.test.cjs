const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');

const entry = path.resolve(__dirname, '../recap/index.cjs');
const sample = JSON.stringify({
  year: 2026,
  end: '2026-12-14',
  days: [{ date: '2026-12-14', tokens: 123 }],
  tools: [{ id: 'codex', tokens: 123 }],
  model: 'gpt-6',
  cost_usd: 1.23,
  cost_coverage: 'unknown',
});

function fixture(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'toktrack-export-test-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const recap = path.join(dir, 'recap');
  fs.mkdirSync(recap);
  fs.copyFileSync(entry, path.join(recap, 'index.cjs'));
  fs.copyFileSync(path.join(path.dirname(entry), 'share.cjs'), path.join(recap, 'share.cjs'));
  fs.copyFileSync(path.join(path.dirname(entry), 'metrics.cjs'), path.join(recap, 'metrics.cjs'));
  const ffmpeg = path.join(dir, 'fake-ffmpeg');
  fs.writeFileSync(ffmpeg, `#!/usr/bin/env node
const fs = require('node:fs');
const args = process.argv.slice(2);
fs.writeFileSync(process.env.RECAP_ARGS, JSON.stringify(args));
if (process.env.RECAP_FAIL === 'early') {
  console.error('intentional encoder failure');
  process.exit(31);
}
let bytes = 0;
process.stdin.on('data', chunk => { bytes += chunk.length; });
process.stdin.on('end', () => {
  if (process.env.RECAP_FAIL === 'late') process.exit(32);
  fs.writeFileSync(args.at(-1), JSON.stringify({ bytes }));
  if (process.env.RECAP_RACE_OUTPUT) fs.writeFileSync(process.env.RECAP_RACE_OUTPUT, 'raced');
});
`, { mode: 0o755 });
  fs.writeFileSync(path.join(recap, 'runtime.cjs'), `module.exports = { loadRuntime: async () => {
  require('node:fs').writeFileSync(process.env.RECAP_RUNTIME_MARKER, 'called');
  return { ffmpeg: process.env.RECAP_FFMPEG };
} };`);
  fs.writeFileSync(path.join(recap, 'assets.cjs'), `if (!require('node:fs').existsSync(process.env.RECAP_RUNTIME_MARKER)) {
  throw new Error('Assets loaded before runtime');
}
module.exports = { loadArt: async () => ({}) };`);
  fs.writeFileSync(path.join(recap, 'scenes.cjs'), `module.exports = { createScene: () => ({
    frame: () => ({ data: () => Buffer.from([1, 2, 3, 4]) })
  }) };`);
  fs.writeFileSync(path.join(recap, 'score.m4a'), 'fake score');
  return { dir, recap, ffmpeg, argsFile: path.join(dir, 'args.json'), runtimeMarker: path.join(dir, 'runtime-called') };
}

function run(f, output, input = sample, extras = {}) {
  return spawnSync(process.execPath, [path.join(f.recap, 'index.cjs'), output], {
    input,
    encoding: 'utf8',
    timeout: 15000,
    env: { ...process.env, RECAP_ARGS: f.argsFile, RECAP_RUNTIME_MARKER: f.runtimeMarker,
      RECAP_FFMPEG: f.ffmpeg, ...extras },
  });
}

test('exports 450 frames to a path with spaces and keeps the audio stream', t => {
  if (process.platform === 'win32') return t.skip('Executable fixture uses a POSIX shebang');
  const f = fixture(t);
  const output = path.join(f.dir, 'annual recap.mp4');
  const result = run(f, output);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(JSON.parse(fs.readFileSync(output, 'utf8')), { bytes: 450 * 4 });
  if (process.platform !== 'win32') assert.equal(fs.statSync(output).mode & 0o777, 0o600);
  const args = JSON.parse(fs.readFileSync(f.argsFile, 'utf8'));
  assert.equal(args.at(-1), path.join(path.dirname(output), path.basename(path.dirname(args.at(-1))), 'recap.mp4'));
  assert.ok(args.includes('pipe:0'));
  assert.ok(args.includes(path.join(fs.realpathSync(f.recap), 'score.m4a')));
  assert.ok(args.includes('copy'));
  assert.ok(args.includes('yuv420p'));
  assert.ok(args.includes('30'));
  assert.deepEqual(fs.readdirSync(f.dir).filter(name => name.startsWith('.toktrack-recap-')), []);
  assert.equal(result.stdout, '');
});

test('private share mode emits only the finished post after saving the MP4', t => {
  if (process.platform === 'win32') return t.skip('Executable fixture uses a POSIX shebang');
  const f = fixture(t);
  const output = path.join(f.dir, 'share.mp4');
  const result = run(f, output, sample, { TOKTRACK_RECAP_SHARE: '1' });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /npx toktrack@latest recap/);
  assert.match(result.stdout, /123 AI coding tokens/);
  assert.match(result.stdout, /\nnpx toktrack@latest recap$/);
  assert.equal(result.stdout.endsWith('\n'), false);
  assert.equal(result.stdout.includes(output), false);
  assert.match(result.stderr, /Saved recap:/);
  assert.ok(fs.existsSync(output));
});

test('share generation failure leaves the saved MP4 successful and stdout empty', t => {
  if (process.platform === 'win32') return t.skip('Executable fixture uses a POSIX shebang');
  const f = fixture(t);
  fs.writeFileSync(path.join(f.recap, 'metrics.cjs'), "throw new Error('intentional share failure');\n");
  const output = path.join(f.dir, 'share-failure.mp4');
  const result = run(f, output, sample, { TOKTRACK_RECAP_SHARE: '1' });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, '');
  assert.match(result.stderr, /Saved recap:/);
  assert.ok(fs.existsSync(output));
});

test('share mode is disabled unless its environment value is exactly one', t => {
  if (process.platform === 'win32') return t.skip('Executable fixture uses a POSIX shebang');
  const f = fixture(t);
  const output = path.join(f.dir, 'no-share.mp4');
  const result = run(f, output, sample, { TOKTRACK_RECAP_SHARE: 'true' });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, '');
});

test('refuses existing output and symlink before loading the runtime', t => {
  const f = fixture(t);
  const target = path.join(f.dir, 'target.mp4');
  fs.writeFileSync(target, 'original');
  const outputs = [target];
  if (process.platform !== 'win32') {
    const symlink = path.join(f.dir, 'link.mp4');
    fs.symlinkSync(target, symlink);
    outputs.push(symlink);
  }
  for (const output of outputs) {
    const result = run(f, output);
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /exists|already/i);
    assert.equal(fs.readFileSync(target, 'utf8'), 'original');
    assert.equal(fs.existsSync(f.runtimeMarker), false);
  }
});

test('real MP4 keeps audio through the end of the 15-second video', t => {
  if (process.env.TOKTRACK_RECAP_MEDIA_TEST !== '1') {
    return t.skip('Set TOKTRACK_RECAP_MEDIA_TEST=1 for the full encode');
  }
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'toktrack-recap-media-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const output = path.join(dir, 'recap.mp4');
  const render = spawnSync(process.execPath, [entry, output], {
    input: sample, encoding: 'utf8', timeout: 240000,
  });
  assert.equal(render.status, 0, render.stderr);
  const probe = spawnSync('ffprobe', [
    '-v', 'error', '-count_packets', '-show_entries',
    'stream=codec_name,duration,nb_frames,nb_read_packets', '-of', 'json', output,
  ], { encoding: 'utf8', timeout: 30000 });
  assert.equal(probe.status, 0, probe.stderr);
  const streams = JSON.parse(probe.stdout).streams;
  const video = streams.find(stream => stream.codec_name === 'h264');
  const audio = streams.find(stream => stream.codec_name === 'aac');
  assert.equal(Number(video.nb_frames), 450);
  assert.ok(Number(audio.duration) >= 14.95, `Audio ended at ${audio.duration}s`);
  const decode = spawnSync('ffmpeg', ['-v', 'error', '-xerror', '-i', output, '-f', 'null', '-'], {
    encoding: 'utf8', timeout: 120000,
  });
  assert.equal(decode.status, 0, decode.stderr);
  t.diagnostic(`video frames=${video.nb_frames}, audio duration=${audio.duration}s, audio packets=${audio.nb_read_packets}, full decode passed`);
});

test('rejects a non-MP4 destination before loading the runtime', t => {
  const f = fixture(t);
  const result = run(f, path.join(f.dir, 'recap.txt'));
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /\.mp4/i);
  assert.equal(fs.existsSync(f.runtimeMarker), false);
});

test('rejects malformed input before loading the runtime', t => {
  const f = fixture(t);
  const result = run(f, path.join(f.dir, 'recap.mp4'), '{broken');
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /valid JSON/i);
  assert.equal(fs.existsSync(f.runtimeMarker), false);
});

test('removes staged output when FFmpeg exits early', t => {
  if (process.platform === 'win32') return t.skip('Executable fixture uses a POSIX shebang');
  const f = fixture(t);
  const output = path.join(f.dir, 'failed.mp4');
  const result = run(f, output, sample, { RECAP_FAIL: 'early', TOKTRACK_RECAP_SHARE: '1' });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /encoder failure|FFmpeg/i);
  assert.equal(result.stdout, '');
  assert.equal(fs.existsSync(output), false);
  assert.deepEqual(fs.readdirSync(f.dir).filter(name => name.startsWith('.toktrack-recap-')), []);
});

test('removes staged output when FFmpeg fails after consuming frames', t => {
  if (process.platform === 'win32') return t.skip('Executable fixture uses a POSIX shebang');
  const f = fixture(t);
  const output = path.join(f.dir, 'failed.mp4');
  const result = run(f, output, sample, { RECAP_FAIL: 'late' });
  assert.notEqual(result.status, 0);
  assert.equal(fs.existsSync(output), false);
  assert.deepEqual(fs.readdirSync(f.dir).filter(name => name.startsWith('.toktrack-recap-')), []);
});

test('does not replace a file created while encoding', t => {
  if (process.platform === 'win32') return t.skip('Executable fixture uses a POSIX shebang');
  const f = fixture(t);
  const output = path.join(f.dir, 'race.mp4');
  const result = run(f, output, sample, { RECAP_RACE_OUTPUT: output });
  assert.notEqual(result.status, 0);
  assert.equal(fs.readFileSync(output, 'utf8'), 'raced');
  assert.deepEqual(fs.readdirSync(f.dir).filter(name => name.startsWith('.toktrack-recap-')), []);
});
