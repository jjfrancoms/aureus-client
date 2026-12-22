// Dibuja el personaje en 3D a partir de su skin: la cabeza para el avatar y el
// cuerpo completo, que se puede girar, para la vista previa de la cuenta. No
// necesita WebGL ni librerías: solo transformaciones afines del canvas 2D.

type Vec3 = [number, number, number];
type Rect = [number, number, number, number]; // x, y, ancho, alto en la plantilla de skin
type Box = { from: Vec3; size: Vec3; uv: [number, number]; inflate?: number };
type Part = { base: Box; overlay?: Box; pivot?: Vec3; rotX?: number; rotZ?: number };
type Camera = { yaw: number; pitch: number; texel: number; square: boolean };
type Face = { tex: Rect; origin: Vec3; u: Vec3; v: Vec3; normal: Vec3 };

const deg = (value: number) => (value * Math.PI) / 180;
const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scale = (a: Vec3, k: number): Vec3 => [a[0] * k, a[1] * k, a[2] * k];

// x hacia la derecha del espectador, y hacia arriba, z hacia el espectador.
// Las caras siguen la plantilla de Minecraft para una caja de ancho w, alto h
// y fondo d con la textura empezando en (u, v).
function boxFaces(box: Box): Face[] {
  const grow = box.inflate ?? 0;
  const [w, h, d] = box.size;
  const [x0, y0, z0] = box.from.map(c => c - grow) as Vec3;
  const [W, H, D] = box.size.map(s => s + grow * 2) as Vec3;
  const x1 = x0 + W, y1 = y0 + H, z1 = z0 + D;
  const [u, v] = box.uv;
  return [
    { tex: [u + d, v + d, w, h], origin: [x0, y1, z1], u: [W, 0, 0], v: [0, -H, 0], normal: [0, 0, 1] },          // frente
    { tex: [u + 2 * d + w, v + d, w, h], origin: [x1, y1, z0], u: [-W, 0, 0], v: [0, -H, 0], normal: [0, 0, -1] }, // espalda
    { tex: [u, v + d, d, h], origin: [x0, y1, z0], u: [0, 0, D], v: [0, -H, 0], normal: [-1, 0, 0] },              // lado derecho del personaje
    { tex: [u + d + w, v + d, d, h], origin: [x1, y1, z1], u: [0, 0, -D], v: [0, -H, 0], normal: [1, 0, 0] },      // lado izquierdo del personaje
    { tex: [u + d, v, w, d], origin: [x0, y1, z0], u: [W, 0, 0], v: [0, 0, D], normal: [0, 1, 0] },                // arriba
    { tex: [u + d + w, v, w, d], origin: [x0, y0, z1], u: [W, 0, 0], v: [0, 0, -D], normal: [0, -1, 0] },          // abajo
  ];
}

function loadSkin(png: Blob): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(png);
    const image = new Image();
    image.onload = () => { URL.revokeObjectURL(url); resolve(image); };
    image.onerror = () => { URL.revokeObjectURL(url); reject(new Error("La skin no es una imagen válida")); };
    image.src = url;
  });
}

async function loadValidSkin(png: Blob): Promise<HTMLImageElement> {
  const image = await loadSkin(png);
  if (image.naturalWidth !== 64 || (image.naturalHeight !== 64 && image.naturalHeight !== 32)) {
    throw new Error("La skin no mide 64×64 ni 64×32");
  }
  return image;
}

function pixels(image: HTMLImageElement, [x, y, w, h]: Rect): Uint8ClampedArray | null {
  const probe = document.createElement("canvas");
  probe.width = w; probe.height = h;
  const context = probe.getContext("2d");
  if (!context) return null;
  context.drawImage(image, x, y, w, h, 0, 0, w, h);
  return context.getImageData(0, 0, w, h).data;
}

// En skins antiguas de 64×32 la zona del sombrero suele venir rellena; Minecraft
// la ignora si no tiene ningún píxel transparente, y aquí se hace lo mismo.
function hatIsUsable(image: HTMLImageElement): boolean {
  if (image.naturalHeight !== 32) return true;
  const data = pixels(image, [32, 0, 32, 16]);
  if (!data) return false;
  for (let i = 3; i < data.length; i += 4) if (data[i] < 255) return true;
  return false;
}

// Las skins de brazos delgados (Alex) dejan vacía la franja que en el modelo
// clásico ocupa la espalda del brazo derecho.
function looksSlim(image: HTMLImageElement): boolean {
  if (image.naturalHeight !== 64) return false;
  const data = pixels(image, [54, 20, 2, 12]);
  if (!data) return false;
  for (let i = 3; i < data.length; i += 4) if (data[i] !== 0) return false;
  return true;
}

type Quad = { tex: Rect; points: [number, number][]; visible: boolean };
type Placed = { depth: number; base: Quad[]; overlay: Quad[] };
type Bounds = { minX: number; minY: number; width: number; height: number };

// Coloca cada pieza con su pose y la proyecta según la cámara, de atrás hacia delante.
function project(parts: Part[], yaw: number, pitch: number): Placed[] {
  const cosY = Math.cos(yaw), sinY = Math.sin(yaw);
  const cosP = Math.cos(pitch), sinP = Math.sin(pitch);
  const view = ([x, y, z]: Vec3): Vec3 => {
    const x1 = x * cosY + z * sinY;
    const z1 = -x * sinY + z * cosY;
    return [x1, y * cosP - z1 * sinP, y * sinP + z1 * cosP];
  };

  const place = (part: Part): Placed => {
    const pivot = part.pivot ?? [0, 0, 0];
    const cx = Math.cos(part.rotX ?? 0), sx = Math.sin(part.rotX ?? 0);
    const cz = Math.cos(part.rotZ ?? 0), sz = Math.sin(part.rotZ ?? 0);
    const turn = ([x, y, z]: Vec3): Vec3 => {
      const y1 = y * cx - z * sx, z1 = y * sx + z * cx;
      return [x * cz - y1 * sz, x * sz + y1 * cz, z1];
    };
    const pose = (p: Vec3) => add(pivot, turn(sub(p, pivot)));
    const quads = (box: Box): Quad[] => boxFaces(box).map(face => {
      // Se agranda la cara un poquito para que no se vea una línea entre caras.
      const center = add(face.origin, scale(add(face.u, face.v), 0.5));
      const at = (p: Vec3) => {
        const [x, y] = view(pose(add(center, scale(sub(p, center), 1.012))));
        return [x, -y] as [number, number];
      };
      return {
        tex: face.tex,
        points: [at(face.origin), at(add(face.origin, face.u)), at(add(face.origin, face.v)), at(add(add(face.origin, face.u), face.v))],
        visible: view(turn(face.normal))[2] > 0,
      };
    });
    const center = add(part.base.from, scale(part.base.size, 0.5));
    return { depth: view(pose(center))[2], base: quads(part.base), overlay: part.overlay ? quads(part.overlay) : [] };
  };

  return parts.map(place).sort((a, b) => a.depth - b.depth);
}

function boundsOf(placed: Placed[][], square: boolean): Bounds {
  const all = placed.flat().flatMap(part => [...part.base, ...part.overlay]).flatMap(quad => quad.points);
  const pad = 0.5;
  const minX = Math.min(...all.map(p => p[0])) - pad, minY = Math.min(...all.map(p => p[1])) - pad;
  let width = Math.max(...all.map(p => p[0])) - minX + pad;
  let height = Math.max(...all.map(p => p[1])) - minY + pad;
  if (square) {
    // Se centra el contenido en el cuadrado.
    const side = Math.max(width, height);
    return { minX: minX - (side - width) / 2, minY: minY - (side - height) / 2, width: side, height: side };
  }
  return { minX, minY, width, height };
}

function paint(canvas: HTMLCanvasElement, image: HTMLImageElement, placed: Placed[], bounds: Bounds, texel: number) {
  const width = Math.ceil(bounds.width * texel), height = Math.ceil(bounds.height * texel);
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("No se pudo crear el lienzo");
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.clearRect(0, 0, width, height);
  context.imageSmoothingEnabled = false;
  const draw = ({ tex: [tx, ty, tw, th], points }: Quad) => {
    const [[ox, oy], [ux, uy], [vx, vy]] = points.map(([x, y]) => [(x - bounds.minX) * texel, (y - bounds.minY) * texel]);
    context.setTransform((ux - ox) / tw, (uy - oy) / tw, (vx - ox) / th, (vy - oy) / th, ox, oy);
    context.drawImage(image, tx, ty, tw, th, 0, 0, tw, th);
  };
  // Por pieza, de atrás hacia delante: interior de la capa exterior, pieza y capa exterior de frente.
  for (const part of placed) {
    part.overlay.filter(quad => !quad.visible).forEach(draw);
    part.base.filter(quad => quad.visible).forEach(draw);
    part.overlay.filter(quad => quad.visible).forEach(draw);
  }
  context.setTransform(1, 0, 0, 1, 0, 0);
}

function renderModel(image: HTMLImageElement, parts: Part[], camera: Camera): string {
  const placed = project(parts, camera.yaw, camera.pitch);
  const canvas = document.createElement("canvas");
  paint(canvas, image, placed, boundsOf([placed], camera.square), camera.texel);
  return canvas.toDataURL("image/png");
}

const headBox = (): Box => ({ from: [-4, 24, -4], size: [8, 8, 8], uv: [0, 0] });
const hatBox = (): Box => ({ ...headBox(), uv: [32, 0], inflate: 0.5 }); // medio píxel más grande por lado

/** Devuelve la cabeza 3D como imagen PNG (data URL) lista para usar de fondo. */
export async function renderSkinHead(png: Blob): Promise<string> {
  const image = await loadValidSkin(png);
  // Ángulo de la referencia: frente girado a la izquierda, costado a la derecha y algo de la parte de arriba.
  const part: Part = { base: headBox(), overlay: hatIsUsable(image) ? hatBox() : undefined };
  return renderModel(image, [part], { yaw: deg(-35), pitch: deg(22), texel: 12, square: true });
}

// El personaje completo con una pose de paso suave.
function bodyParts(image: HTMLImageElement, slim: boolean): Part[] {
  const modern = image.naturalHeight === 64;
  const arm = slim ? 3 : 4;
  // Las skins antiguas no traen brazo ni pierna izquierdos ni capas exteriores del cuerpo.
  const layer = (box: Box, uv: [number, number], inflate = 0.25): Box | undefined =>
    modern ? { ...box, uv, inflate } : undefined;
  const limb = (from: Vec3, width: number, uv: [number, number], legacyUv: [number, number]): Box =>
    ({ from, size: [width, 12, 4], uv: modern ? uv : legacyUv });

  const body: Box = { from: [-4, 12, -2], size: [8, 12, 4], uv: [16, 16] };
  const rightArm = limb([-4 - arm, 12, -2], arm, [40, 16], [40, 16]);
  const leftArm = limb([4, 12, -2], arm, [32, 48], [40, 16]);
  const rightLeg = limb([-4, 0, -2], 4, [0, 16], [0, 16]);
  const leftLeg = limb([0, 0, -2], 4, [16, 48], [0, 16]);

  return [
    { base: headBox(), overlay: hatIsUsable(image) ? hatBox() : undefined },
    { base: body, overlay: layer(body, [16, 32]) },
    { base: rightArm, overlay: layer(rightArm, [40, 32]), pivot: [-4 - arm / 2, 22, 0], rotX: deg(-12), rotZ: deg(-5) },
    { base: leftArm, overlay: layer(leftArm, [48, 48]), pivot: [4 + arm / 2, 22, 0], rotX: deg(12), rotZ: deg(5) },
    { base: rightLeg, overlay: layer(rightLeg, [0, 32]), pivot: [-2, 12, 0], rotX: deg(10) },
    { base: leftLeg, overlay: layer(leftLeg, [0, 48]), pivot: [2, 12, 0], rotX: deg(-10) },
  ];
}

const BODY_YAW = deg(-28);
const BODY_PITCH = deg(10);
const BODY_TEXEL = 14;

/**
 * Devuelve el personaje completo en 3D (data URL).
 * Sin `slim` se deduce de la skin si usa brazos delgados (modelo Alex).
 */
export async function renderSkinBody(png: Blob, slim?: boolean): Promise<string> {
  const image = await loadValidSkin(png);
  return renderModel(image, bodyParts(image, slim ?? looksSlim(image)), { yaw: BODY_YAW, pitch: BODY_PITCH, texel: BODY_TEXEL, square: false });
}

/** Indica si la skin parece de brazos delgados (modelo Alex). */
export async function skinLooksSlim(png: Blob): Promise<boolean> {
  return looksSlim(await loadValidSkin(png));
}

/**
 * Personaje que se gira con el puntero (o con las flechas del teclado)
 * alrededor del eje vertical. Se dibuja en un canvas dentro de `host`.
 */
export class SkinViewer {
  readonly canvas = document.createElement("canvas");
  private image: HTMLImageElement | null = null;
  private slim = false;
  private yaw = BODY_YAW;
  private parts: Part[] = [];
  private bounds: Bounds | null = null;
  private frame = 0;
  private dragX: number | null = null;
  private loads = 0;

  constructor(host: HTMLElement) {
    this.canvas.className = "skin-viewer";
    this.canvas.hidden = true;
    this.canvas.tabIndex = 0;
    this.canvas.setAttribute("role", "img");
    this.canvas.setAttribute("aria-label", "Vista 3D de la skin. Arrastra o usa las flechas para girarla.");
    this.canvas.title = "Arrastra para girar · doble clic para volver al frente";
    host.append(this.canvas);
    this.canvas.addEventListener("pointerdown", event => {
      this.dragX = event.clientX;
      this.canvas.setPointerCapture(event.pointerId);
      this.canvas.classList.add("dragging");
    });
    this.canvas.addEventListener("pointermove", event => {
      if (this.dragX === null) return;
      this.rotate((event.clientX - this.dragX) * 0.012);
      this.dragX = event.clientX;
    });
    const stop = () => { this.dragX = null; this.canvas.classList.remove("dragging"); };
    this.canvas.addEventListener("pointerup", stop);
    this.canvas.addEventListener("pointercancel", stop);
    this.canvas.addEventListener("dblclick", () => { this.yaw = BODY_YAW; this.schedule(); });
    this.canvas.addEventListener("keydown", event => {
      if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
        event.preventDefault();
        this.rotate(deg(event.key === "ArrowLeft" ? -15 : 15));
      }
    });
  }

  get hasSkin() { return this.image !== null; }

  /** Muestra otra skin; devuelve si se dibujó. Sin `slim` se deduce de la skin. */
  async setSkin(png: Blob | null, slim?: boolean): Promise<boolean> {
    // Si llegan dos skins seguidas (por ejemplo al cambiar de cuenta), gana la última.
    const load = ++this.loads;
    if (!png) { this.image = null; this.canvas.hidden = true; return false; }
    try {
      const image = await loadValidSkin(png);
      if (load !== this.loads) return false;
      this.image = image;
      this.slim = slim ?? looksSlim(image);
      this.rebuild();
      this.canvas.hidden = false;
      return true;
    } catch {
      if (load !== this.loads) return false;
      this.image = null;
      this.canvas.hidden = true;
      return false;
    }
  }

  setSlim(slim: boolean) {
    if (slim === this.slim) return;
    this.slim = slim;
    if (this.image) this.rebuild();
  }

  get isSlim() { return this.slim; }

  private rotate(delta: number) {
    this.yaw = (this.yaw + delta) % (Math.PI * 2);
    this.schedule();
  }

  // El marco se calcula para una vuelta entera, así el personaje no cambia de tamaño al girar.
  private rebuild() {
    if (!this.image) return;
    this.parts = bodyParts(this.image, this.slim);
    const turns = Array.from({ length: 24 }, (_, i) => project(this.parts, deg(i * 15), BODY_PITCH));
    this.bounds = boundsOf(turns, false);
    this.schedule();
  }

  private schedule() {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (this.image && this.bounds) paint(this.canvas, this.image, project(this.parts, this.yaw, BODY_PITCH), this.bounds, BODY_TEXEL);
    });
  }
}

/**
 * Pone la cabeza en un círculo de avatar. Sin imagen deja la inicial, que
 * también queda como texto para lectores de pantalla.
 */
export function paintAvatar(node: HTMLElement, letter: string, head: string | null) {
  node.textContent = letter;
  if (head) {
    node.style.backgroundImage = `url("${head}")`;
    node.classList.add("has-head");
  } else {
    node.style.removeProperty("background-image");
    node.classList.remove("has-head");
  }
}
