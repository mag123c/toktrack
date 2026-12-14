const { derive, formatTokens, formatCost, formatModel } = require('./metrics.cjs');

const W = 1080;
const H = 1920;
const SHOT_TIMES = [1.4, 4.7, 253 / 30, 352 / 30];
const MONTHS = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ');
const PALETTE = {
  fg: '#f4f6f6', sub: '#b1bbc1', muted: '#8b939a', line: '#40484b',
  bg: '#050809', cyan: '#39f2f1', green: '#10d548', yellow: '#ffdb77',
  dim: '#192224', gold: '#ffda68', violet: '#e595ff',
};
const HEAT = ['#34393d', '#005f00', '#008700', '#00af00', '#0ed909'];
const CROWN = [
  '......Y......', 'Y....YYY....Y', 'YY...YYY...YY', 'YYY.YYYYY.YYY',
  'YYYYYYYYYYYYY', 'YGYGYYRYYGYGY', 'GGGGGGGGGGGGG', '.............',
  'GYYYYYYYYYYYG',
];
const clamp = value => Math.max(0, Math.min(1, value));
const smooth = value => clamp(value) ** 2 * (3 - 2 * clamp(value));
const ease = value => 1 - (1 - clamp(value)) ** 3;
const round = Math.round;
const share = (tokens, total) => {
  const percent = tokens / total * 100;
  return percent > 0 && percent < 0.1 ? '<0.1%' : `${percent.toFixed(1)}%`;
};

function createScene(data, art) {
  const { createCanvas } = require('./runtime.cjs').canvas();
  const canvas = createCanvas(W, H);
  const g = canvas.getContext('2d');
  const stats = derive(data);
  const hideCost = data.hide_cost === true;
  const costAvailable = data.cost_usd != null && data.cost_coverage !== 'unavailable';
  const cost = costAvailable ? formatCost(data.cost_usd) : 'Unavailable';
  const coverage = costAvailable ? data.cost_coverage : 'unavailable';
  const costLabel = coverage === 'partial' ? 'Est. API cost (partial)'
    : coverage === 'unavailable' ? 'API cost' : 'Est. API cost (priced usage)';
  const recapCostLabel = coverage === 'unknown' ? 'Est. cost (priced usage)' : costLabel;
  const model = formatModel(data.model);
  const total = formatTokens(stats.total);
  const levels = stats.calendar.map(day => day.tokens).filter(value => value > 0).sort((a, b) => a - b);
  const cuts = [0.25, 0.5, 0.75].map(part => levels[Math.max(0, Math.ceil(levels.length * part) - 1)]);
  const command = 'npx toktrack recap';
  let words = [];
  let sprites = [];

  function box(x, y, width, height, color) {
    g.fillStyle = color;
    g.fillRect(round(x), round(y), round(width), round(height));
  }

  function group(alpha, draw) {
    if (alpha <= 0) return;
    g.save();
    g.globalAlpha *= clamp(alpha);
    draw();
    g.restore();
  }

  function prepared(value, size, bold, maxWidth, scaleBasis = value) {
    const font = bold ? 'Galmuri11-Bold' : 'Galmuri11';
    g.font = `${size}px ${font}`;
    g.textBaseline = 'alphabetic';
    const measure = g.measureText(value);
    const scale = Math.min(1, maxWidth / Math.max(1, g.measureText(scaleBasis).width));
    return { font, measure, scale, width: measure.width * scale };
  }

  function text(value, x, y, size, color = PALETTE.fg, align = 'left', bold = false, maxWidth = 940, role = 'evidence', scaleBasis = value) {
    const content = String(value);
    if (!content) return 0;
    g.save();
    const { font, measure, scale, width } = prepared(content, size, bold, maxWidth, scaleBasis);
    const left = round(x - (align === 'right' ? width : align === 'center' ? width / 2 : 0));
    const baseline = round(y + (measure.actualBoundingBoxAscent - measure.actualBoundingBoxDescent) / 2);
    words.push({
      s: content, font, role, size,
      x: left - measure.actualBoundingBoxLeft * scale,
      r: left + measure.actualBoundingBoxRight * scale,
      top: baseline - measure.actualBoundingBoxAscent,
      b: baseline + measure.actualBoundingBoxDescent,
    });
    g.translate(left, baseline);
    g.scale(scale, 1);
    g.fillStyle = color;
    g.fillText(content, 0, 0);
    g.restore();
    return width;
  }

  const center = (value, y, size, color = PALETTE.fg, bold = true, maxWidth = 940, role = 'evidence') =>
    text(value, W / 2, y, size, color, 'center', bold, maxWidth, role);

  function icon(id, pose, x, y, size) {
    const variants = art[id] || art.default;
    const image = variants && (variants[pose] || variants[0] || art.default?.[0]);
    if (!image) return;
    const left = round(x - size / 2);
    const top = round(y - size / 2);
    sprites.push({ type: 'icon', id, pose, x: left, r: left + size, top, b: top + size });
    g.imageSmoothingEnabled = true;
    g.imageSmoothingQuality = 'high';
    g.drawImage(image, left, top, size, size);
  }

  function star(x, y, size, color, beat) {
    const radius = round(size * (0.9 + 0.18 * Math.cos(beat)));
    for (const [a, b] of [[1, 6], [2, 3], [3, 2], [6, 1]]) {
      box(x - a * radius, y - b * radius, 2 * a * radius, 2 * b * radius, color);
    }
  }

  function crown(x, y, size) {
    const colors = { Y: PALETTE.gold, G: '#ee9b37', R: '#ff6b38' };
    const left = x - 6.5 * size;
    const top = y - 4.5 * size;
    sprites.push({ type: 'crown', x: left, r: left + 13 * size, top, b: top + 9 * size });
    for (const [row, cells] of CROWN.entries()) {
      for (const [column, pixel] of [...cells].entries()) {
        if (pixel !== '.') box(x + size * (column - 6) - size / 2, y + size * (row - 4), size, size, colors[pixel]);
      }
    }
  }

  function opening(time) {
    const visible = Math.min(command.length, Math.floor(time / 1.05 * (command.length + 1)));
    text(`# My ${data.year} AI coding recap`, 122, 790, 48, PALETTE.sub, 'left', false, 836, 'intro');
    text(hideCost ? '>' : '$', 122, 938, 82, PALETTE.green, 'left', true, 80, 'prompt');
    const width = text(command.slice(0, visible), 235, 938, 82, PALETTE.fg, 'left', true, 735, 'prompt', command);
    if (time < 1.12) box(239 + width, 892, 36, 88, PALETTE.cyan);
    if (time >= 1.12) box(122, 1050, 33, 64, PALETTE.cyan);
  }

  function header(chapter) {
    text('toktrack', 69, 159, 60, PALETTE.fg, 'left', true, 366, 'header');
    const last = new Date(`${data.end}T00:00:00Z`);
    const period = `Jan 1 – ${MONTHS[last.getUTCMonth()]} ${last.getUTCDate()}, ${data.year}`;
    text(period, 1010, 162, 40, PALETTE.sub, 'right', false, 575, 'header');
    for (const [index, tab] of ['Total', 'Tools', 'Activity', 'Recap'].entries()) {
      const active = index === chapter;
      text(active ? `[${tab}]` : tab, [165, 417, 683, 923][index], 282, 42,
        active ? PALETTE.cyan : PALETTE.muted, 'center', active, [190, 204, 242, 187][index], 'nav');
    }
    box(69, 344, 942, 2, PALETTE.line);
  }

  function title(chapter) {
    const rankingCount = Math.min(3, stats.tools.length);
    const titles = [
      `My ${data.year} token usage`,
      rankingCount === 1 ? 'My top AI tool' : `My top ${rankingCount} AI tools`,
      stats.dayCount >= 30 && stats.active / stats.dayCount >= 0.9 ? 'I used AI coding tools' : 'My AI coding activity',
      'My year in AI coding',
    ];
    if (chapter === 2 && titles[2] === 'I used AI coding tools') {
      center(titles[2], 464, 72, PALETTE.fg, true, 942, 'headline');
      center('almost every day.', 572, 72, PALETTE.fg, true, 942, 'headline');
    } else {
      center(titles[chapter], chapter === 1 ? 455 : 473, 74, PALETTE.fg, true, 944, 'headline');
    }
  }

  function figure(value, y, size, elapsed, maxWidth = 926) {
    group(0.25 + 0.75 * ease((elapsed - 0.32) / 0.21), () => center(value, y, size, PALETTE.cyan, true, maxWidth, 'metric'));
  }

  function heatmap(y, revealed, fromWeek, toWeek, step, small) {
    const first = 155;
    const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
    for (const row of small ? [0, 3, 6] : [0, 1, 2, 3, 4, 5, 6]) {
      text(weekdays[row], first - 16, y + step * (row + 0.5), small ? 24 : 26, PALETTE.sub, 'right', false, 65);
    }
    for (const [index, day] of stats.calendar.entries()) {
      if (day.week < fromWeek || day.week >= toWeek) continue;
      const x = first + (day.week - fromWeek) * step;
      const intensity = day.tokens ? 1 + cuts.filter(cut => day.tokens > cut).length : 0;
      const color = index >= revealed ? PALETTE.dim : HEAT[intensity];
      box(x, y + day.weekday * step, step - 1, step - 1, color);
      if (day.date.endsWith('-01') && (!small || day.month % 2 === 0)) {
        text(MONTHS[day.month], Math.min(x, 943), y + 7 * step + 32, small ? 30 : 32,
          index < revealed ? PALETTE.sub : PALETTE.muted, 'left', false, 66);
      }
    }
  }

  function estimate(elapsed) {
    const time = elapsed - 1.38;
    if (time <= 0) return;
    if (!costAvailable) {
      group(ease(time / 0.16), () => center(cost, 1606, 70, PALETTE.sub, false, 873));
      return;
    }
    const zoom = 0.92 + 0.20 * smooth(time / 0.23) - 0.12 * smooth((time - 0.23) / 0.34);
    const size = round(138 * zoom);
    const width = prepared(cost, size, true, 873).width;
    const progress = clamp((time - 0.18) / 0.55);
    let ink = PALETTE.violet;
    if (progress > 0 && progress < 1) {
      const x = -145 + (width + 235) * progress;
      ink = g.createLinearGradient(x - 86, 0, x + 86, -48);
      ink.addColorStop(0, PALETTE.violet);
      ink.addColorStop(0.29, '#f3b4ff');
      ink.addColorStop(0.5, '#fff7ff');
      ink.addColorStop(0.71, '#f3b4ff');
      ink.addColorStop(1, PALETTE.violet);
    }
    group(ease(time / 0.16), () => center(cost, 1606, size, ink, true, 873));
    const glint = Math.sin(Math.PI * clamp((time - 0.51) / 0.29));
    if (glint > 0.03) group(glint, () => star(540 + width / 2 + 26, 1548, 3.7 * glint, '#ffd9ff', 0));
  }

  function totalChapter(elapsed) {
    figure(total, 719, 257, elapsed, 938);
    center(`${stats.total === 1 ? 'token' : 'tokens'} including cache`, 936, 54, PALETTE.yellow, false);
    const maximum = Math.max(...stats.months, 1);
    const monthCount = Number(data.end.slice(5, 7));
    group(ease((elapsed - 0.57) / 0.23), () => {
      for (let index = 0; index < monthCount; index++) {
        const progress = ease((elapsed - 0.55 - 0.05 * index) / 0.37);
        const bars = round(stats.months[index] * progress / maximum * 18);
        const x = 74 + (index + 0.5) * 942 / monthCount - 31;
        for (let row = 0; row < bars; row++) box(x, 1226 - (row + 1) * 11, 62, 9, row === bars - 1 ? '#a5f2b8' : PALETTE.green);
        text(MONTHS[index], x + 31, 1270, 30, PALETTE.sub, 'center', true, 59);
      }
    });
    group(ease((elapsed - 1.32) / 0.28), () => {
      box(69, 1355, 942, 2, PALETTE.line);
      if (hideCost) {
        center('Active days', 1452, 51, PALETTE.sub, false);
        center(`${stats.active} / ${stats.dayCount}`, 1606, 119, PALETTE.cyan);
      } else {
        center(costLabel, 1452, 51, PALETTE.sub, false);
        estimate(elapsed);
      }
    });
  }

  function winner(elapsed, tool) {
    const jump = value => value <= 0 || value >= 1 ? 0 : 4 * value * (1 - value);
    const time = elapsed - 0.325;
    const jumping = jump((time - 0.2) / 0.53) + jump((time - 1.83) / 0.55);
    const pose = time < 0.19 ? 0 : time < 0.74 ? 13 : time < 1.16 ? 1 : time < 1.6 ? 12 : time < 1.82 ? 3 : time < 2.4 ? 13 : time < 2.83 ? 1 : time < 3.14 ? 3 : 12;
    const isPet = tool.id === 'claude-code' || tool.id === 'codex';
    const size = isPet ? 288 : 256;
    const y = round(799 - 52 * jumping - 3 * Math.sin(5 * time)) + (isPet ? 0 : 10);
    group(ease(time / 0.21), () => {
      icon(tool.id, isPet ? pose : 0, 540, y, size);
      crown(540, y - size / 2 - 65, 9);
      for (const [x, cy, radius, phase] of [[298, 678, 4, 0], [763, 798, 5, 1], [285, 840, 2, 2], [728, 618, 3, 4], [819, 727, 2, 1]]) {
        star(x, cy, radius, radius === 2 ? PALETTE.fg : PALETTE.gold, time * 7 + phase);
      }
    });
    group(ease((time - 0.17) / 0.19), () => {
      const place = '1st';
      const placeWidth = prepared(place, 77, true, 177).width;
      const nameWidth = prepared(tool.name, 81, true, 653).width;
      const left = (W - placeWidth - nameWidth - 40) / 2;
      text(place, left, 992, 77, PALETTE.gold, 'left', true, 177);
      text(tool.name, left + placeWidth + 40, 992, 81, PALETTE.fg, 'left', true, 653);
      center(`${formatTokens(tool.tokens)} ${tool.tokens === 1 ? 'token' : 'tokens'}   ${share(tool.tokens, stats.total)}`, 1104, 51, PALETTE.cyan);
    });
  }

  function toolsChapter(elapsed) {
    winner(elapsed, stats.tools[0]);
    for (const [index, tool] of stats.tools.slice(1, 3).entries()) {
      const y = 1311 + index * 225;
      group(ease((elapsed - 0.83 - index * 0.32) / 0.28), () => {
        box(69, y - 111, 942, 2, PALETTE.line);
        text(index === 0 ? '2nd' : '3rd', 72, y, 48, index ? '#f0a26b' : '#cddae7', 'left', true, 124);
        icon(tool.id, 0, 274, y, index ? 95 : 114);
        text(tool.name, 365, y, 50, PALETTE.fg, 'left', true, 367);
        text(formatTokens(tool.tokens), 1008, y - 31, 48, PALETTE.fg, 'right', true, 242);
        text(share(tool.tokens, stats.total), 1008, y + 39, 40, PALETTE.sub, 'right', false, 224);
      });
    }
    group(ease((elapsed - 1.44) / 0.32), () => box(69, 1650, 942, 2, PALETTE.line));
  }

  function activityChapter(elapsed) {
    const revealed = round(smooth((elapsed - 0.58) / 1.48) * stats.dayCount);
    figure(String(stats.active), 745, 208, elapsed);
    center(`of ${stats.dayCount} ${stats.dayCount === 1 ? 'day' : 'days'}`, 898, 51, PALETTE.yellow, false);
    group(ease((elapsed - 0.53) / 0.21), () => {
      const middle = Math.ceil(stats.weeks / 2);
      heatmap(960, revealed, 0, middle, 31, false);
      if (stats.weeks > middle) heatmap(1257, revealed, middle, stats.weeks, 31, false);
    });
    group(ease((elapsed - 1.79) / 0.24), () => {
      box(69, 1572, 942, 2, PALETTE.line);
      text('Longest streak', 72, 1640, 51, PALETTE.sub, 'left', false, 460);
      text(`${stats.streak.length} ${stats.streak.length === 1 ? 'day' : 'days'}`, 1007, 1640, 58, PALETTE.cyan, 'right', true, 295);
      if (stats.streak.start) {
        const date = value => `${MONTHS[Number(value.slice(5, 7)) - 1]} ${Number(value.slice(8, 10))}`;
        text(stats.streak.start === stats.streak.end ? date(stats.streak.start) : `${date(stats.streak.start)} – ${date(stats.streak.end)}`,
          72, 1709, 36, PALETTE.yellow, 'left', false, 700);
      }
    });
  }

  function recapChapter(elapsed) {
    figure(total, 699, 240, elapsed, 935);
    center(`${stats.total === 1 ? 'token' : 'tokens'} including cache`, 895, 48, PALETTE.yellow, false);
    group(ease((elapsed - 0.45) / 0.23), () => heatmap(975, stats.dayCount, 0, stats.weeks, 15.8, true));
    const rows = [
      ...(!hideCost ? [[recapCostLabel, cost]] : []),
      ['Top CLI', stats.tools[0].name],
      ...(model ? [['Top model', model]] : []),
      ['Active days', `${stats.active} / ${stats.dayCount}`],
      ['Longest streak', `${stats.streak.length} ${stats.streak.length === 1 ? 'day' : 'days'}`],
    ];
    rows.forEach(([label, value], index) => {
      const y = hideCost ? 1218 + index * (267 / (rows.length - 1)) : 1218 + index * 69;
      group(ease((elapsed - 0.53 - index * 0.107) / 0.21), () => {
        text(label, 72, y, 44, PALETTE.sub, 'left', false, 480);
        text(value, 1008, y, 46, !hideCost && index === 0 && costAvailable ? PALETTE.violet : PALETTE.fg, 'right', true, 440);
      });
    });
    group(ease((elapsed - 1.29) / 0.21), () => {
      box(69, 1555, 942, 2, PALETTE.line);
      text("What's your #1?", 72, 1620, 48, PALETTE.fg, 'left', true, 936, 'cta');
      text('>', 72, 1705, 55, PALETTE.green, 'left', true, 54, 'prompt');
      const width = text('npx toktrack@latest recap', 142, 1705, 55, PALETTE.cyan, 'left', true, 830, 'cta');
      if (Math.cos(8 * (elapsed - 1.65)) > 0) {
        const left = 152 + width;
        box(left, 1679, 24, 52, PALETTE.fg);
        sprites.push({ type: 'cursor', x: left, r: left + 24, top: 1679, b: 1731 });
      }
    });
  }

  function frame(index) {
    if (!Number.isInteger(index) || index < 0 || index >= 450) throw new RangeError('Frame index must be an integer from 0 to 449');
    const time = index / 30;
    words = [];
    sprites = [];
    box(0, 0, W, H, PALETTE.bg);
    const chapter = SHOT_TIMES.filter(start => time >= start).length - 1;
    if (chapter < 0) {
      opening(time);
    } else {
      const elapsed = time - SHOT_TIMES[chapter];
      header(chapter);
      title(chapter);
      if (elapsed >= 0.32) [totalChapter, toolsChapter, activityChapter, recapChapter][chapter](elapsed);
    }
    return canvas;
  }

  return { frame, content: () => words, artwork: () => sprites, shotTimes: SHOT_TIMES };
}

module.exports = { createScene };
