// usage: node run.mjs MODULE.wasm
// Calls the program three times in one instance (a page calls again and again) and
// prints what each call printed; a fault's message goes to stderr.
import { readFileSync } from "node:fs";
const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), {});
const x = instance.exports;
const call = () => {
  x.said_clear();
  try { x.run(); } catch (e) {}
  return new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.said_ptr(), x.said_len()));
};
const first = call();
let second = call();
if (second === first) second = call();
const [out, fault] = first.split("\u0001");
process.stdout.write(out);
if (second !== first) process.stderr.write("a later call differs from the first:\n" + second.slice(0, 2000) + "\n");
if (fault !== undefined) { process.stderr.write(fault); process.exit(2); }
