import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const iconsDir = path.resolve(__dirname, '../icons');
fs.mkdirSync(iconsDir, { recursive: true });

function crc32(buf) {
  let c = ~0 >>> 0;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let j = 0; j < 8; j++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return (~c) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const t = Buffer.from(type, 'ascii');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([t, data])), 0);
  return Buffer.concat([len, t, data, crc]);
}

function makePng(size) {
  // Simple branded icon: dark background, blue "Q" ring + accent dot.
  const pixels = Buffer.alloc(size * size * 4);
  const cx = size / 2;
  const cy = size / 2;
  const outer = size * 0.36;
  const inner = size * 0.22;
  const dotR = size * 0.065;
  const dotCx = cx + size * 0.18;
  const dotCy = cy + size * 0.18;

  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const i = (y * size + x) * 4;
      const dx = x + 0.5 - cx;
      const dy = y + 0.5 - cy;
      const d = Math.sqrt(dx * dx + dy * dy);
      // rounded-rect background
      const r = size * 0.22;
      const bx = Math.abs(dx) - (size * 0.5 - r);
      const by = Math.abs(dy) - (size * 0.5 - r);
      const outside = Math.max(bx, 0) ** 2 + Math.max(by, 0) ** 2 > r * r || Math.abs(dx) > size * 0.48 || Math.abs(dy) > size * 0.48;

      let R = 20, G = 24, B = 33, A = 255; // #141821
      if (outside) { R = 0; G = 0; B = 0; A = 0; }
      else {
        // subtle gradient
        const t = (y / size);
        R = Math.round(18 + t * 6);
        G = Math.round(22 + t * 8);
        B = Math.round(32 + t * 10);
      }

      const ring = d <= outer && d >= inner;
      const tail = (x - cx) > inner * 0.2 && (x - cx) < outer * 1.1 && (y - cy) > inner * 0.2 && (y - cy) < outer * 1.1 && Math.abs((y - cy) - (x - cx)) < size * 0.09 && d < outer * 1.05;
      const dot = Math.sqrt((x + 0.5 - dotCx) ** 2 + (y + 0.5 - dotCy) ** 2) <= dotR;
      if (!outside && (ring || tail || dot)) {
        // blue-violet accent gradient
        const g = Math.max(0, Math.min(1, (x + y) / (2 * size)));
        R = Math.round(110 + (154 - 110) * g);
        G = Math.round(139 + (123 - 139) * g);
        B = Math.round(255 + (255 - 255) * g);
        A = 255;
      }

      pixels[i] = R; pixels[i + 1] = G; pixels[i + 2] = B; pixels[i + 3] = A;
    }
  }

  // raw scanlines with filter 0
  const raw = Buffer.alloc(size * (1 + size * 4));
  for (let y = 0; y < size; y++) {
    raw[y * (1 + size * 4)] = 0;
    pixels.copy(raw, y * (1 + size * 4) + 1, y * size * 4, (y + 1) * size * 4);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; ihdr[9] = 6; // RGBA
  const idat = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', ihdr),
    chunk('IDAT', idat),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

function makeIco(pngBuf, size) {
  // ICO container with a single PNG-compressed image.
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0); // reserved
  header.writeUInt16LE(1, 2); // type icon
  header.writeUInt16LE(1, 4); // count
  const entry = Buffer.alloc(16);
  entry[0] = size >= 256 ? 0 : size; // width
  entry[1] = size >= 256 ? 0 : size; // height
  entry[2] = 0; // color count
  entry[3] = 0; // reserved
  entry.writeUInt16LE(1, 4); // planes
  entry.writeUInt16LE(32, 6); // bit count
  entry.writeUInt32LE(pngBuf.length, 8); // bytes in res
  entry.writeUInt32LE(6 + 16, 12); // offset
  return Buffer.concat([header, entry, pngBuf]);
}

function makeIcns(pngBuf) {
  // Minimal ICNS with ic07 (128x128 png). Good enough for dev/bundle.
  const type = Buffer.from('ic07', 'ascii');
  const entryLen = Buffer.alloc(4);
  entryLen.writeUInt32BE(8 + pngBuf.length, 0);
  const body = Buffer.concat([type, entryLen, pngBuf]);
  const total = Buffer.alloc(4);
  total.writeUInt32BE(8 + body.length, 0);
  return Buffer.concat([Buffer.from('icns', 'ascii'), total, body]);
}

const png256 = makePng(256);
const png128 = makePng(128);
fs.writeFileSync(path.join(iconsDir, 'icon.png'), png256);
fs.writeFileSync(path.join(iconsDir, '128x128.png'), png128);
fs.writeFileSync(path.join(iconsDir, '128x128@2x.png'), png256);
fs.writeFileSync(path.join(iconsDir, 'icon.ico'), makeIco(png256, 256));
fs.writeFileSync(path.join(iconsDir, 'icon.icns'), makeIcns(png128));

console.log('Generated icons in', iconsDir);
