// usage: node run.mjs MODULE.wasm [BUNDLE [CHANGED_BUNDLE [RESHAPED_BUNDLE]]]
import { readFileSync } from "node:fs";
const [wasm, ...bundles] = process.argv.slice(2);
const { instance } = await WebAssembly.instantiate(readFileSync(wasm), {});
const x = instance.exports;
const log = () => {
  const text = new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.log_ptr(), x.log_len()));
  x.log_clear();
  return text;
};
const load = (file) => {
  const bytes = readFileSync(file);
  const at = x.buffer(bytes.length);
  new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
  return x.load_bundle(at, bytes.length) === 1;
};

if (bundles[0]) console.log(`definitions loaded: ${load(bundles[0])}`);
x.run();
process.stdout.write(log());
console.log(`memory pages under 300: ${x.memory.buffer.byteLength / 65536 < 300}`);

if (bundles[1]) {
  // New definitions into the same running instance: no rebuild, no restart.
  console.log(`changed definitions loaded: ${load(bundles[1])}`);
  x.run();
  process.stdout.write(log().split("\n").slice(0, 4).join("\n") + "\n");
}
if (bundles[2]) {
  // A function whose shape changed is refused, and the old ones keep running.
  console.log(`reshaped definitions loaded: ${load(bundles[2])}`);
  process.stdout.write(log());
  x.run();
  process.stdout.write(log().split("\n").slice(0, 1).join("\n") + "\n");
}

let stopped = false;
try { x.run_fault(); } catch (e) { stopped = e instanceof WebAssembly.RuntimeError; }
console.log(`a fault stops the call: ${stopped}`);
process.stdout.write(log());

try { x.run_too_deep(); } catch (e) {}
process.stdout.write(log());

// A page will see faults now and then. They must not use the module up.
for (let i = 0; i < 3000; i++) { try { x.run_fault(); } catch (e) {} }
x.log_clear();
let alive = true;
try { x.run(); } catch (e) { alive = false; }
console.log(`still working after 3000 faults: ${alive && log().startsWith('("APPLE FIG PEAR", 16)')}`);
console.log(`memory pages under 512: ${x.memory.buffer.byteLength / 65536 < 512}`);
