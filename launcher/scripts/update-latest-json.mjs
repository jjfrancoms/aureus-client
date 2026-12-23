// Actualiza las entradas de Windows de latest.json (el manifiesto del
// actualizador de Tauri) con los instaladores firmados por SignPath.
//
// Uso: node update-latest-json.mjs <latest.json> <carpeta-firmada> <owner/repo> <tag>
//
// Firmar con Authenticode cambia los bytes del instalador, así que la firma
// del actualizador (.sig) se vuelve a generar después y hay que publicarla aquí.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [manifestPath, signedDirectory, repository, tag] = process.argv.slice(2);
if (!manifestPath || !signedDirectory || !repository || !tag) {
  console.error("Uso: node update-latest-json.mjs <latest.json> <carpeta-firmada> <owner/repo> <tag>");
  process.exit(1);
}

const files = readdirSync(signedDirectory);
const pick = (suffix) => {
  const matches = files.filter((name) => name.endsWith(suffix));
  if (matches.length !== 1) {
    throw new Error(`Se esperaba un solo archivo *${suffix} en ${signedDirectory}, hay ${matches.length}`);
  }
  return matches[0];
};

const entryFor = (name) => ({
  signature: readFileSync(join(signedDirectory, `${name}.sig`), "utf8").trim(),
  url: `https://github.com/${repository}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(name)}`,
});

const nsis = entryFor(pick("-setup.exe"));
const msi = entryFor(pick(".msi"));

const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
manifest.platforms ??= {};
// Igual que tauri-action con updaterJsonPreferNsis: la clave genérica de
// Windows apunta al instalador normal (setup.exe), no al MSI.
manifest.platforms["windows-x86_64"] = nsis;
manifest.platforms["windows-x86_64-msi"] = msi;
manifest.platforms["windows-x86_64-nsis"] = nsis;
writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`latest.json actualizado con ${Object.keys(manifest.platforms).length} plataformas.`);
