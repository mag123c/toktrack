#!/usr/bin/env node
'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');

const FRAME_COUNT = 450;
const MAX_INPUT_BYTES = 8 * 1024 * 1024;
const interrupt = new AbortController();
let activeEncoder;
let receivedSignal;

for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, () => {
    receivedSignal = signal;
    interrupt.abort();
    if (activeEncoder) activeEncoder.kill();
    else process.stdin.destroy();
  });
}

function interrupted() {
  if (interrupt.signal.aborted) throw new Error(`Interrupted by ${receivedSignal}`);
}

function outputPath() {
  if (process.argv.length !== 3) throw new Error('Usage: recap <output.mp4>');
  const output = path.resolve(process.argv[2]);
  if (path.extname(output).toLowerCase() !== '.mp4') {
    throw new Error('Output path must end in .mp4');
  }
  try {
    fs.lstatSync(output);
    throw new Error(`Output already exists: ${output}`);
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  if (!fs.statSync(path.dirname(output)).isDirectory()) {
    throw new Error('Output parent is not a directory');
  }
  return output;
}

async function inputData() {
  const chunks = [];
  let size = 0;
  for await (const chunk of process.stdin) {
    interrupted();
    size += chunk.length;
    if (size > MAX_INPUT_BYTES) throw new Error('Recap input exceeds 8 MiB');
    chunks.push(chunk);
  }
  interrupted();
  let data;
  try {
    data = JSON.parse(Buffer.concat(chunks).toString('utf8'));
  } catch {
    throw new Error('Recap input must be valid JSON');
  }
  if (!data || typeof data !== 'object' || !Number.isInteger(data.year) ||
      typeof data.end !== 'string' || !Array.isArray(data.days) ||
      !Array.isArray(data.tools)) {
    throw new Error('Recap input is missing required fields');
  }
  return data;
}

function encoderArgs(output) {
  return [
    '-hide_banner', '-nostdin', '-loglevel', 'error', '-n',
    '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', '1080x1920',
    '-framerate', '30', '-i', 'pipe:0',
    '-i', path.join(__dirname, 'score.m4a'),
    '-map', '0:v:0', '-map', '1:a:0',
    '-vf', 'scale=out_color_matrix=bt709:in_range=full:out_range=limited:flags=lanczos+accurate_rnd+full_chroma_int,format=yuv420p',
    '-c:v', 'libx264', '-threads', '7', '-preset', 'medium', '-crf', '14',
    '-maxrate', '18M', '-bufsize', '32M', '-pix_fmt', 'yuv420p',
    '-color_primaries', 'bt709', '-colorspace', 'bt709', '-color_trc', 'bt709',
    '-profile:v', 'high', '-level', '4.1', '-g', '60',
    '-c:a', 'copy', '-t', '15',
    '-map_metadata', '-1', '-movflags', '+faststart', output,
  ];
}

async function encode(ffmpeg, scene, output) {
  const child = spawn(ffmpeg, encoderArgs(output), { stdio: ['pipe', 'ignore', 'pipe'] });
  activeEncoder = child;
  let errorText = '';
  child.stderr.on('data', chunk => {
    errorText = (errorText + chunk.toString()).slice(-8192);
  });
  child.stdin.on('error', () => {});
  const closed = new Promise(resolve => {
    child.once('error', error => resolve({ error }));
    child.once('close', (code, signal) => resolve({ code, signal }));
  });
  const abort = new Promise(resolve => {
    if (interrupt.signal.aborted) resolve({ interrupted: true });
    else interrupt.signal.addEventListener('abort', () => resolve({ interrupted: true }), { once: true });
  });
  try {
    for (let i = 0; i < FRAME_COUNT; i += 1) {
      interrupted();
      const pixels = await scene.frame(i).data();
      if (!(pixels instanceof Uint8Array)) throw new Error(`Frame ${i} is not RGBA bytes`);
      const frame = Buffer.from(pixels.buffer, pixels.byteOffset, pixels.byteLength);
      const write = new Promise((resolve, reject) => {
        child.stdin.write(frame, error => error ? reject(error) : resolve({ written: true }));
      });
      const result = await Promise.race([write, closed, abort]);
      if (!result.written) {
        if (result.interrupted) interrupted();
        throw result.error || new Error(`FFmpeg exited before frame ${i} (${result.code ?? result.signal})`);
      }
    }
    child.stdin.end();
    const result = await Promise.race([closed, abort]);
    if (result.interrupted) interrupted();
    if (result.error) throw result.error;
    if (result.code !== 0) throw new Error(`FFmpeg failed (${result.code ?? result.signal})${errorText ? `: ${errorText.trim()}` : ''}`);
  } catch (error) {
    if (child.exitCode === null && !child.killed) child.kill();
    await closed;
    if (error.code === 'EPIPE' || error.code === 'ERR_STREAM_DESTROYED') {
      throw new Error(`FFmpeg stopped while encoding${errorText ? `: ${errorText.trim()}` : ''}`);
    }
    throw error;
  } finally {
    activeEncoder = undefined;
  }
}

async function main() {
  const output = outputPath();
  const data = await inputData();
  interrupted();
  const { ffmpeg } = await require('./runtime.cjs').loadRuntime();
  interrupted();
  const art = await require('./assets.cjs').loadArt();
  interrupted();
  const scene = require('./scenes.cjs').createScene(data, art);
  const staging = fs.mkdtempSync(path.join(path.dirname(output), '.toktrack-recap-'));
  try {
    fs.chmodSync(staging, 0o700);
    const stagedFile = path.join(staging, 'recap.mp4');
    console.error('Rendering 15-second recap...');
    await encode(ffmpeg, scene, stagedFile);
    interrupted();
    fs.chmodSync(stagedFile, 0o600);
    fs.linkSync(stagedFile, output);
    console.error(`Saved recap: ${output}`);
    if (process.env.TOKTRACK_RECAP_SHARE === '1') {
      try {
        process.stdout.write(require('./share.cjs').createShareText(data));
      } catch {
        console.error('Share text unavailable.');
      }
    }
  } finally {
    fs.rmSync(staging, { recursive: true, force: true });
  }
}

main().catch(error => {
  const code = receivedSignal === 'SIGINT' ? 130 : receivedSignal === 'SIGTERM' ? 143 : 1;
  console.error(`Recap export failed: ${error.message}`);
  process.exitCode = code;
});
