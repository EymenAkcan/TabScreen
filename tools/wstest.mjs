// quick protocol check: connect, wait for cfg, count frames
const url = process.env.URL || 'ws://127.0.0.1:8099/stream';
const ws = new WebSocket(url);
ws.binaryType = 'arraybuffer';
let frames = 0, keys = 0, bytes = 0, cfg = null;
const t0 = Date.now();

ws.onopen = () => console.log('open');
ws.onmessage = (ev) => {
  if (typeof ev.data === 'string') {
    cfg = JSON.parse(ev.data);
    console.log('text', ev.data);
    return;
  }
  const b = new Uint8Array(ev.data);
  const key = b[0] === 1;
  frames++; bytes += b.length - 1;
  if (key) { keys++; console.log('keyframe', b.length - 1, 'bytes'); }
  if (Date.now() - t0 > 5000) {
    const s = (Date.now() - t0) / 1000;
    console.log(`frames=${frames} keys=${keys} avg=${(bytes / frames / 1024).toFixed(1)}KB ${(frames / s).toFixed(1)}fps ${(bytes * 8 / s / 1e6).toFixed(2)}Mbit/s`);
    ws.close();
    process.exit(0);
  }
};
ws.onerror = (e) => { console.error('ws error', e.message); process.exit(1); };
ws.onclose = () => { console.log('closed'); process.exit(0); };

// simulate input: move mouse (comment out to be safe)
if (process.env.INPUT) {
  let i = 0;
  const timer = setInterval(() => {
    const t = i++ / 30;
    const x = 0.5 + 0.35 * Math.cos(t);
    const y = 0.5 + 0.35 * Math.sin(t);
    if (ws.readyState === 1) ws.send(JSON.stringify({ t: 'mv', x, y }));
  }, 16);
  setTimeout(() => clearInterval(timer), 4800);
}

if (process.env.SET) {
  setTimeout(() => ws.send(JSON.stringify({ t: 'set', ...JSON.parse(process.env.SET) })), 1500);
}
