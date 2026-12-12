// Plays the built page's game without a browser: starts a round, lets every
// word land, starts another. usage: node check.mjs site/glyphfall.wasm
import { readFileSync } from "node:fs";
const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), {});
const game = instance.exports;
const frame = (keys) => {
  new Uint8Array(game.memory.buffer, game.keys(), 64).set(new TextEncoder().encode(keys));
  game.frame(keys.length, 5);
};
try {
  for (let f = 0; f < 6000; f++) frame(f % 2500 === 3 ? "\n" : "");
} catch (e) {
  console.log("FAIL " + new TextDecoder().decode(new Uint8Array(game.memory.buffer, game.said_ptr(), game.said_len())));
  process.exit(1);
}
const shown = new Uint8Array(game.memory.buffer, game.pixels(), 480 * 300 * 4);
const lit = shown.some((b, i) => i % 4 < 3 && b > 100);
const pages = game.memory.buffer.byteLength / 65536;
console.log(lit && pages < 400 ? "ok" : `FAIL lit ${lit}, ${pages} pages of memory`);
process.exit(lit && pages < 400 ? 0 : 1);
