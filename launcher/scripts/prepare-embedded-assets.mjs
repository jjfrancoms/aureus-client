import { createHash } from "node:crypto";
import { copyFile, mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const launcherDirectory = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repositoryDirectory = resolve(launcherDirectory, "..");
const outputDirectory = resolve(repositoryDirectory, "outputs");

// Cada recurso externo se fija por SHA-256. Si el archivo publicado cambia,
// la compilación falla en lugar de empaquetar un binario distinto.
const assets = [
  {
    name: "fabric-installer-1.1.2.jar",
    url: "https://maven.fabricmc.net/net/fabricmc/fabric-installer/1.1.2/fabric-installer-1.1.2.jar",
    sha256: "61e035bf7bf70153e127440ce34de47c9036f0a2d0c65d1529454bd35ceefe4f",
  },
];

await mkdir(outputDirectory, { recursive: true });
const gradleProperties = await readFile(resolve(repositoryDirectory, "gradle.properties"), "utf8");
const modVersion = gradleProperties.match(/^mod_version=(.+)$/m)?.[1]?.trim();
if (!modVersion) throw new Error("No se encontró mod_version en gradle.properties");
await copyFile(
  resolve(repositoryDirectory, `build/libs/aureus-client-${modVersion}.jar`),
  resolve(outputDirectory, "aureus-client-minecraft-1.21.11.jar"),
);

for (const asset of assets) {
  const response = await fetch(asset.url);
  if (!response.ok) throw new Error(`No se pudo descargar ${asset.name}: HTTP ${response.status}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  const actual = createHash("sha256").update(bytes).digest("hex");
  if (!asset.sha256) {
    throw new Error(`${asset.name} no tiene un SHA-256 fijado. Valor descargado: ${actual}`);
  }
  if (actual !== asset.sha256) {
    throw new Error(`SHA-256 inválido para ${asset.name}: se esperaba ${asset.sha256} y se obtuvo ${actual}`);
  }
  await writeFile(resolve(outputDirectory, asset.name), bytes);
}

console.log("Recursos integrados de Aureus preparados.");
