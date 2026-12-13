// Fetch a game's files, hand them to the engine, collect input, drive frames.
// Everything about the game itself happens in Rust (crates/se-web).
//
//   ?game=game3        which game (default: the first)
//   ?render=ghost      which render module (default: the first)
//   ?frames=30         run exactly that many frames and stop, as `shinra shot -n`
import init, { Player, step_deck } from './pkg/se_web.js';

const $ = id => document.getElementById(id);
const query = new URLSearchParams(location.search);

// Raw input only: what it means (steps, strokes, pad layout) is se-play's, in
// the wasm, the same as in the terminal.

// Key bits, as se-vm's input.rs lays them out.
const letter = c => 1 << (c.charCodeAt(0) - 97);
const KEYS = { ' ': 1 << 26, Enter: 1 << 27, ArrowLeft: 1 << 28, ArrowRight: 1 << 29, ArrowUp: 1 << 30, ArrowDown: 1 << 31 };

// `held` is down now; `tapped` remembers a press shorter than a frame.
let held = 0, tapped = 0;
const bitOf = e => KEYS[e.key] ?? (/^[a-z]$/i.test(e.key) ? letter(e.key.toLowerCase()) : 0);
addEventListener('keydown', e => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  const b = bitOf(e);
  if (b) { held |= b; tapped |= b; e.preventDefault(); }
});
addEventListener('keyup', e => { held &= ~bitOf(e); });
// A key let go while the page is not looking sends no keyup.
addEventListener('blur', () => { held = 0; });

// The row of buttons under the game: the same key bits, for a finger.
const PAD = [['←', KEYS.ArrowLeft], ['↑', KEYS.ArrowUp], ['↓', KEYS.ArrowDown], ['→', KEYS.ArrowRight],
  ['space', KEYS[' ']], ['enter', KEYS.Enter], ...['a', 'd', 'w', 'm', 'g'].map(c => [c, letter(c)])];
for (const [label, bit] of PAD) {
  const b = document.createElement('button');
  b.textContent = label;
  b.onpointerdown = e => { b.setPointerCapture(e.pointerId); b.classList.add('on'); held |= bit; tapped |= bit; };
  b.onpointerup = b.onpointercancel = () => { b.classList.remove('on'); held &= ~bit; };
  $('pad').append(b);
}

const canvas = $('screen');
const finger = { id: null, x: 0, y: 0, down: false, tapped: false };
let trail = [];
// Positions not yet given to the player, which takes them between frames only.
let path = [];

function touched(e) {
  const r = canvas.getBoundingClientRect();
  // Every position between two events too: a sharp corner can fall there.
  for (const p of e.getCoalescedEvents?.().length ? e.getCoalescedEvents() : [e]) {
    finger.x = (p.clientX - r.left) / r.width;
    finger.y = (p.clientY - r.top) / r.height;
    path.push(finger.x, finger.y);
    trail.push({ x: p.clientX, y: p.clientY, t: performance.now() });
  }
}
addEventListener('pointerdown', e => {
  wake();
  // A miss between two buttons is not a tap on the game.
  if (finger.id !== null || e.target.closest('button, #pad')) return;
  finger.id = e.pointerId;
  finger.down = finger.tapped = true;
  trail = [];
  touched(e);
});
addEventListener('pointermove', e => { if (e.pointerId === finger.id) touched(e); });
const lift = e => { if (e.pointerId === finger.id) { finger.id = null; finger.down = false; } };
addEventListener('pointerup', lift);
addEventListener('pointercancel', lift);
addEventListener('contextmenu', e => e.preventDefault());

// The stroke, shown as it is drawn and gone a moment later.
function drawTrail(now) {
  const c = $('trail'), g = c.getContext('2d');
  const w = c.clientWidth * devicePixelRatio, h = c.clientHeight * devicePixelRatio;
  if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
  g.clearRect(0, 0, w, h);
  trail = trail.filter(p => now - p.t < 250);
  g.lineCap = 'round';
  g.lineWidth = 6 * devicePixelRatio;
  for (let i = 1; i < trail.length; i++) {
    g.strokeStyle = `rgba(255,255,255,${1 - (now - trail[i].t) / 250})`;
    g.beginPath();
    g.moveTo(trail[i - 1].x * devicePixelRatio, trail[i - 1].y * devicePixelRatio);
    g.lineTo(trail[i].x * devicePixelRatio, trail[i].y * devicePixelRatio);
    g.stroke();
  }
}

// A browser stays silent until the player has touched the page.
let audio = null;
function wake() {
  audio ??= new AudioContext();
  audio.resume();
}
async function play_sound([bytes, gain]) {
  se.sounds++;
  if (!audio) return;
  const source = audio.createBufferSource(), volume = audio.createGain();
  source.buffer = await audio.decodeAudioData(bytes.slice().buffer);
  volume.gain.value = gain;
  source.connect(volume).connect(audio.destination);
  source.start();
}

function gamepad() {
  const p = navigator.getGamepads?.().find(p => p?.mapping === 'standard');
  if (!p) return [0, []];
  return [p.buttons.reduce((m, b, i) => (b.pressed && i < 32 ? m | 1 << i : m), 0), Float32Array.from(p.axes.slice(0, 4))];
}

// What an automated check reads.
const se = window.se = { ready: false, error: null, sounds: 0 };

// Each file is fetched once per page; the preloader and the player share it.
// `no-cache` revalidates, so a reload picks up a new deployment.
const files = new Map();
function bytes(path) {
  let f = files.get(path);
  if (!f) {
    f = fetch(path, { cache: 'no-cache' }).then(async r => {
      if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
      return new Uint8Array(await r.arrayBuffer());
    });
    f.catch(() => files.delete(path));
    files.set(path, f);
  }
  return f;
}

const renderOf = game => game.render.find(r => r === query.get('render')) ?? game.render[0];

// Every file `start` reads for a game.
const filesOf = game => ['contract.wasm', 'contract.wgsl', `game/${game.game[0]}.wasm`, 'process/process.wasm',
  `render/${renderOf(game)}.wasm`, ...game.assets.map(a => `asset/${a}.wasm`)].map(f => `games/${game.name}/${f}`);

// One file at a time, so the game being played keeps the bandwidth it needs.
// A failure here is left for `start` to report if that game is opened.
async function preload(games) {
  for (const path of games.flatMap(filesOf)) await bytes(path).catch(() => {});
}

let games = [], at = 0;
// `turn` goes up on every switch; a running game stops when it is not its own.
let turn = 0, running = Promise.resolve();
// The engine's own wasm, loading while the first game's files do.
let engine;

async function start(mine) {
  const game = games[at];
  $('name').textContent = game.name;
  $('status').textContent = 'loading…';
  await Promise.all([engine, ...filesOf(game).map(bytes)]);
  const neighbours = [1, -1].map(d => games[step_deck(games.length, at, d)]).filter(g => g !== game);
  if (mine !== turn) return;
  const dir = `games/${game.name}/`;
  const player = new Player(await bytes(dir + 'contract.wasm'));
  try {
    await play(mine, game, player, neighbours);
  } finally {
    if (se.player === player) se.player = null;
    player.free();
  }
}

async function play(mine, game, player, neighbours) {
  const dir = `games/${game.name}/`;
  const render = renderOf(game);
  player.load('game', game.game[0], await bytes(`${dir}game/${game.game[0]}.wasm`));
  player.load('process', 'process', await bytes(dir + 'process/process.wasm'));
  player.load('render', render, await bytes(`${dir}render/${render}.wasm`));
  await player.start(canvas, new TextDecoder().decode(await bytes(dir + 'contract.wgsl')));
  for (const [id, name] of game.assets.entries()) {
    player.asset(id, name, await bytes(`${dir}asset/${name}.wasm`));
  }
  se.player = player;
  se.backend = player.backend();
  const status = extra => {
    $('status').textContent = `wgpu backend: ${se.backend}\nrender: ${render}  gpu errors: ${player.gpu_errors()}\n${extra}`;
  };

  if (query.has('frames')) {
    player.run_frames(Number(query.get('frames')));
    se.pixels = await player.pixels();
    status(`stopped after ${player.frames()} frames`);
    se.ready = true;
    return;
  }

  let last = performance.now(), shown = 0, cpu = 0, total = 0, since = last;
  status('running');
  while (mine === turn) {
    const now = await new Promise(requestAnimationFrame);
    if (mine !== turn) break;
    const dt = Math.max(0, now - last) / 1000;
    last = now;
    const t0 = performance.now();
    // A tap shorter than a frame is still down for this one.
    const down = finger.down || finger.tapped;
    const [buttons, axes] = gamepad();
    for (let i = 0; i < path.length; i += 2) player.touch(path[i], path[i + 1]);
    path = [];
    player.frame(dt, held | tapped, finger.x, finger.y, down, buttons, new Float32Array(axes));
    finger.tapped = false;
    tapped = 0;
    for (const sound of player.take_sounds()) play_sound(sound).catch(e => console.warn(e));
    drawTrail(now);
    const t1 = performance.now();
    await player.done();
    cpu += t1 - t0;
    total += performance.now() - t0;
    shown++;
    if (now - since >= 1000) {
      se.stats = { fps: shown * 1000 / (now - since), cpuMs: cpu / shown, frameMs: total / shown,
        frames: player.frames(), gpuErrors: player.gpu_errors() };
      status(`${se.stats.fps.toFixed(1)} fps  cpu ${se.stats.cpuMs.toFixed(1)} ms  with gpu ${se.stats.frameMs.toFixed(1)} ms  step ${se.stats.frames}`);
      shown = cpu = total = 0;
      since = now;
    }
    if (!se.ready) {
      se.ready = true;
      // This game is on screen: fetch the ones a swipe would open.
      preload(neighbours).then(() => { if (mine === turn) se.preloaded = neighbours.map(g => g.name); });
    }
  }
}

// Stop the running game, then start the current one: one at a time, so two
// games never hold the canvas together.
function open() {
  const mine = ++turn;
  Object.assign(se, { ready: false, error: null, stats: null, preloaded: null });
  held = tapped = 0;
  trail = [];
  path = [];
  running = running.then(() => (mine === turn ? start(mine) : undefined)).catch(fail);
}

// The "swipe": a different game is a different contract, so a new Player.
async function go(d) {
  await engine;
  at = step_deck(games.length, at, d);
  history.pushState(null, '', '?game=' + games[at].name);
  open();
}

const pick = () => {
  const name = new URLSearchParams(location.search).get('game');
  at = Math.max(0, games.findIndex(g => g.name === name));
  open();
};

async function main() {
  games = JSON.parse(new TextDecoder().decode(await bytes('games/index.json')));
  $('prev').onclick = () => go(-1);
  $('next').onclick = () => go(1);
  addEventListener('popstate', pick);
  if (!navigator.gpu) throw new Error('this browser has no WebGPU');
  engine = init();
  pick();
}

function fail(e) {
  se.error = String(e?.message ?? e);
  console.error(se.error);
  $('status').innerHTML = '';
  const s = document.createElement('span');
  s.className = 'err';
  s.textContent = se.error;
  $('status').append(s);
}

main().catch(fail);
