// One-finger drag over the websocket, the way the tablet app sends contacts.
// env: X1 Y1 X2 Y2 as fractions of the 1280x800 frame, STEPS and MS optional.
const url = process.env.URL || 'ws://127.0.0.1:8099/stream';
const X1 = Number(process.env.X1 ?? 0.3);
const Y1 = Number(process.env.Y1 ?? 0.3);
const X2 = Number(process.env.X2 ?? 0.6);
const Y2 = Number(process.env.Y2 ?? 0.6);
const STEPS = Number(process.env.STEPS || 12);
const MS = Number(process.env.MS || 30);
const ws = new WebSocket(url);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const touch = (ph, x, y) => ws.send(JSON.stringify({ t: 'touch', ph, i: 0, x, y }));

ws.onopen = async () => {
  await wait(250);
  touch('d', X1, Y1);
  for (let i = 1; i <= STEPS; i++) {
    await wait(MS);
    touch('m', X1 + ((X2 - X1) * i) / STEPS, Y1 + ((Y2 - Y1) * i) / STEPS);
  }
  await wait(MS);
  touch('u', X2, Y2);
  await wait(350);
  ws.close();
  process.exit(0);
};
ws.onerror = (e) => {
  console.error('ws error', e.message);
  process.exit(1);
};
