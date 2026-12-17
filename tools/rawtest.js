const net = require('net');
const s = net.connect(8099, '127.0.0.1', () => {
  s.write('GET /raw HTTP/1.1\r\nHost: x\r\n\r\n');
});
let head = Buffer.alloc(0), phase = 0, got = 0;
s.on('data', (d) => {
  head = Buffer.concat([head, d]);
  if (phase === 0) {
    const i = head.indexOf('\r\n\r\n');
    if (i < 0) return;
    head = head.slice(i + 4); phase = 1;
  }
  while (head.length >= 5) {
    const type = head[0];
    const len = head.readUInt32LE(1);
    if (head.length < 5 + len) break;
    const payload = head.slice(5, 5 + len);
    head = head.slice(5 + len);
    if (type === 1) { console.log('cfg', payload.toString()); continue; }
    const key = payload[0] === 1;
    const nals = [];
    let i = 0;
    while (i + 3 < payload.length) {
      if (payload[i] === 0 && payload[i+1] === 0 && payload[i+2] === 1) { nals.push(payload[i+3] & 0x1f); i += 3; } else i++;
    }
    got++;
    console.log('frame', got, 'key=' + key, 'len=' + payload.length, 'nals=' + nals.join(','));
    if (got > 4) { s.destroy(); process.exit(0); }
  }
});
setTimeout(() => { console.log('timeout'); process.exit(1); }, 6000);
