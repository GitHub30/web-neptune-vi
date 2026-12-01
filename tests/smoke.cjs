// Headless end-to-end smoke test: serves ./dist, boots the game in Chromium with WebGPU
// (software adapter), plays for a few seconds and fails on any console / GPU error.
// Usage: ./build.sh && xvfb-run -a node tests/smoke.cjs [--shots]
const http = require('http');
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const root = path.join(__dirname, '..', 'dist');
const out = path.join(__dirname, 'out');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm' };
const shots = process.argv.includes('--shots');

const server = http.createServer((req, res) => {
  const rel = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  const file = path.join(root, rel === '/' ? 'index.html' : rel);
  if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});

(async () => {
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${server.address().port}/`;
  // Headless Chromium cannot present a WebGPU canvas on a software stack (the device is lost
  // on the first frame), so run headed under a virtual display: `xvfb-run -a node tests/smoke.cjs`.
  const browser = await chromium.launch({
    headless: !process.env.DISPLAY,
    args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=swiftshader', '--use-webgpu-adapter=swiftshader', '--disable-vulkan-surface', '--ignore-gpu-blocklist'],
  });
  const page = await browser.newPage({ viewport: { width: 640, height: 360 } });
  const problems = [];
  page.on('console', (m) => { if (m.type() === 'error' || m.type() === 'warning') problems.push(`${m.type()}: ${m.text()}`); });
  page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`));
  // Reads back a real rendered frame (the headless canvas itself may not be presentable).
  const shot = async (name) => {
    const r = await page.evaluate(async () => {
      const img = await window.__galatea.capture();
      const c = document.createElement('canvas');
      c.width = img.width;
      c.height = img.height;
      c.getContext('2d').putImageData(img, 0, 0);
      let lit = 0;
      const seen = new Set();
      for (let i = 0; i < img.data.length; i += 4 * 37) {
        if (img.data[i] + img.data[i + 1] + img.data[i + 2] > 24) lit++;
        seen.add((img.data[i] >> 3) << 10 | (img.data[i + 1] >> 3) << 5 | (img.data[i + 2] >> 3));
      }
      return { url: c.toDataURL('image/png'), lit: lit / (img.data.length / (4 * 37)), colors: seen.size };
    });
    if (r.lit < 0.1 || r.colors < 40) problems.push(`${name}: frame looks empty (lit ${r.lit.toFixed(2)}, ${r.colors} colours)`);
    if (shots) {
      fs.mkdirSync(out, { recursive: true });
      fs.writeFileSync(path.join(out, name), Buffer.from(r.url.split(',')[1], 'base64'));
    }
  };

  await page.goto(base + '?autoplay&lang=en&desktop');
  await page.waitForFunction(() => window.__galatea?.ready, null, { timeout: 120000 });
  await page.waitForFunction(() => document.getElementById('overlay').hidden, null, { timeout: 10000 });
  const before = await page.evaluate(() => window.__galatea.hud());
  await shot('1-start.png');

  // walk forward, then jump
  await page.keyboard.down('KeyW');
  await page.waitForTimeout(2500);
  await page.keyboard.press('Space');
  await page.waitForTimeout(800);
  await page.keyboard.up('KeyW');
  const walked = await page.evaluate(() => window.__galatea.hud());
  const moved = Math.hypot(walked[15] - before[15], walked[16] - before[16]);
  if (!(moved > 1)) problems.push(`player did not move (${moved.toFixed(2)} m)`);
  await shot('2-walk.png');

  // save survives a reload
  await page.evaluate(() => window.__galatea.save());
  await page.reload();
  await page.waitForFunction(() => window.__galatea?.ready, null, { timeout: 120000 });
  await page.waitForTimeout(500);
  const reloaded = await page.evaluate(() => window.__galatea.hud());
  const drift = Math.hypot(reloaded[15] - walked[15], reloaded[16] - walked[16]);
  if (!(moved > 3)) problems.push(`walked too little (${moved.toFixed(2)} m) for the save check to mean anything`);
  if (!(drift < Math.min(1.5, moved * 0.3))) problems.push(`save was not restored (drift ${drift.toFixed(1)} m of ${moved.toFixed(1)} m walked)`);

  const info = await page.evaluate(() => ({ frames: window.__galatea.frames, gpuErrors: window.__galatea.gpuErrors, hud: window.__galatea.hud().slice(0, 24) }));
  if (info.gpuErrors) problems.push(`${info.gpuErrors} WebGPU validation errors`);
  if (info.hud.some((v) => !Number.isFinite(v))) problems.push('non-finite HUD values');
  await shot('3-reloaded.png');
  await browser.close();
  server.close();
  console.log(JSON.stringify({ moved: +moved.toFixed(2), drift: +drift.toFixed(2), frames: info.frames }));
  if (problems.length) {
    console.error(problems.join('\n'));
    process.exit(1);
  }
  console.log('smoke test passed');
})().catch((e) => { console.error(e); process.exit(1); });
