'use strict';

const path = require('node:path');
const { canvas } = require('./runtime.cjs');

const asset = name => path.join(__dirname, 'art', name);

async function loadArt() {
  const { createCanvas, loadImage, GlobalFonts } = canvas();
  for (const name of ['Galmuri11', 'Galmuri11-Bold']) {
    if (!GlobalFonts.registerFromPath(asset(name + '.ttf'), name)) {
      throw new Error('Cannot load the bundled ' + name + ' font');
    }
  }

  function tile(image, col, row, size) {
    const result = createCanvas(size, size);
    result.getContext('2d').drawImage(image, col * size, row * size, size, size, 0, 0, size, size);
    return result;
  }

  const sprites = await loadImage(asset('pets.png'));
  const tools = await loadImage(asset('tools.png'));
  const art = Object.create(null);
  for (const [row, name] of ['claude-code', 'codex'].entries()) {
    art[name] = [];
    for (const [col, pose] of [0, 1, 3, 12, 13].entries()) {
      art[name][pose] = tile(sprites, col, row, 96);
    }
  }

  const names = ['copilot', 'gemini', 'qwen', 'opencode', 'pi-agent', 'antigravity', 'grok', 'cline'];
  for (const [i, id] of names.entries()) {
    art[id] = [tile(tools, i % 4, Math.floor(i / 4), 256)];
  }

  const prompt = createCanvas(128, 128);
  const g = prompt.getContext('2d');
  g.font = '80px Galmuri11-Bold';
  g.fillStyle = '#39f2f1';
  g.fillText('>_', 9, 92);
  art.default = [prompt];
  return art;
}

module.exports = { loadArt };
