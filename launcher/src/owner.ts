// Panel de owner: edita la carpeta network/ del repositorio y la publica con
// un solo commit. La Action "Publish server network" firma y publica; aquí
// nunca se maneja la clave privada.
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

type OwnerStatus = { connected: boolean; login: string | null; repository: string | null; error: string | null };
type OwnerFile = { path: string; size: number };
type OwnerRun = { status: string; conclusion: string | null; createdAt: string | null; url: string | null; headSha: string | null };
type OwnerServerData = { id: string; config: ServerConfig; files: OwnerFile[] };
type OwnerNetwork = { branch: string; baseSha: string; network: NetworkConfig; servers: OwnerServerData[]; brandingFiles: OwnerFile[]; lastRun: OwnerRun | null };
type News = { title: string; body: string; date: string };
type Branding = { accent?: string | null; logo?: string | null; background?: string | null };
type ModEntry = { project: string; version: string };
type NetworkConfig = { name: string; branding?: Branding; news?: News[]; [key: string]: unknown };
type ServerConfig = {
  name: string; description?: string; address: string; minecraft: string;
  loader: { type: string; version: string };
  memory?: { recommendedMb: number; minimumMb: number };
  includeAureusMod?: boolean; exclusiveMods?: boolean;
  modrinth?: ModEntry[]; branding?: Branding; news?: News[]; mapUrl?: string;
  [key: string]: unknown;
};
type ModVersion = { id: string; versionNumber: string; versionType: string; datePublished: string };
type ModrinthHit = { project_id: string; slug: string; title: string; description: string; downloads: number; icon_url?: string | null };
type LoaderVersion = { version: string; stable: boolean };
type ModProject = { slug: string; title: string; iconUrl: string | null };
type GameVersion = { id: string; versionType: string };
type Upload = { path: string; contentBase64: string; size: number };
type PingStatus = { online: boolean; latencyMs: number | null; version: string; playersOnline: number; playersMax: number; error: string | null };
type Hooks = {
  notice: (message: string, tone?: "neutral" | "success" | "error") => void;
  toast: (message: string, tone?: "success" | "error") => void;
  openView: (view: "owner" | "settings") => void;
  // Logo y fondo que ya ven los jugadores (data: URL), para la vista previa.
  publishedBranding: () => { logo: string | null; background: string | null };
  publishedServer: (id: string) => { logo: string | null; background: string | null };
  // Muestra el Inicio con la apariencia del borrador hasta que se sale.
  previewHome: (branding: HomeBranding, focus: "logo" | "background") => void;
};
export type HomeBranding = { name: string; accent: string | null; logo: string | null; background: string | null };

const el = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const GITHUB_TOKEN_PAGE = "https://github.com/settings/personal-access-tokens/new";
const SERVER_ID = /^[a-z0-9][a-z0-9-]{0,39}$/;
// Clave temporal de un servidor nuevo sin guardar: no es un identificador válido, nunca se publica.
const NEW_KEY = "_nuevo";
const isBranding = (path: string) => path.startsWith("branding/") || /^servers\/[^/]+\/branding\//.test(path);
// Archivos propios: "files/" se mantiene siempre igual que lo publicado;
// "defaults/" se copia una vez y luego respeta los cambios del jugador.
const FILE_GROUPS: { prefix: string; label: string; help: string; folders: string[] }[] = [
  { prefix: "files", label: "Siempre igual", help: "Se instala tal cual y se repone si el jugador lo cambia o lo borra.", folders: ["mods", "config", "resourcepacks", "shaderpacks"] },
  { prefix: "defaults", label: "Solo la primera vez", help: "Se copia si el jugador no lo tiene; después respeta sus cambios.", folders: ["config", "resourcepacks", "shaderpacks"] },
];

// Nombre e icono de cada mod de Modrinth, para no mostrar solo su identificador.
const modInfo = new Map<string, { title: string; iconUrl: string | null }>();
const modInfoAsked = new Set<string>();
let gameVersions: GameVersion[] | null = null;

let hooks: Hooks;
let status: OwnerStatus = { connected: false, login: null, repository: null, error: null };
let original: OwnerNetwork | null = null;
let network: NetworkConfig | null = null;
let servers = new Map<string, OwnerServerData & { isNew?: boolean }>();
let deleted = new Set<string>();
let uploads = new Map<string, Upload>();
let removed = new Set<string>();
let editing: { id: string; snapshot: string; isNew: boolean; uploads: Map<string, Upload>; removed: Set<string>; baseline?: string } | null = null;
let loading = false;

// Pequeño ayudante para crear nodos sin innerHTML: todo texto entra como texto.
function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Record<string, unknown> = {}, ...children: (Node | string | null | false | undefined)[]) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === "class") node.className = String(value);
    else if (key === "text") node.textContent = String(value);
    else if (key.startsWith("on") && typeof value === "function") node.addEventListener(key.slice(2), value as EventListener);
    else if (key in node) (node as unknown as Record<string, unknown>)[key] = value;
    else node.setAttribute(key, String(value));
  }
  for (const child of children) if (child) node.append(child);
  return node;
}
const kicker = (text: string) => h("span", { class: "panel-kicker", text });
const titleBlock = (k: string, title: string) => h("div", {}, kicker(k), h("h3", { text: title }));
const button = (label: string, kind: "primary" | "secondary" | "danger", onclick: () => void, extra: Record<string, unknown> = {}) =>
  h("button", { class: kind === "danger" ? "secondary danger-action" : kind, text: label, type: "button", onclick, ...extra });
const field = (label: string, input: HTMLElement, hint?: string) => h("div", { class: "library-select" }, h("label", { text: label }), input, hint ? h("small", { text: hint }) : null);
const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value));
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const sizeLabel = (bytes: number) => bytes >= 1048576 ? `${(bytes / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`;

function input(value: string, oninput: (value: string) => void, props: Record<string, unknown> = {}) {
  const node = h("input", { value, ...props }) as HTMLInputElement;
  node.addEventListener("input", () => oninput(node.value));
  return node;
}

function checkbox(checked: boolean, onchange: (value: boolean) => void) {
  const node = h("input", { type: "checkbox", checked }) as HTMLInputElement;
  node.addEventListener("change", () => onchange(node.checked));
  return node;
}

function readBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",", 2)[1] ?? "");
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

// Logo y fondo se guardan como logo.png o fondo.webp, sin importar cómo se
// llamaba el archivo en el equipo del owner.
function brandingName(key: "logo" | "background", original: string) {
  const ext = (original.split(".").pop() ?? "png").toLowerCase().replace("jpeg", "jpg");
  return `${key === "logo" ? "logo" : "fondo"}.${ext}`;
}

function safeFileName(name: string) {
  return name.replace(/[\\/]/g, "_").replace(/^\.+/, "").trim().slice(0, 120);
}

function filePicker(accept: string, multiple: boolean, onfiles: (files: File[]) => void, label: string, kind: "primary" | "secondary" = "secondary") {
  const picker = h("input", { type: "file", accept, multiple, hidden: true }) as HTMLInputElement;
  picker.addEventListener("change", () => { onfiles([...(picker.files ?? [])]); picker.value = ""; });
  return h("span", {}, picker, button(label, kind, () => picker.click()));
}

const MEDIA_TYPES: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", webp: "image/webp", gif: "image/gif", mp4: "video/mp4", webm: "video/webm" };

// Lo que se ve en «Vista previa»: el archivo recién elegido o, si no cambió,
// el que ya está publicado.
function brandingPreview(key: "logo" | "background"): string | null {
  const path = network?.branding?.[key];
  if (!path) return null;
  const upload = uploads.get(path);
  if (upload) {
    const type = MEDIA_TYPES[path.split(".").pop()?.toLowerCase() ?? ""];
    return type ? `data:${type};base64,${upload.contentBase64}` : null;
  }
  if (path !== original?.network.branding?.[key]) return null;
  return hooks.publishedBranding()[key];
}

// Igual que brandingPreview, para el logo o el fondo de un servidor.
function serverBrandingPreview(id: string, config: ServerConfig, key: "logo" | "background"): string | null {
  const ref = config.branding?.[key];
  if (!ref) return null;
  const upload = uploads.get(`servers/${id}/${ref}`);
  if (upload) {
    const type = MEDIA_TYPES[String(ref).split(".").pop()?.toLowerCase() ?? ""];
    return type ? `data:${type};base64,${upload.contentBase64}` : null;
  }
  if (ref !== original?.servers.find(item => item.id === id)?.config.branding?.[key]) return null;
  return hooks.publishedServer(id)[key];
}

// Abre el Inicio tal como lo verán los jugadores con el borrador actual:
// nombre, color, logo y fondo juntos.
function previewHome(focus: "logo" | "background") {
  if (!network) return;
  hooks.previewHome({
    name: network.name ?? "",
    accent: network.branding?.accent ?? null,
    logo: brandingPreview("logo"),
    background: brandingPreview("background"),
  }, focus);
}

function openGitHub(url: string | null | undefined) {
  if (url && url.startsWith("https://github.com/")) void openUrl(url);
}

// ── Estado de conexión ─────────────────────────────────────────────────────
function applyStatus() {
  const nav = el<HTMLButtonElement>("#owner-nav");
  nav.hidden = !status.connected;
  const card = el("#owner-connect-card");
  card.classList.toggle("advanced-only", !status.connected);
  // Ya conectado, el panel está en la pestaña Owner; aquí solo se ofrece conectar.
  card.hidden = status.connected;
  el("#owner-connect-title").textContent = status.connected ? `Conectado como ${status.login}` : "Administra tu red desde aquí";
  el("#owner-connect-copy").textContent = status.connected
    ? `Puedes editar ${status.repository} y publicar cambios para tus jugadores.`
    : status.error ?? "Conecta tu cuenta de GitHub para editar tus servidores y publicarlos. Tus jugadores no ven esta sección.";
  el("#owner-connect").textContent = status.connected ? "Abrir panel" : "Conectar GitHub";
}

async function refreshStatus() {
  try { status = await invoke<OwnerStatus>("owner_status"); } catch (error) { status = { connected: false, login: null, repository: null, error: String(error) }; }
  applyStatus();
}

function openTokenDialog() {
  const dialog = el<HTMLDialogElement>("#owner-token-dialog");
  el<HTMLInputElement>("#owner-token").value = "";
  el("#owner-token-error").textContent = "";
  el("#owner-token-repo").textContent = status.repository ?? "el repositorio de tu red";
  dialog.showModal();
}

async function connect() {
  const tokenInput = el<HTMLInputElement>("#owner-token");
  const submit = el<HTMLButtonElement>("#owner-token-submit");
  submit.disabled = true;
  el("#owner-token-error").textContent = "Comprobando el acceso…";
  try {
    status = await invoke<OwnerStatus>("owner_connect", { token: tokenInput.value });
    tokenInput.value = "";
    el<HTMLDialogElement>("#owner-token-dialog").close();
    applyStatus();
    hooks.toast(`Conectado como ${status.login}.`);
    hooks.openView("owner");
  } catch (error) {
    el("#owner-token-error").textContent = String(error);
  } finally {
    submit.disabled = false;
  }
}

async function disconnect() {
  try { await invoke("owner_disconnect"); } catch (error) { hooks.notice(String(error), "error"); return; }
  status = { connected: false, login: null, repository: status.repository, error: null };
  original = null; network = null; servers.clear(); resetDraft();
  applyStatus();
  hooks.openView("settings");
  hooks.toast("Se borró el acceso de GitHub de este equipo.");
}

// ── Carga y borrador ───────────────────────────────────────────────────────
function resetDraft() {
  deleted = new Set(); uploads = new Map(); removed = new Set(); editing = null;
}

// «Personalizar portada» vive en index.html. En la vista de la red se coloca en
// la columna derecha; en las demás vuelve encima del panel para no perderse.
let coverCard: HTMLElement | null = null;
// La portada es de este equipo, no del servidor: en el editor se oculta para
// no mezclarla con la apariencia que verán los jugadores.
function parkCover(visible = true) {
  coverCard ??= document.querySelector<HTMLElement>(".owner-cover");
  if (!coverCard) return;
  el("#owner-root").before(coverCard);
  coverCard.hidden = !visible;
}
function setOwnerRoot(...children: Node[]) {
  parkCover();
  el("#owner-root").replaceChildren(...children);
}

export async function loadOwnerPanel(force = false) {
  if (!status.connected) { renderDisconnected(); return; }
  if (original && !force) { render(); return; }
  if (loading) return;
  loading = true;
  setOwnerRoot(h("p", { class: "muted-copy", text: "Leyendo tu red desde GitHub…" }));
  try {
    original = await invoke<OwnerNetwork>("owner_load");
    network = clone(original.network);
    network.branding ??= {};
    network.news ??= [];
    servers = new Map(original.servers.map(server => [server.id, clone(server)]));
    resetDraft();
    render();
  } catch (error) {
    setOwnerRoot(h("article", { class: "panel" }, titleBlock("OWNER", "No se pudo leer tu red"), h("p", { class: "muted-copy", text: String(error) }), button("Reintentar", "secondary", () => void loadOwnerPanel(true))));
  } finally {
    loading = false;
  }
}

function renderDisconnected() {
  setOwnerRoot(h("article", { class: "panel settings-row" },
    h("div", {}, kicker("OWNER"), h("h3", { text: "Conecta tu GitHub" }), h("p", { text: "El panel de owner necesita acceso a tu repositorio para editar y publicar tu red." })),
    button("Conectar GitHub", "primary", openTokenDialog)));
}

function changes(): string[] {
  if (!original || !network) return [];
  const list: string[] = [];
  const before = original.network;
  if ((before.name ?? "") !== network.name) list.push(`Red: nombre "${network.name}"`);
  if (!same(before.branding ?? {}, network.branding ?? {})) list.push("Red: color, logo o fondo");
  if (!same(before.news ?? [], network.news ?? [])) list.push("Red: noticias actualizadas");
  for (const [id, server] of servers) {
    const prev = original.servers.find(item => item.id === id);
    if (!prev) { list.push(`${server.config.name || id}: servidor nuevo`); continue; }
    const a = prev.config.modrinth ?? [];
    const b = server.config.modrinth ?? [];
    const mods: string[] = [];
    for (const mod of b) {
      const old = a.find(item => item.project === mod.project);
      if (!old) mods.push(`+ ${mod.project}`);
      else if (old.version !== mod.version) mods.push(`${mod.project} ${old.version === "latest" ? "última" : old.version} → ${mod.version === "latest" ? "última" : mod.version}`);
    }
    for (const mod of a) if (!b.some(item => item.project === mod.project)) mods.push(`− ${mod.project}`);
    const restA = { ...prev.config, modrinth: undefined };
    const restB = { ...server.config, modrinth: undefined };
    const parts = [...mods];
    if (!same(restA, restB)) parts.push("datos actualizados");
    if (parts.length) list.push(`${server.config.name || id}: ${parts.join(" · ")}`);
  }
  for (const id of deleted) list.push(`${original.servers.find(item => item.id === id)?.config.name ?? id}: servidor eliminado`);
  const added = [...uploads.values()].filter(upload => !isBranding(upload.path));
  if (added.length) list.push(`${added.length} archivo(s) propio(s) subido(s)`);
  if (removed.size) list.push(`${removed.size} archivo(s) propio(s) quitado(s)`);
  return list;
}

// ── Vista principal ────────────────────────────────────────────────────────
function render() {
  if (editing) { renderEditor(); return; }
  if (!original || !network) return;
  const pending = changes();
  const root = el("#owner-root");
  const heading = h("div", { class: "library-heading" },
    h("div", {}, kicker("OWNER"), h("h2", { text: "Tu red" }), h("p", { text: "Lo que cambies aquí llega a tus jugadores cuando publiques." })),
    h("div", { class: "actions owner-actions" },
      pending.length ? h("span", { class: "state-pill owner-pending", text: `${pending.length} cambio${pending.length === 1 ? "" : "s"} sin publicar` }) : null,
      button("Publicar cambios", "primary", openPublishDialog, { disabled: !pending.length })));

  const net = network;
  net.branding ??= {};
  const brandingInfo = (key: "logo" | "background") => net.branding?.[key] ? String(net.branding[key]).split("/").pop()! : "Sin imagen";
  // El logo es una imagen fija; el fondo también acepta GIF, WebP animado y video corto.
  const imagePicker = (key: "logo" | "background") => filePicker(key === "logo" ? "image/png,image/jpeg,image/webp" : "image/png,image/jpeg,image/webp,image/gif,video/mp4,video/webm", false, async files => {
    const file = files[0]; if (!file) return;
    const video = /\.(mp4|webm)$/i.test(file.name);
    if (key === "logo" && !/\.(png|jpe?g|webp)$/i.test(file.name)) return hooks.notice("El logo debe ser PNG, JPG o WebP.", "error");
    if (key === "background" && !video && !/\.(png|jpe?g|webp|gif)$/i.test(file.name)) return hooks.notice("El fondo debe ser PNG, JPG, WebP, GIF, MP4 o WebM.", "error");
    if (video && file.size > 10 * 1024 * 1024) return hooks.notice("El video supera 10 MB.", "error");
    if (!video && file.size > 2 * 1024 * 1024) return hooks.notice("La imagen supera 2 MB.", "error");
    const name = brandingName(key, file.name);
    uploads.set(`branding/${name}`, { path: `branding/${name}`, contentBase64: await readBase64(file), size: file.size });
    net.branding![key] = `branding/${name}`;
    render();
  }, net.branding?.[key] ? "Cambiar" : "Subir");
  const color = h("input", { type: "color", value: net.branding.accent ?? "#f5b942", class: "owner-color" }) as HTMLInputElement;
  color.addEventListener("input", () => { net.branding!.accent = color.value; render(); });
  // Logo y fondo: nombre arriba con sus botones y el archivo debajo. Los
  // formatos aceptados quedan en la ayuda del botón para no recargar la tarjeta.
  const mediaRow = (key: "logo" | "background", label: string, help: string) => {
    const picker = imagePicker(key);
    picker.title = help;
    return h("div", { class: "owner-media-row" },
      h("div", { class: "owner-media-head" }, h("label", { text: label }),
        h("div", { class: "owner-media-actions" },
          net.branding?.[key] ? button("Vista previa", "secondary", () => previewHome(key), { title: "Ver el Inicio como lo verán tus jugadores" }) : null,
          picker)),
      h("small", { class: "owner-file-name", text: brandingInfo(key) }));
  };
  const red = h("article", { class: "panel owner-section" }, titleBlock("RED", "Nombre y apariencia"),
    h("div", { class: "owner-red" },
      h("div", { class: "owner-red-fields" },
        field("Nombre de la red", input(net.name ?? "", value => { net.name = value; refreshPending(); }, { maxLength: 48 })),
        field("Color", h("div", { class: "owner-inline" }, color, h("span", { text: net.branding.accent ?? "Sin color" })))),
      h("div", { class: "owner-red-media" },
        mediaRow("logo", "Logo", "PNG, JPG o WebP, hasta 2 MB"),
        mediaRow("background", "Fondo de Inicio", "PNG, JPG, WebP o GIF hasta 2 MB; MP4 o WebM hasta 10 MB. Se usa si el jugador no puso su propia portada"))));

  const serverList = h("div", { class: "content-list owner-list" });
  for (const [id, server] of servers) {
    const prev = original.servers.find(item => item.id === id);
    const dirty = !prev || !same(prev.config, server.config) || [...uploads.keys(), ...removed].some(path => path.startsWith(`servers/${id}/`));
    serverList.append(h("div", { class: "content-entry" },
      h("div", {}, h("strong", { text: server.config.name || id }),
        h("small", { class: dirty ? "owner-dirty" : "", text: `${server.config.address || "sin dirección"} · Minecraft ${server.config.minecraft} · ${(server.config.modrinth ?? []).length} mods · ${dirty ? "cambios sin publicar" : "publicado"}` })),
      h("div", { class: "account-actions" }, button("Editar", "secondary", () => openEditor(id)))));
  }
  if (!servers.size) serverList.append(h("p", { class: "muted-copy", text: "Todavía no tienes servidores. Añade el primero para que tus jugadores lo vean." }));
  const serversCard = h("article", { class: "panel owner-section" },
    h("div", { class: "panel-title" }, titleBlock("SERVIDORES", "Tus servidores"), button("Añadir servidor", "secondary", newServer)), serverList);

  const newsCard = h("article", { class: "panel owner-section" },
    h("div", { class: "panel-title" }, titleBlock("NOTICIAS", "Noticias de la red"), button("Añadir noticia", "secondary", () => { net.news = [{ title: "Nueva noticia", body: "", date: new Date().toISOString().slice(0, 10) }, ...(net.news ?? [])].slice(0, 20); render(); })),
    newsEditor(net.news ??= [], render));

  const run = original.lastRun;
  const runLabel = !run ? "Sin publicaciones todavía" : run.status !== "completed" ? "En curso" : run.conclusion === "success" ? "Correcta" : "Falló";
  const lastCard = h("article", { class: "panel settings-row" },
    h("div", {}, kicker("ÚLTIMA PUBLICACIÓN"), h("h3", { text: run?.createdAt ? new Date(run.createdAt).toLocaleString() : "Todavía no publicaste" }),
      h("p", { text: run ? `Estado: ${runLabel}` : "Cuando publiques, aquí verás si la Action terminó bien." })),
    h("div", { class: "actions" }, run ? h("span", { class: `state-pill${run.conclusion === "success" ? " good" : ""}`, text: runLabel }) : null, run?.url ? button("Ver en GitHub", "secondary", () => openGitHub(run.url)) : null));

  const account = h("article", { class: "panel settings-row" },
    h("div", {}, kicker("CUENTA DE GITHUB"), h("h3", { text: status.login ?? "" }), h("p", { text: `Acceso guardado en el llavero del sistema. Solo se usa para ${status.repository}.` })),
    button("Desconectar", "secondary", () => void disconnect()));

  coverCard ??= document.querySelector<HTMLElement>(".owner-cover");
  if (coverCard) coverCard.hidden = false;
  // Dos columnas: a la izquierda lo que ven los jugadores (nombre, apariencia y
  // noticias); a la derecha servidores, portada de este equipo y la cuenta.
  const columns = h("div", { class: "owner-columns" },
    h("div", { class: "owner-column" }, red, newsCard),
    h("div", { class: "owner-column" }, serversCard, coverCard, lastCard, account));
  root.replaceChildren(heading, columns);
}

function refreshPending() {
  const pending = changes().length;
  const pill = document.querySelector<HTMLElement>(".owner-pending");
  const publish = document.querySelector<HTMLButtonElement>(".owner-actions .primary");
  if (publish) publish.disabled = !pending;
  if (pill) pill.textContent = `${pending} cambio${pending === 1 ? "" : "s"} sin publicar`;
  else if (pending && !editing) render();
}

function newsEditor(news: News[], rerender: () => void) {
  const list = h("div", { class: "content-list owner-list" });
  news.forEach((item, index) => {
    list.append(h("div", { class: "owner-news" },
      h("div", { class: "owner-grid" },
        field("Título", input(item.title, value => { item.title = value; refreshPending(); }, { maxLength: 120 })),
        field("Fecha", input(item.date, value => { item.date = value; refreshPending(); }, { maxLength: 32, placeholder: "2026-12-13" }))),
      field("Texto", (() => { const area = h("textarea", { rows: 3, maxLength: 2000, value: item.body }) as HTMLTextAreaElement; area.addEventListener("input", () => { item.body = area.value; refreshPending(); }); return area; })()),
      h("div", { class: "account-actions" }, button("Quitar", "danger", () => { news.splice(index, 1); rerender(); }))));
  });
  if (!news.length) list.append(h("p", { class: "muted-copy", text: "Sin noticias." }));
  return list;
}

// ── Editor de servidor ─────────────────────────────────────────────────────
function newServer() {
  const template: ServerConfig = {
    name: "", description: "", address: "", minecraft: "1.21.11",
    loader: { type: "fabric", version: [...servers.values()][0]?.config.loader?.version ?? "0.19.3" },
    memory: { recommendedMb: 6144, minimumMb: 4096 },
    includeAureusMod: true, exclusiveMods: true,
    modrinth: [{ project: "fabric-api", version: "latest" }],
    branding: { accent: null, logo: null, background: null }, news: [],
  };
  editing = { id: NEW_KEY, snapshot: JSON.stringify(template), isNew: true, uploads: new Map(uploads), removed: new Set(removed) };
  servers.set(NEW_KEY, { id: NEW_KEY, config: template, files: [], isNew: true });
  render();
}

function openEditor(id: string) {
  const server = servers.get(id);
  if (!server) return;
  editing = { id, snapshot: JSON.stringify(server.config), isNew: Boolean(server.isNew), uploads: new Map(uploads), removed: new Set(removed) };
  render();
}

function closeEditor() {
  if (!editing) return;
  // Cancelar deshace todo lo hecho en el editor, archivos incluidos.
  uploads = editing.uploads;
  removed = editing.removed;
  if (editing.id === NEW_KEY) servers.delete(NEW_KEY);
  else servers.get(editing.id)!.config = JSON.parse(editing.snapshot);
  editing = null;
  render();
}

function validMapUrl(value: string) {
  try {
    const url = new URL(value.trim());
    return value.length <= 300 && (url.protocol === "http:" || url.protocol === "https:") && Boolean(url.hostname) && !url.username && !url.password;
  } catch { return false; }
}

function validateServer(id: string, config: ServerConfig): string | null {
  if (!SERVER_ID.test(id)) return "El identificador usa minúsculas, números y guiones, sin espacios.";
  if (!config.name.trim()) return "Pon un nombre al servidor.";
  if (!config.address.trim() || /\s/.test(config.address)) return "Pon la dirección del servidor, por ejemplo play.miservidor.net.";
  if (!/^\d+\.\d+(\.\d+)?$/.test(config.minecraft.trim())) return "La versión de Minecraft no es válida.";
  if (!/^\d+\.\d+\.\d+/.test(config.loader.version.trim())) return "La versión de Fabric Loader no es válida.";
  const memory = config.memory;
  if (memory && (memory.minimumMb > memory.recommendedMb)) return "La RAM mínima no puede ser mayor que la recomendada.";
  if (config.mapUrl && !validMapUrl(config.mapUrl)) return "La dirección del mapa debe empezar por http:// o https://, por ejemplo http://play.miservidor.net:8080.";
  return null;
}

// El aviso general queda arriba de la página, fuera de la vista en el editor:
// el motivo también se escribe en la barra de guardar.
function editorProblem(message: string) {
  hooks.notice(message, "error");
  const bar = document.querySelector<HTMLElement>(".owner-editor-bar");
  const state = bar?.querySelector<HTMLElement>(".owner-editor-state");
  if (!bar || !state) return;
  state.textContent = message;
  bar.classList.add("error");
}

function saveEditor(idInput: HTMLInputElement | null) {
  if (!editing) return;
  const server = servers.get(editing.id)!;
  let id = editing.id;
  if (editing.id === NEW_KEY && idInput) {
    id = idInput.value.trim();
    if (servers.has(id) || deleted.has(id)) return editorProblem(`Ya existe un servidor con el identificador «${id}». Usa otro.`);
  }
  const problem = validateServer(id, server.config);
  if (problem) return editorProblem(problem);
  if (id !== editing.id) {
    servers.delete(editing.id);
    server.id = id;
    for (const [path, upload] of [...uploads]) {
      if (path.startsWith(`servers/${editing.id}/`)) {
        uploads.delete(path);
        const moved = path.replace(`servers/${editing.id}/`, `servers/${id}/`);
        uploads.set(moved, { ...upload, path: moved });
      }
    }
    servers.set(id, server);
  }
  editing = null;
  hooks.notice(`${server.config.name} queda guardado aquí. Publica para que llegue a tus jugadores.`, "success");
  render();
}

function renderEditor() {
  if (!editing) return;
  const server = servers.get(editing.id)!;
  const config = server.config;
  config.branding ??= {};
  config.memory ??= { recommendedMb: 6144, minimumMb: 4096 };
  config.modrinth ??= [];
  config.news ??= [];
  // Base para el aviso de cambios, ya con los valores por defecto puestos.
  editing.baseline ??= JSON.stringify(config);
  const id = editing.id;
  const unsaved = id === NEW_KEY;
  const root = el("#owner-root");
  const idInput = unsaved ? input("", () => undefined, { maxLength: 40, placeholder: "survival" }) as HTMLInputElement : null;
  const back = h("button", { class: "owner-back", type: "button", text: "← Tu red", onclick: () => closeEditor() });
  const heading = h("div", { class: "library-heading" },
    h("div", {}, kicker("SERVIDOR"), h("h2", { text: config.name || "Servidor nuevo" }), h("p", { text: config.address || "Completa los datos y guarda" })));

  // Barra fija abajo: siempre a mano para guardar sin volver arriba, y avisa si
  // hay cambios sin guardar.
  const dirtyText = h("span", { class: "owner-editor-state" });
  const editorBar = h("div", { class: "owner-editor-bar" }, dirtyText,
    h("div", { class: "actions" }, button("Cancelar", "secondary", () => closeEditor()), button("Guardar", "primary", () => saveEditor(idInput))));
  const snapshotUploads = editing.uploads;
  const snapshotRemoved = editing.removed;
  const refreshBar = (clearError = true) => {
    if (!editing) return;
    // Un error al guardar se queda hasta que se vuelve a editar algo.
    if (!clearError && editorBar.classList.contains("error")) return;
    const filesChanged = uploads.size !== snapshotUploads.size || removed.size !== snapshotRemoved.size
      || [...uploads].some(([path, upload]) => snapshotUploads.get(path) !== upload)
      || [...removed].some(path => !snapshotRemoved.has(path));
    const dirty = unsaved || filesChanged || JSON.stringify(config) !== editing.baseline;
    dirtyText.textContent = unsaved ? "Servidor nuevo · sin guardar" : dirty ? "Cambios sin guardar" : "Sin cambios";
    editorBar.classList.toggle("dirty", dirty);
    editorBar.classList.remove("error");
  };

  // Probar conexión usa el mismo ping que la pestaña Servidores.
  const pingState = h("small", { class: "owner-ping" });
  const ping = button("Probar conexión", "secondary", async () => {
    const address = config.address.trim();
    pingState.dataset.state = "";
    if (!address) { pingState.textContent = "Escribe primero la dirección."; return; }
    ping.disabled = true;
    pingState.textContent = "Probando…";
    try {
      const result = await invoke<PingStatus>("ping_server", { address });
      // Aternos y otros hosts contestan aunque el servidor esté apagado, con
      // una versión tipo «● Offline».
      const version = result.version.replace(/§./g, "").trim();
      if (result.online && /offline/i.test(version)) {
        pingState.dataset.state = "bad";
        pingState.textContent = "La dirección es correcta, pero el servidor está apagado. Enciéndelo desde tu panel (por ejemplo, Aternos).";
      } else if (result.online) {
        pingState.dataset.state = "good";
        pingState.textContent = `En línea · ${version} · ${result.playersOnline}/${result.playersMax} jugadores${result.latencyMs !== null ? ` · ${result.latencyMs} ms` : ""}`;
      } else {
        pingState.dataset.state = "bad";
        const aternos = /^aternos\.me(:\d+)?$/i.test(address) ? " En Aternos la dirección completa es tunombre.aternos.me." : "";
        pingState.textContent = `Sin respuesta${result.error ? ` (${result.error})` : ""}. Revisa la dirección y que el servidor esté encendido.${aternos}`;
      }
    } catch (error) {
      pingState.dataset.state = "bad";
      pingState.textContent = String(error);
    } finally { ping.disabled = false; }
  });

  // Versiones: se eligen de una lista en vez de escribirlas a mano.
  const mcSelect = h("select", {}, h("option", { value: config.minecraft, text: config.minecraft })) as HTMLSelectElement;
  const mcHint = h("small", {});
  const loaderSelect = h("select", {}, h("option", { value: config.loader.version, text: config.loader.version })) as HTMLSelectElement;
  const loaderHint = h("small", {});
  const drawMcHint = () => {
    mcHint.textContent = config.includeAureusMod !== false && config.minecraft !== "1.21.11" ? "El mod de Aureus es para 1.21.11; en esta versión no se instalará." : "";
  };
  const fillLoaders = async (pickRecommended: boolean, forceRecommended = false) => {
    loaderSelect.disabled = true;
    loaderHint.textContent = "Cargando versiones…";
    try {
      const list = await invoke<LoaderVersion[]>("owner_loader_versions", { minecraft: config.minecraft });
      if (!list.length) { loaderHint.textContent = `Fabric aún no tiene loader para ${config.minecraft}.`; return; }
      const recommended = list.find(item => item.stable)?.version ?? list[0].version;
      const known = list.some(item => item.version === config.loader.version);
      if (forceRecommended || (!known && pickRecommended)) config.loader.version = recommended;
      const options = list.map(item => h("option", { value: item.version, text: `${item.version}${item.version === recommended ? " · recomendada" : item.stable ? "" : " · beta"}` }));
      if (!list.some(item => item.version === config.loader.version)) options.unshift(h("option", { value: config.loader.version, text: `${config.loader.version} · no existe para ${config.minecraft}` }));
      loaderSelect.replaceChildren(...options);
      loaderSelect.value = config.loader.version;
      loaderHint.textContent = list.some(item => item.version === config.loader.version) ? "" : "Elige una versión de la lista.";
    } catch {
      loaderHint.textContent = "No se pudo cargar la lista; se mantiene la versión actual.";
    } finally { loaderSelect.disabled = false; refreshBar(); }
  };
  const fillVersions = async () => {
    try {
      gameVersions ??= (await invoke<GameVersion[]>("version_catalog")).filter(item => item.versionType === "release");
      const ids = gameVersions.map(item => item.id);
      if (!ids.includes(config.minecraft)) ids.unshift(config.minecraft);
      mcSelect.replaceChildren(...ids.map(version => h("option", { value: version, text: version === "1.21.11" ? `${version} · la del mod de Aureus` : version })));
      mcSelect.value = config.minecraft;
    } catch { /* se queda la versión actual como única opción */ }
  };
  mcSelect.addEventListener("change", () => {
    config.minecraft = mcSelect.value;
    drawCard(); drawMcHint();
    void fillLoaders(true);
    if ((config.modrinth ?? []).some(mod => mod.version !== "latest")) hooks.notice("Revisa los mods con versión fijada: puede que no existan para esta versión de Minecraft.", "neutral");
  });
  loaderSelect.addEventListener("change", () => { config.loader.version = loaderSelect.value; loaderHint.textContent = ""; });
  drawMcHint();
  void fillVersions();
  // Un servidor nuevo empieza con el loader estable más reciente.
  void fillLoaders(false, unsaved);

  const general = h("article", { class: "panel owner-section" }, titleBlock("GENERAL", "Datos del servidor"),
    h("div", { class: "owner-grid" },
      field("Nombre", input(config.name, value => { config.name = value; drawCard(); }, { maxLength: 48 })),
      field("Identificador", idInput ?? h("input", { value: id, disabled: true }), unsaved ? "Minúsculas, números y guiones. No se puede cambiar después de publicar" : "No se puede cambiar después de publicar")),
    h("div", { class: "library-select" }, h("label", { text: "Dirección" }),
      h("div", { class: "owner-address" }, input(config.address, value => { config.address = value.trim(); pingState.textContent = ""; drawCard(); }, { maxLength: 260, placeholder: "play.miservidor.net" }), ping),
      pingState),
    h("div", { class: "owner-grid" },
      h("div", { class: "library-select" }, h("label", { text: "Versión de Minecraft" }), mcSelect, mcHint),
      h("div", { class: "library-select" }, h("label", { text: "Fabric Loader" }), loaderSelect, loaderHint)),
    field("Descripción", input(config.description ?? "", value => { config.description = value; drawCard(); }, { maxLength: 240 })),
    field("Mapa en vivo (opcional)", input(config.mapUrl ?? "", value => { const url = value.trim(); if (url) config.mapUrl = url; else delete config.mapUrl; drawCard(); }, { maxLength: 300, placeholder: "http://play.miservidor.net:8080" }),
      "Página de squaremap, BlueMap o Dynmap. Tus jugadores la abren con el botón «Mapa» de la tarjeta del servidor"));

  const gb = (mb: number) => String(Math.round(mb / 1024));
  const memory = h("article", { class: "panel owner-section" }, titleBlock("MEMORIA", "RAM para tu modpack"),
    h("div", { class: "owner-grid" },
      field("Recomendada (GB)", input(gb(config.memory.recommendedMb), value => { config.memory!.recommendedMb = Math.min(32, Math.max(1, Number(value) || 1)) * 1024; }, { type: "number", min: 1, max: 32 })),
      field("Mínima (GB)", input(gb(config.memory.minimumMb), value => { config.memory!.minimumMb = Math.min(32, Math.max(1, Number(value) || 1)) * 1024; }, { type: "number", min: 1, max: 32 }))),
    h("p", { class: "muted-copy", text: "Aureus nunca usa más de la mitad de la RAM del equipo del jugador, y le avisa si no alcanza el mínimo." }));

  const modList = h("div", { class: "content-list owner-list" });
  const modsHeading = titleBlock("MODS DE MODRINTH", "");
  const lookupMods = () => {
    const missing = (config.modrinth ?? []).map(mod => mod.project).filter(project => !modInfo.has(project) && !modInfoAsked.has(project));
    if (!missing.length) return;
    missing.forEach(project => modInfoAsked.add(project));
    void invoke<ModProject[]>("owner_mod_projects", { projects: missing }).then(found => {
      for (const item of found) modInfo.set(item.slug, { title: item.title, iconUrl: item.iconUrl });
      if (found.length && modList.isConnected) drawMods();
    }).catch(() => undefined);
  };
  const drawMods = () => {
    const count = (config.modrinth ?? []).length;
    modsHeading.querySelector("h3")!.textContent = `${count} mod${count === 1 ? "" : "s"}`;
    lookupMods();
    modList.replaceChildren(...(config.modrinth ?? []).map((mod, index) => {
      const actions = h("div", { class: "account-actions" });
      const pin = button(mod.version === "latest" ? "Fijar versión" : "Cambiar versión", "secondary", async () => {
        pin.disabled = true;
        try {
          const versions = await invoke<ModVersion[]>("owner_mod_versions", { project: mod.project, minecraft: config.minecraft });
          const select = h("select", {}, h("option", { value: "latest", text: "Última versión" }), ...versions.map(v => h("option", { value: v.versionNumber, text: `${v.versionNumber}${v.versionType === "release" ? "" : ` (${v.versionType})`}` }))) as HTMLSelectElement;
          select.value = mod.version;
          select.addEventListener("change", () => { mod.version = select.value; drawMods(); });
          actions.replaceChildren(select, remove);
        } catch (error) { hooks.notice(String(error), "error"); pin.disabled = false; }
      });
      const remove = button("Quitar", "danger", () => { config.modrinth!.splice(index, 1); drawMods(); });
      actions.append(pin, remove);
      const info = modInfo.get(mod.project);
      const icon = h("div", { class: "owner-mod-icon" }, info?.iconUrl ? h("img", { src: info.iconUrl, alt: "", loading: "lazy" }) : (info?.title ?? mod.project).slice(0, 1).toUpperCase());
      return h("div", { class: "content-entry owner-mod" },
        h("div", { class: "owner-mod-name" }, icon, h("div", {}, h("strong", { text: info?.title ?? mod.project }), h("small", { text: `${mod.project} · ${mod.version === "latest" ? "última versión" : `${mod.version} (fijada)`}` }))),
        actions);
    }));
    if (!config.modrinth?.length) modList.append(h("p", { class: "muted-copy", text: "Sin mods de Modrinth." }));
  };
  drawMods();
  const results = h("div", { class: "content-list owner-list", hidden: true });
  const search = h("input", { type: "search", placeholder: "Buscar mods compatibles en Modrinth" }) as HTMLInputElement;
  const doSearch = async () => {
    if (!search.value.trim()) return;
    results.hidden = false;
    results.replaceChildren(h("p", { class: "muted-copy", text: "Buscando…" }));
    try {
      const hits = await invoke<ModrinthHit[]>("search_modrinth", { query: search.value.trim(), version: config.minecraft });
      results.replaceChildren(...hits.slice(0, 8).map(hit => h("div", { class: "content-entry" },
        h("div", {}, h("strong", { text: hit.title }), h("small", { text: hit.description.slice(0, 90) })),
        h("div", { class: "account-actions" }, button((config.modrinth ?? []).some(mod => mod.project === hit.slug) ? "Añadido" : "Añadir", "secondary", () => {
          modInfo.set(hit.slug, { title: hit.title, iconUrl: hit.icon_url?.startsWith("https://cdn.modrinth.com/") ? hit.icon_url : null });
          if (!(config.modrinth ?? []).some(mod => mod.project === hit.slug)) config.modrinth!.push({ project: hit.slug, version: "latest" });
          drawMods(); results.hidden = true; search.value = "";
        })))));
      if (!hits.length) results.replaceChildren(h("p", { class: "muted-copy", text: `Sin resultados para Fabric ${config.minecraft}.` }));
    } catch (error) { results.replaceChildren(h("p", { class: "muted-copy", text: String(error) })); }
  };
  search.addEventListener("keydown", event => { if (event.key === "Enter") void doSearch(); });
  const mods = h("article", { class: "panel owner-section" }, modsHeading,
    h("div", { class: "content-search" }, search, button("Buscar", "secondary", () => void doSearch())), results, modList,
    h("div", { class: "essential-settings owner-toggles" },
      h("label", {}, h("span", {}, h("strong", { text: "Incluir el mod de Aureus" }), h("small", { text: "HUD y optimización para 1.21.11" })), checkbox(config.includeAureusMod !== false, value => { config.includeAureusMod = value; drawMcHint(); })),
      h("label", {}, h("span", {}, h("strong", { text: "Bloquear mods del jugador" }), h("small", { text: "Solo se cargan los mods de esta lista. Si el jugador añade los suyos, se apartan a la carpeta mods-desactivados; nunca se borran" })), checkbox(config.exclusiveMods !== false, value => { config.exclusiveMods = value; }))));

  const files = h("article", { class: "panel owner-section" }, titleBlock("ARCHIVOS PROPIOS", "Configs, resourcepacks y shaders"));
  const target = h("select", { title: "Dónde se instalan los archivos que subas" }, ...FILE_GROUPS.map(group => h("optgroup", { label: group.label },
    ...group.folders.map(folder => h("option", { value: `${group.prefix}/${folder}`, text: `${group.label} · ${folder}` }))))) as HTMLSelectElement;
  const fileRows = h("div", { class: "content-list owner-list" });
  const drawFiles = () => {
    const current = server.files.filter(file => !file.path.startsWith("branding/") && !removed.has(`servers/${id}/${file.path}`)).map(file => ({ path: file.path, size: file.size, pending: false }));
    const pending = [...uploads.values()].filter(upload => upload.path.startsWith(`servers/${id}/`) && !upload.path.startsWith(`servers/${id}/branding/`)).map(upload => ({ path: upload.path.slice(`servers/${id}/`.length), size: upload.size, pending: true }));
    const rows = [...current.filter(file => !pending.some(p => p.path === file.path)), ...pending];
    const row = (file: (typeof rows)[number]) => h("div", { class: "content-entry" },
      h("div", {}, h("strong", { text: file.path.split("/").pop() ?? file.path }), h("small", { class: file.pending ? "owner-dirty" : "", text: `${file.path.split("/").slice(1, -1).join("/")} · ${sizeLabel(file.size)}${file.pending ? " · sin publicar" : ""}` })),
      h("div", { class: "account-actions" }, button("Quitar", "danger", () => {
        const full = `servers/${id}/${file.path}`;
        if (file.pending) uploads.delete(full); else removed.add(full);
        drawFiles();
      })));
    fileRows.replaceChildren(...FILE_GROUPS.map(group => {
      const inGroup = rows.filter(file => file.path.startsWith(`${group.prefix}/`));
      return h("div", { class: "owner-file-group" },
        h("div", { class: "owner-file-group-head" }, h("strong", { text: group.label }), h("small", { text: group.help })),
        ...(inGroup.length ? inGroup.map(row) : [h("p", { class: "muted-copy", text: "Nada aún." })]));
    }));
    refreshBar();
  };
  drawFiles();
  files.append(h("div", { class: "content-search" }, target, filePicker("", true, async picked => {
    for (const file of picked) {
      if (file.size > 50 * 1024 * 1024) { hooks.notice(`${file.name} supera 50 MB.`, "error"); continue; }
      const path = `servers/${id}/${target.value}/${safeFileName(file.name)}`;
      uploads.set(path, { path, contentBase64: await readBase64(file), size: file.size });
    }
    drawFiles();
  }, "Subir archivos", "primary")), fileRows,
  h("p", { class: "muted-copy", text: "Se publican en tu repositorio público: sube solo mods o archivos que puedas compartir. Los demás mods añádelos desde Modrinth." }));

  // Vista de la tarjeta tal como sale en Inicio: se actualiza con cada cambio.
  const card = h("article", { class: "network-server owner-server-card" });
  const drawCard = () => {
    const accent = config.branding?.accent;
    if (accent) card.style.setProperty("--server-accent", accent); else card.style.removeProperty("--server-accent");
    const logo = serverBrandingPreview(id, config, "logo");
    const icon = h("div", { class: "network-server-icon" }, logo ? h("img", { src: logo, alt: "" }) : (config.name || "?").slice(0, 1).toUpperCase());
    card.replaceChildren(icon,
      h("div", { class: "network-server-copy" },
        h("strong", { text: config.name || "Nombre del servidor" }),
        h("small", { text: `${config.address || "play.miservidor.net"} · Minecraft ${config.minecraft || "?"}` }),
        config.description ? h("p", { text: config.description }) : null,
        h("small", { class: "network-server-state", text: "En línea · 12/100 jugadores" })),
      h("div", { class: "network-server-actions" },
        config.mapUrl ? h("button", { class: "secondary", type: "button", text: "Mapa", tabIndex: -1 }) : null,
        h("button", { class: "primary", type: "button", text: "Jugar", tabIndex: -1 })));
  };
  const color = h("input", { type: "color", value: config.branding.accent ?? network?.branding?.accent ?? "#3fb68b", class: "owner-color" }) as HTMLInputElement;
  const colorText = h("span", { text: config.branding.accent ?? "El de tu red" });
  color.addEventListener("input", () => { config.branding!.accent = color.value; colorText.textContent = color.value; drawCard(); });
  const backgroundThumb = h("div", { class: "owner-thumb" });
  const drawThumb = () => {
    const background = serverBrandingPreview(id, config, "background");
    backgroundThumb.replaceChildren(...(background ? [h("img", { src: background, alt: "" })] : []));
    backgroundThumb.hidden = !background;
  };
  const mediaRow = (key: "logo" | "background", label: string, help: string) => {
    const name = h("small", { class: "owner-file-name", text: config.branding?.[key] ? String(config.branding[key]).split("/").pop()! : "Sin imagen" });
    const preview = button("Vista previa", "secondary", () => {
      const target = key === "logo" ? card : backgroundThumb;
      target.scrollIntoView({ behavior: "smooth", block: "center" });
      target.classList.remove("owner-spot");
      void target.offsetWidth;
      target.classList.add("owner-spot");
    }, { title: key === "logo" ? "Ver cómo queda en la tarjeta del servidor" : "Ver el fondo elegido" });
    preview.hidden = !config.branding?.[key];
    const picker = filePicker("image/png,image/jpeg,image/webp", false, async picked => {
      const file = picked[0]; if (!file) return;
      if (!/\.(png|jpe?g|webp)$/i.test(file.name)) return hooks.notice("Usa una imagen PNG, JPG o WebP.", "error");
      if (file.size > 2 * 1024 * 1024) return hooks.notice("La imagen supera 2 MB.", "error");
      const fileName = brandingName(key, file.name);
      const path = `servers/${id}/branding/${fileName}`;
      uploads.set(path, { path, contentBase64: await readBase64(file), size: file.size });
      config.branding![key] = `branding/${fileName}`;
      name.textContent = fileName;
      preview.hidden = false;
      pickerButton.textContent = "Cambiar";
      drawCard(); drawThumb(); refreshBar();
    }, config.branding?.[key] ? "Cambiar" : "Subir");
    picker.title = help;
    const pickerButton = picker.querySelector("button")!;
    return h("div", { class: "owner-media-row" },
      h("div", { class: "owner-media-head" }, h("label", { text: label }), h("div", { class: "owner-media-actions" }, preview, picker)),
      name);
  };
  const look = h("article", { class: "panel owner-section" }, titleBlock("APARIENCIA", "Color, logo y fondo del servidor"),
    h("div", { class: "owner-red" },
      h("div", { class: "owner-red-fields" },
        field("Color", h("div", { class: "owner-inline" }, color, colorText), "Borde de la tarjeta y estado del servidor"),
        mediaRow("logo", "Logo", "PNG, JPG o WebP, hasta 2 MB. Mejor cuadrado"),
        mediaRow("background", "Fondo", "PNG, JPG o WebP, hasta 2 MB")),
      h("div", { class: "owner-red-media" },
        h("div", { class: "library-select" }, h("label", { text: "Así lo verán en Inicio" }), card),
        backgroundThumb)));
  drawCard(); drawThumb();

  const newsCard = h("article", { class: "panel owner-section" },
    h("div", { class: "panel-title" }, titleBlock("NOTICIAS", "Noticias del servidor"), button("Añadir noticia", "secondary", () => { config.news = [{ title: "Nueva noticia", body: "", date: new Date().toISOString().slice(0, 10) }, ...(config.news ?? [])].slice(0, 20); renderEditor(); })),
    newsEditor(config.news, renderEditor));

  const danger = h("article", { class: "panel settings-row" },
    h("div", {}, kicker("ZONA DE PELIGRO"), h("h3", { text: "Eliminar servidor" }), h("p", { text: "Sale de la lista de tus jugadores cuando publiques. Sus mundos no se tocan." })),
    button("Eliminar servidor", "danger", () => {
      if (!window.confirm(`¿Quitar ${config.name || "este servidor"} de tu red? Se aplica al publicar.`)) return;
      if (original?.servers.some(item => item.id === id)) deleted.add(id);
      for (const path of [...uploads.keys()]) if (path.startsWith(`servers/${id}/`)) uploads.delete(path);
      for (const path of [...removed]) if (path.startsWith(`servers/${id}/`)) removed.delete(path);
      servers.delete(id);
      editing = null;
      render();
    }));

  // Dos columnas: datos técnicos a la izquierda; lo que ven los jugadores y los
  // archivos a la derecha. La zona de peligro queda al final, aparte.
  const columns = h("div", { class: "owner-columns owner-editor-columns" },
    h("div", { class: "owner-column" }, general, memory, mods),
    h("div", { class: "owner-column" }, look, newsCard, files));
  const editor = h("div", { class: "owner-editor" }, back, heading, columns, ...(unsaved ? [] : [danger]), editorBar);
  // Los campos cambian config directamente; tras cada edición se recalcula el aviso.
  for (const type of ["input", "change"]) editor.addEventListener(type, () => setTimeout(refreshBar));
  editor.addEventListener("click", () => setTimeout(() => refreshBar(false)));
  refreshBar();
  parkCover(false);
  root.replaceChildren(editor);
}

// ── Publicar ───────────────────────────────────────────────────────────────
function openPublishDialog() {
  const list = changes();
  if (!list.length) return;
  el("#owner-publish-summary").replaceChildren(...list.map(item => h("div", {}, h("b", { text: item }))));
  el("#owner-publish-body").hidden = false;
  el("#owner-publish-progress").hidden = true;
  el<HTMLButtonElement>("#owner-publish-confirm").hidden = false;
  el<HTMLButtonElement>("#owner-publish-confirm").disabled = false;
  el<HTMLButtonElement>("#owner-publish-cancel").textContent = "Cancelar";
  el<HTMLButtonElement>("#owner-publish-github").hidden = true;
  el<HTMLDialogElement>("#owner-publish-dialog").showModal();
}

function setStep(index: number, state: "done" | "run" | "todo" | "fail") {
  const step = document.querySelectorAll<HTMLElement>("#owner-publish-progress li")[index];
  if (step) step.dataset.state = state;
}

async function publish() {
  if (!original || !network) return;
  const list = changes();
  const confirm = el<HTMLButtonElement>("#owner-publish-confirm");
  confirm.disabled = true;
  el("#owner-publish-body").hidden = true;
  el("#owner-publish-progress").hidden = false;
  el("#owner-publish-message").textContent = "Guardando tus cambios en GitHub…";
  setStep(0, "run"); setStep(1, "todo"); setStep(2, "todo");
  const referenced = new Set<string>();
  if (network.branding?.logo) referenced.add(String(network.branding.logo));
  if (network.branding?.background) referenced.add(String(network.branding.background));
  for (const [id, server] of servers) for (const key of ["logo", "background"] as const) if (server.config.branding?.[key]) referenced.add(`servers/${id}/${server.config.branding[key]}`);
  const finalUploads = [...uploads.values()].filter(upload => !isBranding(upload.path) || referenced.has(upload.path));
  try {
    const result = await invoke<{ commitSha: string; commitUrl: string | null }>("owner_publish", {
      request: {
        baseSha: original.baseSha,
        network,
        servers: [...servers.values()].map(server => ({ id: server.id, config: server.config })),
        deletedServers: [...deleted],
        uploads: finalUploads.map(upload => ({ path: upload.path, contentBase64: upload.contentBase64 })),
        removedFiles: [...removed],
        message: list.slice(0, 3).join("; ").slice(0, 190) || "Cambios desde el panel de owner",
      },
    });
    setStep(0, "done"); setStep(1, "run");
    el("#owner-publish-message").textContent = "La Action está firmando y subiendo los archivos. Puedes seguir usando el launcher.";
    confirm.hidden = true;
    el<HTMLButtonElement>("#owner-publish-cancel").textContent = "Cerrar";
    original = null;
    void followRun(result.commitSha);
  } catch (error) {
    setStep(0, "fail");
    el("#owner-publish-message").textContent = String(error);
    confirm.hidden = true;
    el<HTMLButtonElement>("#owner-publish-cancel").textContent = "Cerrar";
  }
}

async function followRun(sha: string) {
  const github = el<HTMLButtonElement>("#owner-publish-github");
  for (let attempt = 0; attempt < 60; attempt += 1) {
    await new Promise(resolve => setTimeout(resolve, 5000));
    let run: OwnerRun | null = null;
    try { run = await invoke<OwnerRun | null>("owner_publish_status", { commitSha: sha }); } catch { continue; }
    if (!run) continue;
    github.hidden = !run.url;
    github.onclick = () => openGitHub(run!.url);
    if (run.status !== "completed") continue;
    if (run.conclusion === "success") {
      setStep(1, "done"); setStep(2, "done");
      el("#owner-publish-message").textContent = "Listo. Tus jugadores reciben los cambios la próxima vez que pulsen Jugar.";
      hooks.toast("Tu red quedó publicada.");
    } else {
      setStep(1, "fail");
      el("#owner-publish-message").textContent = "La Action falló y no publicó nada: tus jugadores siguen con la versión anterior. Revisa el detalle en GitHub.";
      hooks.notice("La publicación de tu red falló. Abre el detalle en GitHub desde el panel de owner.", "error");
    }
    void loadOwnerPanel(true);
    return;
  }
  el("#owner-publish-message").textContent = "La Action sigue en curso. Revisa su estado en GitHub.";
  void loadOwnerPanel(true);
}

export async function setupOwner(options: Hooks) {
  hooks = options;
  el("#owner-connect").addEventListener("click", () => status.connected ? hooks.openView("owner") : openTokenDialog());
  el("#owner-token-open").addEventListener("click", () => void openUrl(GITHUB_TOKEN_PAGE));
  el("#owner-token-submit").addEventListener("click", () => void connect());
  el("#owner-token-cancel").addEventListener("click", () => el<HTMLDialogElement>("#owner-token-dialog").close());
  el("#owner-publish-confirm").addEventListener("click", () => void publish());
  el("#owner-publish-cancel").addEventListener("click", () => el<HTMLDialogElement>("#owner-publish-dialog").close());
  await refreshStatus();
  if (document.querySelector(".view.active")?.getAttribute("data-view-panel") === "owner") void loadOwnerPanel();
}
