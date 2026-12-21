// Optional owned loopback source for Test-MediaSubjects.ps1. No browser
// profile, external HTTP request, directory listing or input-dependent path.
import { createHash } from "node:crypto";
import { readFileSync, lstatSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { asPng, illustration, subjects, uhdSailboat } from "./MediaSubjectFixtures.mjs";

// Held-out photographs, before model qualification. Use the original files
// from github.com/scikit-image/scikit-image/tree/v0.24.0/skimage/data.
// The dataset notes at https://scikit-image.org/docs/stable/api/skimage.data.html
// identify these samples as CC0 or public domain. No photos are redistributed.
const photos = [
  ["brick.png", 512, 512, "7966caf324f6ba843118d98f7a07746d22f6a343430add0233eca5f6eaaa8fcf",
    ["a brick wall", "кирпичная стена", "цегляна стіна", "ceglana ściana"]],
  ["camera.png", 512, 512, "b0793d2adda0fa6ae899c03989482bff9a42d3d5690fc7e3648f2795d730c23a",
    ["a person with a camera", "человек с фотоаппаратом", "людина з фотоапаратом", "osoba z aparatem"]],
  ["chelsea.png", 451, 300, "596aa1e7cb875eb79f437e310381d26b338a81c2da23439704a73c4651e8c4bb",
    ["a striped cat", "полосатая кошка", "смугастий кіт", "pasiasty kot"]],
  ["clock_motion.png", 400, 300, "f029226b28b642e80113d86622e9b215ee067a0966feaf5e60604a1e05733955",
    ["a wall clock", "настенные часы", "настінний годинник", "zegar ścienny"]],
  ["coffee.png", 600, 400, "cc02f8ca188b167c775a7101b5d767d1e71792cf762c33d6fa15a4599b5a8de7",
    ["a cup of coffee on a table", "чашка кофе на столе", "чашка кави на столі", "filiżanka kawy na stole"]],
  ["grass.png", 512, 512, "b6b6022426b38936c43a4ac09635cd78af074e90f42ffa8227ac8b7452d39f89",
    ["a patch of grass", "трава на земле", "трава на землі", "trawa na ziemi"]],
  ["hubble_deep_field.jpg", 1000, 872, "3a19c5dd8a927a9334bb1229a6d63711b1c0c767fb27e2286e7c84a3e2c2f5f4",
    ["galaxies in space", "галактики в космосе", "галактики в космосі", "galaktyki w kosmosie"]],
  ["rocket.jpg", 640, 427, "c2dd0de7c538df8d111e479619b129464d0269d0ae5fd18ca91d33a7fdfea95c",
    ["a rocket launch", "запуск ракеты", "запуск ракети", "start rakiety"]],
];

const images = new Map(), expected = [];
function add(name, width, height, bytes, words, approved) {
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  if (approved && approved !== sha256) throw new Error("Unrecognized photograph");
  images.set("/" + name, bytes);
  expected.push({ name, width, height, words, sha256 });
}

const uhd = process.argv[2] === "--uhd";
for (const [i, words] of subjects.entries()) {
  if (uhd && i === 1) add("s1.png", 3840, 2160, uhdSailboat(), words);
  else add("s" + i + ".png", 224, 224, asPng(illustration(i)), words);
}
// Same bytes and independent queue/file identities.
add("copy.png", expected[1].width, expected[1].height, images.get("/s1.png"), []);
if (process.env.REFLEX_TEST_PHOTOS) {
  for (const [i, [file, width, height, hash, words]] of photos.entries()) {
    const source = join(process.env.REFLEX_TEST_PHOTOS, file);
    const info = lstatSync(source);
    if (!info.isFile() || info.size > 1_048_576) throw new Error("Unexpected test photo");
    add("p" + i + file.slice(-4), width, height, readFileSync(source), words, hash);
  }
}

const requests = [];
const server = createServer((req, res) => {
  const buf = images.get(req.url);
  if (!buf || req.method !== "GET") return res.writeHead(404).end();
  requests.push(req.url.slice(1));
  res.writeHead(200, {
    "Content-Type": req.url.endsWith(".png") ? "image/png" : "image/jpeg",
    "Content-Length": buf.length,
    "Connection": "close"
  }).end(buf);
});
server.listen(0, "127.0.0.1", () => {
  console.log(JSON.stringify({ port: server.address().port, expected }));
});
process.stdin.once("end", () => server.close(() => console.log(JSON.stringify({ requests }))));
process.stdin.resume();
