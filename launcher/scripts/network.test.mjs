// Pruebas del generador de la red: node --test scripts/network.test.mjs
import assert from "node:assert/strict";
import { cp, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { assetName, buildNetwork, publicKeyFromPrivate, sha512, validateManagedPath, verifyNetwork } from "./build-network.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const fixture = join(here, "fixtures", "network");
// Clave SOLO para pruebas. Nunca se usa para publicar la red real.
export const TEST_PRIVATE_KEY = `-----BEGIN PRIVATE KEY-----
MC4CAQAwBQYDK2VwBCIEIH4+BuQpTdWpKFGrQcR+Yc/lVqUM/Vdg+mOost3m0p4H
-----END PRIVATE KEY-----
`;

const sodiumHash = "a".repeat(128);
const fabricApiHash = "b".repeat(128);
function fakeModrinth(url) {
  const path = new URL(url).pathname;
  const reply = body => ({ ok: true, status: 200, json: async () => body });
  if (path.endsWith("/project/sodium/version")) {
    return reply([
      { id: "old", project_id: "AANobbMI", version_number: "0.6.0", version_type: "release", date_published: "2026-01-01", dependencies: [], files: [] },
      { id: "new", project_id: "AANobbMI", version_number: "0.7.0", version_type: "release", date_published: "2026-06-01",
        dependencies: [{ dependency_type: "required", project_id: "P7dR8mSH" }, { dependency_type: "optional", project_id: "opt" }],
        files: [{ primary: true, filename: "sodium-0.7.0.jar", url: "https://cdn.modrinth.com/data/AANobbMI/sodium-0.7.0.jar", size: 10, hashes: { sha512: sodiumHash } }] },
    ]);
  }
  if (path.endsWith("/project/P7dR8mSH/version")) {
    return reply([{ id: "fa", project_id: "P7dR8mSH", version_number: "0.141.6", version_type: "release", date_published: "2026-05-01", dependencies: [],
      files: [{ primary: true, filename: "fabric-api-0.141.6.jar", url: "https://cdn.modrinth.com/data/P7dR8mSH/fabric-api.jar", size: 20, hashes: { sha512: fabricApiHash } }] }]);
  }
  return { ok: false, status: 404, json: async () => ({}) };
}

async function build(outDir, sequence = 1765480000) {
  return buildNetwork({
    sourceDir: fixture,
    outDir,
    baseUrl: "https://github.com/jjfrancoms/aureus-client/releases/download/network/",
    privateKeyPem: TEST_PRIVATE_KEY,
    sequence,
    generatedAt: new Date(sequence * 1000).toISOString(),
    fetchImpl: async url => fakeModrinth(url),
  });
}

test("genera un índice firmado con la cadena de hashes completa", async () => {
  const out = await mkdtemp(join(tmpdir(), "aureus-network-"));
  try {
    const { index } = await build(out);
    assert.equal(index.servers.length, 1, "las carpetas con _ se ignoran");
    const result = await verifyNetwork({ outDir: out, publicKey: publicKeyFromPrivate(TEST_PRIVATE_KEY) });
    assert.deepEqual(result, { servers: 1, files: 4 });
    const lobby = index.servers[0];
    assert.equal(lobby.address, "lobby.example.net:25570");
    assert.equal(lobby.branding.accent, "#3fb68b");
    assert.ok(index.branding.logo.url.endsWith(encodeURIComponent(assetName("network", "branding/logo.png", index.branding.logo.sha512))));
    const manifest = JSON.parse(await readFile(join(out, "assets", decodeURIComponent(lobby.manifest.url.split("/").pop()))));
    assert.deepEqual(manifest.files.map(file => [file.path, file.mode]), [
      ["config/opciones.properties", "once"],
      ["mods/fabric-api-0.141.6.jar", "always"],
      ["mods/propio.jar", "always"],
      ["mods/sodium-0.7.0.jar", "always"],
    ]);
    assert.deepEqual(manifest.memory, { recommendedMb: 6144, minimumMb: 4096 });
    const local = manifest.files.find(file => file.path === "mods/propio.jar");
    assert.equal(local.sha512, sha512(Buffer.from("local mod bytes")));
  } finally {
    await rm(out, { recursive: true, force: true });
  }
});

test("rechaza una firma de otra clave y un manifiesto alterado", async () => {
  const out = await mkdtemp(join(tmpdir(), "aureus-network-"));
  try {
    const { index } = await build(out);
    await assert.rejects(verifyNetwork({ outDir: out, publicKey: "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo" }), /firma/);
    const manifestFile = join(out, "assets", decodeURIComponent(index.servers[0].manifest.url.split("/").pop()));
    await writeFile(manifestFile, (await readFile(manifestFile, "utf8")).replace("propio.jar", "otro.jar"));
    await assert.rejects(verifyNetwork({ outDir: out, publicKey: publicKeyFromPrivate(TEST_PRIVATE_KEY) }), /no coincide/);
  } finally {
    await rm(out, { recursive: true, force: true });
  }
});

test("solo acepta rutas dentro de las carpetas gestionadas", () => {
  for (const bad of ["../mods/a.jar", "mods/../../a.jar", "saves/mundo.dat", "mods", "mods/.oculto.jar", "options.txt", "mods\\a.jar", "/mods/a.jar"]) {
    assert.throws(() => validateManagedPath(bad), /Ruta no permitida/, bad);
  }
  assert.equal(validateManagedPath("config/sodium/opciones.json"), "config/sodium/opciones.json");
});

test("los nombres publicados no tienen puntos que GitHub cambiaría", () => {
  const hash = "0123456789abcdef";
  assert.equal(assetName("network", "branding/16 jul 2026, 11_45_00 a.m..png", hash), "network--0123456789ab--branding__16_jul_2026__11_45_00_a.m.png");
  assert.equal(assetName("lobby", "config/.oculto/a.json", hash), "lobby--0123456789ab--config__oculto__a.json");
  assert.equal(assetName("lobby", "mods/sodium-0.6.jar", hash), "lobby--0123456789ab--mods__sodium-0.6.jar");
});

test("el fondo acepta GIF y video; el logo solo imágenes fijas", async () => {
  const source = await mkdtemp(join(tmpdir(), "aureus-media-src-"));
  const out = await mkdtemp(join(tmpdir(), "aureus-media-out-"));
  try {
    await cp(fixture, source, { recursive: true });
    await writeFile(join(source, "branding", "fondo.gif"), Buffer.from("GIF89a fondo"));
    await writeFile(join(source, "branding", "fondo.mp4"), Buffer.concat([Buffer.from([0, 0, 0, 24]), Buffer.from("ftypisom video")]));
    const config = JSON.parse(await readFile(join(fixture, "network.json"), "utf8"));
    const run = async branding => {
      await writeFile(join(source, "network.json"), JSON.stringify({ ...config, branding: { ...config.branding, ...branding } }));
      return buildNetwork({ sourceDir: source, outDir: out, baseUrl: "https://github.com/jjfrancoms/aureus-client/releases/download/network/",
        privateKeyPem: TEST_PRIVATE_KEY, sequence: 1765480000, generatedAt: new Date(0).toISOString(), fetchImpl: async url => fakeModrinth(url) });
    };
    for (const background of ["branding/fondo.gif", "branding/fondo.mp4"]) {
      const { index } = await run({ background });
      assert.ok(index.branding.background.url.includes("fondo"), background);
    }
    await assert.rejects(run({ logo: "branding/fondo.gif" }), /PNG, JPG o WebP/);
  } finally {
    await rm(source, { recursive: true, force: true });
    await rm(out, { recursive: true, force: true });
  }
});

test("el mapa en vivo es opcional y solo acepta páginas http(s)", async () => {
  const source = await mkdtemp(join(tmpdir(), "aureus-map-src-"));
  const out = await mkdtemp(join(tmpdir(), "aureus-map-out-"));
  try {
    await cp(fixture, source, { recursive: true });
    const file = join(source, "servers", "lobby", "server.json");
    const server = JSON.parse(await readFile(file, "utf8"));
    const run = async mapUrl => {
      await writeFile(file, JSON.stringify({ ...server, mapUrl }));
      return buildNetwork({ sourceDir: source, outDir: out, baseUrl: "https://github.com/jjfrancoms/aureus-client/releases/download/network/",
        privateKeyPem: TEST_PRIVATE_KEY, sequence: 1765480000, generatedAt: new Date(0).toISOString(), fetchImpl: async url => fakeModrinth(url) });
    };
    assert.equal((await run("http://lobby.example.net:8080")).index.servers[0].mapUrl, "http://lobby.example.net:8080");
    assert.ok(!("mapUrl" in (await run("")).index.servers[0]), "sin mapa no se añade el campo");
    await assert.rejects(run("javascript:alert(1)"), /mapUrl/);
    await assert.rejects(run("http://user:pass@example.net"), /mapUrl/);
  } finally {
    await rm(source, { recursive: true, force: true });
    await rm(out, { recursive: true, force: true });
  }
});

// Regenera la muestra que usan las pruebas de Rust: node scripts/network.test.mjs --write-fixture
if (process.argv.includes("--write-fixture")) {
  const target = resolve(here, "..", "src-tauri", "tests-data", "network");
  await rm(target, { recursive: true, force: true });
  await build(target);
  console.log(`Muestra escrita en ${target}. Clave pública de prueba: ${publicKeyFromPrivate(TEST_PRIVATE_KEY)}`);
}
