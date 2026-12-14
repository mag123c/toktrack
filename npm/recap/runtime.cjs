'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { createHash } = require('node:crypto');
const { execFileSync } = require('node:child_process');

// Keep the native video dependencies out of normal tracker installations.
const lock = fs.readFileSync(path.join(__dirname, 'runtime-lock.json'));
const version = createHash('sha256').update(lock).digest('hex').slice(0, 16);
const platform = process.platform + '-' + process.arch;
const libc = process.platform === 'linux'
  ? (process.report.getReport().header.glibcVersionRuntime ? 'gnu' : 'musl') : '';
const packages = platformPackages(platform, libc);
const root = path.join(os.homedir(), '.toktrack', 'recap');
const cache = path.join(root, [platform, libc, version].filter(Boolean).join('-'));
const canvasPath = path.join('node_modules', '@napi-rs', 'canvas');
const encoderPath = path.join('node_modules', packages.encoder,
  process.platform === 'win32' ? 'ffmpeg.exe' : 'ffmpeg');

function platformPackages(target, libc) {
  const abi = target === 'win32-x64' ? 'msvc' : libc;
  return {
    canvas: '@napi-rs/canvas-' + target + (abi ? '-' + abi : ''),
    encoder: '@ffmpeg-installer/' + target,
  };
}

function complete(dir) {
  return [encoderPath, canvasPath, path.join('node_modules', packages.canvas)]
    .every(file => fs.existsSync(path.join(dir, file)));
}

function install() {
  fs.mkdirSync(root, { recursive: true, mode: 0o700 });
  const work = fs.mkdtempSync(path.join(root, '.install-'));
  try {
    const manifest = JSON.parse(lock).packages[''];
    fs.writeFileSync(path.join(work, 'package.json'), JSON.stringify(manifest));
    fs.writeFileSync(path.join(work, 'package-lock.json'), lock);
    console.error('Installing the local video renderer with npm (first export only)...');
    // No user-supplied paths or usage data go to npm. Never run package install scripts.
    const flags = ['ci', '--prefix=.', '--global=false', '--ignore-scripts', '--include=optional',
      '--no-audit', '--no-fund', '--no-update-notifier', '--prefer-offline'];
    const windows = process.platform === 'win32';
    execFileSync(windows ? 'npm.cmd' : 'npm', flags, {
      cwd: work, shell: windows, stdio: ['ignore', 'ignore', 'inherit'], windowsHide: true,
    });
    if (!complete(work)) throw new Error('Missing native dependencies for ' + platform);
    if (!windows) fs.chmodSync(path.join(work, encoderPath), 0o700);
    try {
      fs.renameSync(work, cache);
    } catch (err) {
      // Another export can finish the same installation first.
      if (!complete(cache)) throw err;
    }
  } catch (err) {
    throw new Error('Could not install the video renderer. Check your npm connection and retry. ' + err.message);
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

function canvas() {
  return require(path.join(cache, canvasPath));
}

function loadRuntime() {
  if (!complete(cache)) install();
  return { ffmpeg: path.join(cache, encoderPath) };
}

module.exports = { loadRuntime, canvas, platformPackages };
