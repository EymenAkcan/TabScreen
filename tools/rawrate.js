const net = require('net');
const s = net.connect(8099, '127.0.0.1', () => s.write('GET /raw HTTP/1.1\r\nHost: x\r\n\r\n'));
let head = Buffer.alloc(0), phase = 0, n = 0, keys = 0, bytes = 0;
const t0 = Date.now();
s.on('data', (d) => {
  head = Buffer.concat([head, d]);
  if (phase === 0) { const i = head.indexOf('\r\n\r\n'); if (i < 0) return; head = head.slice(i + 4); phase = 1; }
  while (head.length >= 5) {
    const type = head[0], len = head.readUInt32LE(1);
    if (head.length < 5 + len) break;
    if (type === 2) { n++; bytes += len; if (head[5] === 1) keys++; }
    head = head.slice(5 + len);
  }
});
setTimeout(() => {
  const secs = (Date.now() - t0) / 1000;
  console.log(`frames=${n} ${(n/secs).toFixed(1)}/s keys=${keys} ${(bytes*8/secs/1e6).toFixed(2)}Mbit/s`);
  process.exit(0);
}, 4000);
