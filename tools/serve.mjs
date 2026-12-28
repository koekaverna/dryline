// Local web server for the browser build, with Brotli like a real host.
// Usage: node tools/serve.mjs [folder] [port]
import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { extname, join, normalize, resolve, sep } from "node:path";
import { brotliCompress, constants } from "node:zlib";
import { promisify } from "node:util";

const root = resolve(process.argv[2] ?? "dist");
const port = Number(process.argv[3] ?? 8080);
const compress = promisify(brotliCompress);
const types = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".wasm": "application/wasm",
  ".png": "image/png",
  ".glb": "model/gltf-binary",
  ".wesl": "text/plain; charset=utf-8",
  ".wgsl": "text/plain; charset=utf-8",
};
const cache = new Map();

async function load(path) {
  const { mtimeMs } = await stat(path);
  const known = cache.get(path);
  if (known?.mtimeMs === mtimeMs) return known;
  const raw = await readFile(path);
  const packed = await compress(raw, { params: { [constants.BROTLI_PARAM_QUALITY]: 5 } });
  const entry = { mtimeMs, raw, packed };
  cache.set(path, entry);
  return entry;
}

createServer(async (request, response) => {
  try {
    const url = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
    const path = normalize(join(root, url.endsWith("/") ? url + "index.html" : url));
    if (path !== root && !path.startsWith(root + sep)) throw new Error("outside root");
    const { raw, packed } = await load(path);
    const brotli = (request.headers["accept-encoding"] ?? "").includes("br");
    response.writeHead(200, {
      "content-type": types[extname(path)] ?? "application/octet-stream",
      "cache-control": "no-cache",
      ...(brotli && { "content-encoding": "br" }),
    });
    response.end(brotli ? packed : raw);
  } catch {
    response.writeHead(404).end("not found");
  }
}).listen(port, "127.0.0.1", () => console.log(`http://localhost:${port} serves ${root}`));
