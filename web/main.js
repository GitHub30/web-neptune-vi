// Galatea host: a thin WebGPU + input + HUD layer around the Rust/WASM simulation core.
import { terrainShader, instanceShader, skyShader, shadowShader } from './shaders.js';

const DEFAULT_SEED = 0x6a1a7ea6;
const SHADOW_RES = 2048;
const SAMPLES = 4;
const DEPTH = 'depth32float';
const INST_BYTES = 80;

// input slots / hud slots: keep in sync with game.rs
const IN = { MX: 0, MY: 1, LOOK_X: 2, LOOK_Y: 3, JUMP: 4, SPRINT: 5, INTERACT: 6, UPGRADE: 7, RECALL: 8, ASPECT: 9, ZOOM: 10, LIGHT: 11 };
const HUD = { MODE: 0, O2: 1, FUEL: 2, SPEED: 3, CREDITS: 4, CRYSTALS: 5, UPGRADE: 6, PROMPT: 7, OBJ_DIST: 8, OBJ_BEAR: 9, YAW: 10, TOD: 11,
  MSG: 12, MSG_SEQ: 13, MSG_PARAM: 14, X: 15, Z: 16, BODY_YAW: 17, RELAYS: 18, SOUND: 19, READY: 20, TOTAL: 21, COST: 22, ALT: 23,
  NSITES: 24, OBJ_X: 25, OBJ_Z: 26, RPM: 27, FADE: 28, SITES: 32 };

const params = new URLSearchParams(location.search);
const $ = (id) => document.getElementById(id);

// ---------------------------------------------------------------- i18n
const STR = {
  ja: {
    subtitle: 'NEPTUNE VI — 海王星第6衛星',
    lead: '海王星が空の四分の一を覆う小さな氷の月。ローバーを駆って中継塔を再起動し、結晶を集め、前哨基地をつないでいこう。',
    loading: '読み込み中…', start: 'クリックして開始', resume: 'クリックして再開', startTouch: 'タップして開始', resumeTouch: 'タップして再開', lockFailed: 'マウスをロックできませんでした。もう一度クリックしてください。', reset: '最初からやり直す',
    resetConfirm: 'セーブデータを消して最初から始めますか？',
    credit: 'Rust → WebAssembly + WebGPU',
    terrain: (a, b) => `地形を生成中… ${a}/${b}`,
    ready: '準備完了',
    noGpu: 'このブラウザでは WebGPU が利用できません。最新の Chrome / Edge / Safari / Firefox でお試しください。',
    noAdapter: 'WebGPU アダプターを取得できませんでした。GPU ドライバーまたはブラウザ設定をご確認ください。',
    lost: 'GPU デバイスが失われました。ページを再読み込みしてください。',
    failed: '起動に失敗しました: ',
    o2: 'O₂', fuel: 'JET', foot: '徒歩', rover: 'ローバー',
    objective: (d) => `中継塔を再起動 — ${d}`, noObjective: '近くに未起動の中継塔はありません',
    prompts: { 1: 'ローバーに乗る', 2: (cost) => `端末: 結晶を売却・補給` + (cost ? `　<kbd>F</kbd>強化 (¢${cost})` : ''), 3: '中継塔を起動する', 4: '降りる' },
    msg: {
      1: (n) => `結晶を回収（所持 ${n}）`, 2: (n) => `中継塔オンライン +¢${n}`, 3: (n) => `結晶を売却 +¢${n}`,
      4: (n) => `装備を強化 Lv.${n}（速度・O₂・ジェット）`, 5: (n) => `クレジット不足（¢${n} 必要）`, 6: () => '酸素残量わずか — ローバーか基地へ',
      7: () => '救助されました。結晶の半分を失いました', 8: () => 'ローバーを呼び寄せました', 9: (n) => `ローバー再呼び出しまで ${n} 秒`,
      10: () => '探査許可区域の端です', 11: () => '酸素とジェット燃料を補給しました', 12: () => 'これ以上強化できません',
    },
    keys: [['W A S D', '移動 / アクセル・ハンドル'], ['マウス', '視点　ホイール: ズーム'], ['Space', 'ジャンプ・長押しでジェット / ブレーキ'],
      ['Shift', 'ダッシュ / ブースト'], ['E', '乗る・降りる・使う'], ['F', '端末で強化を購入'], ['R', '自分のローバーを呼ぶ'], ['L', 'ライト切替'], ['Esc', '一時停止']],
    day: '昼', night: '夜',
  },
  en: {
    subtitle: 'NEPTUNE VI — THE SIXTH MOON',
    lead: 'A small icy moon where Neptune fills a quarter of the sky. Drive your rover, bring relay towers back online, gather crystals and link the outposts.',
    loading: 'Loading…', start: 'Click to start', resume: 'Click to resume', startTouch: 'Tap to start', resumeTouch: 'Tap to resume', lockFailed: 'Could not capture the mouse. Click again.', reset: 'Start over',
    resetConfirm: 'Erase your save and start over?',
    credit: 'Rust → WebAssembly + WebGPU',
    terrain: (a, b) => `Generating terrain… ${a}/${b}`,
    ready: 'Ready',
    noGpu: 'WebGPU is not available in this browser. Try a current Chrome, Edge, Safari or Firefox.',
    noAdapter: 'No WebGPU adapter was found. Check your GPU driver or browser settings.',
    lost: 'The GPU device was lost. Please reload the page.',
    failed: 'Failed to start: ',
    o2: 'O₂', fuel: 'JET', foot: 'ON FOOT', rover: 'ROVER',
    objective: (d) => `Restart the relay — ${d}`, noObjective: 'No offline relay nearby',
    prompts: { 1: 'Board rover', 2: (cost) => `Terminal: sell crystals, resupply` + (cost ? `  <kbd>F</kbd>Upgrade (¢${cost})` : ''), 3: 'Activate relay', 4: 'Exit' },
    msg: {
      1: (n) => `Crystal collected (${n} carried)`, 2: (n) => `Relay online +¢${n}`, 3: (n) => `Crystals sold +¢${n}`,
      4: (n) => `Gear upgraded to Lv.${n} (speed, O₂, jet)`, 5: (n) => `Not enough credits (¢${n} needed)`, 6: () => 'Oxygen low — reach a rover or an outpost',
      7: () => 'You were rescued and lost half your crystals', 8: () => 'Rover recalled', 9: (n) => `Rover recall ready in ${n}s`,
      10: () => 'Edge of the survey zone', 11: () => 'Oxygen and jet fuel resupplied', 12: () => 'Fully upgraded',
    },
    keys: [['W A S D', 'Move / throttle and steer'], ['Mouse', 'Look — wheel zooms'], ['Space', 'Jump, hold for jetpack / brake'],
      ['Shift', 'Sprint / boost'], ['E', 'Board, exit, use'], ['F', 'Buy upgrade at a terminal'], ['R', 'Recall your rover'], ['L', 'Toggle lights'], ['Esc', 'Pause']],
    day: 'DAY', night: 'NIGHT',
  },
};
const lang = (params.get('lang') || navigator.language || 'en').toLowerCase().startsWith('ja') ? 'ja' : 'en';
const T = STR[lang];
document.documentElement.lang = lang;
for (const el of document.querySelectorAll('[data-t]')) {
  const v = T[el.dataset.t];
  if (typeof v === 'string') el.textContent = v;
}
{
  const table = $('keys');
  for (const [k, d] of T.keys) {
    const tr = table.insertRow();
    const kbd = document.createElement('kbd');
    kbd.textContent = k;
    tr.insertCell().append(kbd);
    tr.insertCell().textContent = d;
  }
}

function fail(message) {
  const s = $('status');
  s.textContent = message;
  s.classList.add('error');
  $('progress').hidden = true;
  $('start').hidden = true;
  $('overlay').hidden = false;
}

// ---------------------------------------------------------------- seed + save
function parseSeed() {
  const raw = params.get('seed');
  if (raw === null || !/^\d{1,10}$/.test(raw)) return DEFAULT_SEED;
  const n = Number(raw);
  return n <= 0xffffffff ? n >>> 0 : DEFAULT_SEED;
}
const seed = parseSeed();
const SAVE_KEY = `galatea-save-v2-${seed}`;

function storageGet(key) {
  try { return localStorage.getItem(key); } catch { return null; }
}
function storageSet(key, value) {
  try { localStorage.setItem(key, value); } catch { /* private mode / quota: progress simply is not kept */ }
}
function storageRemove(key) {
  try { localStorage.removeItem(key); } catch { /* ignore */ }
}

// ---------------------------------------------------------------- boot
async function loadWasm() {
  const url = new URL('./galatea.wasm', import.meta.url);
  const res = await fetch(url);
  if (!res.ok) throw new Error(`galatea.wasm: HTTP ${res.status}`);
  const { instance } = await WebAssembly.instantiate(await res.arrayBuffer(), {});
  return instance.exports;
}

async function main() {
  if (!navigator.gpu) return fail(T.noGpu);
  const [wasm, adapter] = await Promise.all([
    loadWasm(),
    navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }),
  ]);
  if (!adapter) return fail(T.noAdapter);
  const device = await adapter.requestDevice();
  let alive = true;
  device.lost.then((info) => {
    // This code never calls device.destroy(), so any loss (whatever reason is reported) is fatal.
    alive = false;
    try { if (started) writeSave(); } catch { /* best effort */ }
    console.error('WebGPU device lost:', info.reason, info.message);
    fail(T.lost);
  });
  let gpuErrors = 0;
  device.addEventListener('uncapturederror', (e) => {
    if (gpuErrors++ < 5) console.error('WebGPU:', e.error?.message ?? e.error);
  });

  wasm.init(seed);
  // Views must be rebuilt whenever linear memory grows, so never cache them across calls.
  const mem = () => wasm.memory.buffer;
  const f32 = (ptr, len) => new Float32Array(mem(), ptr, len);
  const u32 = (ptr, len) => new Uint32Array(mem(), ptr, len);

  // ---- save / load
  function loadSave() {
    const b64 = storageGet(SAVE_KEY);
    if (!b64) return false;
    try {
      const bin = atob(b64);
      if (bin.length % 4 !== 0 || bin.length > 1 << 20) return false;
      const words = bin.length / 4;
      const ptr = wasm.save_alloc(words);
      if (!ptr) return false;
      const dst = new Uint8Array(mem(), ptr, bin.length);
      for (let i = 0; i < bin.length; i++) dst[i] = bin.charCodeAt(i);
      return wasm.save_load(words) === 1;
    } catch {
      return false;
    }
  }
  function writeSave() {
    const words = wasm.save_write();
    const bytes = new Uint8Array(mem(), wasm.save_ptr(), words * 4);
    let bin = '';
    for (let i = 0; i < bytes.length; i += 0x2000) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x2000));
    storageSet(SAVE_KEY, btoa(bin));
  }
  loadSave();

  // ---- canvas
  const canvas = $('view');
  const ctx = canvas.getContext('webgpu');
  const format = navigator.gpu.getPreferredCanvasFormat();
  ctx.configure({ device, format, alphaMode: 'opaque' });

  // ---- static buffers
  const makeBuffer = (size, usage, label) => device.createBuffer({ size: Math.max(4, (size + 3) & ~3), usage: usage | GPUBufferUsage.COPY_DST, label });
  const meshVB = makeBuffer(wasm.mesh_vertex_len() * 4, GPUBufferUsage.VERTEX, 'mesh vertices');
  device.queue.writeBuffer(meshVB, 0, mem(), wasm.mesh_vertex_ptr(), wasm.mesh_vertex_len() * 4);
  const meshIB = makeBuffer(wasm.mesh_index_len() * 4, GPUBufferUsage.INDEX, 'mesh indices');
  device.queue.writeBuffer(meshIB, 0, mem(), wasm.mesh_index_ptr(), wasm.mesh_index_len() * 4);
  const meshCount = wasm.mesh_count();
  const meshRanges = Array.from(u32(wasm.mesh_ranges_ptr(), meshCount * 3));

  const gridCount = wasm.grid_index_len();
  const gridIB = makeBuffer(gridCount * 4, GPUBufferUsage.INDEX, 'terrain indices');
  device.queue.writeBuffer(gridIB, 0, mem(), wasm.grid_index_ptr(), gridCount * 4);
  const chunkBytes = wasm.chunk_vertex_count() * wasm.chunk_vertex_bytes();
  const chunkVB = Array.from({ length: wasm.chunk_slots() }, (_, i) => makeBuffer(chunkBytes, GPUBufferUsage.VERTEX, `chunk ${i}`));

  const uniformLen = wasm.uniforms_len();
  const uniformBuf = makeBuffer(uniformLen * 4, GPUBufferUsage.UNIFORM, 'globals');
  let instCap = 2048;
  let instBuf = makeBuffer(instCap * INST_BYTES, GPUBufferUsage.VERTEX, 'instances');

  // ---- pipelines
  const shadowTex = device.createTexture({ size: [SHADOW_RES, SHADOW_RES], format: DEPTH, usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING });
  const shadowView = shadowTex.createView();
  const mainLayout = device.createBindGroupLayout({
    entries: [
      { binding: 0, visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT, buffer: {} },
      { binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'depth' } },
      { binding: 2, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'comparison' } },
    ],
  });
  const shadowLayout = device.createBindGroupLayout({ entries: [{ binding: 0, visibility: GPUShaderStage.VERTEX, buffer: {} }] });
  const mainBind = device.createBindGroup({
    layout: mainLayout,
    entries: [
      { binding: 0, resource: { buffer: uniformBuf } },
      { binding: 1, resource: shadowView },
      { binding: 2, resource: device.createSampler({ compare: 'less', magFilter: 'linear', minFilter: 'linear' }) },
    ],
  });
  const shadowBind = device.createBindGroup({ layout: shadowLayout, entries: [{ binding: 0, resource: { buffer: uniformBuf } }] });

  const terrainVL = [{
    arrayStride: 28,
    attributes: [
      { shaderLocation: 0, offset: 0, format: 'float32x3' },
      { shaderLocation: 1, offset: 12, format: 'float32x3' },
      { shaderLocation: 2, offset: 24, format: 'unorm8x4' },
    ],
  }];
  const meshVL = [
    { arrayStride: 24, attributes: [{ shaderLocation: 0, offset: 0, format: 'float32x3' }, { shaderLocation: 1, offset: 12, format: 'float32x3' }] },
    {
      arrayStride: INST_BYTES, stepMode: 'instance',
      attributes: [2, 3, 4, 5, 6].map((loc, i) => ({ shaderLocation: loc, offset: i * 16, format: 'float32x4' })),
    },
  ];
  // the shadow pass does not read normals or colours, so it declares only what it uses
  const shadowTerrainVL = [{ arrayStride: 28, attributes: [terrainVL[0].attributes[0]] }];
  const shadowMeshVL = [
    { arrayStride: 24, attributes: [meshVL[0].attributes[0]] },
    { arrayStride: INST_BYTES, stepMode: 'instance', attributes: meshVL[1].attributes.slice(0, 4) },
  ];

  async function compile(code, label) {
    const module = device.createShaderModule({ code, label });
    const info = await module.getCompilationInfo();
    const errors = info.messages.filter((m) => m.type === 'error');
    if (errors.length) throw new Error(`${label}: ${errors.map((m) => `${m.lineNum}:${m.linePos} ${m.message}`).join('; ')}`);
    return module;
  }
  const [terrainMod, instMod, skyMod, shadowMod] = await Promise.all([
    compile(terrainShader, 'terrain'), compile(instanceShader, 'instances'), compile(skyShader, 'sky'), compile(shadowShader, 'shadow'),
  ]);
  const mainPL = device.createPipelineLayout({ bindGroupLayouts: [mainLayout] });
  const shadowPL = device.createPipelineLayout({ bindGroupLayouts: [shadowLayout] });
  const scene = (module, buffers, label) => device.createRenderPipeline({
    label, layout: mainPL,
    vertex: { module, entryPoint: 'vs', buffers },
    fragment: { module, entryPoint: 'fs', targets: [{ format }] },
    primitive: { topology: 'triangle-list', cullMode: 'back', frontFace: 'ccw' },
    depthStencil: { format: DEPTH, depthWriteEnabled: true, depthCompare: 'less' },
    multisample: { count: SAMPLES },
  });
  const depthOnly = (entryPoint, buffers, label) => device.createRenderPipeline({
    label, layout: shadowPL,
    vertex: { module: shadowMod, entryPoint, buffers },
    primitive: { topology: 'triangle-list', cullMode: 'back', frontFace: 'ccw' },
    depthStencil: { format: DEPTH, depthWriteEnabled: true, depthCompare: 'less', depthBias: 2, depthBiasSlopeScale: 2.5 },
  });
  device.pushErrorScope('validation');
  const terrainPipe = scene(terrainMod, terrainVL, 'terrain');
  const instPipe = scene(instMod, meshVL, 'instances');
  const skyPipe = device.createRenderPipeline({
    label: 'sky', layout: mainPL,
    vertex: { module: skyMod, entryPoint: 'vs' },
    fragment: { module: skyMod, entryPoint: 'fs', targets: [{ format }] },
    primitive: { topology: 'triangle-list' },
    depthStencil: { format: DEPTH, depthWriteEnabled: false, depthCompare: 'always' },
    multisample: { count: SAMPLES },
  });
  const terrainShadowPipe = depthOnly('vsTerrain', shadowTerrainVL, 'terrain shadow');
  const instShadowPipe = depthOnly('vsInstance', shadowMeshVL, 'instance shadow');
  const setupError = await device.popErrorScope();
  if (setupError) throw new Error(setupError.message);

  // ---- render targets
  let colorTex = null, depthTex = null, colorView = null, depthView = null;
  function targetSize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const max = device.limits.maxTextureDimension2D;
    return [Math.max(1, Math.min(max, Math.round(canvas.clientWidth * dpr))), Math.max(1, Math.min(max, Math.round(canvas.clientHeight * dpr)))];
  }
  function needsResize() {
    const [w, h] = targetSize();
    return canvas.width !== w || canvas.height !== h;
  }
  function resize() {
    const [w, h] = targetSize();
    if (colorTex && canvas.width === w && canvas.height === h) return;
    canvas.width = w;
    canvas.height = h;
    colorTex?.destroy();
    depthTex?.destroy();
    colorTex = device.createTexture({ size: [w, h], format, sampleCount: SAMPLES, usage: GPUTextureUsage.RENDER_ATTACHMENT });
    depthTex = device.createTexture({ size: [w, h], format: DEPTH, sampleCount: SAMPLES, usage: GPUTextureUsage.RENDER_ATTACHMENT });
    colorView = colorTex.createView();
    depthView = depthTex.createView();
  }

  // ---------------------------------------------------------------- input
  const touchMode = matchMedia('(pointer: coarse)').matches && !params.has('desktop');
  const autoplay = params.has('autoplay');
  const keys = new Set();
  const edge = { interact: false, upgrade: false, recall: false, light: false };
  const look = { x: 0, y: 0, zoom: 0 };
  const stick = { x: 0, y: 0, jump: false, boost: false };
  let started = false;
  const locked = () => document.pointerLockElement === canvas;
  let paused = false;
  const running = () => started && !paused && !document.hidden && (locked() || touchMode || autoplay);
  const GAME_KEYS = new Set(['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Space', 'ShiftLeft', 'ShiftRight', 'KeyE', 'KeyF', 'KeyR', 'KeyL']);

  addEventListener('keydown', (e) => {
    if (!running() || e.ctrlKey || e.metaKey || e.altKey) return;
    if (GAME_KEYS.has(e.code)) e.preventDefault();
    keys.add(e.code);
    if (e.repeat) return;
    if (e.code === 'KeyE') edge.interact = true;
    if (e.code === 'KeyF') edge.upgrade = true;
    if (e.code === 'KeyR') edge.recall = true;
    if (e.code === 'KeyL') edge.light = true;
  });
  addEventListener('keyup', (e) => keys.delete(e.code));
  addEventListener('blur', () => keys.clear());
  document.addEventListener('mousemove', (e) => {
    if (!locked()) return;
    look.x += e.movementX;
    look.y += e.movementY;
  });
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    if (running()) look.zoom += Math.sign(e.deltaY);
  }, { passive: false });

  // touch: left half is a virtual stick, right half drags the camera
  if (touchMode) {
    $('touch').hidden = false;
    const knob = $('stick').firstElementChild;
    let moveId = null, lookId = null, origin = null, last = null;
    canvas.addEventListener('pointerdown', (e) => {
      if (!started) return;
      canvas.setPointerCapture(e.pointerId);
      if (e.clientX < innerWidth / 2 && moveId === null) {
        moveId = e.pointerId;
        origin = [e.clientX, e.clientY];
      } else if (lookId === null) {
        lookId = e.pointerId;
        last = [e.clientX, e.clientY];
      }
    });
    canvas.addEventListener('pointermove', (e) => {
      if (e.pointerId === moveId) {
        const dx = (e.clientX - origin[0]) / 50, dy = (e.clientY - origin[1]) / 50;
        const l = Math.max(1, Math.hypot(dx, dy));
        stick.x = dx / l;
        stick.y = -dy / l;
        knob.style.transform = `translate(${stick.x * 35}px, ${-stick.y * 35}px)`;
      } else if (e.pointerId === lookId) {
        look.x += (e.clientX - last[0]) * 2.2;
        look.y += (e.clientY - last[1]) * 2.2;
        last = [e.clientX, e.clientY];
      }
    });
    const end = (e) => {
      if (e.pointerId === moveId) {
        moveId = null;
        stick.x = stick.y = 0;
        knob.style.transform = '';
      } else if (e.pointerId === lookId) lookId = null;
    };
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointercancel', end);
    const hold = (el, on) => {
      el.addEventListener('pointerdown', (e) => { e.preventDefault(); on(true); });
      for (const t of ['pointerup', 'pointercancel', 'pointerleave']) el.addEventListener(t, () => on(false));
    };
    hold($('tJump'), (v) => (stick.jump = v));
    hold($('tBoost'), (v) => (stick.boost = v));
    const tap = (id, fn) => $(id).addEventListener('pointerdown', (e) => { e.preventDefault(); fn(); });
    tap('tUse', () => (edge.interact = true));
    tap('tUpgrade', () => (edge.upgrade = true));
    tap('tRecall', () => (edge.recall = true));
    tap('tLight', () => (edge.light = true));
    tap('tPause', () => pause());
    document.body.classList.add('touch');
    $('start').textContent = T.startTouch;
    $('keys').hidden = true;
  }

  // gamepad: left stick move, right stick look, A jump/brake, B boost, X use, Y upgrade, LB recall, RB lights
  const padPrev = [];
  function pollPad(dt) {
    const pad = (navigator.getGamepads?.() ?? []).find((p) => p && p.connected && p.mapping === 'standard');
    const out = { x: 0, y: 0, jump: false, boost: false };
    if (!pad) return out;
    const dz = (v) => (Math.abs(v) < 0.16 ? 0 : v);
    out.x = dz(pad.axes[0] ?? 0);
    out.y = -dz(pad.axes[1] ?? 0);
    look.x += dz(pad.axes[2] ?? 0) * 900 * dt;
    look.y += dz(pad.axes[3] ?? 0) * 600 * dt;
    const down = (i) => !!pad.buttons[i]?.pressed;
    const hit = (i) => { const d = down(i), was = padPrev[i]; padPrev[i] = d; return d && !was; };
    out.jump = down(0);
    out.boost = down(1) || down(7);
    if (hit(2)) edge.interact = true;
    if (hit(3)) edge.upgrade = true;
    if (hit(4)) edge.recall = true;
    if (hit(5)) edge.light = true;
    return out;
  }

  // ---------------------------------------------------------------- audio (procedural, optional)
  let audio = null;
  function initAudio() {
    if (audio) return;
    try {
      const ac = new AudioContext();
      const master = ac.createGain();
      master.gain.value = 0.25;
      master.connect(ac.destination);
      const engine = ac.createOscillator();
      engine.type = 'sawtooth';
      const engineFilter = ac.createBiquadFilter();
      engineFilter.type = 'lowpass';
      engineFilter.frequency.value = 300;
      const engineGain = ac.createGain();
      engineGain.gain.value = 0;
      engine.connect(engineFilter).connect(engineGain).connect(master);
      engine.start();
      const noiseBuf = ac.createBuffer(1, ac.sampleRate, ac.sampleRate);
      const data = noiseBuf.getChannelData(0);
      for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
      const noise = ac.createBufferSource();
      noise.buffer = noiseBuf;
      noise.loop = true;
      const jetFilter = ac.createBiquadFilter();
      jetFilter.type = 'bandpass';
      jetFilter.frequency.value = 900;
      const jetGain = ac.createGain();
      jetGain.gain.value = 0;
      noise.connect(jetFilter).connect(jetGain).connect(master);
      noise.start();
      const blip = (freqs, type = 'sine', len = 0.12) => {
        freqs.forEach((f, i) => {
          const o = ac.createOscillator(), gn = ac.createGain();
          o.type = type;
          o.frequency.value = f;
          const t0 = ac.currentTime + i * len * 0.8;
          gn.gain.setValueAtTime(0.0001, t0);
          gn.gain.exponentialRampToValueAtTime(0.5, t0 + 0.01);
          gn.gain.exponentialRampToValueAtTime(0.0001, t0 + len);
          o.connect(gn).connect(master);
          o.start(t0);
          o.stop(t0 + len + 0.02);
        });
      };
      audio = { ac, engine, engineGain, engineFilter, jetGain, blip };
    } catch {
      audio = null;
    }
  }
  function updateAudio(h, active) {
    if (!audio) return;
    const { ac, engine, engineGain, engineFilter, jetGain, blip } = audio;
    const t = ac.currentTime;
    const driving = active && h[HUD.MODE] > 0.5;
    const rpm = Math.min(1.5, h[HUD.RPM]);
    engine.frequency.setTargetAtTime(38 + rpm * 85, t, 0.08);
    engineFilter.frequency.setTargetAtTime(220 + rpm * 900, t, 0.08);
    engineGain.gain.setTargetAtTime(driving ? 0.10 + rpm * 0.16 : 0, t, 0.1);
    const s = active ? h[HUD.SOUND] | 0 : 0;
    jetGain.gain.setTargetAtTime(s & 8 ? 0.5 : 0, t, 0.05);
    if (s & 1) blip([880, 1320]);
    if (s & 2) blip([440, 660, 880, 1320], 'triangle', 0.16);
    if (s & 4) blip([70], 'sine', 0.22);
    if (s & 16) blip([660, 990], 'triangle');
    if (s & 32) blip([180, 140], 'square', 0.1);
  }

  // ---------------------------------------------------------------- HUD
  const el = Object.fromEntries(['hud', 'o2', 'fuel', 'speed', 'mode', 'crystals', 'credits', 'relays', 'strip', 'goal', 'objective', 'map', 'clock', 'prompt', 'toasts', 'fps', 'fade', 'overlay', 'start', 'status', 'progress']
    .map((id) => [id, $(id)]));
  const cache = {};
  const set = (key, node, prop, value) => {
    if (cache[key] !== value) {
      cache[key] = value;
      node[prop] = value;
    }
  };
  // compass strip: 4 px per degree, three repeats so it can wrap
  const PX_PER_DEG = 4;
  {
    const names = lang === 'ja' ? ['北', '北東', '東', '南東', '南', '南西', '西', '北西'] : ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'];
    for (let rep = -1; rep <= 1; rep++) {
      for (let d = 0; d < 360; d += 15) {
        const s = document.createElement('span');
        s.style.left = `${(d + rep * 360) * PX_PER_DEG}px`;
        if (d % 45 === 0) {
          s.textContent = names[d / 45];
          if (d % 90 === 0) s.className = 'card';
        } else s.textContent = '·';
        el.strip.append(s);
      }
    }
  }
  const fmtDist = (m) => (m >= 1000 ? `${(m / 1000).toFixed(1)} km` : `${Math.round(m)} m`);
  let lastMsgSeq = -1;
  function toast(text, warn) {
    const d = document.createElement('div');
    d.className = warn ? 'toast warn' : 'toast';
    d.textContent = text;
    el.toasts.append(d);
    while (el.toasts.childElementCount > 4) el.toasts.firstElementChild.remove();
    setTimeout(() => d.remove(), 3300);
  }

  // minimap: a terrain image refreshed a few times a second, markers drawn every frame
  const mapCtx = el.map.getContext('2d');
  const MAP_N = 64, MAP_RANGE = 420, MAP_VIEW = 330;
  const mapImg = new OffscreenCanvas(MAP_N, MAP_N);
  const mapImgCtx = mapImg.getContext('2d');
  const mapPixels = mapImgCtx.createImageData(MAP_N, MAP_N);
  const mapHeights = new Float32Array(MAP_N * MAP_N);
  let mapCenter = [0, 0], mapAge = 1e9;
  function refreshMap(x, z) {
    const step = (MAP_RANGE * 2) / MAP_N;
    for (let j = 0; j < MAP_N; j++) {
      for (let i = 0; i < MAP_N; i++) mapHeights[j * MAP_N + i] = wasm.height_at(x - MAP_RANGE + (i + 0.5) * step, z - MAP_RANGE + (j + 0.5) * step);
    }
    const px = mapPixels.data;
    for (let j = 0; j < MAP_N; j++) {
      for (let i = 0; i < MAP_N; i++) {
        const k = j * MAP_N + i;
        const hgt = mapHeights[k];
        const west = mapHeights[j * MAP_N + Math.max(0, i - 1)], north = mapHeights[Math.max(0, j - 1) * MAP_N + i];
        const shade = Math.max(0.35, Math.min(1.5, 1 + ((hgt - west) + (hgt - north)) * 0.035));
        const t = Math.max(0, Math.min(1, (hgt + 60) / 200));
        px[k * 4] = (38 + t * 120) * shade;
        px[k * 4 + 1] = (52 + t * 125) * shade;
        px[k * 4 + 2] = (84 + t * 120) * shade;
        px[k * 4 + 3] = 255;
      }
    }
    mapImgCtx.putImageData(mapPixels, 0, 0);
    mapCenter = [x, z];
  }
  function drawMap(h) {
    const S = el.map.width, half = S / 2, scale = half / MAP_VIEW;
    const x = h[HUD.X], z = h[HUD.Z];
    const c = mapCtx;
    c.save();
    c.clearRect(0, 0, S, S);
    c.beginPath();
    c.arc(half, half, half, 0, Math.PI * 2);
    c.clip();
    c.imageSmoothingEnabled = true;
    const size = MAP_RANGE * 2 * scale;
    c.drawImage(mapImg, half + (mapCenter[0] - MAP_RANGE - x) * scale, half + (mapCenter[1] - MAP_RANGE - z) * scale, size, size);
    const dot = (wx, wz, color, r, clampEdge) => {
      let dx = (wx - x) * scale, dz = (wz - z) * scale;
      const l = Math.hypot(dx, dz), lim = half - 8;
      if (l > lim) {
        if (!clampEdge) return;
        dx *= lim / l;
        dz *= lim / l;
      }
      c.fillStyle = color;
      c.beginPath();
      c.arc(half + dx, half + dz, r, 0, Math.PI * 2);
      c.fill();
    };
    const n = Math.min(24, h[HUD.NSITES] | 0);
    for (let i = 0; i < n; i++) {
      const o = HUD.SITES + i * 4;
      const kind = h[o + 2], state = h[o + 3];
      const color = kind === 1 ? '#ffffff' : kind === 2 ? (state ? '#58e6ff' : '#ff6a5a') : kind === 3 ? '#d38bff' : (state ? '#ffb347' : '#6bb6ff');
      dot(h[o], h[o + 1], color, kind === 4 ? 5 : 7, false);
    }
    if (h[HUD.OBJ_DIST] >= 0) {
      c.strokeStyle = '#58e6ff';
      c.lineWidth = 3;
      let dx = (h[HUD.OBJ_X] - x) * scale, dz = (h[HUD.OBJ_Z] - z) * scale;
      const l = Math.hypot(dx, dz), lim = half - 12;
      if (l > lim) { dx *= lim / l; dz *= lim / l; }
      c.beginPath();
      c.arc(half + dx, half + dz, 10, 0, Math.PI * 2);
      c.stroke();
    }
    // player arrow (north up)
    c.translate(half, half);
    c.rotate(h[HUD.BODY_YAW]);
    c.fillStyle = '#fff';
    c.beginPath();
    c.moveTo(0, -12);
    c.lineTo(8, 9);
    c.lineTo(0, 4);
    c.lineTo(-8, 9);
    c.closePath();
    c.fill();
    c.restore();
  }

  function updateHud(h, dt) {
    set('o2w', el.o2.style, 'width', `${Math.round(h[HUD.O2] * 100)}%`);
    set('o2c', el.o2, 'className', h[HUD.O2] < 0.2 ? 'low' : '');
    set('fuelw', el.fuel.style, 'width', `${Math.round(h[HUD.FUEL] * 100)}%`);
    set('speed', el.speed, 'textContent', String(Math.round(h[HUD.SPEED] * 3.6)));
    set('mode', el.mode, 'textContent', h[HUD.MODE] > 0.5 ? T.rover : T.foot);
    set('crystals', el.crystals, 'textContent', String(h[HUD.CRYSTALS] | 0));
    set('credits', el.credits, 'textContent', String(Math.round(h[HUD.CREDITS])));
    set('relays', el.relays, 'textContent', String(h[HUD.RELAYS] | 0));
    const deg = ((h[HUD.YAW] * 180) / Math.PI + 360) % 360;
    el.strip.style.transform = `translateX(${(-deg * PX_PER_DEG).toFixed(1)}px)`;
    const dist = h[HUD.OBJ_DIST];
    if (dist >= 0) {
      const bearing = (h[HUD.OBJ_BEAR] * 180) / Math.PI;
      const w = el.goal.parentElement.clientWidth;
      const x = Math.max(8, Math.min(w - 8, w / 2 + bearing * PX_PER_DEG));
      el.goal.style.left = `${x.toFixed(1)}px`;
      set('goalv', el.goal.style, 'visibility', 'visible');
      set('obj', el.objective, 'textContent', T.objective(fmtDist(dist)));
    } else {
      set('goalv', el.goal.style, 'visibility', 'hidden');
      set('obj', el.objective, 'textContent', T.noObjective);
    }
    const tod = h[HUD.TOD];
    const isDay = tod < 0.5;
    const hours = ((tod * 24 + 6) % 24);
    set('clock', el.clock, 'textContent', `${isDay ? T.day : T.night} ${String(Math.floor(hours)).padStart(2, '0')}:${String(Math.floor((hours % 1) * 60)).padStart(2, '0')}`);
    const p = h[HUD.PROMPT] | 0;
    if (p) {
      const text = T.prompts[p];
      const body = typeof text === 'function' ? text(h[HUD.COST] | 0) : text;
      set('prompt', el.prompt, 'innerHTML', `<kbd>E</kbd>${body}`);
    }
    set('promptHidden', el.prompt, 'hidden', !p);
    if (h[HUD.MSG_SEQ] !== lastMsgSeq) {
      if (lastMsgSeq !== -1) {
        const id = h[HUD.MSG] | 0;
        const f = T.msg[id];
        if (f) toast(f(Math.round(h[HUD.MSG_PARAM])), id === 5 || id === 6 || id === 7 || id === 10);
      }
      lastMsgSeq = h[HUD.MSG_SEQ];
    }
    set('fade', el.fade.style, 'opacity', h[HUD.FADE].toFixed(2));
    // the terrain image covers more than is shown, so it only needs redrawing after real travel
    mapAge += dt;
    const travelled = Math.hypot(h[HUD.X] - mapCenter[0], h[HUD.Z] - mapCenter[1]);
    if (mapAge > 1e8 || (mapAge > 0.5 && travelled > 30) || travelled > MAP_RANGE - MAP_VIEW) {
      mapAge = 0;
      refreshMap(h[HUD.X], h[HUD.Z]);
    }
    drawMap(h);
  }

  // ---------------------------------------------------------------- start / pause overlay
  function showOverlay(show) {
    el.overlay.hidden = !show;
    el.hud.hidden = show;
  }
  function begin() {
    // browsers only allow audio after a real user gesture
    if (navigator.userActivation?.isActive ?? true) {
      initAudio();
      audio?.ac.resume?.();
    }
    started = true;
    paused = false;
    if (!touchMode && !autoplay) {
      // older browsers return undefined instead of a promise
      try { canvas.requestPointerLock()?.catch?.(() => lockFailed()); } catch { lockFailed(); }
    }
    if (touchMode || autoplay) showOverlay(false);
    canvas.focus({ preventScroll: true });
  }
  function pause() {
    paused = true;
    keys.clear();
    el.start.textContent = touchMode ? T.resumeTouch : T.resume;
    showOverlay(true);
    el.start.focus({ preventScroll: true });
    audio?.ac.suspend?.();
    if (started) writeSave();
  }
  function lockFailed() {
    if (locked()) return;
    el.status.textContent = T.lockFailed;
  }
  el.start.addEventListener('click', begin);
  canvas.addEventListener('click', () => { if (started && !running()) begin(); });
  document.addEventListener('pointerlockerror', lockFailed);
  document.addEventListener('pointerlockchange', () => {
    if (touchMode || autoplay) return;
    if (locked()) {
      keys.clear();
      el.status.textContent = T.ready;
      showOverlay(false);
    } else pause();
  });
  $('reset').addEventListener('click', () => {
    if (!confirm(T.resetConfirm)) return;
    storageRemove(SAVE_KEY);
    resetting = true;
    location.reload();
  });
  let resetting = false;
  const saveNow = () => { if (!resetting && started) writeSave(); };
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      keys.clear();
      audio?.ac.suspend?.();
      saveNow();
    } else if (running()) audio?.ac.resume?.();
  });
  addEventListener('pagehide', saveNow);

  // ---------------------------------------------------------------- frame capture (tests, screenshots)
  // Renders one frame into an offscreen texture and reads it back, so automated tests can
  // check real pixels even where the canvas itself cannot be presented.
  let captureRequest = null;
  function beginCapture() {
    const w = canvas.width, h = canvas.height;
    const stride = Math.ceil((w * 4) / 256) * 256;
    const texture = device.createTexture({ size: [w, h], format, usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC });
    const buffer = device.createBuffer({ size: stride * h, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
    const request = captureRequest;
    captureRequest = null;
    return { w, h, stride, texture, buffer, view: texture.createView(), request };
  }
  function finishCapture(shot) {
    shot.buffer.mapAsync(GPUMapMode.READ).then(() => {
      const src = new Uint8Array(shot.buffer.getMappedRange());
      const rgba = new Uint8ClampedArray(shot.w * shot.h * 4);
      const swap = format === 'bgra8unorm';
      for (let y = 0; y < shot.h; y++) {
        for (let x = 0; x < shot.w; x++) {
          const i = y * shot.stride + x * 4, o = (y * shot.w + x) * 4;
          rgba[o] = src[i + (swap ? 2 : 0)];
          rgba[o + 1] = src[i + 1];
          rgba[o + 2] = src[i + (swap ? 0 : 2)];
          rgba[o + 3] = 255;
        }
      }
      shot.buffer.unmap();
      shot.request.resolve(new ImageData(rgba, shot.w, shot.h));
    }, shot.request.reject).finally(() => {
      shot.buffer.destroy();
      shot.texture.destroy();
    });
  }

  // ---------------------------------------------------------------- frame loop
  let lastTime = performance.now();
  let idleFrames = 0;
  let saveTimer = 0, fpsTimer = 0, fpsFrames = 0, frames = 0, ready = false;

  function frame(now) {
    if (!alive) return;
    requestAnimationFrame(frame);
    const rawDt = Math.min(0.1, Math.max(0, (now - lastTime) / 1000));
    lastTime = now;
    const active = running() && ready;
    const dt = active ? rawDt : 0;
    // while paused there is nothing new to show: redraw only occasionally (and after a resize)
    if (ready && !active && !captureRequest && ++idleFrames % 12 !== 0 && !needsResize()) return;
    resize();

    // ---- inputs
    const pad = pollPad(rawDt);
    const k = (c) => keys.has(c);
    const inp = f32(wasm.input_ptr(), wasm.input_len());
    const clamp1 = (v) => Math.max(-1, Math.min(1, v));
    inp[IN.MX] = clamp1((k('KeyD') || k('ArrowRight') ? 1 : 0) - (k('KeyA') || k('ArrowLeft') ? 1 : 0) + stick.x + pad.x);
    inp[IN.MY] = clamp1((k('KeyW') || k('ArrowUp') ? 1 : 0) - (k('KeyS') || k('ArrowDown') ? 1 : 0) + stick.y + pad.y);
    inp[IN.LOOK_X] = active ? look.x : 0;
    inp[IN.LOOK_Y] = active ? look.y : 0;
    inp[IN.JUMP] = k('Space') || stick.jump || pad.jump ? 1 : 0;
    inp[IN.SPRINT] = k('ShiftLeft') || k('ShiftRight') || stick.boost || pad.boost ? 1 : 0;
    inp[IN.INTERACT] = edge.interact ? 1 : 0;
    inp[IN.UPGRADE] = edge.upgrade ? 1 : 0;
    inp[IN.RECALL] = edge.recall ? 1 : 0;
    inp[IN.LIGHT] = edge.light ? 1 : 0;
    inp[IN.ASPECT] = canvas.width / canvas.height;
    inp[IN.ZOOM] = active ? clamp1(look.zoom) : 0;
    look.x = look.y = look.zoom = 0;
    edge.interact = edge.upgrade = edge.recall = edge.light = false;

    wasm.frame(dt);

    // ---- terrain streaming, inside a per-frame time budget
    const budget = ready ? 5 : 14;
    const t0 = performance.now();
    for (;;) {
      const slot = wasm.chunk_gen_next();
      if (slot < 0) break;
      device.queue.writeBuffer(chunkVB[slot], 0, mem(), wasm.chunk_scratch_ptr(), chunkBytes);
      if (performance.now() - t0 > budget) break;
    }

    // ---- uploads
    device.queue.writeBuffer(uniformBuf, 0, mem(), wasm.uniforms_ptr(), uniformLen * 4);
    const instCount = wasm.inst_count();
    if (instCount > instCap) {
      instBuf.destroy();
      instCap = Math.ceil(instCount * 1.5);
      instBuf = makeBuffer(instCap * INST_BYTES, GPUBufferUsage.VERTEX, 'instances');
    }
    if (instCount) device.queue.writeBuffer(instBuf, 0, mem(), wasm.inst_ptr(), instCount * INST_BYTES);
    const ranges = u32(wasm.inst_ranges_ptr(), (meshCount + 1) * 2);
    const draws = u32(wasm.draw_list_ptr(), wasm.draw_list_len());

    const drawInstances = (pass, withBeams) => {
      pass.setVertexBuffer(0, meshVB);
      pass.setVertexBuffer(1, instBuf);
      pass.setIndexBuffer(meshIB, 'uint32');
      const n = withBeams ? meshCount + 1 : meshCount;
      for (let m = 0; m < n; m++) {
        const count = ranges[m * 2 + 1];
        if (!count) continue;
        const mesh = m === meshCount ? 1 : m; // the extra list reuses the cylinder
        pass.drawIndexed(meshRanges[mesh * 3 + 1], count, meshRanges[mesh * 3], meshRanges[mesh * 3 + 2], ranges[m * 2]);
      }
    };
    const drawTerrain = (pass, bit) => {
      pass.setIndexBuffer(gridIB, 'uint32');
      for (let i = 0; i < draws.length; i++) {
        const d = draws[i];
        if (!(d & bit)) continue;
        pass.setVertexBuffer(0, chunkVB[d & 0xffff]);
        pass.drawIndexed(gridCount);
      }
    };

    const enc = device.createCommandEncoder();
    const sp = enc.beginRenderPass({
      colorAttachments: [],
      depthStencilAttachment: { view: shadowView, depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'store' },
    });
    sp.setBindGroup(0, shadowBind);
    sp.setPipeline(terrainShadowPipe);
    drawTerrain(sp, 1 << 17);
    sp.setPipeline(instShadowPipe);
    drawInstances(sp, false);
    sp.end();

    const shot = captureRequest ? beginCapture() : null;
    const mp = enc.beginRenderPass({
      colorAttachments: [{ view: colorView, resolveTarget: shot ? shot.view : ctx.getCurrentTexture().createView(), clearValue: { r: 0, g: 0, b: 0, a: 1 }, loadOp: 'clear', storeOp: 'discard' }],
      depthStencilAttachment: { view: depthView, depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'discard' },
    });
    mp.setBindGroup(0, mainBind);
    mp.setPipeline(skyPipe);
    mp.draw(3);
    mp.setPipeline(terrainPipe);
    drawTerrain(mp, 1 << 16);
    mp.setPipeline(instPipe);
    drawInstances(mp, true);
    mp.end();
    if (shot) enc.copyTextureToBuffer({ texture: shot.texture }, { buffer: shot.buffer, bytesPerRow: shot.stride }, [shot.w, shot.h]);
    device.queue.submit([enc.finish()]);
    if (shot) finishCapture(shot);

    // ---- HUD, audio, bookkeeping
    const h = f32(wasm.hud_ptr(), wasm.hud_len());
    if (!ready) {
      const done = h[HUD.READY], total = h[HUD.TOTAL];
      el.progress.firstElementChild.style.width = `${Math.round((done / total) * 100)}%`;
      el.status.textContent = T.terrain(done | 0, total | 0);
      if (done >= total) {
        ready = true;
        el.status.textContent = T.ready;
        el.start.disabled = false;
        el.progress.hidden = true;
        if (!el.overlay.hidden) el.start.focus({ preventScroll: true });
        if (autoplay) begin();
      }
    }
    updateHud(h, rawDt);
    updateAudio(h, active);
    frames++;
    fpsFrames++;
    fpsTimer += rawDt;
    if (fpsTimer >= 1) {
      el.fps.textContent = `${Math.round(fpsFrames / fpsTimer)} fps`;
      fpsTimer = fpsFrames = 0;
    }
    if (active) {
      saveTimer += rawDt;
      if (saveTimer > 15) {
        saveTimer = 0;
        writeSave();
      }
    }
  }
  resize();
  requestAnimationFrame(frame);

  // debugging / automated-test hook
  window.__galatea = {
    wasm,
    hud: () => Array.from(f32(wasm.hud_ptr(), wasm.hud_len())),
    get frames() { return frames; },
    get ready() { return ready; },
    get gpuErrors() { return gpuErrors; },
    save: writeSave,
    // freeze the simulation (rendering continues at a low rate) so tests can drive it frame by frame
    freeze: (v) => { paused = !!v; },
    capture: () => new Promise((resolve, reject) => {
      captureRequest?.reject(new Error('superseded by a newer capture'));
      captureRequest = { resolve, reject };
    }),
  };
}

main().catch((err) => {
  console.error(err);
  fail(T.failed + (err?.message ?? err));
});
