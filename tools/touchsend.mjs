// Sends touch contacts over the websocket the way the tablet app does.
//
// Used to exercise the server-side PostMessage path without a finger: the test
// window should see mouse down/up at the mapped point, and a second contact
// drag should arrive as WM_MOUSEWHEEL. The PC cursor must stay put.
const url = process.env.URL || 'ws://127.0.0.1:8099/stream';
const NX = Number(process.env.NX || 0.4);
const NY = Number(process.env.NY || 0.4);
const ws = new WebSocket(url);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const send = (o) => ws.send(JSON.stringify(o));
const touch = (ph, i, x, y) => send({ t: 'touch', ph, i, x, y });

ws.onopen = async () => {
  await wait(300);
  if (process.env.SINGLE) {
    touch('d', 0, NX, NY);
    await wait(60);
    touch('u', 0, NX, NY);
    await wait(300);
    ws.close();
    process.exit(0);
  }
  // one finger: press, drag a little, release (skip when testing double-click)
  if (!process.env.DOUBLE) {
    touch('d', 0, NX, NY);
    await wait(60);
    touch('m', 0, NX + 0.01, NY + 0.01);
    await wait(60);
    touch('m', 0, NX + 0.02, NY + 0.02);
    await wait(60);
    touch('u', 0, NX + 0.02, NY + 0.02);
    await wait(400);
  } else {
    // two quick taps in the same spot: the second press must be a double-click
    touch('d', 0, NX, NY);
    await wait(50);
    touch('u', 0, NX, NY);
    await wait(120);
    touch('d', 0, NX, NY);
    await wait(50);
    touch('u', 0, NX, NY);
    await wait(400);
  }
  // second finger: vertical drag becomes the wheel
  touch('d', 1, 0.4, 0.5);
  await wait(60);
  for (const y of [0.45, 0.4, 0.35]) {
    touch('m', 1, 0.4, y);
    await wait(60);
  }
  touch('u', 1, 0.4, 0.35);
  await wait(300);
  ws.close();
  process.exit(0);
};
ws.onerror = (e) => {
  console.error('ws error', e.message);
  process.exit(1);
};
