// Runs a test program built for wasm32-wasip1 on Node (node:wasi), so that the suites of
// openecraft-base run on wasm without wasmtime:
//
//   CARGO_TARGET_WASM32_WASIP1_RUNNER="node $PWD/crates/openecraft-base/tests-wasi-runner.mjs" \
//     cargo test -p openecraft-base --target wasm32-wasip1 format_lang
//
// The path is absolute because cargo starts the runner in the folder of the crate. Cargo calls it with the path of the .wasm file and the arguments of the test program.
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";

const [file, ...args] = process.argv.slice(2);
if (!file) {
  console.error("usage: node tests-wasi-runner.mjs <test.wasm> [test arguments]");
  process.exit(2);
}

const wasi = new WASI({
  version: "preview1",
  args: [file, ...args],
  env: process.env,
  preopens: { ".": "." },
  returnOnExit: true,
});
const module = await WebAssembly.compile(await readFile(file));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);
