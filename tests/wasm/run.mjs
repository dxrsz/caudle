import { readFileSync } from "node:fs";
const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), {});
const { memory, run, run_len, run_fault } = instance.exports;
const ptr = run();
const pages = memory.buffer.byteLength / 65536;
process.stdout.write(new TextDecoder().decode(new Uint8Array(memory.buffer, ptr, run_len())));
console.log(`memory pages under 64: ${pages < 64}`);
let stopped = false;
try { run_fault(); } catch (e) { stopped = e instanceof WebAssembly.RuntimeError; }
console.log(`a fault stops the call: ${stopped}`);
