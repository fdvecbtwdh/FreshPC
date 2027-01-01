// 生成 FreshPC 图标（无第三方依赖）：src-tauri/icons/32x32.png、128x128.png、icon.ico
// 用法：node scripts/gen-icons.mjs
import { deflateSync } from "node:zlib";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(root, "src-tauri", "icons");
mkdirSync(outDir, { recursive: true });

// 32x32 上画一个蓝色圆角方块 + 白色 "F"。返回 RGBA（非预乘）。
function draw(size) {
  const px = new Uint8Array(size * size * 4);
  const put = (x, y, r, g, b, a) => {
    if (x < 0 || y < 0 || x >= size || y >= size) return;
    const i = (y * size + x) * 4;
    px[i] = r;
    px[i + 1] = g;
    px[i + 2] = b;
    px[i + 3] = a;
  };
  const s = size / 32;
  const inset = Math.round(1 * s);
  const radius = Math.round(6 * s);
  const inRounded = (x, y) => {
    const x0 = inset, y0 = inset, x1 = size - 1 - inset, y1 = size - 1 - inset;
    if (x < x0 || x > x1 || y < y0 || y > y1) return false;
    const cx = x < x0 + radius ? x0 + radius : x > x1 - radius ? x1 - radius : x;
    const cy = y < y0 + radius ? y0 + radius : y > y1 - radius ? y1 - radius : y;
    if (cx === x || cy === y) return true;
    const dx = x - cx, dy = y - cy;
    return dx * dx + dy * dy <= radius * radius;
  };
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (inRounded(x, y)) {
        const t = y / size;
        put(x, y, 0, 120 - Math.round(40 * t), 212 - Math.round(30 * t), 255);
      }
    }
  }
  // 白色 "F"：按 32x32 网格定义
  const bars = [
    [10, 8, 14, 3], // 顶横
    [10, 8, 3, 16], // 竖
    [10, 14, 9, 3], // 中横
  ];
  for (const [bx, by, bw, bh] of bars) {
    const x0 = Math.round(bx * s), y0 = Math.round(by * s);
    const x1 = Math.round((bx + bw) * s), y1 = Math.round((by + bh) * s);
    for (let y = y0; y < y1 && y < size; y++)
      for (let x = x0; x < x1 && x < size; x++) put(x, y, 255, 255, 255, 255);
  }
  return px;
}

function crc32(buf) {
  let c, crc = 0xffffffff;
  for (let n = 0; n < buf.length; n++) {
    c = (crc ^ buf[n]) & 0xff;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crc = (crc >>> 8) ^ c;
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}

function png(size, rgba) {
  const raw = Buffer.alloc((size * 4 + 1) * size);
  for (let y = 0; y < size; y++) {
    raw[y * (size * 4 + 1)] = 0;
    Buffer.from(rgba.buffer, y * size * 4, size * 4).copy(raw, y * (size * 4 + 1) + 1);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

// ICO 里的 BMP 条目（32bpp BGRA + AND mask）
function icoBmp(size, rgba) {
  const header = Buffer.alloc(40);
  header.writeUInt32LE(40, 0);
  header.writeInt32LE(size, 4);
  header.writeInt32LE(size * 2, 8);
  header.writeUInt16LE(1, 12);
  header.writeUInt16LE(32, 14);
  header.writeUInt32LE(0, 16);
  header.writeUInt32LE(size * size * 4, 20);
  const pixels = Buffer.alloc(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const si = (y * size + x) * 4;
      const di = ((size - 1 - y) * size + x) * 4; // bottom-up
      pixels[di] = rgba[si + 2];
      pixels[di + 1] = rgba[si + 1];
      pixels[di + 2] = rgba[si];
      pixels[di + 3] = rgba[si + 3];
    }
  }
  const maskRow = Math.ceil(size / 32) * 4;
  const mask = Buffer.alloc(maskRow * size);
  return Buffer.concat([header, pixels, mask]);
}

const icon32 = png(32, draw(32));
const icon128 = png(128, draw(128));
writeFileSync(join(outDir, "32x32.png"), icon32);
writeFileSync(join(outDir, "128x128.png"), icon128);

const sizes = [16, 32, 48, 64, 256];
const images = sizes.map((s) => (s >= 128 ? png(s, draw(s)) : icoBmp(s, draw(s))));
const dir = Buffer.alloc(6);
dir.writeUInt16LE(0, 0);
dir.writeUInt16LE(1, 2);
dir.writeUInt16LE(sizes.length, 4);
const entries = [];
let offset = 6 + 16 * sizes.length;
sizes.forEach((s, i) => {
  const e = Buffer.alloc(16);
  e[0] = s >= 256 ? 0 : s;
  e[1] = s >= 256 ? 0 : s;
  e.writeUInt16LE(1, 4);
  e.writeUInt16LE(32, 6);
  e.writeUInt32LE(images[i].length, 8);
  e.writeUInt32LE(offset, 12);
  entries.push(e);
  offset += images[i].length;
});
writeFileSync(join(outDir, "icon.ico"), Buffer.concat([dir, ...entries, ...images]));
console.log("icons written to", outDir);
