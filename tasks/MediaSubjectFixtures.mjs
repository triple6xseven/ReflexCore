// Owned drawings only. Neutral file IDs and an independent multilingual answer key.
// No subject name or text appears in a drawing or an image address.
import zlib from "node:zlib";

export const subjects = [
  ["a car", "машина", "автомобіль", "samochód"],
  ["a sailboat", "парусная лодка", "вітрильник", "żaglówka"],
  ["a tree", "дерево", "дерево", "drzewo"],
  ["a clock", "часы", "годинник", "zegar"],
  ["a flower", "цветок", "квітка", "kwiat"],
  ["a house", "дом", "будинок", "dom"],
  ["a cup of coffee", "чашка кофе", "чашка кави", "filiżanka kawy"],
  ["a bicycle", "велосипед", "велосипед", "rower"],
  ["a rainbow", "радуга", "веселка", "tęcza"],
  ["a mountain", "гора", "гора", "góra"],
  ["a rocket", "ракета", "ракета", "rakieta"],
  ["an ice cream cone", "мороженое", "морозиво", "lody"],
];

export function illustration(index) {
  const size = 224;
  const pixels = Buffer.alloc(size * size * 3);
  const dark = 0x232e40, red = 0xe34331, sky = 0xaddef5, white = 0xffffff;
  const blue = 0x226ecc, gold = 0xffc521, leaf = 0x238a45, brown = 0x88442b;
  function paint(color, contains) {
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
      if (contains(x, y)) pixels.writeUIntBE(color, (x + size * y) * 3, 3);
    }
  }
  function box(color, x0, y0, x1, y1) {
    paint(color, (x, y) => x >= x0 && x <= x1 && y >= y0 && y <= y1);
  }
  function oval(color, a, b, rx, ry = rx) {
    paint(color, (x, y) => ((x - a) / rx) ** 2 + ((y - b) / ry) ** 2 <= 1);
  }
  function polygon(color, points) {
    paint(color, (x, y) => {
      let inside = false;
      for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
        const [ax, ay] = points[i], [bx, by] = points[j];
        if ((ay > y) !== (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax) inside = !inside;
      }
      return inside;
    });
  }
  function stroke(color, x0, y0, x1, y1, width) {
    const dx = x1 - x0, dy = y1 - y0;
    paint(color, (x, y) => {
      const t = Math.max(0, Math.min(1, ((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)));
      return (x - x0 - dx * t) ** 2 + (y - y0 - dy * t) ** 2 <= width * width;
    });
  }
  box(white, 0, 0, 223, 223);
  switch (index) {
    case 0:
      polygon(red, [[12, 144], [12, 112], [35, 101], [70, 62], [138, 62], [168, 102], [209, 113], [211, 144]]);
      polygon(sky, [[47, 101], [74, 70], [96, 70], [96, 101]]);
      polygon(sky, [[105, 101], [105, 70], [135, 70], [156, 101]]);
      box(gold, 199, 115, 210, 124);
      for (const x of [54, 166]) { oval(dark, x, 143, 23); oval(0x9ea5ae, x, 143, 12); }
      break;
    case 1:
      box(sky, 0, 0, 223, 223); box(blue, 0, 171, 223, 223);
      box(brown, 105, 22, 109, 151);
      polygon(white, [[113, 24], [195, 141], [113, 141]]);
      polygon(red, [[100, 54], [35, 141], [100, 141]]);
      polygon(dark, [[19, 151], [207, 151], [178, 178], [58, 178]]);
      break;
    case 2:
      box(brown, 98, 102, 126, 201);
      for (const [x, y] of [[71, 92], [111, 63], [153, 94], [112, 101]]) oval(leaf, x, y, 44);
      break;
    case 3:
      oval(dark, 112, 112, 95); oval(white, 112, 112, 87);
      for (let i = 0; i < 12; i++) oval(dark, 112 + Math.sin(i * Math.PI / 6) * 77, 112 + Math.cos(i * Math.PI / 6) * 77, 4);
      stroke(dark, 112, 112, 112, 47, 4); stroke(dark, 112, 112, 154, 134, 5);
      stroke(red, 112, 112, 62, 139, 2); oval(red, 112, 112, 7);
      break;
    case 4:
      box(leaf, 108, 81, 115, 208); oval(leaf, 141, 165, 34, 15);
      for (let i = 0; i < 8; i++) oval(0xe64984, 112 + Math.sin(i * Math.PI / 4) * 43, 82 + Math.cos(i * Math.PI / 4) * 43, 25);
      oval(gold, 112, 82, 29);
      break;
    case 5:
      box(0xe3b486, 39, 93, 185, 196); box(brown, 147, 42, 166, 87);
      polygon(red, [[21, 96], [112, 24], [203, 96]]);
      box(brown, 92, 130, 132, 196);
      for (const x of [52, 141]) { box(white, x, 112, x + 30, 146); box(blue, x + 4, 116, x + 26, 142); }
      break;
    case 6:
      oval(0xcccccc, 105, 176, 86, 15);
      oval(red, 166, 119, 41, 31); oval(white, 166, 119, 31, 21);
      box(red, 31, 89, 166, 139); oval(red, 98, 139, 67, 41);
      oval(0xf8a59a, 98, 89, 68, 19); oval(0x482b1b, 98, 90, 60, 14);
      for (const x of [70, 97, 124]) paint(0xb4a299, (u, y) => y > 23 && y < 64 && Math.abs(x + Math.sin(y / 6) * 4 - u) < 3);
      break;
    case 7:
      for (const x of [49, 176]) { oval(dark, x, 141, 41); oval(white, x, 141, 35); oval(dark, x, 141, 5); }
      for (const [a,b,c,d] of [[49,141,104,141],[104,141,82,69],[49,141,88,89],[88,89,157,89],
        [104,141,157,89],[149,57,176,141]]) stroke(blue,a,b,c,d,3);
      stroke(dark, 148, 57, 175, 57, 4); stroke(dark, 60, 68, 95, 68, 5); oval(dark, 104, 141, 8);
      break;
    case 8:
      [red, 0xff8420, gold, leaf, blue, 0x5652aa, 0x904bad, white].forEach((c, i) => oval(c, 112, 165, 106 - 9 * i));
      box(white, 0, 166, 223, 223);
      break;
    case 9:
      box(sky, 0, 0, 223, 223);
      polygon(0x334651, [[-7, 194], [55, 96], [162, 191]]);
      polygon(0x748291, [[22, 205], [126, 22], [227, 205]]);
      polygon(white, [[87, 90], [126, 22], [163, 89], [137, 72], [122, 91], [110, 75]]);
      box(leaf, 0, 195, 223, 223);
      break;
    case 10:
      box(0x0d2248, 0, 0, 223, 223);
      for (let i = 1; i <= 42; i++) oval(white, i * 31 % 220, i * 74 % 213, 1);
      polygon(red, [[50, 182], [65, 123], [111, 90], [158, 123], [174, 182], [112, 152]]);
      oval(white, 112, 94, 34, 76);
      polygon(red, [[82, 54], [112, 12], [143, 54]]);
      oval(dark, 112, 87, 18); oval(blue, 112, 87, 14);
      polygon(gold, [[93, 163], [112, 213], [131, 163]]);
      break;
    case 11:
      polygon(0xe0a14b, [[59, 83], [165, 83], [112, 215]]);
      for (const [x, y, c] of [[84, 85, 0xf6a3bc], [141, 85, 0xf2da9b], [112, 48, 0xc36661]]) oval(c, x, y, 35);
      break;
    default: throw new Error("Unknown synthetic example");
  }
  return pixels;
}

// A 4K RGBA8 original, not an enlarged preview receipt. Keep the same
// independent subject key and the same centered field of view as s1.png.
export function uhdSailboat() {
  const picture = illustration(1);
  const width = 3840, side = 2160;
  const stride = 1 + width * 4;
  const lines = Buffer.alloc(stride * side);
  const source = Array.from({ length: side }, (_, i) => Math.floor(i * 224 / side));
  for (let y = 0; y < side; y++) {
    const start = y * stride + 1 + (width - side) * 2;
    for (let x = 0; x < side; x++) {
      const offset = (source[y] * 224 + source[x]) * 3;
      const to = start + x * 4;
      lines[to] = picture[offset];
      lines[to + 1] = picture[offset + 1];
      lines[to + 2] = picture[offset + 2];
      lines[to + 3] = 255;
    }
  }
  return encodePng(width, side, 6, lines);
}

export function asPng(pixels) {
  const lines = Buffer.alloc(673 * 224);
  for (let y = 0; y < 224; y++) pixels.copy(lines, y * 673 + 1, y * 672, (y + 1) * 672);
  return encodePng(224, 224, 2, lines);
}

function encodePng(width, height, type, lines) {
  const u32 = n => { const p = Buffer.alloc(4); p.writeUInt32BE(n); return p; };
  const chunk = (name, data) => {
    const content = Buffer.concat([Buffer.from(name), data]);
    return Buffer.concat([u32(data.length), content, u32(zlib.crc32(content))]);
  };
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", Buffer.concat([u32(width), u32(height), Buffer.from([8, type, 0, 0, 0])])),
    chunk("IDAT", zlib.deflateSync(lines)), chunk("IEND", Buffer.alloc(0))]);
}
