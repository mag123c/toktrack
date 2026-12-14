const { test, before } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { loadRuntime, canvas } = require('../recap/runtime.cjs');
const { derive, formatCost, formatModel, formatTokens } = require('../recap/metrics.cjs');
const { createScene } = require('../recap/scenes.cjs');

let createCanvas;
before(async () => {
  await loadRuntime();
  const { GlobalFonts, createCanvas: makeCanvas } = canvas();
  createCanvas = makeCanvas;
  for (const name of ['Galmuri11', 'Galmuri11-Bold']) {
    const font = path.join(__dirname, '../recap/art', `${name}.ttf`);
    assert(GlobalFonts.registerFromPath(font, name), `Font fixture ${name}`);
  }
});

function art() {
  const icon = createCanvas(24, 24);
  const context = icon.getContext('2d');
  context.fillStyle = '#f4f6f6';
  context.fillRect(0, 0, 24, 24);
  return Object.fromEntries(['default', 'claude-code', 'codex', 'gemini', 'qwen', 'opencode', 'antigravity', 'pi-agent', 'copilot', 'grok', 'cline'].map(id => [id, Array(14).fill(icon)]));
}

function makeData(overrides = {}) {
  return {
    year: 2026,
    end: '2026-12-13',
    days: [{ date: '2026-01-01', tokens: 2_500 }, { date: '2026-12-13', tokens: 500 }],
    tools: [{ id: 'claude-code', tokens: 2_500 }, { id: 'codex', tokens: 500 }],
    model: 'claude-opus-4-5',
    cost_usd: 0.35,
    cost_coverage: 'unknown',
    ...overrides,
  };
}

function inspect(scene, frameNumber) {
  const canvas = scene.frame(frameNumber);
  assert.equal(canvas.width, 1080);
  assert.equal(canvas.height, 1920);
  return { copy: scene.content().map(row => row.s).join(' '), rows: scene.content(), sprites: scene.artwork() };
}

test('calendar derives the exact cutoff, sorted peak and 54-week leap layout', () => {
  const result = derive(makeData({
    year: 2012,
    end: '2012-12-31',
    days: [{ date: '2012-12-31', tokens: 7 }, { date: '2012-01-01', tokens: 3 }, { date: '2013-01-01', tokens: 9 }],
    tools: [{ id: 'codex', tokens: 10 }],
  }));
  assert.equal(result.dayCount, 366);
  assert.equal(result.weeks, 54);
  assert.equal(result.total, 10);
  assert.equal(result.active, 2);
  assert.deepEqual(result.peak, { date: '2012-12-31', tokens: 7 });
  assert.equal(result.streak.length, 1);
  assert.equal(result.calendar[0].weekday, 6);
  assert.equal(result.calendar.at(-1).date, '2012-12-31');
});

test('large estimates retain the approved compact headline and display names keep punctuation', () => {
  assert.equal(formatCost(103_148), '~$103K');
  assert.equal(formatTokens(123_520_000_000), '123.52B');
  assert.equal(formatModel('GPT-5.5'), 'GPT-5.5');
  assert.equal(formatModel('Opus 4.5'), 'Opus 4.5');
});

test('single-tool sparse recap shows truthful counts, partial small cost, and no model row', () => {
  const scene = createScene(makeData({
    year: 2012,
    end: '2012-01-01',
    days: [{ date: '2012-01-01', tokens: 1 }],
    tools: [{ id: 'pi-agent', tokens: 1 }],
    model: null,
    cost_usd: 0.004,
    cost_coverage: 'partial',
  }), art());
  const opening = inspect(scene, 35).copy;
  assert.match(opening, /2012 AI coding recap/);
  assert.match(opening, /npx toktrack recap/);
  const total = inspect(scene, 110).copy;
  assert.match(total, /1 token/);
  assert.match(total, /Est\. API cost \(partial\)/);
  assert.match(total, /<\$0\.01/);
  assert.doesNotMatch(total, /Feb|Mar|Dec/);
  const ranks = inspect(scene, 230);
  assert.match(ranks.copy, /My top AI tool/);
  assert.match(ranks.copy, /Pi Agent/);
  assert.doesNotMatch(ranks.copy, /2nd|3rd|almost every day/);
  assert.equal(ranks.sprites.filter(item => item.type === 'icon').length, 1);
  const activity = inspect(scene, 340).copy;
  assert.match(activity, /1 of 1 day/);
  assert.doesNotMatch(activity, /almost every day/);
  const recap = inspect(scene, 449).copy;
  assert.match(recap, /npx toktrack@latest recap/);
  assert.doesNotMatch(recap, /Top model/);
  assert.match(recap, /Est\. API cost \(partial\)/);
});

test('two and three tool rankings show only available sources in descending order', () => {
  const two = createScene(makeData(), art());
  const twoCopy = inspect(two, 230).copy;
  assert.match(twoCopy, /My top 2 AI tools/);
  assert(twoCopy.indexOf('Claude Code') < twoCopy.indexOf('Codex'));
  assert.doesNotMatch(twoCopy, /3rd/);

  const three = createScene(makeData({
    days: [{ date: '2026-01-01', tokens: 10_000 }],
    tools: [{ id: 'grok', tokens: 2_000 }, { id: 'antigravity', tokens: 7_000 }, { id: 'cline', tokens: 1_000 }],
    cost_usd: null,
    cost_coverage: 'unavailable',
  }), art());
  const rankCopy = inspect(three, 230).copy;
  assert.match(rankCopy, /My top 3 AI tools/);
  assert(rankCopy.indexOf('Antigravity') < rankCopy.indexOf('Grok'));
  assert(rankCopy.indexOf('Grok') < rankCopy.indexOf('Cline'));
  assert.match(rankCopy, /70\.0%|20\.0%|10\.0%/);
  assert.match(inspect(three, 449).copy, /API cost Unavailable/);
  assert.doesNotMatch(inspect(three, 449).copy, /\$0\.00/);
  assert(inspect(three, 110).rows.find(row => row.s === 'Unavailable').size <= 70);
});

test('unknown cost coverage describes priced usage without claiming full coverage', () => {
  const scene = createScene(makeData({ cost_usd: 103_148, cost_coverage: 'unknown' }), art());
  const first = inspect(scene, 110).copy;
  assert.match(first, /Est\. API cost \(priced usage\)/);
  assert.match(first, /~\$103K/);
  assert.doesNotMatch(first, /Estimated API cost|\(partial\)/);
  const recap = inspect(scene, 449).copy;
  assert.match(recap, /Est\. cost \(priced usage\)/);
  assert.match(recap, /~\$103K/);
  assert.doesNotMatch(recap, /Estimated API cost|\(partial\)/);
});

test('the opening command keeps the same horizontal scale while typing', () => {
  const scene = createScene(makeData(), art());
  const context = createCanvas(1, 1).getContext('2d');
  const scaleAt = number => {
    const row = inspect(scene, number).rows.find(item => item.role === 'prompt' && item.s.startsWith('npx'));
    assert(row, `Missing typed command at frame ${number}`);
    context.font = `${row.size}px ${row.font}`;
    const measure = context.measureText(row.s);
    return (row.r - row.x) / (measure.actualBoundingBoxLeft + measure.actualBoundingBoxRight);
  };
  assert(Math.abs(scaleAt(10) - scaleAt(35)) < 0.001);
});

test('tiny positive ranked shares remain visible below one tenth of a percent', () => {
  const scene = createScene(makeData({
    days: [{ date: '2026-01-01', tokens: 2_000 }],
    tools: [{ id: 'claude-code', tokens: 1_989 }, { id: 'codex', tokens: 10 }, { id: 'gemini', tokens: 1 }],
  }), art());
  const copy = inspect(scene, 230).copy;
  assert.match(copy, /0\.5%/);
  assert.match(copy, /<0\.1%/);
});

test('ranked winner animates with a separated crown and cost reveal pulses', () => {
  const scene = createScene(makeData(), art());
  const poses = new Set();
  for (const frameNumber of [159, 171, 190, 211, 235]) {
    const shot = inspect(scene, frameNumber);
    const icon = shot.sprites.find(item => item.type === 'icon');
    const crown = shot.sprites.find(item => item.type === 'crown');
    assert(icon && crown);
    assert(crown.b < icon.top, `Crown touches icon at frame ${frameNumber}`);
    poses.add(icon.pose);
  }
  assert(poses.size >= 3);
  const sizes = [89, 94, 100].map(number => inspect(scene, number).rows.find(row => row.s.includes('$'))?.size);
  assert(new Set(sizes.filter(Boolean)).size >= 2, `Cost reveal sizes: ${sizes}`);
  assert.equal(scene.frame(0).data().length, 1080 * 1920 * 4);
});

test('captions and artwork remain inside the safe area at every chapter boundary', () => {
  const scene = createScene(makeData(), art());
  for (const number of [0, 35, 42, 70, 110, 141, 160, 200, 252, 300, 351, 400, 449]) {
    const { rows, sprites } = inspect(scene, number);
    for (const item of [...rows, ...sprites]) {
      if (item.s) assert.match(item.font, /^Galmuri11/);
      assert(item.x >= 48 && item.r <= 1032 && item.top >= 80 && item.b <= 1750, `Frame ${number}: ${JSON.stringify(item)}`);
    }
  }
});

test('captions and artwork never overlap across the full animation', () => {
  const scene = createScene(makeData(), art());
  for (let number = 0; number < 450; number++) {
    const { rows, sprites } = inspect(scene, number);
    const items = [...rows, ...sprites];
    for (const [index, left] of items.entries()) {
      assert(left.x >= 48 && left.r <= 1032 && left.top >= 80 && left.b <= 1750,
        `Frame ${number}: ${JSON.stringify(left)}`);
      for (const right of items.slice(index + 1)) {
        const separate = left.r <= right.x || right.r <= left.x || left.b <= right.top || right.b <= left.top;
        assert(separate, `Frame ${number}: ${JSON.stringify([left, right])}`);
      }
    }
  }
});

test('the final card asks for a top tool and shows the exact install command once', () => {
  for (const hide_cost of [false, true]) {
    const { rows, copy } = inspect(createScene(makeData({ hide_cost }), art()), 449);
    const command = rows.filter(row => row.s === 'npx toktrack@latest recap');
    const question = rows.find(row => row.s === "What's your #1?");
    assert.equal(command.length, 1);
    assert(question);
    assert(question.b + 20 < command[0].top, `CTA spacing: ${JSON.stringify([question, command[0]])}`);
    assert.equal((copy.match(/npx toktrack@latest recap/g) || []).length, 1);
  }
});

test('hidden cost removes prices and their animation from every frame without empty sections', () => {
  for (const cost_coverage of ['unknown', 'unavailable']) {
    const scene = createScene(makeData({
      hide_cost: true,
      cost_usd: 103_148,
      cost_coverage,
      model: cost_coverage === 'unavailable' ? null : 'claude-opus-4-5',
    }), art());
    for (let number = 0; number < 450; number++) {
      const { rows, sprites } = inspect(scene, number);
      assert(!rows.some(row => /cost|\$|~\$|unavailable/i.test(row.s)), `Frame ${number}: ${rows.map(row => row.s).join(' ')}`);
      const items = [...rows, ...sprites];
      for (const [index, left] of items.entries()) {
        assert(left.x >= 48 && left.r <= 1032 && left.top >= 80 && left.b <= 1750,
          `Frame ${number}: ${JSON.stringify(left)}`);
        for (const right of items.slice(index + 1)) {
          const separate = left.r <= right.x || right.r <= left.x || left.b <= right.top || right.b <= left.top;
          assert(separate, `Frame ${number}: ${JSON.stringify([left, right])}`);
        }
      }
    }
    const total = inspect(scene, 110).copy;
    assert.match(total, /Active days/);
    assert.match(total, /2 \/ 347/);
    const recap = inspect(scene, 449).rows;
    assert(recap.some(row => row.s === 'Longest streak'));
    assert(recap.some(row => row.s === 'Active days'));
    assert(recap.some(row => row.s === "What's your #1?"));
  }
});

test('a 54-week calendar fits the activity and recap grids', () => {
  const scene = createScene(makeData({
    year: 2012,
    end: '2012-12-31',
    days: [{ date: '2012-01-01', tokens: 1 }, { date: '2012-12-31', tokens: 1 }],
    tools: [{ id: 'codex', tokens: 2 }],
  }), art());
  for (const number of [340, 449]) {
    const { rows } = inspect(scene, number);
    for (const row of rows) {
      assert(row.x >= 48 && row.r <= 1032 && row.top >= 80 && row.b <= 1750,
        `Frame ${number}: ${JSON.stringify(row)}`);
    }
  }
});
