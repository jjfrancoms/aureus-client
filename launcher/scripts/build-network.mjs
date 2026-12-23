#!/usr/bin/env node
// Genera la red de servidores de Aureus a partir de la carpeta network/.
//
//   node scripts/build-network.mjs keygen
//       Crea un par de claves Ed25519. La privada va al secreto
//       AUREUS_NETWORK_SIGNING_KEY de GitHub; la pública, a
//       src-tauri/network.config.json.
//
//   node scripts/build-network.mjs build --source ../network --out ../dist-network --base-url URL
//       Resuelve los mods de Modrinth, calcula SHA-512 y tamaño de cada archivo,
//       escribe un manifiesto por servidor y un índice firmado.
//
//   node scripts/build-network.mjs verify --out ../dist-network --public-key CLAVE
//       Comprueba la firma y la cadena de hashes de una salida ya generada.
//
// Sin dependencias: solo módulos de Node 20+.

import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign, verify } from "node:crypto";
import { copyFile, mkdir, readdir, readFile, rm, stat, writeFile } from "node:fs/promises";
import { basename, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

export const SCHEMA = 1;
const MODRINTH_API = "https://api.modrinth.com/v2";
const USER_AGENT = "jjfrancoms/aureus-client network builder";
// Carpetas que el launcher acepta dentro de una instancia de servidor.
export const MANAGED_ROOTS = ["mods", "config", "resourcepacks", "shaderpacks"];
const MAX_IMAGE_BYTES = 2 * 1024 * 1024;
const MAX_VIDEO_BYTES = 10 * 1024 * 1024;
const MAX_NEWS = 20;
const ID_PATTERN = /^[a-z0-9][a-z0-9-]{0,39}$/;
const COLOR_PATTERN = /^#[0-9a-fA-F]{6}$/;
const LOADER_VERSION_PATTERN = /^[0-9A-Za-z.+-]{1,40}$/;
const MC_VERSION_PATTERN = /^[0-9A-Za-z._-]{1,32}$/;

export function sha512(bytes) {
  return createHash("sha512").update(bytes).digest("hex");
}

function fail(message) {
  throw new Error(message);
}

function parseArgs(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (!arg.startsWith("--")) continue;
    const key = arg.slice(2);
    const next = argv[index + 1];
    if (next === undefined || next.startsWith("--")) options[key] = true;
    else { options[key] = next; index += 1; }
  }
  return options;
}

// Nombre plano y seguro para un archivo publicado en la release "network".
// Incluye parte del hash: dos versiones del mismo archivo nunca chocan.
export function assetName(serverId, relativePath, hash) {
  // GitHub renombra los adjuntos con puntos seguidos o al inicio; si el
  // nombre cambia al subirlo, el índice apuntaría a un archivo inexistente.
  const safe = relativePath
    .replace(/[\\/]+/g, "__")
    .replace(/[^A-Za-z0-9._-]/g, "_")
    .replace(/\.{2,}/g, ".")
    .replace(/(^|_)\./g, "$1");
  return `${serverId}--${hash.slice(0, 12)}--${safe}`.slice(0, 200);
}

export function validateManagedPath(path) {
  const parts = path.split("/");
  if (
    path.length === 0 || path.length > 200 || path.includes("\\") || parts.length > 8 ||
    !MANAGED_ROOTS.includes(parts[0]) || parts.length < 2 ||
    parts.some(part => part === "" || part.startsWith(".") || part.endsWith(".download"))
  ) {
    fail(`Ruta no permitida: "${path}". Usa mods/, config/, resourcepacks/ o shaderpacks/.`);
  }
  return path;
}

// Memoria que el owner recomienda para su modpack. El launcher nunca usa más
// de la mitad de la RAM del equipo del jugador.
function validateMemory(memory, where) {
  if (memory === undefined || memory === null) return null;
  const recommendedMb = Number(memory.recommendedMb);
  const minimumMb = Number(memory.minimumMb ?? recommendedMb);
  const valid = value => Number.isInteger(value) && value >= 1024 && value <= 32768;
  if (!valid(recommendedMb) || !valid(minimumMb) || minimumMb > recommendedMb) {
    fail(`${where}: "memory" necesita recommendedMb y minimumMb entre 1024 y 32768, con el mínimo menor o igual al recomendado`);
  }
  return { recommendedMb, minimumMb };
}

function validateNews(news, where) {
  if (news === undefined) return [];
  if (!Array.isArray(news) || news.length > MAX_NEWS) fail(`${where}: "news" debe ser una lista de hasta ${MAX_NEWS} noticias`);
  return news.map((item, index) => {
    const title = String(item?.title ?? "").trim();
    const body = String(item?.body ?? "").trim();
    const date = String(item?.date ?? "").trim();
    if (!title || title.length > 120) fail(`${where}: la noticia ${index + 1} necesita un título de hasta 120 caracteres`);
    if (body.length > 2000) fail(`${where}: la noticia ${index + 1} supera 2000 caracteres`);
    if (date.length > 32) fail(`${where}: la fecha de la noticia ${index + 1} es demasiado larga`);
    return { title, body, date };
  });
}

async function walk(directory) {
  const entries = await readdir(directory, { withFileTypes: true }).catch(() => []);
  const files = [];
  for (const entry of entries) {
    const full = join(directory, entry.name);
    if (entry.isDirectory()) files.push(...await walk(full));
    else if (entry.isFile()) files.push(full);
  }
  return files.sort();
}

class Publisher {
  constructor(outDir, baseUrl) {
    this.outDir = outDir;
    this.baseUrl = baseUrl.endsWith("/") ? baseUrl : `${baseUrl}/`;
    this.assets = new Map();
  }

  async publishFile(sourcePath, name) {
    const bytes = await readFile(sourcePath);
    const hash = sha512(bytes);
    const asset = name(hash);
    if (!this.assets.has(asset)) {
      await copyFile(sourcePath, join(this.outDir, "assets", asset));
      this.assets.set(asset, true);
    }
    return { url: this.baseUrl + encodeURIComponent(asset), size: bytes.length, sha512: hash };
  }

  async publishBytes(bytes, asset) {
    await writeFile(join(this.outDir, "assets", asset), bytes);
    this.assets.set(asset, true);
    return { url: this.baseUrl + encodeURIComponent(asset), size: bytes.length, sha512: sha512(bytes) };
  }
}

// El logo es una imagen fija; el fondo también puede ser GIF, WebP animado o video.
async function publishImage(publisher, scopeId, baseDir, relativePath, label, kind = "logo") {
  if (relativePath === undefined || relativePath === null || relativePath === "") return null;
  const source = resolve(baseDir, String(relativePath));
  if (!source.startsWith(baseDir + sep)) fail(`${label}: la imagen debe estar dentro de su carpeta`);
  const info = await stat(source).catch(() => fail(`${label}: no existe ${relativePath}`));
  const video = /\.(mp4|webm)$/i.test(source);
  if (kind === "logo" && !/\.(png|jpe?g|webp)$/i.test(source)) fail(`${label}: usa PNG, JPG o WebP`);
  if (kind === "background" && !video && !/\.(png|jpe?g|webp|gif)$/i.test(source)) fail(`${label}: usa PNG, JPG, WebP, GIF, MP4 o WebM`);
  if (video && info.size > MAX_VIDEO_BYTES) fail(`${label}: ${relativePath} supera 10 MB`);
  if (!video && info.size > MAX_IMAGE_BYTES) fail(`${label}: ${relativePath} supera 2 MB`);
  return publisher.publishFile(source, hash => assetName(scopeId, `branding/${basename(source)}`, hash));
}

async function publishBranding(publisher, scopeId, baseDir, branding = {}, label) {
  const accent = branding.accent ?? null;
  if (accent !== null && !COLOR_PATTERN.test(accent)) fail(`${label}: "accent" debe ser un color como #f5b942`);
  return {
    accent,
    logo: await publishImage(publisher, scopeId, baseDir, branding.logo, `${label} (logo)`),
    background: await publishImage(publisher, scopeId, baseDir, branding.background, `${label} (fondo)`, "background"),
  };
}

async function modrinthJson(path, fetchImpl) {
  const response = await fetchImpl(`${MODRINTH_API}${path}`, { headers: { "User-Agent": USER_AGENT } });
  if (!response.ok) fail(`Modrinth respondió HTTP ${response.status} para ${path}`);
  return response.json();
}

// Elige la versión pedida (número, id o "latest") compatible con Fabric y la
// versión de Minecraft del servidor, y agrega sus dependencias obligatorias.
async function resolveModrinth(server, fetchImpl) {
  const resolved = new Map();
  const queue = (server.modrinth ?? []).map(entry => ({
    project: String(entry.project ?? "").trim(),
    version: String(entry.version ?? "latest").trim(),
    requestedBy: null,
  }));
  const loaders = encodeURIComponent(JSON.stringify([server.loader.type]));
  const games = encodeURIComponent(JSON.stringify([server.minecraft]));
  while (queue.length) {
    const item = queue.shift();
    if (!item.project) fail(`${server.id}: hay una entrada de Modrinth sin "project"`);
    const versions = await modrinthJson(`/project/${encodeURIComponent(item.project)}/version?loaders=${loaders}&game_versions=${games}`, fetchImpl);
    if (!Array.isArray(versions) || versions.length === 0) {
      fail(`${server.id}: ${item.project} no tiene versiones para Fabric ${server.minecraft}${item.requestedBy ? ` (lo necesita ${item.requestedBy})` : ""}`);
    }
    versions.sort((a, b) => String(b.date_published).localeCompare(String(a.date_published)));
    const chosen = item.version === "latest"
      ? versions.find(version => version.version_type === "release") ?? versions[0]
      : versions.find(version => version.version_number === item.version || version.id === item.version);
    if (!chosen) fail(`${server.id}: ${item.project} no tiene la versión "${item.version}" para Fabric ${server.minecraft}`);
    if (resolved.has(chosen.project_id)) continue;
    const file = chosen.files.find(candidate => candidate.primary) ?? chosen.files[0];
    if (!file?.hashes?.sha512) fail(`${server.id}: ${item.project} no publica SHA-512`);
    const url = new URL(file.url);
    if (url.protocol !== "https:" || url.hostname !== "cdn.modrinth.com") fail(`${server.id}: URL inesperada para ${item.project}`);
    resolved.set(chosen.project_id, {
      path: validateManagedPath(`mods/${file.filename}`),
      url: file.url,
      size: file.size,
      sha512: file.hashes.sha512.toLowerCase(),
      mode: "always",
      source: `modrinth:${item.project}@${chosen.version_number}`,
    });
    for (const dependency of chosen.dependencies ?? []) {
      if (dependency.dependency_type !== "required" || !dependency.project_id) continue;
      if (resolved.has(dependency.project_id)) continue;
      queue.push({ project: dependency.project_id, version: "latest", requestedBy: item.project });
    }
  }
  return [...resolved.values()];
}

async function collectLocalFiles(publisher, server, directory, mode) {
  const root = join(server.directory, directory);
  const files = [];
  for (const full of await walk(root)) {
    if (/^(leeme|readme)(\.|$)/i.test(basename(full))) continue;
    const path = validateManagedPath(relative(root, full).split(sep).join("/"));
    const published = await publisher.publishFile(full, hash => assetName(server.id, path, hash));
    files.push({ path, ...published, mode, source: directory });
  }
  return files;
}

async function readServer(sourceDir, id) {
  const directory = join(sourceDir, "servers", id);
  const raw = JSON.parse(await readFile(join(directory, "server.json"), "utf8"));
  if (!ID_PATTERN.test(id)) fail(`La carpeta "${id}" debe usar minúsculas, números y guiones (máx. 40)`);
  const name = String(raw.name ?? "").trim();
  if (!name || name.length > 48) fail(`${id}: "name" es obligatorio (máx. 48 caracteres)`);
  const address = String(raw.address ?? "").trim();
  if (!address || address.length > 260 || /\s/.test(address)) fail(`${id}: "address" es obligatorio, por ejemplo play.miservidor.net`);
  const minecraft = String(raw.minecraft ?? "").trim();
  if (!MC_VERSION_PATTERN.test(minecraft)) fail(`${id}: "minecraft" no es una versión válida`);
  const loader = { type: String(raw.loader?.type ?? "fabric"), version: String(raw.loader?.version ?? "").trim() };
  if (loader.type !== "fabric") fail(`${id}: por ahora solo se admite el loader "fabric"`);
  if (!LOADER_VERSION_PATTERN.test(loader.version)) fail(`${id}: indica loader.version, por ejemplo "0.19.3"`);
  return {
    id, directory, name, address, minecraft, loader,
    description: String(raw.description ?? "").trim().slice(0, 240),
    includeAureusMod: raw.includeAureusMod !== false,
    exclusiveMods: raw.exclusiveMods !== false,
    memory: validateMemory(raw.memory, id),
    modrinth: raw.modrinth ?? [],
    branding: raw.branding ?? {},
    news: validateNews(raw.news, id),
    mapUrl: validateMapUrl(raw.mapUrl, id),
  };
}

// Mapa en vivo opcional (squaremap, BlueMap, Dynmap…): solo páginas http(s).
function validateMapUrl(value, id) {
  if (value === undefined || value === null || String(value).trim() === "") return undefined;
  const text = String(value).trim();
  let url;
  try { url = new URL(text); } catch { fail(`${id}: "mapUrl" no es una dirección válida`); }
  if (text.length > 300 || !["http:", "https:"].includes(url.protocol) || !url.hostname || url.username || url.password) {
    fail(`${id}: "mapUrl" debe ser una página http(s), por ejemplo http://play.miservidor.net:8080`);
  }
  return text;
}

export async function buildNetwork({ sourceDir, outDir, baseUrl, privateKeyPem, sequence, fetchImpl = fetch, generatedAt }) {
  const network = JSON.parse(await readFile(join(sourceDir, "network.json"), "utf8"));
  const networkName = String(network.name ?? "").trim();
  if (!networkName || networkName.length > 48) fail(`network.json: "name" es obligatorio (máx. 48 caracteres)`);
  await rm(outDir, { recursive: true, force: true });
  await mkdir(join(outDir, "assets"), { recursive: true });
  const publisher = new Publisher(outDir, baseUrl);
  const serverIds = (await readdir(join(sourceDir, "servers"), { withFileTypes: true }))
    .filter(entry => entry.isDirectory() && !entry.name.startsWith("_"))
    .map(entry => entry.name)
    .sort();
  if (serverIds.length === 0) fail("No hay servidores en network/servers/ (las carpetas que empiezan con _ son ejemplos y se ignoran)");
  const servers = [];
  for (const id of serverIds) {
    const server = await readServer(sourceDir, id);
    const files = [
      ...await resolveModrinth(server, fetchImpl),
      ...await collectLocalFiles(publisher, server, "files", "always"),
      ...await collectLocalFiles(publisher, server, "defaults", "once"),
    ];
    const seen = new Set();
    for (const file of files) {
      const key = file.path.toLowerCase();
      if (seen.has(key)) fail(`${id}: ${file.path} aparece dos veces (Modrinth y archivos propios, o files/ y defaults/)`);
      seen.add(key);
    }
    files.sort((a, b) => a.path.localeCompare(b.path));
    const manifest = {
      schema: SCHEMA,
      id,
      minecraft: server.minecraft,
      loader: server.loader,
      includeAureusMod: server.includeAureusMod,
      exclusiveMods: server.exclusiveMods,
      memory: server.memory,
      files,
    };
    const manifestBytes = Buffer.from(`${JSON.stringify(manifest, null, 2)}\n`);
    const manifestRef = await publisher.publishBytes(manifestBytes, `server-${id}-${sha512(manifestBytes).slice(0, 12)}.json`);
    servers.push({
      id,
      name: server.name,
      description: server.description,
      address: server.address,
      minecraft: server.minecraft,
      manifest: manifestRef,
      branding: await publishBranding(publisher, id, server.directory, server.branding, id),
      news: server.news,
      fileCount: files.length,
      ...(server.mapUrl ? { mapUrl: server.mapUrl } : {}),
    });
  }
  const index = {
    schema: SCHEMA,
    sequence,
    generatedAt,
    name: networkName,
    branding: await publishBranding(publisher, "network", sourceDir, network.branding ?? {}, "network.json"),
    news: validateNews(network.news, "network.json"),
    servers,
  };
  const indexBytes = Buffer.from(`${JSON.stringify(index, null, 2)}\n`);
  const signature = sign(null, indexBytes, createPrivateKey(privateKeyPem));
  await writeFile(join(outDir, "network.json"), indexBytes);
  await writeFile(join(outDir, "network.json.sig"), `${signature.toString("base64")}\n`);
  return { index, assets: [...publisher.assets.keys()] };
}

export function publicKeyFromPrivate(privateKeyPem) {
  return createPublicKey(createPrivateKey(privateKeyPem)).export({ format: "jwk" }).x;
}

function publicKeyObject(publicKeyBase64Url) {
  return createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x: publicKeyBase64Url }, format: "jwk" });
}

function assetFromUrl(url) {
  return decodeURIComponent(new URL(url).pathname.split("/").pop());
}

export async function verifyNetwork({ outDir, publicKey }) {
  const indexBytes = await readFile(join(outDir, "network.json"));
  const signature = Buffer.from((await readFile(join(outDir, "network.json.sig"), "utf8")).trim(), "base64");
  if (!verify(null, indexBytes, publicKeyObject(publicKey), signature)) fail("La firma del índice no coincide con la clave pública del launcher: revisa que el secreto AUREUS_NETWORK_SIGNING_KEY y el \"publicKey\" de network.config.json salgan del mismo keygen");
  const index = JSON.parse(indexBytes);
  let files = 0;
  for (const server of index.servers) {
    const manifestBytes = await readFile(join(outDir, "assets", assetFromUrl(server.manifest.url)));
    if (sha512(manifestBytes) !== server.manifest.sha512) fail(`El manifiesto de ${server.id} no coincide con el índice`);
    const manifest = JSON.parse(manifestBytes);
    for (const file of manifest.files) {
      validateManagedPath(file.path);
      if (!/^[0-9a-f]{128}$/.test(file.sha512)) fail(`${server.id}: hash inválido para ${file.path}`);
      const bytes = await readFile(join(outDir, "assets", assetFromUrl(file.url))).catch(() => null);
      if (bytes && sha512(bytes) !== file.sha512) fail(`${server.id}: ${file.path} no coincide con su hash`);
      files += 1;
    }
  }
  return { servers: index.servers.length, files };
}

async function main() {
  const [command, ...rest] = process.argv.slice(2);
  const options = parseArgs(rest);
  if (command === "keygen") {
    const { privateKey } = generateKeyPairSync("ed25519");
    const pem = privateKey.export({ format: "pem", type: "pkcs8" });
    console.log("CLAVE PRIVADA (cópiala completa al secreto AUREUS_NETWORK_SIGNING_KEY; no la compartas ni la subas al repositorio):\n");
    console.log(pem);
    console.log(`CLAVE PÚBLICA (pégala en launcher/src-tauri/network.config.json, campo "publicKey"):\n\n${publicKeyFromPrivate(pem)}\n`);
    return;
  }
  if (command === "build") {
    const privateKeyPem = process.env.AUREUS_NETWORK_SIGNING_KEY;
    if (!privateKeyPem) fail("Falta el secreto AUREUS_NETWORK_SIGNING_KEY");
    const baseUrl = options["base-url"] ?? (process.env.GITHUB_REPOSITORY
      ? `https://github.com/${process.env.GITHUB_REPOSITORY}/releases/download/network/`
      : fail("Indica --base-url"));
    const sequence = Number(options.sequence ?? Math.floor(Date.now() / 1000));
    if (!Number.isSafeInteger(sequence) || sequence <= 0) fail("--sequence debe ser un entero positivo");
    const result = await buildNetwork({
      sourceDir: resolve(options.source ?? "../network"),
      outDir: resolve(options.out ?? "../dist-network"),
      baseUrl,
      privateKeyPem,
      sequence,
      generatedAt: new Date(sequence * 1000).toISOString(),
    });
    console.log(`Red "${result.index.name}" generada: ${result.index.servers.length} servidores, ${result.assets.length} archivos para publicar.`);
    for (const server of result.index.servers) console.log(`  · ${server.name} (${server.id}): ${server.fileCount} archivos, Minecraft ${server.minecraft}`);
    console.log(`Clave pública que debe tener el launcher: ${publicKeyFromPrivate(privateKeyPem)}`);
    return;
  }
  if (command === "verify") {
    const publicKey = options["public-key"] ?? JSON.parse(await readFile(resolve(options.config ?? "src-tauri/network.config.json"), "utf8")).publicKey;
    if (!publicKey) fail("launcher/src-tauri/network.config.json no tiene \"publicKey\": pega ahí la clave pública que te dio npm run network:keygen");
    const result = await verifyNetwork({ outDir: resolve(options.out ?? "../dist-network"), publicKey });
    console.log(`Firma y hashes correctos: ${result.servers} servidores, ${result.files} archivos.`);
    return;
  }
  console.log("Uso: build-network.mjs keygen | build [--source DIR --out DIR --base-url URL] | verify [--out DIR --public-key CLAVE]");
  process.exitCode = command ? 1 : 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch(error => {
    console.error(`Error: ${error.message}`);
    process.exit(1);
  });
}
