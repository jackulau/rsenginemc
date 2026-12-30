/**
 * Minecraft-accurate WebGL2 3D Redstone Viewport for RSEngineMC Studio.
 *
 * Graphics & Minecraft Interaction features:
 *  - Per-vertex baked Voxel Ambient Occlusion (exact Minecraft 4-corner smooth AO + diagonal flip)
 *  - Exact Minecraft directional face shading (+Y 1.0, +/-Z 0.88, +/-X 0.78, -Y 0.56)
 *  - Real PCFSoftShadowMap directional shadows & 3 lighting environments (dark / daylight / studio)
 *  - Infinite anti-aliased GLSL shader coordinate grid fading cleanly to horizon
 *  - Pixel-art alpha-cutout Redstone Dust with automatic flat & vertical wall-climbing connections
 *  - Authentic multi-part Repeater, Comparator, Torch, Lever, Extended/Retracted Piston, Observer, Hopper & Lectern models
 *  - Authentic pixel-art spinning 3D dropped item entities (diamonds, swords, sticks, pearls, blocks)
 *  - Minecraft Creative hover wireframe, Build placement ghost + facing arrow, floor-grid placement, and Middle-Click Pick Block
 *  - Crisp non-pulsing 3D Causal Backtrace arcs, X-Ray cutaway sliders, and Camera Spline .webm capture
 */

import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { createBlockTextures, REDSTONE_POWER_RGB, getCatalogEntry } from './textures.js';

const DIR_VEC = {
  east: [1, 0, 0],
  west: [-1, 0, 0],
  south: [0, 0, 1],
  north: [0, 0, -1],
  up: [0, 1, 0],
  down: [0, -1, 0],
};

// Yaw around Y so local +X points toward `dir`
const DIR_YAW = {
  east: 0,
  north: Math.PI / 2,
  west: Math.PI,
  south: -Math.PI / 2,
};

const REDSTONE_TYPES = new Set([
  'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'observer',
  'piston', 'sticky_piston', 'piston_head', 'lamp', 'copper_bulb', 'redstone_block',
  'target', 'rail', 'trapdoor', 'note_block', 'sculk_sensor', 'calibrated_sculk_sensor',
  'daylight_detector', 'oak_pressure_plate', 'stone_pressure_plate',
  'light_weighted_pressure_plate', 'heavy_weighted_pressure_plate', 'tripwire',
]);

const CONTAINER_KINDS = new Set([
  'barrel', 'chest', 'trapped_chest', 'ender_chest', 'furnace', 'blast_furnace',
  'smoker', 'lectern', 'composter', 'cauldron', 'water_cauldron', 'lava_cauldron',
  'powder_snow_cauldron', 'crafter', 'shulker_box',
]);

const CONTAINER_TYPES = new Set(['container', 'hopper', 'dropper', 'dispenser', ...CONTAINER_KINDS]);

const FULL_OCCLUDER_EXCLUDE = new Set([
  'air', 'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'hopper',
  'glass', 'slime', 'honey', 'water', 'lava', 'bubble_column', 'top_slab', 'piston_head', 'rail', 'trapdoor',
  'oak_pressure_plate', 'stone_pressure_plate', 'light_weighted_pressure_plate',
  'heavy_weighted_pressure_plate', 'tripwire', 'lectern', 'chest', 'trapped_chest',
  'ender_chest', 'composter', 'cauldron', 'water_cauldron', 'lava_cauldron',
  'powder_snow_cauldron', 'sculk_sensor', 'calibrated_sculk_sensor', 'daylight_detector',
  'iron_door', 'oak_door', 'oak_fence_gate', 'anvil', 'chipped_anvil', 'damaged_anvil',
  'enchanting_table', 'stonecutter', 'end_portal_frame', 'sculk_shrieker', 'farmland',
  'dirt_path', 'cactus', 'brewing_stand', 'grindstone', 'bell', 'campfire', 'soul_campfire',
]);

const FACING_NORTH_YAW = {
  north: 0,
  west: Math.PI / 2,
  south: Math.PI,
  east: -Math.PI / 2,
};

const DUST_CONNECTORS = new Set([
  'dust', 'torch', 'repeater', 'comparator', 'lever', 'button',
  'redstone_block', 'target', 'observer', 'sculk_sensor', 'calibrated_sculk_sensor',
  'daylight_detector', 'oak_pressure_plate', 'stone_pressure_plate',
  'light_weighted_pressure_plate', 'heavy_weighted_pressure_plate',
]);

function powerToThreeColor(power) {
  const rgb = REDSTONE_POWER_RGB[Math.max(0, Math.min(15, power | 0))];
  return new THREE.Color(rgb[0] / 255, rgb[1] / 255, rgb[2] / 255);
}

// 6 faces of a unit cube centered at origin (-0.5..+0.5) with face normal, tangent u, bitangent v, and Minecraft shade
const CUBE_FACES = [
  { name: 'east', matIdx: 0, n: [1, 0, 0], u: [0, 0, -1], v: [0, 1, 0], shade: 0.78 },
  { name: 'west', matIdx: 1, n: [-1, 0, 0], u: [0, 0, 1], v: [0, 1, 0], shade: 0.78 },
  { name: 'up', matIdx: 2, n: [0, 1, 0], u: [1, 0, 0], v: [0, 0, -1], shade: 1.0 },
  { name: 'down', matIdx: 3, n: [0, -1, 0], u: [1, 0, 0], v: [0, 0, 1], shade: 0.56 },
  { name: 'south', matIdx: 4, n: [0, 0, 1], u: [1, 0, 0], v: [0, 1, 0], shade: 0.88 },
  { name: 'north', matIdx: 5, n: [0, 0, -1], u: [-1, 0, 0], v: [0, 1, 0], shade: 0.88 },
];

const FACE_BY_NAME = Object.fromEntries(CUBE_FACES.map((f) => [f.name, f]));

const AO_CURVE = [1.0, 0.82, 0.66, 0.50];

function worldNormalShade(wn) {
  if (wn[1] > 0) return 1.0;
  if (wn[1] < 0) return 0.56;
  return wn[2] !== 0 ? 0.88 : 0.78;
}

/**
 * Build a unit BoxGeometry with per-vertex Minecraft voxel Ambient Occlusion + world-space directional face shading.
 * Automatically flips quad triangulation diagonal so AO interpolates symmetrically.
 */
function buildAoCubeGeometry(bx, by, bz, isSolidAt, localRotY = 0, localRotZ = 0, localRotX = 0) {
  const positions = [];
  const normals = [];
  const uvs = [];
  const colors = [];
  const groups = [];

  // Match Three.js Mesh default Euler 'XYZ' order
  const quat = new THREE.Quaternion().setFromEuler(new THREE.Euler(localRotX, localRotY, localRotZ, 'XYZ'));
  const rotInt = (vec) => {
    const v = new THREE.Vector3(vec[0], vec[1], vec[2]).applyQuaternion(quat);
    return [Math.round(v.x), Math.round(v.y), Math.round(v.z)];
  };

  let vertCursor = 0;
  for (const f of CUBE_FACES) {
    const wn = rotInt(f.n);
    const wu = rotInt(f.u);
    const wv = rotInt(f.v);
    const faceShade = worldNormalShade(wn);

    const su = [-1, 1, 1, -1];
    const sv = [-1, -1, 1, 1];
    const cornerUV = [[0, 0], [1, 0], [1, 1], [0, 1]];
    const cornerPos = [];
    const cornerAO = [];

    for (let c = 0; c < 4; c++) {
      const pu = su[c];
      const pv = sv[c];
      cornerPos.push([
        0.5 * (f.n[0] + pu * f.u[0] + pv * f.v[0]),
        0.5 * (f.n[1] + pu * f.u[1] + pv * f.v[1]),
        0.5 * (f.n[2] + pu * f.u[2] + pv * f.v[2]),
      ]);
      const s1 = isSolidAt(bx + wn[0] + pu * wu[0], by + wn[1] + pu * wu[1], bz + wn[2] + pu * wu[2]) ? 1 : 0;
      const s2 = isSolidAt(bx + wn[0] + pv * wv[0], by + wn[1] + pv * wv[1], bz + wn[2] + pv * wv[2]) ? 1 : 0;
      const cr = (s1 && s2)
        ? 1
        : (isSolidAt(
            bx + wn[0] + pu * wu[0] + pv * wv[0],
            by + wn[1] + pu * wu[1] + pv * wv[1],
            bz + wn[2] + pu * wu[2] + pv * wv[2]
          ) ? 1 : 0);
      const occ = (s1 && s2) ? 3 : (s1 + s2 + cr);
      cornerAO.push(AO_CURVE[occ] * faceShade);
    }

    const tris = (cornerAO[0] + cornerAO[2] > cornerAO[1] + cornerAO[3])
      ? [0, 1, 2, 0, 2, 3]
      : [1, 2, 3, 1, 3, 0];

    for (const idx of tris) {
      positions.push(...cornerPos[idx]);
      normals.push(...f.n);
      uvs.push(...cornerUV[idx]);
      const shade = cornerAO[idx];
      colors.push(shade, shade, shade);
    }
    groups.push({ start: vertCursor, count: 6, materialIndex: f.matIdx });
    vertCursor += 6;
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
  for (const g of groups) geo.addGroup(g.start, g.count, g.materialIndex);
  geo.userData.disposeGeo = true;
  return geo;
}

function defaultMcFaceUV(faceName, from, to) {
  const [x1, y1, z1] = from;
  const [x2, y2, z2] = to;
  switch (faceName) {
    case 'north': return [16 - x2, 16 - y2, 16 - x1, 16 - y1];
    case 'south': return [x1, 16 - y2, x2, 16 - y1];
    case 'east':  return [16 - z2, 16 - y2, 16 - z1, 16 - y1];
    case 'west':  return [z1, 16 - y2, z2, 16 - y1];
    case 'up':    return [x1, z1, x2, z2];
    case 'down':  return [x1, 16 - z2, x2, 16 - z1];
    default:      return [0, 0, 16, 16];
  }
}

/**
 * Build a pixel-exact Minecraft 1.21.4 block-model element geometry from Mojang [0..16] pixel coordinates,
 * per-face [u1, v1, u2, v2] pixel UVs, clockwise UV rotation (0|90|180|270), and optional element rotation.
 */
function buildMcElementGeometry(from, to, faceDefs, elemRot = null) {
  const [x1, y1, z1] = from;
  const [x2, y2, z2] = to;
  const cx = (x1 + x2) / 32 - 0.5;
  const cy = (y1 + y2) / 32 - 0.5;
  const cz = (z1 + z2) / 32 - 0.5;
  const hx = (x2 - x1) / 32;
  const hy = (y2 - y1) / 32;
  const hz = (z2 - z1) / 32;

  let rotMat = null;
  let origin = null;
  if (elemRot && elemRot.angle) {
    const rad = (elemRot.angle * Math.PI) / 180;
    const axis = elemRot.axis === 'x'
      ? new THREE.Vector3(1, 0, 0)
      : (elemRot.axis === 'z' ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3(0, 1, 0));
    rotMat = new THREE.Matrix4().makeRotationAxis(axis, rad);
    const o = elemRot.origin || [8, 8, 8];
    origin = new THREE.Vector3(o[0] / 16 - 0.5, o[1] / 16 - 0.5, o[2] / 16 - 0.5);
  }

  const positions = [];
  const normals = [];
  const uvs = [];
  const colors = [];
  const groups = [];
  const matKeys = [];
  const matKeyIndex = new Map();

  let vertCursor = 0;
  const su = [-1, 1, 1, -1];
  const sv = [-1, -1, 1, 1];
  const tmpP = new THREE.Vector3();
  const tmpN = new THREE.Vector3();

  for (const [faceName, def] of Object.entries(faceDefs)) {
    if (!def || !def.tex) continue;
    const f = FACE_BY_NAME[faceName];
    if (!f) continue;

    const matKey = def.matKey || def.tex;
    let mIdx = matKeyIndex.get(matKey);
    if (mIdx === undefined) {
      mIdx = matKeys.length;
      matKeyIndex.set(matKey, mIdx);
      matKeys.push({ key: matKey, tex: def.tex, opts: def.opts || {} });
    }

    const [u1, v1, u2, v2] = def.uv || defaultMcFaceUV(faceName, from, to);
    const baseUV = [
      [u1 / 16, 1 - v2 / 16], // c=0: bottom-left
      [u2 / 16, 1 - v2 / 16], // c=1: bottom-right
      [u2 / 16, 1 - v1 / 16], // c=2: top-right
      [u1 / 16, 1 - v1 / 16], // c=3: top-left
    ];
    const steps = ((((def.rot || 0) / 90) | 0) % 4 + 4) % 4;

    tmpN.set(f.n[0], f.n[1], f.n[2]);
    if (rotMat) tmpN.transformDirection(rotMat);
    const shade = f.shade;

    const cornerPos = [];
    for (let c = 0; c < 4; c++) {
      const pu = su[c];
      const pv = sv[c];
      tmpP.set(
        cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
        cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
        cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz
      );
      if (rotMat) {
        tmpP.sub(origin).applyMatrix4(rotMat).add(origin);
      }
      cornerPos.push([tmpP.x, tmpP.y, tmpP.z]);
    }

    for (const idx of [0, 1, 2, 0, 2, 3]) {
      positions.push(...cornerPos[idx]);
      normals.push(tmpN.x, tmpN.y, tmpN.z);
      uvs.push(...baseUV[(idx + steps) & 3]);
      colors.push(shade, shade, shade);
    }
    groups.push({ start: vertCursor, count: 6, materialIndex: mIdx });
    vertCursor += 6;
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
  for (const g of groups) geo.addGroup(g.start, g.count, g.materialIndex);
  geo.userData.disposeGeo = true;
  return { geo, matKeys };
}

/**
 * Infinite anti-aliased procedural GLSL grid (1-block minor + 16-block chunk major, smooth radial fog).
 */
function createInfiniteGridMesh() {
  const geo = new THREE.PlaneGeometry(400, 400);
  geo.rotateX(-Math.PI / 2);
  const mat = new THREE.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    uniforms: {
      uMinorColor: { value: new THREE.Color(0x232732) },
      uMajorColor: { value: new THREE.Color(0x363d4e) },
      uFadeDist: { value: 64.0 },
      uOpacity: { value: 0.9 },
    },
    vertexShader: `
      varying vec3 vWorldPos;
      void main() {
        vec4 wp = modelMatrix * vec4(position, 1.0);
        vWorldPos = wp.xyz;
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
    fragmentShader: `
      uniform vec3 uMinorColor;
      uniform vec3 uMajorColor;
      uniform float uFadeDist;
      uniform float uOpacity;
      varying vec3 vWorldPos;

      float gridLine(vec2 coord, float scale) {
        vec2 g = abs(fract(coord / scale - 0.5) - 0.5) / fwidth(coord / scale);
        float line = min(g.x, g.y);
        return 1.0 - min(line, 1.0);
      }

      void main() {
        float minor = gridLine(vWorldPos.xz, 1.0);
        float major = gridLine(vWorldPos.xz, 16.0);
        float dist = length(vWorldPos.xz - cameraPosition.xz);
        float fade = smoothstep(uFadeDist, uFadeDist * 0.14, dist);
        vec3 col = mix(uMinorColor, uMajorColor, major);
        float alpha = max(minor * 0.48, major * 0.85) * fade * uOpacity;
        if (alpha < 0.005) discard;
        gl_FragColor = vec4(col, alpha);
      }
    `,
  });
  const mesh = new THREE.Mesh(geo, mat);
  mesh.position.y = -0.004;
  mesh.renderOrder = -1;
  return mesh;
}

export class RedstoneRenderer3D {
  constructor(canvas, callbacks = {}) {
    this.canvas = canvas;
    this.callbacks = callbacks;

    this.scene = new THREE.Scene();
    this.envMode = 'dark';

    const w = canvas.clientWidth || 800;
    const h = canvas.clientHeight || 600;
    this.camera = new THREE.PerspectiveCamera(44, w / h, 0.1, 450);
    this.camera.position.set(10, 9, 12);

    this.renderer = new THREE.WebGLRenderer({
      canvas,
      antialias: true,
      alpha: true,
      preserveDrawingBuffer: true,
      powerPreference: 'high-performance',
    });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.setSize(w, h, false);
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.06;
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;

    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.09;
    this.controls.target.set(3, 1.5, 2);

    this.hemiLight = new THREE.HemisphereLight(0xdce8ff, 0x2a2f3d, 0.78);
    this.scene.add(this.hemiLight);

    this.sunLight = new THREE.DirectionalLight(0xfff7e8, 1.18);
    this.sunLight.position.set(22, 36, 18);
    this.sunLight.castShadow = true;
    this.sunLight.shadow.mapSize.set(2048, 2048);
    this.sunLight.shadow.camera.near = 2;
    this.sunLight.shadow.camera.far = 120;
    this.sunLight.shadow.camera.left = -28;
    this.sunLight.shadow.camera.right = 28;
    this.sunLight.shadow.camera.top = 28;
    this.sunLight.shadow.camera.bottom = -28;
    this.sunLight.shadow.bias = -0.0006;
    this.sunLight.shadow.normalBias = 0.025;
    this.scene.add(this.sunLight);
    this.scene.add(this.sunLight.target);

    this.fillLight = new THREE.DirectionalLight(0x88a8d8, 0.28);
    this.fillLight.position.set(-18, 14, -20);
    this.scene.add(this.fillLight);

    const shadowPlaneGeo = new THREE.PlaneGeometry(240, 240);
    shadowPlaneGeo.rotateX(-Math.PI / 2);
    this.shadowFloor = new THREE.Mesh(
      shadowPlaneGeo,
      new THREE.ShadowMaterial({ opacity: 0.28 })
    );
    this.shadowFloor.receiveShadow = true;
    this.shadowFloor.position.y = -0.002;
    this.scene.add(this.shadowFloor);

    this.grid = createInfiniteGridMesh();
    this.scene.add(this.grid);

    // Invisible floor plane for raycasting empty grid cells in Build mode (supports blank canvas building!)
    this.floorY = 0;
    this.floorPlane = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);

    this.textures = createBlockTextures(THREE);

    // Real Minecraft 1.21.4 Superflat Grass World + Chunky 3D Voxel Clouds (visible in `minecraft` env mode!)
    const mcGrassGeo = new THREE.PlaneGeometry(1400, 1400);
    mcGrassGeo.rotateX(-Math.PI / 2);
    this._mcGrassEntry = this.textures.getTexture('grass_block_top');
    const mcGrassTex = new THREE.CanvasTexture(this._mcGrassEntry.canvas);
    mcGrassTex.wrapS = THREE.RepeatWrapping;
    mcGrassTex.wrapT = THREE.RepeatWrapping;
    mcGrassTex.repeat.set(1400, 1400);
    mcGrassTex.magFilter = THREE.NearestFilter;
    mcGrassTex.minFilter = THREE.NearestMipmapLinearFilter;
    mcGrassTex.colorSpace = THREE.SRGBColorSpace;
    mcGrassTex.needsUpdate = true;
    this._mcGrassTex = mcGrassTex;
    this.mcGrassFloor = new THREE.Mesh(
      mcGrassGeo,
      new THREE.MeshLambertMaterial({ map: mcGrassTex })
    );
    this.mcGrassFloor.receiveShadow = true;
    this.mcGrassFloor.position.set(0, -0.005, 0);
    this.mcGrassFloor.visible = false;
    this.scene.add(this.mcGrassFloor);

    // Official Mojang Minecraft Fancy 3D Voxel Cloud Deck floating in heroic sky horizon
    this.mcClouds = new THREE.Group();
    const cloudMat = new THREE.MeshLambertMaterial({ color: 0xffffff, emissive: 0xe8f2ff, emissiveIntensity: 0.45 });
    const cloudLayout = [
      [-68, 22, -62, 28, 2.2, 12], [-22, 23, -72, 36, 2.2, 14], [28, 22, -64, 30, 2.2, 12],
      [78, 23, -58, 28, 2.2, 14], [-96, 24, -105, 36, 2.2, 16], [-38, 25, -112, 46, 2.2, 16],
      [22, 25, -108, 40, 2.2, 14], [84, 24, -100, 34, 2.2, 14], [-10, 21, -48, 20, 2.2, 10],
      [48, 22, -46, 22, 2.2, 10], [-52, 26, -148, 48, 2.2, 18], [32, 26, -145, 44, 2.2, 16],
    ];
    for (const [cx, cy, cz, cw, ch, cd] of cloudLayout) {
      const cm = new THREE.Mesh(new THREE.BoxGeometry(cw, ch, cd), cloudMat);
      cm.position.set(cx, cy, cz);
      this.mcClouds.add(cm);
    }
    this.mcClouds.visible = false;
    this.scene.add(this.mcClouds);

    this.worldGroup = new THREE.Group();
    this.entityGroup = new THREE.Group();
    this.causalGroup = new THREE.Group();
    this.labelGroup = new THREE.Group();
    this.scene.add(this.worldGroup, this.entityGroup, this.causalGroup, this.labelGroup);

    // Selected block outline
    const selGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.012, 1.012, 1.012));
    this.selectionBox = new THREE.LineSegments(
      selGeo,
      new THREE.LineBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.95 })
    );
    this.selectionBox.visible = false;
    this.scene.add(this.selectionBox);

    // Minecraft Creative hover outline (existing block)
    const hoverGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.008, 1.008, 1.008));
    this.hoverBox = new THREE.LineSegments(
      hoverGeo,
      new THREE.LineBasicMaterial({ color: 0xe4e7ec, transparent: true, opacity: 0.45 })
    );
    this.hoverBox.visible = false;
    this.scene.add(this.hoverBox);

    // Minecraft Build ghost wireframe + directional facing arrow
    this.ghostGroup = new THREE.Group();
    const ghostWire = new THREE.LineSegments(
      new THREE.EdgesGeometry(new THREE.BoxGeometry(1.006, 1.006, 1.006)),
      new THREE.LineBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.9 })
    );
    const ghostFill = new THREE.Mesh(
      new THREE.BoxGeometry(0.98, 0.98, 0.98),
      new THREE.MeshBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.14, depthWrite: false })
    );
    // Crisp arrow on top of ghost box pointing along +X (rotated to placement facing)
    this.ghostArrow = new THREE.Group();
    const shaft = new THREE.Mesh(
      new THREE.BoxGeometry(0.46, 0.03, 0.10),
      new THREE.MeshBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.92 })
    );
    shaft.position.set(-0.06, 0.52, 0);
    const tip = new THREE.Mesh(
      new THREE.ConeGeometry(0.14, 0.24, 4),
      new THREE.MeshBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.95 })
    );
    tip.rotation.z = -Math.PI / 2;
    tip.position.set(0.24, 0.52, 0);
    this.ghostArrow.add(shaft, tip);
    this.ghostGroup.add(ghostWire, ghostFill, this.ghostArrow);
    this.ghostGroup.visible = false;
    this.scene.add(this.ghostGroup);

    this.hoverConfig = { tool: 'interact', facing: 'east', showArrow: false };

    // Reusable unit geometries
    this.geoCube = new THREE.BoxGeometry(1, 1, 1);
    this.geoSlab = new THREE.BoxGeometry(1, 0.5, 1);
    this.geoDiodeBase = new THREE.BoxGeometry(1, 0.125, 1);
    this.geoDustPlane = new THREE.PlaneGeometry(1, 1);
    this.geoDustPlane.rotateX(-Math.PI / 2);
    this.geoTorchPeg = new THREE.BoxGeometry(0.125, 0.5, 0.125);
    this.geoTorchTip = new THREE.BoxGeometry(0.125, 0.125, 0.125);
    this.geoDiodePeg = new THREE.BoxGeometry(0.125, 0.18, 0.125);
    this.geoDiodeTip = new THREE.BoxGeometry(0.125, 0.11, 0.125);

    this.lastBlocks = [];
    this.lastEntities = [];
    this.lastCausalEdges = [];
    this.diffHighlightSet = new Set();
    this.pickableMeshes = [];
    this.selectedPos = null;
    this._lastQuatKey = '';

    this.xray = {
      minY: -64,
      maxY: 256,
      solidOpacity: 1.0,
      containerOpacity: 1.0,
      redstoneOpacity: 1.0,
      showSignalLabels: false,
    };

    this.keyframes = [];
    this.splineAnim = null;
    this.keysDown = new Set();
    this.raycaster = new THREE.Raycaster();
    this.pointerDownPos = null;

    this._frames = 0;
    this._fpsTime = performance.now();
    this.fps = 60;

    this.setEnvironment('dark');
    this._bindEvents();
    this._animate();
  }

  setHoverConfig({ tool, facing, showArrow } = {}) {
    if (tool !== undefined) this.hoverConfig.tool = tool;
    if (facing !== undefined) this.hoverConfig.facing = facing;
    if (showArrow !== undefined) this.hoverConfig.showArrow = showArrow;
    this._applyGhostArrowOrientation();
    if (this.hoverConfig.tool !== 'place') this.ghostGroup.visible = false;
  }

  _applyGhostArrowOrientation() {
    const f = this.hoverConfig.facing || 'east';
    this.ghostArrow.visible = !!this.hoverConfig.showArrow;
    this.ghostArrow.rotation.set(0, 0, 0);
    if (f === 'up') this.ghostArrow.rotation.z = Math.PI / 2;
    else if (f === 'down') this.ghostArrow.rotation.z = -Math.PI / 2;
    else this.ghostArrow.rotation.y = DIR_YAW[f] ?? 0;
  }

  /** Return the horizontal cardinal direction the camera is currently looking toward (real Minecraft placement rule). */
  getHorizontalLookFacing() {
    const dir = new THREE.Vector3();
    this.camera.getWorldDirection(dir);
    if (Math.abs(dir.x) >= Math.abs(dir.z)) return dir.x >= 0 ? 'east' : 'west';
    return dir.z >= 0 ? 'south' : 'north';
  }

  setEnvironment(mode = 'dark') {
    this.envMode = mode;
    const isMc = mode === 'minecraft';
    const isMatte = mode === 'matte';
    if (this.mcGrassFloor) this.mcGrassFloor.visible = isMc;
    if (this.mcClouds) this.mcClouds.visible = isMc;
    this.grid.visible = !isMc && !isMatte;
    if (this.shadowFloor) this.shadowFloor.visible = !isMatte;
    if (isMatte) {
      // Pixel-perfect transparent 3D foreground alpha-matte pass from the exact same camera!
      this.scene.background = null;
      this.scene.fog = null;
      this.renderer.setClearColor(0x000000, 0);
      this.hemiLight.color.setHex(0xe8f3ff);
      this.hemiLight.groundColor.setHex(0x527d3c);
      this.hemiLight.intensity = 1.02;
      this.sunLight.color.setHex(0xfff6dc);
      this.sunLight.intensity = 1.38;
      this.fillLight.color.setHex(0xa8ccff);
      this.fillLight.intensity = 0.28;
      return;
    }
    this.renderer.setClearColor(0x000000, 1);
    if (isMc) {
      if (this._mcGrassTex) this._mcGrassTex.needsUpdate = true;
      // Authentic Minecraft Java 1.21.4 Superflat Plains daylight sky, crisp pixelated grass, chunky voxel clouds!
      this.scene.background = new THREE.Color(0x78a7ff);
      this.scene.fog = new THREE.Fog(0xaed0ff, 110, 340);
      this.hemiLight.color.setHex(0xe8f3ff);
      this.hemiLight.groundColor.setHex(0x527d3c);
      this.hemiLight.intensity = 1.02;
      this.sunLight.color.setHex(0xfff6dc);
      this.sunLight.intensity = 1.38;
      this.fillLight.color.setHex(0xa8ccff);
      this.fillLight.intensity = 0.28;
      this.shadowFloor.material.opacity = 0.24;
      this.hoverBox.material.color.setHex(0x1f2430);
    } else if (mode === 'daylight') {
      this.scene.background = new THREE.Color(0xc8e0f6);
      this.scene.fog = new THREE.Fog(0xc8e0f6, 48, 145);
      this.hemiLight.color.setHex(0xffffff);
      this.hemiLight.groundColor.setHex(0x6d7d8f);
      this.hemiLight.intensity = 0.92;
      this.sunLight.color.setHex(0xfff5de);
      this.sunLight.intensity = 1.25;
      this.fillLight.intensity = 0.22;
      this.shadowFloor.material.opacity = 0.22;
      this.grid.material.uniforms.uMinorColor.value.setHex(0x9ab4cc);
      this.grid.material.uniforms.uMajorColor.value.setHex(0x7292b0);
      this.grid.material.uniforms.uOpacity.value = 0.68;
      this.hoverBox.material.color.setHex(0x1f2430);
    } else if (mode === 'studio') {
      this.scene.background = new THREE.Color(0x1c1f26);
      this.scene.fog = new THREE.Fog(0x1c1f26, 48, 145);
      this.hemiLight.color.setHex(0xf0f4ff);
      this.hemiLight.groundColor.setHex(0x3a3f4c);
      this.hemiLight.intensity = 0.88;
      this.sunLight.color.setHex(0xfffaf0);
      this.sunLight.intensity = 1.15;
      this.fillLight.intensity = 0.34;
      this.shadowFloor.material.opacity = 0.26;
      this.grid.material.uniforms.uMinorColor.value.setHex(0x2f3440);
      this.grid.material.uniforms.uMajorColor.value.setHex(0x474f60);
      this.grid.material.uniforms.uOpacity.value = 0.82;
      this.hoverBox.material.color.setHex(0xe4e7ec);
    } else {
      this.scene.background = new THREE.Color(0x0c0d10);
      this.scene.fog = new THREE.Fog(0x0c0d10, 44, 130);
      this.hemiLight.color.setHex(0xe8effc);
      this.hemiLight.groundColor.setHex(0x262a34);
      this.hemiLight.intensity = 0.82;
      this.sunLight.color.setHex(0xfff7ea);
      this.sunLight.intensity = 1.18;
      this.fillLight.intensity = 0.30;
      this.shadowFloor.material.opacity = 0.34;
      this.grid.material.uniforms.uMinorColor.value.setHex(0x2a2f3b);
      this.grid.material.uniforms.uMajorColor.value.setHex(0x41485a);
      this.grid.material.uniforms.uOpacity.value = 0.95;
      this.hoverBox.material.color.setHex(0xe4e7ec);
    }
  }

  snapView(axis) {
    const tgt = this.controls.target.clone();
    const dist = Math.max(7, this.camera.position.distanceTo(tgt));
    const offsets = {
      east: [dist, 0.01, 0],
      west: [-dist, 0.01, 0],
      south: [0, 0.01, dist],
      north: [0, 0.01, -dist],
      top: [0.01, dist, 0.01],
      bottom: [0.01, -dist, 0.01],
      iso: [dist * 0.62, dist * 0.56, dist * 0.72],
    };
    const off = offsets[axis] || offsets.iso;
    this.camera.position.set(tgt.x + off[0], tgt.y + off[1], tgt.z + off[2]);
    this.controls.update();
  }

  _bindEvents() {
    window.addEventListener('resize', () => this.resize());
    window.addEventListener('keydown', (e) => {
      if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;
      this.keysDown.add(e.code);
    });
    window.addEventListener('keyup', (e) => this.keysDown.delete(e.code));

    this.canvas.addEventListener('pointerdown', (e) => {
      this.pointerDownPos = { x: e.clientX, y: e.clientY, button: e.button };
      if (e.button === 1) e.preventDefault();
    });
    this.canvas.addEventListener('pointermove', (e) => {
      if (e.buttons !== 0) {
        this.hoverBox.visible = false;
        this.ghostGroup.visible = false;
        return;
      }
      this._updateHover(e);
    });
    this.canvas.addEventListener('pointerleave', () => {
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;
    });
    this.canvas.addEventListener('pointerup', (e) => {
      if (!this.pointerDownPos) return;
      const dx = e.clientX - this.pointerDownPos.x;
      const dy = e.clientY - this.pointerDownPos.y;
      const btn = this.pointerDownPos.button;
      this.pointerDownPos = null;
      if (Math.hypot(dx, dy) > 6) return;
      if (btn === 0) this._handleClick(e);
      else if (btn === 1) this._handlePickBlock(e);
    });
  }

  resize() {
    const parent = this.canvas.parentElement;
    if (!parent) return;
    const w = Math.max(100, parent.clientWidth);
    const h = Math.max(100, parent.clientHeight);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(w, h, false);
  }

  _raycastPointer(event) {
    const rect = this.canvas.getBoundingClientRect();
    const mouse = new THREE.Vector2(
      ((event.clientX - rect.left) / rect.width) * 2 - 1,
      -((event.clientY - rect.top) / rect.height) * 2 + 1
    );
    this.raycaster.setFromCamera(mouse, this.camera);
    const hits = this.raycaster.intersectObjects(this.pickableMeshes, true);
    if (hits.length) {
      let obj = hits[0].object;
      while (obj && !obj.userData?.block) obj = obj.parent;
      if (obj && obj.userData?.block) {
        const blk = obj.userData.block;
        const normal = hits[0].face?.normal
          ? hits[0].face.normal.clone().transformDirection(hits[0].object.matrixWorld).round()
          : new THREE.Vector3(0, 1, 0);
        const nx = Math.round(normal.x);
        const ny = Math.round(normal.y);
        const nz = Math.round(normal.z);
        return {
          hitBlock: true,
          blk,
          normal: [nx, ny, nz],
          adjacentPos: [blk.pos[0] + nx, blk.pos[1] + ny, blk.pos[2] + nz],
        };
      }
    }
    // Fallback to ground floor grid cell (for empty canvas or building outward on y=floorY)
    const pt = new THREE.Vector3();
    if (this.raycaster.ray.intersectPlane(this.floorPlane, pt)) {
      if (Math.abs(pt.x) <= 64 && Math.abs(pt.z) <= 64) {
        return {
          hitBlock: false,
          blk: null,
          normal: [0, 1, 0],
          adjacentPos: [Math.floor(pt.x), this.floorY, Math.floor(pt.z)],
        };
      }
    }
    return null;
  }

  _updateHover(event) {
    const hit = this._raycastPointer(event);
    if (!hit) {
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;
      return;
    }
    if (this.hoverConfig.tool === 'place') {
      this.hoverBox.visible = false;
      const [ax, ay, az] = hit.adjacentPos;
      this.ghostGroup.position.set(ax + 0.5, ay + 0.5, az + 0.5);
      this._applyGhostArrowOrientation();
      this.ghostGroup.visible = true;
    } else if (hit.hitBlock) {
      this.ghostGroup.visible = false;
      const [bx, by, bz] = hit.blk.pos;
      this.hoverBox.position.set(bx + 0.5, by + 0.5, bz + 0.5);
      this.hoverBox.visible = true;
    } else {
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;
    }
  }

  _handleClick(event) {
    const hit = this._raycastPointer(event);
    if (!hit) return;
    if (hit.hitBlock) {
      this.setSelectedPos(hit.blk.pos);
      if (this.callbacks.onBlockClick) {
        this.callbacks.onBlockClick(hit.blk, hit.adjacentPos, hit.normal);
      }
    } else if (this.hoverConfig.tool === 'place' && this.callbacks.onFloorPlace) {
      this.callbacks.onFloorPlace(hit.adjacentPos, hit.normal);
    }
  }

  _handlePickBlock(event) {
    const hit = this._raycastPointer(event);
    if (hit?.hitBlock && this.callbacks.onPickBlock) {
      this.callbacks.onPickBlock(hit.blk);
    }
  }

  setSelectedPos(pos) {
    this.selectedPos = pos ? [...pos] : null;
    if (pos) {
      this.selectionBox.position.set(pos[0] + 0.5, pos[1] + 0.5, pos[2] + 0.5);
      this.selectionBox.visible = true;
    } else {
      this.selectionBox.visible = false;
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;
    }
  }

  focusBlock(pos) {
    if (!pos) return;
    this.setSelectedPos(pos);
    this.controls.target.set(pos[0] + 0.5, pos[1] + 0.5, pos[2] + 0.5);
  }

  frameCircuit(blocks) {
    if (!blocks || !blocks.length) {
      this.floorY = 0;
      this.floorPlane.constant = 0;
      this.grid.position.set(0, -0.004, 0);
      this.shadowFloor.position.set(0, -0.002, 0);
      this.controls.target.set(3, 0.5, 3);
      this.camera.position.set(10, 8, 11);
      this.controls.update();
      return;
    }
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
    for (const b of blocks) {
      minX = Math.min(minX, b.pos[0]); maxX = Math.max(maxX, b.pos[0]);
      minY = Math.min(minY, b.pos[1]); maxY = Math.max(maxY, b.pos[1]);
      minZ = Math.min(minZ, b.pos[2]); maxZ = Math.max(maxZ, b.pos[2]);
    }
    const cx = (minX + maxX) / 2 + 0.5;
    const cy = (minY + maxY) / 2 + 0.5;
    const cz = (minZ + maxZ) / 2 + 0.5;
    const span = Math.max(maxX - minX + 1, maxY - minY + 1, maxZ - minZ + 1, 5);
    this.controls.target.set(cx, cy, cz);
    this.camera.position.set(cx + span * 0.78, cy + span * 0.64 + 1.6, cz + span * 0.94);
    this.controls.update();

    this.floorY = minY;
    this.floorPlane.constant = -minY;
    this.grid.position.set(Math.floor(cx), minY - 0.004, Math.floor(cz));
    this.shadowFloor.position.set(cx, minY - 0.002, cz);
    if (this.mcGrassFloor) this.mcGrassFloor.position.set(Math.floor(cx), minY - 0.005, Math.floor(cz));
    if (this.mcClouds) this.mcClouds.position.set(cx, minY, cz);

    const pad = Math.max(18, span * 1.4);
    this.sunLight.position.set(cx + pad * 0.7, cy + pad * 1.2, cz + pad * 0.55);
    this.sunLight.target.position.set(cx, cy, cz);
    this.sunLight.shadow.camera.left = -pad;
    this.sunLight.shadow.camera.right = pad;
    this.sunLight.shadow.camera.top = pad;
    this.sunLight.shadow.camera.bottom = -pad;
    this.sunLight.shadow.camera.updateProjectionMatrix();
  }

  setXray(opts) {
    Object.assign(this.xray, opts);
    this.updateScene(this.lastBlocks, this.lastEntities);
  }

  setDiffHighlights(posList) {
    this.diffHighlightSet = new Set((posList || []).map((p) => `${p[0]},${p[1]},${p[2]}`));
    this.updateScene(this.lastBlocks, this.lastEntities);
  }

  _clearGroup(group) {
    while (group.children.length) {
      const ch = group.children[0];
      group.remove(ch);
      ch.traverse((o) => {
        if (o.material) {
          const mats = Array.isArray(o.material) ? o.material : [o.material];
          for (const m of mats) {
            if (m.userData?.disposeTex && m.map) m.map.dispose();
            m.dispose();
          }
        }
        if (o.geometry && o.userData?.disposeGeo) o.geometry.dispose();
      });
    }
  }

  _categoryOpacity(type) {
    if (REDSTONE_TYPES.has(type)) return this.xray.redstoneOpacity;
    if (CONTAINER_TYPES.has(type)) return this.xray.containerOpacity;
    return this.xray.solidOpacity;
  }

  _makeStdMat(texKey, opacity = 1.0, { emissive = 0x000000, emissiveIntensity = 0, vertexColors = false, side = THREE.FrontSide, cutout = false } = {}) {
    const entry = this.textures.getTexture(texKey);
    const isTranslucent =
      texKey === 'water' || texKey === 'water_still' || texKey === 'slime' || texKey === 'slime_block' ||
      texKey === 'honey' || texKey === 'honey_block_side' || texKey === 'ice' || texKey === 'frosted_ice' ||
      texKey.includes('stained_glass') || texKey === 'tinted_glass';
    const isCutout = cutout || (!isTranslucent && entry.transparent);
    const trans = isTranslucent || isCutout || opacity < 0.99;
    return new THREE.MeshStandardMaterial({
      map: entry.tex,
      roughness: 0.84,
      metalness: 0.04,
      transparent: trans,
      alphaTest: isCutout ? 0.35 : 0,
      opacity,
      depthWrite: isCutout || !trans || opacity > 0.88,
      emissive,
      emissiveIntensity,
      vertexColors,
      side,
    });
  }

  _catalogSixFaces(blockId, fallbackKey = null) {
    const entry = getCatalogEntry(blockId);
    const fb = fallbackKey || blockId;
    if (!entry || !entry.f) return [fb, fb, fb, fb, fb, fb];
    const f = entry.f;
    if (typeof f === 'string') {
      const k = f || fb;
      return [k, k, k, k, k, k];
    }
    if (Array.isArray(f) && f.length === 3) {
      const [up, down, side] = f;
      return [side || fb, side || fb, up || fb, down || fb, side || fb, side || fb];
    }
    if (Array.isArray(f) && f.length === 6) {
      return f.map((k) => k || fb);
    }
    return [fb, fb, fb, fb, fb, fb];
  }

  _makeSixFaceMats(faceKeys, opacity, opts = {}) {
    const uniq = new Set(faceKeys);
    if (uniq.size === 1) return this._makeStdMat(faceKeys[0], opacity, opts);
    const map = new Map();
    return faceKeys.map((k) => {
      if (!map.has(k)) map.set(k, this._makeStdMat(k, opacity, opts));
      return map.get(k);
    });
  }

  _makeMcElem(from, to, faceDefs, opacity = 1.0, elemRot = null, { castShadow = true, receiveShadow = true } = {}) {
    const { geo, matKeys } = buildMcElementGeometry(from, to, faceDefs, elemRot);
    const mats = matKeys.map((mk) => this._makeStdMat(mk.tex, opacity, { vertexColors: true, ...mk.opts }));
    const mesh = new THREE.Mesh(geo, mats.length === 1 ? mats[0] : mats);
    mesh.castShadow = castShadow && opacity > 0.4;
    mesh.receiveShadow = receiveShadow;
    return mesh;
  }

  _makeSignalSprite(text, bgColor = 'rgba(20, 22, 28, 0.88)', textColor = '#f1f5f9') {
    const c = document.createElement('canvas');
    c.width = 64; c.height = 64;
    const ctx = c.getContext('2d');
    ctx.fillStyle = bgColor;
    ctx.beginPath();
    ctx.roundRect(10, 14, 44, 36, 10);
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.22)';
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.fillStyle = textColor;
    ctx.font = 'bold 26px ui-monospace, monospace';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(String(text), 32, 33);
    const tex = new THREE.CanvasTexture(c);
    tex.colorSpace = THREE.SRGBColorSpace;
    const mat = new THREE.SpriteMaterial({ map: tex, depthTest: false });
    mat.userData.disposeTex = true;
    const sp = new THREE.Sprite(mat);
    sp.scale.set(0.42, 0.42, 1);
    return sp;
  }

  updateScene(blocks, entities = []) {
    this.lastBlocks = blocks || [];
    this.lastEntities = entities || [];
    this._clearGroup(this.worldGroup);
    this._clearGroup(this.entityGroup);
    this._clearGroup(this.labelGroup);
    this.pickableMeshes = [];

    const posLookup = new Map();
    for (const b of this.lastBlocks) {
      posLookup.set(`${b.pos[0]},${b.pos[1]},${b.pos[2]}`, b);
    }

    const isSolidAt = (x, y, z) => {
      if (y < this.xray.minY || y > this.xray.maxY) return false;
      const nb = posLookup.get(`${x},${y},${z}`);
      if (!nb) return false;
      if (FULL_OCCLUDER_EXCLUDE.has(nb.type)) return false;
      if ((nb.type === 'piston' || nb.type === 'sticky_piston') && nb.extended) return false;
      const cat = getCatalogEntry(nb.type);
      if (cat) {
        if (cat.tr) return false;
        if (cat.shape === 'slab') return nb.props?.type === 'double';
        if (cat.shape !== 'cube' && cat.shape !== 'shulker') return false;
      }
      return this._categoryOpacity(nb.type) > 0.7;
    };

    for (const b of this.lastBlocks) {
      const [x, y, z] = b.pos;
      if (y < this.xray.minY || y > this.xray.maxY) continue;
      const op = this._categoryOpacity(b.type);
      if (op <= 0.01) continue;

      const node = this._buildBlockMesh(b, posLookup, isSolidAt, op);
      if (!node) continue;
      node.position.set(x + 0.5, y + 0.5, z + 0.5);
      node.userData.block = b;
      this.worldGroup.add(node);
      this.pickableMeshes.push(node);

      if (this.diffHighlightSet.has(`${x},${y},${z}`)) {
        const hlGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.04, 1.04, 1.04));
        const hl = new THREE.LineSegments(hlGeo, new THREE.LineBasicMaterial({ color: 0xeab308 }));
        hl.userData.disposeGeo = true;
        hl.position.set(x + 0.5, y + 0.5, z + 0.5);
        this.labelGroup.add(hl);
      }

      if (this.xray.showSignalLabels) {
        if (b.type === 'dust' && (b.power | 0) > 0) {
          const sp = this._makeSignalSprite(b.power, 'rgba(155, 22, 18, 0.92)', '#ffffff');
          sp.position.set(x + 0.5, y + 0.34, z + 0.5);
          this.labelGroup.add(sp);
        } else if (b.type === 'comparator' && (b.output | 0) > 0) {
          const sp = this._makeSignalSprite(b.output, 'rgba(20, 24, 34, 0.92)', '#7cc4fa');
          sp.position.set(x + 0.5, y + 0.52, z + 0.5);
          this.labelGroup.add(sp);
        } else if ((b.type === 'container' || CONTAINER_KINDS.has(b.type)) && (b.signal | 0) > 0) {
          const sp = this._makeSignalSprite(b.signal, 'rgba(20, 24, 34, 0.92)', '#f59e0b');
          sp.position.set(x + 0.5, y + 1.18, z + 0.5);
          this.labelGroup.add(sp);
        }
      }
    }

    // Authentic Minecraft Entities (Items, Primed TNT, Falling Blocks, Minecart Variants,
    // Living Mobs, Boats, Armor Stands, Projectiles, XP Orbs)
    for (const ent of this.lastEntities) {
      const grp = this._buildEntityMesh(ent);
      if (grp) this.entityGroup.add(grp);
    }
  }

  _entityBox(w, h, d, colorHex, x = 0, y = 0, z = 0, extraMat = {}) {
    const geo = new THREE.BoxGeometry(w, h, d);
    geo.userData.disposeGeo = true;
    const mat = new THREE.MeshStandardMaterial({
      color: colorHex,
      roughness: 0.85,
      metalness: 0.04,
      ...extraMat,
    });
    const m = new THREE.Mesh(geo, mat);
    m.position.set(x, y, z);
    m.castShadow = true;
    m.receiveShadow = true;
    return m;
  }

  _buildEntityMesh(ent) {
    const grp = new THREE.Group();
    const [ex, ey, ez] = ent.pos || [0, 0, 0];
    const et = ent.type || ent.kind;

    if (et === 'item') {
      grp.position.set(ex, ey + 0.28, ez);
      grp.userData.isDroppedItem = true;
      const nm = String(ent.item || 'diamond').toLowerCase().replace(/^minecraft:/, '');
      const cnt = Number(ent.count || 1);
      if (nm.includes('shulker') || nm.includes('cobble') || nm.includes('stone') || nm.includes('wool') || nm === 'iron_block' || nm === 'gold_block') {
        const mats = nm.includes('shulker')
          ? this._makeSixFaceMats(['shulker_side', 'shulker_side', 'shulker_top', 'shulker_bottom', 'shulker_side', 'shulker_side'], 1.0)
          : this._makeStdMat(nm.includes('cobble') ? 'cobblestone' : nm.includes('wool') ? 'white_wool' : nm === 'iron_block' ? 'item_iron_block' : 'smooth_stone', 1.0);
        const m = new THREE.Mesh(this.geoCube, mats);
        m.scale.setScalar(nm.includes('shulker') ? 0.34 : 0.26);
        m.castShadow = true;
        grp.add(m);
        if (cnt > 1) {
          const m2 = new THREE.Mesh(this.geoCube, mats);
          m2.scale.setScalar(0.24);
          m2.position.set(0.11, 0.07, 0.09);
          grp.add(m2);
        }
      } else {
        const entry = this.textures.getTexture(`item_${nm}`);
        const mat = new THREE.SpriteMaterial({
          map: entry.tex,
          transparent: true,
          alphaTest: 0.15,
        });
        const sp = new THREE.Sprite(mat);
        sp.scale.set(0.46, 0.46, 1);
        grp.add(sp);
        if (cnt > 1) {
          const sp2 = new THREE.Sprite(mat.clone());
          sp2.scale.set(0.40, 0.40, 1);
          sp2.position.set(0.10, 0.06, 0.06);
          grp.add(sp2);
        }
      }
      return grp;
    }

    if (et === 'primed_tnt') {
      grp.position.set(ex, ey + 0.49, ez);
      const fuse = typeof ent.fuse === 'number' ? ent.fuse : 79;
      const fuseFlash = Math.floor(fuse / 5) % 2 === 0;
      const mats = this._makeSixFaceMats(
        ['tnt_side', 'tnt_side', 'tnt_top', 'tnt_bottom', 'tnt_side', 'tnt_side'],
        1.0,
        fuseFlash ? { emissive: 0xffffff, emissiveIntensity: 0.42 } : {},
      );
      const m = new THREE.Mesh(this.geoCube, mats);
      m.scale.setScalar(0.98);
      m.castShadow = true;
      m.receiveShadow = true;
      grp.add(m);
      return grp;
    }

    if (et === 'falling_block') {
      grp.position.set(ex, ey + 0.49, ez);
      const blkTex = String(ent.block || 'sand').toLowerCase();
      const m = new THREE.Mesh(this.geoCube, this._makeStdMat(blkTex, 1.0));
      m.scale.setScalar(0.98);
      m.castShadow = true;
      m.receiveShadow = true;
      grp.add(m);
      return grp;
    }

    if (et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart') {
      grp.position.set(ex, ey, ez);
      if (ent.axis === 'north_south') grp.rotation.y = Math.PI / 2;
      const metal = { roughness: 0.45, metalness: 0.42 };
      // Hollow iron minecart hull (base + 4 walls + 4 wheels)
      grp.add(this._entityBox(0.88, 0.08, 0.70, 0x525660, 0, 0.10, 0, metal));
      grp.add(this._entityBox(0.88, 0.42, 0.08, 0x626773, 0, 0.31, 0.31, metal));
      grp.add(this._entityBox(0.88, 0.42, 0.08, 0x626773, 0, 0.31, -0.31, metal));
      grp.add(this._entityBox(0.08, 0.42, 0.56, 0x686d7a, 0.40, 0.31, 0, metal));
      grp.add(this._entityBox(0.08, 0.42, 0.56, 0x686d7a, -0.40, 0.31, 0, metal));
      grp.add(this._entityBox(0.76, 0.06, 0.56, 0x353942, 0, 0.15, 0, metal));
      for (const wx of [-0.26, 0.26]) {
        for (const wz of [-0.30, 0.30]) {
          grp.add(this._entityBox(0.16, 0.12, 0.06, 0x2e3138, wx, 0.06, wz, metal));
        }
      }
      const variant = ent.variant || (et === 'hopper_minecart' ? 'hopper' : et === 'chest_minecart' ? 'chest' : et === 'tnt_minecart' ? 'tnt' : 'normal');
      if (variant === 'hopper') {
        grp.add(this._entityBox(0.64, 0.26, 0.54, 0x454952, 0, 0.52, 0, metal));
        grp.add(this._entityBox(0.50, 0.14, 0.42, 0x272a30, 0, 0.62, 0, metal));
        grp.add(this._entityBox(0.36, 0.18, 0.34, 0x3a3e47, 0, 0.30, 0, metal));
      } else if (variant === 'chest') {
        const chestMats = this._makeSixFaceMats(
          ['chest_side', 'chest_side', 'chest_top', 'chest_top', 'chest_front', 'chest_side'],
          1.0,
        );
        const cm = new THREE.Mesh(this.geoCube, chestMats);
        cm.scale.set(0.62, 0.54, 0.54);
        cm.position.set(0, 0.46, 0);
        cm.castShadow = true;
        grp.add(cm);
      } else if (variant === 'tnt') {
        const flash = typeof ent.fuse === 'number' && Math.floor(ent.fuse / 5) % 2 === 0;
        const tntMats = this._makeSixFaceMats(
          ['tnt_side', 'tnt_side', 'tnt_top', 'tnt_bottom', 'tnt_side', 'tnt_side'],
          1.0,
          flash ? { emissive: 0xffffff, emissiveIntensity: 0.45 } : {},
        );
        const tm = new THREE.Mesh(this.geoCube, tntMats);
        tm.scale.set(0.62, 0.54, 0.54);
        tm.position.set(0, 0.46, 0);
        tm.castShadow = true;
        grp.add(tm);
      }
      if (ent.inventory && ent.inventory.total_items > 0) {
        // Subtle cargo fill indicator resting inside cart rim
        grp.add(this._entityBox(0.24, 0.14, 0.24, 0xd8a848, 0, 0.72, 0));
      }
      return grp;
    }

    if (et === 'mob') {
      grp.position.set(ex, ey, ez);
      const mob = String(ent.mob || 'sheep').toLowerCase();
      const hurt = Number(ent.hurt_cooldown || 0) > 5;
      const fire = Number(ent.on_fire || 0) > 0;
      const fx = hurt
        ? { emissive: 0xd92626, emissiveIntensity: 0.45 }
        : fire
          ? { emissive: 0xf97316, emissiveIntensity: 0.35 }
          : {};
      if (ent.baby) grp.scale.setScalar(0.6);

      if (mob === 'sheep') {
        const sheared = !!ent.sheared;
        const legCol = 0xc9a78c;
        for (const lx of [-0.20, 0.20]) {
          for (const lz of [-0.30, 0.30]) {
            grp.add(this._entityBox(0.18, 0.48, 0.18, legCol, lx, 0.24, lz, fx));
          }
        }
        // Body: fluffy white wool vs slim sheared skin
        grp.add(this._entityBox(
          sheared ? 0.54 : 0.76,
          sheared ? 0.42 : 0.62,
          sheared ? 0.88 : 1.04,
          sheared ? 0xd9b5a0 : 0xf2f2ef,
          0, 0.72, 0, fx,
        ));
        // Head + snout + eyes
        grp.add(this._entityBox(0.40, 0.38, 0.46, 0xc9a78c, 0, 0.96, 0.62, fx));
        if (!sheared) {
          grp.add(this._entityBox(0.44, 0.16, 0.36, 0xf2f2ef, 0, 1.14, 0.56, fx));
        }
        grp.add(this._entityBox(0.08, 0.08, 0.04, 0x1c1e24, -0.11, 1.00, 0.85));
        grp.add(this._entityBox(0.08, 0.08, 0.04, 0x1c1e24, 0.11, 1.00, 0.85));
      } else if (mob === 'iron_golem') {
        const iron = 0xdad7cf;
        const ironDark = 0xb8b4aa;
        const vine = 0x4c7c34;
        // Thick legs (0..0.96)
        grp.add(this._entityBox(0.34, 0.96, 0.34, ironDark, -0.24, 0.48, 0, fx));
        grp.add(this._entityBox(0.34, 0.96, 0.34, ironDark, 0.24, 0.48, 0, fx));
        // Waist + massive chest (0.96..2.18)
        grp.add(this._entityBox(0.58, 0.34, 0.42, ironDark, 0, 1.13, 0, fx));
        grp.add(this._entityBox(1.06, 0.88, 0.62, iron, 0, 1.72, 0, fx));
        // Decorative moss/vine bands on golem chest
        grp.add(this._entityBox(0.24, 0.52, 0.64, vine, -0.28, 1.76, 0, fx));
        grp.add(this._entityBox(0.18, 0.36, 0.64, vine, 0.34, 1.60, 0, fx));
        // Long hanging iron arms
        grp.add(this._entityBox(0.28, 1.56, 0.32, iron, -0.68, 1.32, 0, fx));
        grp.add(this._entityBox(0.28, 1.56, 0.32, iron, 0.68, 1.32, 0, fx));
        // Blocky head + villager nose + glowing red eyes (2.16..2.70)
        grp.add(this._entityBox(0.48, 0.56, 0.48, iron, 0, 2.42, 0.08, fx));
        grp.add(this._entityBox(0.12, 0.24, 0.14, ironDark, 0, 2.28, 0.36, fx));
        grp.add(this._entityBox(0.10, 0.06, 0.04, 0x991b1b, -0.12, 2.46, 0.33, { emissive: 0xef4444, emissiveIntensity: 0.4 }));
        grp.add(this._entityBox(0.10, 0.06, 0.04, 0x991b1b, 0.12, 2.46, 0.33, { emissive: 0xef4444, emissiveIntensity: 0.4 }));
      } else if (mob === 'chicken') {
        grp.add(this._entityBox(0.08, 0.20, 0.08, 0xd8a62a, -0.09, 0.10, 0, fx));
        grp.add(this._entityBox(0.08, 0.20, 0.08, 0xd8a62a, 0.09, 0.10, 0, fx));
        grp.add(this._entityBox(0.36, 0.32, 0.44, 0xf5f5f2, 0, 0.36, 0, fx));
        grp.add(this._entityBox(0.22, 0.24, 0.22, 0xf5f5f2, 0, 0.56, 0.22, fx));
        grp.add(this._entityBox(0.14, 0.08, 0.12, 0xe8a825, 0, 0.54, 0.36, fx));
        grp.add(this._entityBox(0.08, 0.08, 0.06, 0xd92626, 0, 0.46, 0.34, fx));
      } else if (mob === 'creeper') {
        const green = 0x4aa83b;
        for (const lx of [-0.15, 0.15]) {
          for (const lz of [-0.14, 0.14]) {
            grp.add(this._entityBox(0.20, 0.38, 0.20, 0x3b8c2e, lx, 0.19, lz, fx));
          }
        }
        grp.add(this._entityBox(0.46, 0.84, 0.28, green, 0, 0.80, 0, fx));
        grp.add(this._entityBox(0.48, 0.48, 0.48, green, 0, 1.46, 0, fx));
        grp.add(this._entityBox(0.10, 0.10, 0.04, 0x111318, -0.11, 1.52, 0.24));
        grp.add(this._entityBox(0.10, 0.10, 0.04, 0x111318, 0.11, 1.52, 0.24));
        grp.add(this._entityBox(0.14, 0.14, 0.04, 0x111318, 0, 1.38, 0.24));
      } else if (mob === 'enderman') {
        const blk = 0x18181f;
        grp.add(this._entityBox(0.14, 1.45, 0.14, blk, -0.14, 0.725, 0, fx));
        grp.add(this._entityBox(0.14, 1.45, 0.14, blk, 0.14, 0.725, 0, fx));
        grp.add(this._entityBox(0.44, 0.76, 0.24, blk, 0, 1.83, 0, fx));
        grp.add(this._entityBox(0.12, 1.35, 0.12, blk, -0.30, 1.54, 0, fx));
        grp.add(this._entityBox(0.12, 1.35, 0.12, blk, 0.30, 1.54, 0, fx));
        grp.add(this._entityBox(0.46, 0.46, 0.46, blk, 0, 2.46, 0, fx));
        grp.add(this._entityBox(0.12, 0.06, 0.04, 0xd946ef, -0.11, 2.48, 0.24, { emissive: 0xd946ef, emissiveIntensity: 0.9 }));
        grp.add(this._entityBox(0.12, 0.06, 0.04, 0xd946ef, 0.11, 2.48, 0.24, { emissive: 0xd946ef, emissiveIntensity: 0.9 }));
      } else if (mob === 'cow' || mob === 'pig') {
        const isCow = mob === 'cow';
        const bodyCol = isCow ? 0x5c4230 : 0xeb9eb0;
        for (const lx of [-0.20, 0.20]) {
          for (const lz of [-0.30, 0.30]) {
            grp.add(this._entityBox(0.18, isCow ? 0.52 : 0.34, 0.18, bodyCol, lx, isCow ? 0.26 : 0.17, lz, fx));
          }
        }
        grp.add(this._entityBox(isCow ? 0.70 : 0.58, isCow ? 0.62 : 0.46, isCow ? 1.04 : 0.86, bodyCol, 0, isCow ? 0.82 : 0.56, 0, fx));
        grp.add(this._entityBox(0.44, 0.44, 0.42, bodyCol, 0, isCow ? 1.02 : 0.68, 0.56, fx));
      } else {
        // Humanoid mob: Zombie, Skeleton, Villager, Witch, Piglin
        const legCol = mob === 'skeleton' ? 0xd6d6ce : mob === 'villager' ? 0x593d29 : mob === 'witch' ? 0x3b1f54 : mob === 'piglin' ? 0x5c3e26 : 0x384b9c;
        const bodyCol = mob === 'skeleton' ? 0xd6d6ce : mob === 'villager' ? 0x735036 : mob === 'witch' ? 0x4c266e : mob === 'piglin' ? 0xc98a2c : 0x2b8c8c;
        const headCol = mob === 'skeleton' ? 0xe0e0d8 : mob === 'zombie' ? 0x4f8a42 : mob === 'piglin' ? 0xd99b82 : 0xcfa486;
        const thin = mob === 'skeleton' ? 0.14 : 0.22;
        grp.add(this._entityBox(thin, 0.72, thin, legCol, -0.13, 0.36, 0, fx));
        grp.add(this._entityBox(thin, 0.72, thin, legCol, 0.13, 0.36, 0, fx));
        grp.add(this._entityBox(0.48, 0.72, 0.26, bodyCol, 0, 1.08, 0, fx));
        if (mob === 'zombie' || mob === 'skeleton') {
          grp.add(this._entityBox(thin, thin, 0.68, headCol, -0.34, 1.32, 0.26, fx));
          grp.add(this._entityBox(thin, thin, 0.68, headCol, 0.34, 1.32, 0.26, fx));
        } else {
          grp.add(this._entityBox(0.20, 0.66, 0.22, bodyCol, -0.34, 1.10, 0, fx));
          grp.add(this._entityBox(0.20, 0.66, 0.22, bodyCol, 0.34, 1.10, 0, fx));
        }
        grp.add(this._entityBox(0.48, 0.48, 0.48, headCol, 0, 1.68, 0, fx));
        if (mob === 'witch') {
          grp.add(this._entityBox(0.64, 0.08, 0.64, 0x1d1b24, 0, 1.94, 0, fx));
          grp.add(this._entityBox(0.40, 0.30, 0.40, 0x1d1b24, 0, 2.12, 0, fx));
        }
      }
      if (fire) {
        grp.add(this._entityBox(0.46, 0.56, 0.46, 0xf97316, 0, 0.45, 0, {
          emissive: 0xf97316, emissiveIntensity: 0.7, transparent: true, opacity: 0.55,
        }));
      }
      return grp;
    }

    if (et === 'boat') {
      grp.position.set(ex, ey, ez);
      grp.add(this._entityBox(1.26, 0.10, 0.92, 0x9c7848, 0, 0.08, 0));
      grp.add(this._entityBox(1.26, 0.34, 0.10, 0xa8824e, 0, 0.26, 0.41));
      grp.add(this._entityBox(1.26, 0.34, 0.10, 0xa8824e, 0, 0.26, -0.41));
      grp.add(this._entityBox(0.10, 0.34, 0.74, 0x8c6b3f, 0.58, 0.26, 0));
      grp.add(this._entityBox(0.10, 0.34, 0.74, 0x8c6b3f, -0.58, 0.26, 0));
      return grp;
    }

    if (et === 'armor_stand') {
      grp.position.set(ex, ey, ez);
      // Stone base slab + oak frame (legs, waist, torso struts, shoulders, arms, head post)
      grp.add(this._entityBox(0.74, 0.08, 0.74, 0x9c9ea6, 0, 0.04, 0));
      grp.add(this._entityBox(0.10, 0.68, 0.10, 0xb58d54, -0.12, 0.42, 0));
      grp.add(this._entityBox(0.10, 0.68, 0.10, 0xb58d54, 0.12, 0.42, 0));
      grp.add(this._entityBox(0.46, 0.12, 0.14, 0x9e7844, 0, 0.80, 0));
      grp.add(this._entityBox(0.10, 0.56, 0.10, 0xb58d54, -0.12, 1.12, 0));
      grp.add(this._entityBox(0.10, 0.56, 0.10, 0xb58d54, 0.12, 1.12, 0));
      grp.add(this._entityBox(0.78, 0.12, 0.14, 0xb58d54, 0, 1.44, 0));
      grp.add(this._entityBox(0.10, 0.62, 0.10, 0xa8824c, -0.34, 1.12, 0));
      grp.add(this._entityBox(0.10, 0.62, 0.10, 0xa8824c, 0.34, 1.12, 0));
      grp.add(this._entityBox(0.14, 0.44, 0.14, 0xb58d54, 0, 1.72, 0));
      return grp;
    }

    if (et === 'trident') {
      grp.position.set(ex, ey + 0.35, ez);
      const teal = { roughness: 0.35, metalness: 0.4, emissive: 0x14b8a6, emissiveIntensity: 0.18 };
      grp.add(this._entityBox(0.08, 0.92, 0.08, 0x2dd4bf, 0, 0, 0, teal));
      grp.add(this._entityBox(0.32, 0.08, 0.08, 0x14b8a6, 0, 0.40, 0, teal));
      grp.add(this._entityBox(0.06, 0.24, 0.06, 0x5eead4, -0.13, 0.54, 0, teal));
      grp.add(this._entityBox(0.06, 0.28, 0.06, 0x5eead4, 0, 0.56, 0, teal));
      grp.add(this._entityBox(0.06, 0.24, 0.06, 0x5eead4, 0.13, 0.54, 0, teal));
      return grp;
    }

    if (et === 'arrow' || et === 'egg' || et === 'snowball' || et === 'ender_pearl') {
      grp.position.set(ex, ey + 0.18, ez);
      if (et === 'arrow') {
        grp.add(this._entityBox(0.46, 0.05, 0.05, 0x8f6231, 0, 0, 0));
        grp.add(this._entityBox(0.10, 0.08, 0.08, 0x9ca3af, 0.22, 0, 0));
        grp.add(this._entityBox(0.10, 0.12, 0.12, 0xf3f4f6, -0.20, 0, 0));
      } else if (et === 'egg') {
        grp.add(this._entityBox(0.22, 0.28, 0.22, 0xebe3ca, 0, 0, 0));
      } else if (et === 'snowball') {
        grp.add(this._entityBox(0.22, 0.22, 0.22, 0xf8fafc, 0, 0, 0));
      } else {
        grp.add(this._entityBox(0.24, 0.24, 0.24, 0x0f766e, 0, 0, 0, { emissive: 0x2dd4bf, emissiveIntensity: 0.45 }));
      }
      return grp;
    }

    if (et === 'xp_orb') {
      grp.position.set(ex, ey + 0.22, ez);
      grp.userData.isDroppedItem = true;
      grp.add(this._entityBox(0.20, 0.20, 0.20, 0xa3e635, 0, 0, 0, {
        emissive: 0x84cc16, emissiveIntensity: 0.75, transparent: true, opacity: 0.85,
      }));
      return grp;
    }

    grp.position.set(ex, ey + 0.28, ez);
    grp.add(this._entityBox(0.28, 0.28, 0.28, 0x94a3b8, 0, 0, 0));
    return grp;
  }

  _buildTorchAssembly(lit, isDiode = false, opacity = 1.0) {
    const grp = new THREE.Group();
    const pegGeo = isDiode ? this.geoDiodePeg : this.geoTorchPeg;
    const tipGeo = isDiode ? this.geoDiodeTip : this.geoTorchTip;
    const peg = new THREE.Mesh(pegGeo, this._makeStdMat('torch_wood', opacity));
    peg.castShadow = !isDiode;
    const tip = new THREE.Mesh(
      tipGeo,
      this._makeStdMat(lit ? 'torch_head_on' : 'torch_head_off', opacity, {
        emissive: lit ? 0xd91810 : 0x000000,
        emissiveIntensity: lit ? 0.55 : 0,
      })
    );
    if (isDiode) {
      peg.position.y = 0.09;
      tip.position.y = 0.22;
    } else {
      peg.position.y = -0.25;
      tip.position.y = 0.0625;
    }
    grp.add(peg, tip);
    return grp;
  }

  _buildBlockMesh(b, posLookup, isSolidAt, opacity) {
    const t = b.type;
    const [bx, by, bz] = b.pos;

    // 1. Pixel-Art Redstone Dust (Flat + Vertical Wall-Climbing Connections)
    if (t === 'dust') {
      const grp = new THREE.Group();
      const power = b.power | 0;
      const col = powerToThreeColor(power);
      const em = power > 0 ? new THREE.Color(0xd80800) : new THREE.Color(0x000000);
      const emInt = power > 0 ? 0.06 + (power / 15) * 0.14 : 0;

      const makeDustMat = (texKey) => {
        const entry = this.textures.getTexture(texKey);
        return new THREE.MeshStandardMaterial({
          map: entry.tex,
          color: col,
          emissive: em,
          emissiveIntensity: emInt,
          roughness: 0.9,
          transparent: true,
          alphaTest: 0.15,
          opacity,
          side: THREE.DoubleSide,
          polygonOffset: true,
          polygonOffsetFactor: -1,
        });
      };

      const dotMesh = new THREE.Mesh(this.geoDustPlane, makeDustMat('redstone_dust_dot'));
      dotMesh.position.y = -0.486;
      dotMesh.receiveShadow = true;
      grp.add(dotMesh);

      const armMat = makeDustMat('redstone_dust_arm');
      const climbMat = makeDustMat('redstone_dust_line');
      const dirs = [
        { dx: 1, dz: 0, yaw: 0 },
        { dx: -1, dz: 0, yaw: Math.PI },
        { dx: 0, dz: 1, yaw: -Math.PI / 2 },
        { dx: 0, dz: -1, yaw: Math.PI / 2 },
      ];
      const aboveOpaque = isSolidAt(bx, by + 1, bz);
      let connected = 0;

      for (const d of dirs) {
        const nx = bx + d.dx, nz = bz + d.dz;
        const same = posLookup.get(`${nx},${by},${nz}`);
        const up = !aboveOpaque ? posLookup.get(`${nx},${by + 1},${nz}`) : null;
        const down = !isSolidAt(nx, by, nz) ? posLookup.get(`${nx},${by - 1},${nz}`) : null;

        const connSame = same && DUST_CONNECTORS.has(same.type);
        const connUp = up && up.type === 'dust' && isSolidAt(nx, by, nz);
        const connDown = down && down.type === 'dust';

        if (connSame || connUp || connDown) {
          connected++;
          const arm = new THREE.Mesh(this.geoDustPlane, armMat);
          arm.position.y = -0.485;
          arm.rotation.y = d.yaw;
          arm.receiveShadow = true;
          grp.add(arm);

          if (connUp) {
            const climbGeo = new THREE.PlaneGeometry(1, 1);
            climbGeo.userData.disposeGeo = true;
            const climb = new THREE.Mesh(climbGeo, climbMat);
            climb.position.set(d.dx * 0.486, 0.0, d.dz * 0.486);
            if (d.dx === 1) climb.rotation.y = -Math.PI / 2;
            else if (d.dx === -1) climb.rotation.y = Math.PI / 2;
            else if (d.dz === 1) climb.rotation.y = Math.PI;
            grp.add(climb);
          }
        }
      }

      if (connected === 0) {
        for (const d of dirs) {
          const arm = new THREE.Mesh(this.geoDustPlane, armMat);
          arm.position.y = -0.485;
          arm.rotation.y = d.yaw;
          grp.add(arm);
        }
      }
      return grp;
    }

    // 2. Redstone Torch (Standing or Wall-Mounted)
    if (t === 'torch') {
      const grp = new THREE.Group();
      const lit = b.lit !== false;
      const torch = this._buildTorchAssembly(lit, false, opacity);
      const att = b.attached || 'down';
      if (att !== 'down' && att !== 'up') {
        const v = DIR_VEC[att] || [-1, 0, 0];
        torch.position.set(v[0] * 0.36, -0.02, v[2] * 0.36);
        torch.rotation.z = v[0] * 0.40;
        torch.rotation.x = -v[2] * 0.40;
      }
      grp.add(torch);
      return grp;
    }

    // 3. Repeater
    if (t === 'repeater') {
      const grp = new THREE.Group();
      const lit = !!b.powered;
      const topTex = lit ? 'repeater_top_on' : 'repeater_top_off';
      const base = this._makeMcElem(
        [0, 0, 0],
        [16, 2, 16],
        {
          up: { tex: topTex, uv: [0, 0, 16, 16] },
          down: { tex: 'diode_side', uv: [0, 0, 16, 16] },
          north: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          south: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          east: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          west: { tex: 'diode_side', uv: [0, 14, 16, 16] },
        },
        opacity
      );
      grp.add(base);

      const frontTorch = this._buildTorchAssembly(lit, true, opacity);
      frontTorch.position.set(0.3125, -0.375, 0);
      grp.add(frontTorch);

      const delay = Math.max(1, Math.min(4, b.delay || 1));
      const rearX = 0.0625 - (delay - 1) * 0.125;
      if (b.locked) {
        const barGeo = new THREE.BoxGeometry(0.125, 0.125, 0.75);
        barGeo.userData.disposeGeo = true;
        const bar = new THREE.Mesh(barGeo, this._makeStdMat('bedrock', opacity));
        bar.position.set(rearX, -0.3125, 0);
        bar.castShadow = true;
        grp.add(bar);
      } else {
        const rearTorch = this._buildTorchAssembly(lit, true, opacity);
        rearTorch.position.set(rearX, -0.375, 0);
        grp.add(rearTorch);
      }

      grp.rotation.y = DIR_YAW[b.facing || 'east'] ?? 0;
      return grp;
    }

    // 4. Comparator
    if (t === 'comparator') {
      const grp = new THREE.Group();
      const outLit = (b.output | 0) > 0;
      const subLit = b.mode === 'subtract';
      const topTex = outLit ? 'comparator_top_on' : 'comparator_top_off';
      const base = this._makeMcElem(
        [0, 0, 0],
        [16, 2, 16],
        {
          up: { tex: topTex, uv: [0, 0, 16, 16] },
          down: { tex: 'diode_side', uv: [0, 0, 16, 16] },
          north: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          south: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          east: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          west: { tex: 'diode_side', uv: [0, 14, 16, 16] },
        },
        opacity
      );
      grp.add(base);

      for (const zOff of [-0.1875, 0.1875]) {
        const rt = this._buildTorchAssembly(outLit, true, opacity);
        rt.position.set(-0.25, -0.375, zOff);
        grp.add(rt);
      }
      const ft = this._buildTorchAssembly(subLit, true, opacity);
      ft.position.set(0.3125, subLit ? -0.375 : -0.455, 0);
      grp.add(ft);

      grp.rotation.y = DIR_YAW[b.facing || 'east'] ?? 0;
      return grp;
    }

    // 5. Lever (Floor, Ceiling, Wall)
    if (t === 'lever') {
      const grp = new THREE.Group();
      const pivot = new THREE.Group();
      const baseGeo = new THREE.BoxGeometry(0.375, 0.1875, 0.5);
      baseGeo.userData.disposeGeo = true;
      const base = new THREE.Mesh(baseGeo, this._makeStdMat('cobblestone', opacity));
      base.position.y = -0.40625;
      base.castShadow = true;

      const handleGeo = new THREE.BoxGeometry(0.125, 0.56, 0.125);
      handleGeo.userData.disposeGeo = true;
      const handle = new THREE.Mesh(handleGeo, this._makeStdMat('torch_wood', opacity));
      handle.castShadow = true;
      const angle = b.powered ? 0.62 : -0.62;
      handle.position.set(0, -0.22, Math.sin(angle) * 0.22);
      handle.rotation.x = angle;
      pivot.add(base, handle);

      const att = b.attached || 'down';
      if (att === 'up') pivot.rotation.z = Math.PI;
      else if (att === 'east') pivot.rotation.z = Math.PI / 2;
      else if (att === 'west') pivot.rotation.z = -Math.PI / 2;
      else if (att === 'north') pivot.rotation.x = Math.PI / 2;
      else if (att === 'south') pivot.rotation.x = -Math.PI / 2;
      grp.add(pivot);
      return grp;
    }

    // 6. Button
    if (t === 'button') {
      const grp = new THREE.Group();
      const h = b.powered ? 0.0625 : 0.125;
      const geo = new THREE.BoxGeometry(0.375, h, 0.25);
      geo.userData.disposeGeo = true;
      const mesh = new THREE.Mesh(geo, this._makeStdMat(b.wood ? 'oak_planks' : 'stone', opacity));
      mesh.position.y = -0.5 + h / 2;
      mesh.castShadow = true;
      const pivot = new THREE.Group();
      pivot.add(mesh);
      const att = b.attached || 'down';
      if (att === 'up') pivot.rotation.z = Math.PI;
      else if (att === 'east') pivot.rotation.z = Math.PI / 2;
      else if (att === 'west') pivot.rotation.z = -Math.PI / 2;
      else if (att === 'north') pivot.rotation.x = Math.PI / 2;
      else if (att === 'south') pivot.rotation.x = -Math.PI / 2;
      grp.add(pivot);
      return grp;
    }

    // 7. Tapered Iron Hopper (Authentic Hollow Bowl + hopper_top Rim + hopper_inside Floor + Funnel + Spout)
    if (t === 'hopper') {
      const grp = new THREE.Group();
      const hSide = 'hopper';
      const hTop = 'hopper_top';
      const hIn = 'hopper_inside';
      // Floor of bowl (y=10..11)
      grp.add(this._makeMcElem([2, 10, 2], [14, 11, 14], {
        up: { tex: hIn, uv: [2, 2, 14, 14] },
        down: { tex: hSide },
      }, opacity));
      // 4 hollow upper bowl walls (y=10..16, 2px thick)
      const rimFaces = (wFrom, wTo) => ({
        up: { tex: hTop },
        down: { tex: hSide },
        north: { tex: hSide },
        south: { tex: hSide },
        east: { tex: hSide },
        west: { tex: hSide },
      });
      grp.add(this._makeMcElem([0, 10, 0], [16, 16, 2], rimFaces(), opacity));
      grp.add(this._makeMcElem([0, 10, 14], [16, 16, 16], rimFaces(), opacity));
      grp.add(this._makeMcElem([0, 10, 2], [2, 16, 14], rimFaces(), opacity));
      grp.add(this._makeMcElem([14, 10, 2], [16, 16, 14], rimFaces(), opacity));
      // Middle tapered body (y=4..10, 8x8)
      grp.add(this._makeMcElem([4, 4, 4], [12, 10, 12], {
        down: { tex: hSide }, north: { tex: hSide }, south: { tex: hSide }, east: { tex: hSide }, west: { tex: hSide },
      }, opacity));
      // Directional spout (4x4)
      const f = b.facing || 'down';
      let spFrom = [6, 0, 6], spTo = [10, 4, 10];
      if (f === 'east') { spFrom = [12, 4, 6]; spTo = [16, 8, 10]; }
      else if (f === 'west') { spFrom = [0, 4, 6]; spTo = [4, 8, 10]; }
      else if (f === 'south') { spFrom = [6, 4, 12]; spTo = [10, 8, 16]; }
      else if (f === 'north') { spFrom = [6, 4, 0]; spTo = [10, 8, 4]; }
      grp.add(this._makeMcElem(spFrom, spTo, {
        up: { tex: hSide }, down: { tex: hSide }, north: { tex: hSide }, south: { tex: hSide }, east: { tex: hSide }, west: { tex: hSide },
      }, opacity));

      if (b.locked) {
        const ringGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.02, 0.39, 1.02));
        ringGeo.userData.disposeGeo = true;
        const ring = new THREE.LineSegments(ringGeo, new THREE.LineBasicMaterial({ color: 0xd9463e }));
        ring.position.y = 0.3125;
        grp.add(ring);
      }
      return grp;
    }

    // 8. Piston & Sticky Piston (Retracted full cube OR Extended 12px recessed cobblestone base with inner cavity!)
    if (t === 'piston' || t === 'sticky_piston') {
      const f = b.facing || 'east';
      const rotY = (f === 'up' || f === 'down') ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);

      if (b.extended) {
        // Exact vanilla piston_extended.json: 12px cobble+iron body ([0..12] along +X) WITHOUT wooden head strip!
        const grp = new THREE.Group();
        const body = this._makeMcElem(
          [0, 0, 0],
          [12, 16, 16],
          {
            east: { tex: 'piston_inner', uv: [0, 0, 16, 16] },
            west: { tex: 'piston_back', uv: [0, 0, 16, 16] },
            up: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
            down: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
            south: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
            north: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 270 },
          },
          opacity
        );
        const rod = this._makeMcElem(
          [12, 6, 6],
          [16, 10, 10],
          {
            up: { tex: 'piston_side', uv: [0, 0, 4, 4] },
            down: { tex: 'piston_side', uv: [0, 0, 4, 4] },
            south: { tex: 'piston_side', uv: [0, 0, 4, 4] },
            north: { tex: 'piston_side', uv: [0, 0, 4, 4] },
          },
          opacity
        );
        grp.add(body, rod);
        grp.rotation.y = rotY;
        grp.rotation.z = rotZ;
        return grp;
      }

      const sideMat = this._makeStdMat('piston_side_x', opacity, { vertexColors: true });
      const sideFlipMat = this._makeStdMat('piston_side_x_flip', opacity, { vertexColors: true });
      const backMat = this._makeStdMat('piston_back', opacity, { vertexColors: true });
      const faceTex = t === 'sticky_piston' ? 'sticky_piston_face' : 'piston_face';
      const faceMat = this._makeStdMat(faceTex, opacity, { vertexColors: true });
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ);
      const mesh = new THREE.Mesh(geo, [faceMat, backMat, sideMat, sideMat, sideMat, sideFlipMat]);
      mesh.rotation.y = rotY;
      mesh.rotation.z = rotZ;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      return mesh;
    }

    // 9. Piston Head (Exact vanilla template_piston_head.json: front=sticky/wood, back=wood, rims+rod=top 4px piston_side!)
    if (t === 'piston_head') {
      const grp = new THREE.Group();
      const plate = this._makeMcElem(
        [12, 0, 0],
        [16, 16, 16],
        {
          east: { tex: b.sticky ? 'sticky_piston_face' : 'piston_face', uv: [0, 0, 16, 16] },
          west: { tex: 'piston_face', uv: [0, 0, 16, 16] },
          up: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
          down: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
          south: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
          north: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 270 },
        },
        opacity
      );
      const rod = this._makeMcElem(
        [0, 6, 6],
        [12, 10, 10],
        {
          up: { tex: 'piston_side', uv: [0, 0, 12, 4] },
          down: { tex: 'piston_side', uv: [0, 0, 12, 4] },
          south: { tex: 'piston_side', uv: [0, 0, 12, 4] },
          north: { tex: 'piston_side', uv: [0, 0, 12, 4] },
          west: { tex: 'piston_face', uv: [6, 6, 10, 10] },
        },
        opacity
      );
      grp.add(plate, rod);
      const f = b.facing || 'east';
      if (f === 'up') grp.rotation.z = Math.PI / 2;
      else if (f === 'down') grp.rotation.z = -Math.PI / 2;
      else grp.rotation.y = DIR_YAW[f] ?? 0;
      return grp;
    }

    // 10. Observer (AO Cube + Oriented Grumpy Face, Top & Bottom Arrow -> Output Dot, Red Dot Back)
    if (t === 'observer') {
      const f = b.facing || 'west';
      const rotY = (f === 'up' || f === 'down') ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      const faceMat = this._makeStdMat('observer_face', opacity, { vertexColors: true });
      const backMat = this._makeStdMat(b.powered ? 'observer_back_on' : 'observer_back_off', opacity, {
        emissive: b.powered ? 0xff2218 : 0,
        emissiveIntensity: b.powered ? 0.45 : 0,
        vertexColors: true,
      });
      const topMat = this._makeStdMat('observer_top', opacity, { vertexColors: true });
      const sideMat = this._makeStdMat('observer_side', opacity, { vertexColors: true });
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ);
      const mesh = new THREE.Mesh(geo, [faceMat, backMat, topMat, topMat, sideMat, sideMat]);
      mesh.rotation.y = rotY;
      mesh.rotation.z = rotZ;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      return mesh;
    }

    // 11. Dropper & Dispenser (Exact vanilla horizontal + vertical front/side/top faces!)
    if (t === 'dropper' || t === 'dispenser') {
      const f = b.facing || 'east';
      const isVert = f === 'up' || f === 'down';
      const rotY = isVert ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      const frontMat = this._makeStdMat(isVert ? `${t}_vertical` : t, opacity, { vertexColors: true });
      const topMat = this._makeStdMat('furnace_top', opacity, { vertexColors: true });
      const sideMat = isVert ? topMat : this._makeStdMat('furnace_side', opacity, { vertexColors: true });
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ);
      const mesh = new THREE.Mesh(geo, [frontMat, sideMat, topMat, topMat, sideMat, sideMat]);
      mesh.rotation.y = rotY;
      mesh.rotation.z = rotZ;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      return mesh;
    }

    // 12. Top Slab
    if (t === 'top_slab') {
      const grp = new THREE.Group();
      const m = new THREE.Mesh(this.geoSlab, this._makeStdMat('smooth_stone', opacity));
      m.position.y = 0.25;
      m.castShadow = true; m.receiveShadow = true;
      grp.add(m);
      return grp;
    }

    // 13. Redstone Lamp & Copper Bulb
    if (t === 'lamp') {
      const lit = !!b.lit;
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt);
      const mat = this._makeStdMat(lit ? 'lamp_on' : 'lamp_off', opacity, {
        emissive: lit ? 0xffb347 : 0,
        emissiveIntensity: lit ? 0.48 : 0,
        vertexColors: true,
      });
      const m = new THREE.Mesh(geo, mat);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }
    if (t === 'copper_bulb') {
      const lit = !!b.lit;
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt);
      const mat = this._makeStdMat(lit ? 'copper_bulb_on' : 'copper_bulb_off', opacity, {
        emissive: lit ? 0xff9e33 : 0,
        emissiveIntensity: lit ? 0.52 : 0,
        vertexColors: true,
      });
      const m = new THREE.Mesh(geo, mat);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }

    // 14. Containers (Lectern, Barrel, Chest/EnderChest, Shulker Boxes, Crafter, Furnace/Smoker, Composter, Cauldron!)
    // Note: Rust/WASM serializes Block::Container with type === kind (e.g. 'lectern', 'shulker_box', 'barrel', ...),
    // while client/NBT inputs may use type === 'container' with kind set. Handle BOTH seamlessly!
    const isShulkerType = t === 'shulker_box' || t.endsWith('_shulker_box') || (t === 'container' && b.kind === 'shulker_box');
    const isContainerBlock = t === 'container' || CONTAINER_KINDS.has(t) || isShulkerType;
    if (isContainerBlock) {
      const ck = t === 'container' ? (b.kind || 'barrel') : t;
      const props = b.props || {};
      const facing = b.facing || props.facing;

      // 14a. Pixel-Exact Vanilla 1.21.4 3D Lectern (base plinth + carved pillar + slanted -22.5° desk + open book!)
      if (ck === 'lectern') {
        const grp = new THREE.Group();
        // Base plinth [0, 0, 0] -> [16, 2, 16]
        grp.add(this._makeMcElem([0, 0, 0], [16, 2, 16], {
          north: { tex: 'lectern_base', uv: [0, 14, 16, 16] },
          east:  { tex: 'lectern_base', uv: [0, 6, 16, 8] },
          south: { tex: 'lectern_base', uv: [0, 6, 16, 8] },
          west:  { tex: 'lectern_base', uv: [0, 6, 16, 8] },
          up:    { tex: 'lectern_base', uv: [0, 0, 16, 16], rot: 180 },
          down:  { tex: 'oak_planks', uv: [0, 0, 16, 16] },
        }, opacity));
        // Central pedestal pillar [4, 2, 4] -> [12, 15, 12]
        // Uses exact sub-rectangles of lectern_front.png so books ONLY appear inside the recessed front alcove!
        grp.add(this._makeMcElem([4, 2, 4], [12, 15, 12], {
          north: { tex: 'lectern_front', uv: [0, 0, 8, 13] },
          south: { tex: 'lectern_front', uv: [8, 3, 16, 16] },
          east:  { tex: 'lectern_sides', uv: [2, 16, 15, 8], rot: 90 },
          west:  { tex: 'lectern_sides', uv: [2, 8, 15, 16], rot: 90 },
        }, opacity));
        // Slanted top lectern desk [0.0125, 12, 3] -> [15.9875, 16, 16] rotated -22.5° around X at [8, 8, 8]
        const deskRot = { angle: -22.5, axis: 'x', origin: [8, 8, 8] };
        grp.add(this._makeMcElem([0.05, 12, 3], [15.95, 16, 16], {
          north: { tex: 'lectern_sides', uv: [0, 0, 16, 4] },
          east:  { tex: 'lectern_sides', uv: [0, 4, 13, 8] },
          south: { tex: 'lectern_sides', uv: [0, 4, 16, 8] },
          west:  { tex: 'lectern_sides', uv: [0, 4, 13, 8] },
          up:    { tex: 'lectern_top', uv: [0, 1, 16, 14], rot: 180 },
          down:  { tex: 'oak_planks', uv: [0, 0, 16, 13] },
        }, opacity, deskRot));
        // Open crimson & parchment book on the slanted desk when book is present
        const hasBook = props.has_book === 'true' || props.has_book === true || (b.signal | 0) > 0 || props.has_book === undefined;
        if (hasBook) {
          const bookGrp = new THREE.Group();
          bookGrp.position.set(0, 0, 0);
          bookGrp.rotation.x = (-22.5 * Math.PI) / 180;
          const coverMat = new THREE.MeshStandardMaterial({ color: 0x7c2018, roughness: 0.85, transparent: opacity < 0.99, opacity });
          const pageMat = new THREE.MeshStandardMaterial({ color: 0xefe6cf, roughness: 0.9, transparent: opacity < 0.99, opacity });
          const spineMat = new THREE.MeshStandardMaterial({ color: 0x52140e, roughness: 0.9, transparent: opacity < 0.99, opacity });
          const coverGeo = new THREE.BoxGeometry(0.68, 0.035, 0.48); coverGeo.userData.disposeGeo = true;
          const leftPageGeo = new THREE.BoxGeometry(0.30, 0.045, 0.42); leftPageGeo.userData.disposeGeo = true;
          const rightPageGeo = new THREE.BoxGeometry(0.30, 0.045, 0.42); rightPageGeo.userData.disposeGeo = true;
          const spineGeo = new THREE.BoxGeometry(0.06, 0.05, 0.48); spineGeo.userData.disposeGeo = true;
          const cover = new THREE.Mesh(coverGeo, coverMat); cover.position.set(0, 0.515, 0.09); cover.castShadow = true;
          const lp = new THREE.Mesh(leftPageGeo, pageMat); lp.position.set(-0.165, 0.545, 0.09); lp.rotation.z = -0.08;
          const rp = new THREE.Mesh(rightPageGeo, pageMat); rp.position.set(0.165, 0.545, 0.09); rp.rotation.z = 0.08;
          const sp = new THREE.Mesh(spineGeo, spineMat); sp.position.set(0, 0.53, 0.09);
          bookGrp.add(cover, lp, rp, sp);
          grp.add(bookGrp);
        }
        // Default to facing south (toward viewer) when engine Block::Container omits facing; honor explicit facing!
        grp.rotation.y = FACING_NORTH_YAW[facing || 'south'] ?? Math.PI;
        return grp;
      }

      // 14b. Authentic 14x14x14 3D Chest / Trapped Chest / Ender Chest with Protruding 3D Latch!
      if (ck === 'chest' || ck === 'trapped_chest' || ck === 'ender_chest') {
        const grp = new THREE.Group();
        const pfx = ck === 'ender_chest' ? 'ender_chest' : (ck === 'trapped_chest' ? 'trapped_chest' : 'chest');
        grp.add(this._makeMcElem([1, 0, 1], [15, 14, 15], {
          north: { tex: `${pfx}_front`, uv: [0, 0, 16, 16] },
          south: { tex: `${pfx}_side`, uv: [0, 0, 16, 16] },
          east:  { tex: `${pfx}_side`, uv: [0, 0, 16, 16] },
          west:  { tex: `${pfx}_side`, uv: [0, 0, 16, 16] },
          up:    { tex: `${pfx}_top`, uv: [0, 0, 16, 16] },
          down:  { tex: `${pfx}_bottom`, uv: [0, 0, 16, 16] },
        }, opacity));
        grp.add(this._makeMcElem([7, 7, 0], [9, 11, 1], {
          north: { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          east:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          west:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          up:    { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          down:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
        }, opacity));
        grp.rotation.y = FACING_NORTH_YAW[facing || 'south'] ?? Math.PI;
        return grp;
      }

      // 14c. Authentic Entity-Textured Shulker Box (Default + ALL 16 Dye Colors with Lid Seam & Spiral Bottom!)
      if (isShulkerType || ck === 'shulker_box' || ck.endsWith('_shulker_box')) {
        const pfx = ck === 'shulker_box' ? 'shulker' : `shulker_${ck.slice(0, -'_shulker_box'.length)}`;
        const sf = facing || 'up';
        let rotX = 0, rotY = 0, rotZ = 0;
        if (sf === 'down') rotZ = Math.PI;
        else if (sf === 'east') rotZ = -Math.PI / 2;
        else if (sf === 'west') rotZ = Math.PI / 2;
        else if (sf === 'south') rotX = Math.PI / 2;
        else if (sf === 'north') rotX = -Math.PI / 2;
        const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ, rotX);
        const side = this._makeStdMat(`${pfx}_side`, opacity, { vertexColors: true });
        const top = this._makeStdMat(`${pfx}_top`, opacity, { vertexColors: true });
        const bot = this._makeStdMat(`${pfx}_bottom`, opacity, { vertexColors: true });
        const m = new THREE.Mesh(geo, [side, side, top, bot, side, side]);
        m.rotation.set(rotX, rotY, rotZ);
        m.castShadow = true;
        m.receiveShadow = true;
        return m;
      }

      // 14d. Hollow 3D Composter with Live Fill Level (0..8)
      if (ck === 'composter') {
        const grp = new THREE.Group();
        const walls = [
          [[0, 0, 0], [16, 16, 2]],
          [[0, 0, 14], [16, 16, 16]],
          [[0, 0, 2], [2, 16, 14]],
          [[14, 0, 2], [16, 16, 14]],
        ];
        for (const [wf, wt] of walls) {
          grp.add(this._makeMcElem(wf, wt, {
            up: { tex: 'composter_top' }, down: { tex: 'composter_bottom' },
            north: { tex: 'composter_side' }, south: { tex: 'composter_side' },
            east: { tex: 'composter_side' }, west: { tex: 'composter_side' },
          }, opacity));
        }
        grp.add(this._makeMcElem([2, 0, 2], [14, 2, 14], {
          up: { tex: 'composter_bottom' }, down: { tex: 'composter_bottom' },
        }, opacity));
        const lvl = Math.min(8, Math.max(0, Number(props.level ?? b.signal ?? 0)));
        if (lvl > 0) {
          const fillY = Math.min(15, 2 + lvl * 1.6);
          const fillTex = lvl >= 8 ? 'composter_ready' : 'composter_compost';
          grp.add(this._makeMcElem([2, 2, 2], [14, fillY, 14], {
            up: { tex: fillTex, uv: [2, 2, 14, 14] },
          }, opacity));
        }
        return grp;
      }

      // 14e. Hollow 3D Cauldron (empty / water / lava / powder snow with 4 feet!)
      if (ck === 'cauldron' || ck === 'water_cauldron' || ck === 'lava_cauldron' || ck === 'powder_snow_cauldron') {
        const grp = new THREE.Group();
        const walls = [
          [[0, 3, 0], [16, 16, 2]],
          [[0, 3, 14], [16, 16, 16]],
          [[0, 3, 2], [2, 16, 14]],
          [[14, 3, 2], [16, 16, 14]],
        ];
        for (const [wf, wt] of walls) {
          grp.add(this._makeMcElem(wf, wt, {
            up: { tex: 'cauldron_top' }, down: { tex: 'cauldron_inner' },
            north: { tex: 'cauldron_side' }, south: { tex: 'cauldron_side' },
            east: { tex: 'cauldron_side' }, west: { tex: 'cauldron_side' },
          }, opacity));
        }
        // Bottom plate + 4 feet
        grp.add(this._makeMcElem([2, 3, 2], [14, 4, 14], {
          up: { tex: 'cauldron_inner' }, down: { tex: 'cauldron_bottom' },
        }, opacity));
        for (const [fx, fz] of [[0, 0], [12, 0], [0, 12], [12, 12]]) {
          grp.add(this._makeMcElem([fx, 0, fz], [fx + 4, 3, fz + 4], {
            north: { tex: 'cauldron_side' }, south: { tex: 'cauldron_side' },
            east: { tex: 'cauldron_side' }, west: { tex: 'cauldron_side' },
            down: { tex: 'cauldron_bottom' },
          }, opacity));
        }
        const lvl = Number(props.level ?? b.signal ?? (ck === 'lava_cauldron' ? 3 : 0));
        if (ck === 'lava_cauldron' || lvl > 0) {
          const fy = ck === 'lava_cauldron' ? 15 : (6 + Math.min(3, lvl) * 3);
          const ftex = ck === 'lava_cauldron' ? 'lava' : (ck === 'powder_snow_cauldron' ? 'powder_snow' : 'water');
          grp.add(this._makeMcElem([2, 4, 2], [14, fy, 14], {
            up: {
              tex: ftex,
              uv: [2, 2, 14, 14],
              opts: ck === 'lava_cauldron' ? { emissive: 0xff6a00, emissiveIntensity: 0.35 } : {},
            },
          }, opacity));
        }
        return grp;
      }

      // 14f. Multi-Face Barrel (6-direction facing + open lid + distinct bottom!)
      if (ck === 'barrel') {
        const bf = facing || 'up';
        let rotX = 0, rotY = 0, rotZ = 0;
        if (bf === 'down') rotZ = Math.PI;
        else if (bf === 'east') rotZ = -Math.PI / 2;
        else if (bf === 'west') rotZ = Math.PI / 2;
        else if (bf === 'south') rotX = Math.PI / 2;
        else if (bf === 'north') rotX = -Math.PI / 2;
        const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ, rotX);
        const side = this._makeStdMat('barrel', opacity, { vertexColors: true });
        const top = this._makeStdMat(props.open === 'true' ? 'barrel_top_open' : 'barrel_top', opacity, { vertexColors: true });
        const bot = this._makeStdMat('barrel_bottom', opacity, { vertexColors: true });
        const m = new THREE.Mesh(geo, [side, side, top, bot, side, side]);
        m.rotation.set(rotX, rotY, rotZ);
        m.castShadow = true; m.receiveShadow = true;
        return m;
      }

      // 14g. Multi-Face Crafter (All 6 official faces: crafter_{east,west,top,bottom,south,north}!)
      if (ck === 'crafter') {
        const rotY = FACING_NORTH_YAW[facing || 'north'] ?? 0;
        const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, 0, 0);
        const mats = this._makeSixFaceMats([
          'crafter_east', 'crafter_west',
          (b.triggered || props.triggered === 'true') ? 'crafter_top_triggered' : 'crafter_top',
          'crafter_bottom', 'crafter_south', 'crafter_north',
        ], opacity, { vertexColors: true });
        const m = new THREE.Mesh(geo, mats);
        m.rotation.y = rotY;
        m.castShadow = true; m.receiveShadow = true;
        return m;
      }

      // 14h. Multi-Face Furnace / Blast Furnace / Smoker (Front on -Z rotated by facing + lit emissive ONLY on front!)
      const rotY = FACING_NORTH_YAW[facing || 'north'] ?? 0;
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, 0, 0);
      const isLit = b.lit || props.lit === 'true';
      const prefix = (ck === 'blast_furnace' || ck === 'smoker') ? ck : 'furnace';
      const frontKey = isLit ? `${prefix}_front_on` : `${prefix}_front`;
      const sideKey = `${prefix}_side`;
      const topKey = `${prefix}_top`;
      const botKey = prefix === 'smoker' ? 'smoker_bottom' : topKey;
      const sideMat = this._makeStdMat(sideKey, opacity, { vertexColors: true });
      const topMat = this._makeStdMat(topKey, opacity, { vertexColors: true });
      const botMat = botKey === topKey ? topMat : this._makeStdMat(botKey, opacity, { vertexColors: true });
      const frontMat = this._makeStdMat(frontKey, opacity, {
        vertexColors: true,
        emissive: isLit ? 0xff7722 : 0,
        emissiveIntensity: isLit ? 0.35 : 0,
      });
      const m = new THREE.Mesh(geo, [sideMat, sideMat, topMat, botMat, sideMat, frontMat]);
      m.rotation.y = rotY;
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }

    // 14i. Chiseled Bookshelf (Per-Slot 6-Bit Occupied/Empty Books ONLY on Front Face; Clean Wood Sides & Top!)
    if (t === 'chiseled_bookshelf') {
      const props = b.props || {};
      const facing = b.facing || props.facing || 'north';
      const rotY = FACING_NORTH_YAW[facing] ?? 0;
      let bits = '';
      if (typeof b.occupied_slots === 'number') {
        for (let i = 0; i < 6; i++) bits += ((b.occupied_slots >> i) & 1) ? '1' : '0';
      } else {
        for (let i = 0; i < 6; i++) {
          const v = props[`slot_${i}_occupied`];
          bits += (v === 'true' || v === true) ? '1' : '0';
        }
      }
      const frontKey = bits === '000000'
        ? 'chiseled_bookshelf_empty'
        : (bits === '111111' ? 'chiseled_bookshelf_occupied' : `chiseled_bookshelf_slots_${bits}`);
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, 0, 0);
      const mats = this._makeSixFaceMats(
        ['chiseled_bookshelf_side', 'chiseled_bookshelf_side', 'chiseled_bookshelf_top', 'chiseled_bookshelf_top', 'chiseled_bookshelf_side', frontKey],
        opacity,
        { vertexColors: true }
      );
      const m = new THREE.Mesh(geo, mats);
      m.rotation.y = rotY;
      m.castShadow = true;
      m.receiveShadow = true;
      return m;
    }

    // 15. Thin Interactive Plates / Trapdoors / Doors / Fence Gates / Rails / Sculk / Target / TNT
    if (t === 'trapdoor' || t.endsWith('_trapdoor')) {
      const grp = new THREE.Group();
      const props = b.props || {};
      const texKey = props._mc_id || (t === 'trapdoor' ? 'iron_trapdoor' : t);
      const isOpen = !!b.open || props.open === 'true';
      const isTop = props.half === 'top';
      let mesh;
      if (isOpen) {
        // Open trapdoor stands vertically flush against the back (+Z) face (north-facing opens at south edge)
        mesh = this._makeMcElem([0, 0, 13], [16, 16, 16], {
          north: { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
          south: { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
          east:  { tex: texKey, uv: [13, 0, 16, 16], opts: { cutout: true } },
          west:  { tex: texKey, uv: [0, 0, 3, 16], opts: { cutout: true } },
          up:    { tex: texKey, uv: [0, 13, 16, 16], opts: { cutout: true } },
          down:  { tex: texKey, uv: [0, 0, 16, 3], opts: { cutout: true } },
        }, opacity);
      } else {
        const y0 = isTop ? 13 : 0;
        const y1 = isTop ? 16 : 3;
        mesh = this._makeMcElem([0, y0, 0], [16, y1, 16], {
          up:    { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
          down:  { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
          north: { tex: texKey, uv: [0, 0, 16, 3], opts: { cutout: true } },
          south: { tex: texKey, uv: [0, 13, 16, 16], opts: { cutout: true } },
          east:  { tex: texKey, uv: [0, 0, 16, 3], opts: { cutout: true } },
          west:  { tex: texKey, uv: [0, 13, 16, 16], opts: { cutout: true } },
        }, opacity);
      }
      grp.add(mesh);
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (t === 'iron_door' || t === 'oak_door' || t.endsWith('_door')) {
      const grp = new THREE.Group();
      const props = b.props || {};
      const baseId = t;
      const isUpper = props.half === 'upper';
      const texKey = `${baseId}_${isUpper ? 'top' : 'bottom'}`;
      const isOpen = !!b.open || props.open === 'true';
      const mesh = this._makeMcElem(
        isOpen ? [0, 0, 0] : [0, 0, 0],
        isOpen ? [3, 16, 16] : [16, 16, 3],
        {
          north: { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
          south: { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
          east:  { tex: texKey, uv: [0, 0, isOpen ? 16 : 3, 16], opts: { cutout: true } },
          west:  { tex: texKey, uv: [0, 0, isOpen ? 16 : 3, 16], opts: { cutout: true } },
          up:    { tex: texKey, uv: [0, 0, 16, 3], opts: { cutout: true } },
          down:  { tex: texKey, uv: [0, 13, 16, 16], opts: { cutout: true } },
        },
        opacity
      );
      grp.add(mesh);
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (t === 'oak_fence_gate' || t.endsWith('_fence_gate')) {
      const grp = new THREE.Group();
      const props = b.props || {};
      const fTex = this._catalogSixFaces(t, 'oak_planks')[0];
      const mat = this._makeStdMat(fTex, opacity);
      for (const sx of [-0.4375, 0.4375]) {
        const postGeo = new THREE.BoxGeometry(0.125, 0.6875, 0.125); postGeo.userData.disposeGeo = true;
        const post = new THREE.Mesh(postGeo, mat); post.position.set(sx, -0.09, 0); post.castShadow = true;
        grp.add(post);
      }
      if (!b.open && props.open !== 'true') {
        for (const sy of [-0.18, 0.16]) {
          const barGeo = new THREE.BoxGeometry(0.75, 0.1875, 0.125); barGeo.userData.disposeGeo = true;
          const bar = new THREE.Mesh(barGeo, mat); bar.position.set(0, sy, 0); bar.castShadow = true;
          grp.add(bar);
        }
      }
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (t.endsWith('_pressure_plate')) {
      const pressed = (b.power | 0) > 0 || !!b.powered || b.props?.powered === 'true';
      const h = pressed ? 0.5 : 1.0;
      const tex = this._catalogSixFaces(t, t.includes('oak') ? 'oak_planks' : (t.includes('light_weighted') ? 'gold_block' : (t.includes('heavy_weighted') ? 'iron_block' : 'stone')))[0];
      return this._makeMcElem([1, 0, 1], [15, h, 15], {
        up: { tex, uv: [1, 1, 15, 15] },
        down: { tex, uv: [1, 1, 15, 15] },
        north: { tex, uv: [1, 15, 15, 16] },
        south: { tex, uv: [1, 15, 15, 16] },
        east: { tex, uv: [1, 15, 15, 16] },
        west: { tex, uv: [1, 15, 15, 16] },
      }, opacity, null, { castShadow: false, receiveShadow: true });
    }
    if (t === 'rail' || t.endsWith('_rail')) {
      const geo = new THREE.PlaneGeometry(1, 1);
      geo.rotateX(-Math.PI / 2);
      geo.userData.disposeGeo = true;
      const isPow = !!b.powered || b.props?.powered === 'true';
      let rTex = t;
      if (t === 'rail') {
        rTex = b.kind === 'powered'
          ? (isPow ? 'powered_rail_on' : 'powered_rail')
          : (b.kind === 'detector' ? (isPow ? 'detector_rail_on' : 'detector_rail') : (b.kind === 'activator' ? (isPow ? 'activator_rail_on' : 'activator_rail') : 'rail'));
      } else if (isPow) {
        rTex = `${t}_on`;
      }
      const m = new THREE.Mesh(geo, this._makeStdMat(rTex, opacity, { cutout: true, side: THREE.DoubleSide }));
      m.position.y = -0.485;
      if (b.axis === 'east_west' || b.props?.shape === 'east_west') m.rotation.y = Math.PI / 2;
      return m;
    }
    if (t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') {
      const grp = new THREE.Group();
      const isCal = t === 'calibrated_sculk_sensor';
      // Exact vanilla 8px base [0,0,0]->[16,8,16] with side UV [0,8,16,16] (NO transparent upper half!)
      grp.add(this._makeMcElem([0, 0, 0], [16, 8, 16], {
        up:    { tex: isCal ? 'calibrated_sculk_sensor_top' : 'sculk_sensor_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'sculk_sensor_bottom', uv: [0, 0, 16, 16] },
        north: { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
        east:  { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
        west:  { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
        south: { tex: isCal ? 'calibrated_sculk_sensor_input_side' : 'sculk_sensor_side', uv: [0, 8, 16, 16] },
      }, opacity));

      const lit = (b.power | 0) > 0;
      const tendrilTex = lit ? 'sculk_sensor_tendril_active' : 'sculk_sensor_tendril_inactive';
      const tendrilOpts = {
        cutout: true, side: THREE.DoubleSide,
        emissive: lit ? 0x22d3ee : 0, emissiveIntensity: lit ? 0.45 : 0,
      };
      // 4 exact vanilla angled tendrils at corners (3,12,3), (13,12,3), (13,12,13), (3,12,13)
      const tendrilSpecs = [
        { from: [-1, 8, 3], to: [7, 16, 3], rot: { angle: 45, axis: 'y', origin: [3, 12, 3] } },
        { from: [9, 8, 3], to: [17, 16, 3], rot: { angle: -45, axis: 'y', origin: [13, 12, 3] } },
        { from: [9, 8, 13], to: [17, 16, 13], rot: { angle: 45, axis: 'y', origin: [13, 12, 13] } },
        { from: [-1, 8, 13], to: [7, 16, 13], rot: { angle: -45, axis: 'y', origin: [3, 12, 13] } },
      ];
      for (const ts of tendrilSpecs) {
        grp.add(this._makeMcElem(ts.from, ts.to, {
          north: { tex: tendrilTex, uv: [4, 8, 12, 16], opts: tendrilOpts },
        }, opacity, ts.rot, { castShadow: false, receiveShadow: false }));
      }
      if (isCal) {
        // Iconic glowing crossed purple amethyst crystal in the center of Calibrated Sculk Sensor!
        const amOpts = { cutout: true, side: THREE.DoubleSide, emissive: 0x9b5de5, emissiveIntensity: 0.25 };
        const amRot = { angle: 45, axis: 'y', origin: [8, 9, 8] };
        grp.add(this._makeMcElem([8, 8, 1], [8, 20, 15], {
          east: { tex: 'calibrated_sculk_sensor_amethyst', uv: [0, 4, 16, 16], opts: amOpts },
        }, opacity, amRot, { castShadow: false, receiveShadow: false }));
        grp.add(this._makeMcElem([1, 8, 8], [15, 20, 8], {
          north: { tex: 'calibrated_sculk_sensor_amethyst', uv: [0, 4, 16, 16], opts: amOpts },
        }, opacity, amRot, { castShadow: false, receiveShadow: false }));
        grp.rotation.y = FACING_NORTH_YAW[b.facing || b.props?.facing || 'north'] ?? 0;
      }
      return grp;
    }
    if (t === 'daylight_detector') {
      const inv = !!b.inverted || b.props?.inverted === 'true';
      return this._makeMcElem([0, 0, 0], [16, 6, 16], {
        up:    { tex: inv ? 'daylight_detector_inverted_top' : 'daylight_detector_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'daylight_detector_side', uv: [0, 0, 16, 16] },
        north: { tex: 'daylight_detector_side', uv: [0, 0, 16, 6] },
        south: { tex: 'daylight_detector_side', uv: [0, 0, 16, 6] },
        east:  { tex: 'daylight_detector_side', uv: [0, 0, 16, 6] },
        west:  { tex: 'daylight_detector_side', uv: [0, 0, 16, 6] },
      }, opacity);
    }
    if (t === 'target') {
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt);
      const side = this._makeStdMat('target_side', opacity, { vertexColors: true });
      const top = this._makeStdMat('target_top', opacity, { vertexColors: true });
      const m = new THREE.Mesh(geo, [side, side, top, top, side, side]);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }
    if (t === 'tnt') {
      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt);
      const side = this._makeStdMat('tnt_side', opacity, { vertexColors: true });
      const top = this._makeStdMat('tnt_top', opacity, { vertexColors: true });
      const bot = this._makeStdMat('tnt_bottom', opacity, { vertexColors: true });
      const m = new THREE.Mesh(geo, [side, side, top, bot, side, side]);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }

    // 16. Universal Renderer for ALL 1,087 Minecraft 1.21.4 Blocks (Catalog Shapes + 6-Face Textures + Props!)
    let blockId = t;
    if (t === 'solid') {
      const colors = [
        'smooth_stone', 'white_wool', 'orange_wool', 'magenta_wool', 'light_blue_wool',
        'yellow_wool', 'lime_wool', 'pink_wool', 'gray_wool', 'light_gray_wool',
        'cyan_wool', 'purple_wool', 'blue_wool', 'brown_wool', 'green_wool', 'red_wool', 'black_wool',
      ];
      blockId = colors[(b.color | 0) % colors.length];
    } else if (t === 'slime') {
      blockId = 'slime_block';
    } else if (t === 'honey') {
      blockId = 'honey_block';
    } else if (t === 'glazed_terracotta') {
      blockId = 'cyan_glazed_terracotta';
    }

    const cat = getCatalogEntry(blockId);
    const shape = cat?.shape || 'cube';
    const props = b.props || {};
    const faces = this._catalogSixFaces(blockId, blockId);

    // 16a. Slabs (bottom / top / double)
    if (shape === 'slab') {
      if (props.type === 'double') {
        const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt);
        const m = new THREE.Mesh(geo, this._makeSixFaceMats(faces, opacity, { vertexColors: true }));
        m.castShadow = true; m.receiveShadow = true;
        return m;
      }
      const grp = new THREE.Group();
      const m = new THREE.Mesh(this.geoSlab, this._makeSixFaceMats(faces, opacity));
      m.position.y = props.type === 'top' ? 0.25 : -0.25;
      m.castShadow = true; m.receiveShadow = true;
      grp.add(m);
      return grp;
    }

    // 16b. Stairs (authentic L-shaped 2-box Minecraft stairs with facing & half=bottom|top!)
    if (shape === 'stairs') {
      const grp = new THREE.Group();
      const mats = this._makeSixFaceMats(faces, opacity);
      const isTop = props.half === 'top';
      const baseGeo = new THREE.BoxGeometry(1, 0.5, 1); baseGeo.userData.disposeGeo = true;
      const stepGeo = new THREE.BoxGeometry(0.5, 0.5, 1); stepGeo.userData.disposeGeo = true;
      const base = new THREE.Mesh(baseGeo, mats);
      base.position.y = isTop ? 0.25 : -0.25;
      base.castShadow = true; base.receiveShadow = true;
      const step = new THREE.Mesh(stepGeo, mats);
      step.position.set(0.25, isTop ? -0.25 : 0.25, 0);
      step.castShadow = true; step.receiveShadow = true;
      grp.add(base, step);
      // In Minecraft stairs, `facing` points toward the tall half (+X in local space)
      grp.rotation.y = DIR_YAW[props.facing || 'east'] ?? 0;
      return grp;
    }

    // 16c. Fences (center post + automatic neighbor rails!)
    if (shape === 'fence') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat(faces[0], opacity);
      const postGeo = new THREE.BoxGeometry(0.25, 1, 0.25); postGeo.userData.disposeGeo = true;
      const post = new THREE.Mesh(postGeo, mat); post.castShadow = true; post.receiveShadow = true;
      grp.add(post);
      const connects = (nx, ny, nz) => {
        const nb = posLookup.get(`${nx},${ny},${nz}`);
        if (!nb) return false;
        const ncat = getCatalogEntry(nb.type);
        return ncat?.shape === 'fence' || ncat?.shape === 'gate' || nb.type === 'oak_fence_gate' || isSolidAt(nx, ny, nz);
      };
      for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        if (connects(bx + dx, by, bz + dz)) {
          for (const ry of [-0.125, 0.25]) {
            const bg = new THREE.BoxGeometry(dx ? 0.5 : 0.125, 0.1875, dz ? 0.5 : 0.125); bg.userData.disposeGeo = true;
            const bm = new THREE.Mesh(bg, mat);
            bm.position.set(dx * 0.25, ry, dz * 0.25);
            bm.castShadow = true;
            grp.add(bm);
          }
        }
      }
      return grp;
    }

    // 16d. Stone Walls (center column + automatic neighbor wall segments!)
    if (shape === 'wall') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat(faces[0], opacity);
      const postGeo = new THREE.BoxGeometry(0.5, 1, 0.5); postGeo.userData.disposeGeo = true;
      const post = new THREE.Mesh(postGeo, mat); post.castShadow = true; post.receiveShadow = true;
      grp.add(post);
      for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const nb = posLookup.get(`${bx + dx},${by},${bz + dz}`);
        if (nb && (getCatalogEntry(nb.type)?.shape === 'wall' || isSolidAt(bx + dx, by, bz + dz))) {
          const wg = new THREE.BoxGeometry(dx ? 0.5 : 0.375, 0.875, dz ? 0.5 : 0.375); wg.userData.disposeGeo = true;
          const wm = new THREE.Mesh(wg, mat);
          wm.position.set(dx * 0.25, -0.0625, dz * 0.25);
          wm.castShadow = true;
          grp.add(wm);
        }
      }
      return grp;
    }

    // 16e. Glass Panes & Iron Bars (thin 2px center + auto neighbor bars!)
    if (shape === 'pane') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat(faces[0], opacity, { cutout: !blockId.includes('stained_glass') });
      const postGeo = new THREE.BoxGeometry(0.125, 1, 0.125); postGeo.userData.disposeGeo = true;
      grp.add(new THREE.Mesh(postGeo, mat));
      for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const nb = posLookup.get(`${bx + dx},${by},${bz + dz}`);
        if (nb && (getCatalogEntry(nb.type)?.shape === 'pane' || isSolidAt(bx + dx, by, bz + dz))) {
          const pg = new THREE.BoxGeometry(dx ? 0.5 : 0.125, 1, dz ? 0.5 : 0.125); pg.userData.disposeGeo = true;
          const pm = new THREE.Mesh(pg, mat);
          pm.position.set(dx * 0.25, 0, dz * 0.25);
          grp.add(pm);
        }
      }
      return grp;
    }

    // 16f. Cross Plants, Flowers, Saplings, Grass, Ferns, Cobweb
    if (shape === 'cross') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat(faces[0], opacity, { cutout: true, side: THREE.DoubleSide });
      for (const ang of [Math.PI / 4, -Math.PI / 4]) {
        const pg = new THREE.PlaneGeometry(0.92, 0.92); pg.userData.disposeGeo = true;
        const pm = new THREE.Mesh(pg, mat);
        pm.position.y = -0.04;
        pm.rotation.y = ang;
        grp.add(pm);
      }
      return grp;
    }

    // 16g. Carpets & Snow Layers
    if (shape === 'carpet' || shape === 'snow_layer') {
      const h = shape === 'snow_layer' ? 0.125 : 0.0625;
      const geo = new THREE.BoxGeometry(1, h, 1); geo.userData.disposeGeo = true;
      const m = new THREE.Mesh(geo, this._makeSixFaceMats(faces, opacity));
      m.position.y = -0.5 + h / 2;
      m.receiveShadow = true;
      return m;
    }

    // 16h. Lanterns (warm / soul glowing iron lantern!)
    if (shape === 'lantern') {
      const grp = new THREE.Group();
      const isSoul = blockId.includes('soul');
      const bodyGeo = new THREE.BoxGeometry(0.375, 0.4375, 0.375); bodyGeo.userData.disposeGeo = true;
      const capGeo = new THREE.BoxGeometry(0.25, 0.125, 0.25); capGeo.userData.disposeGeo = true;
      const bodyMat = new THREE.MeshStandardMaterial({
        color: isSoul ? 0x5be8f0 : 0xffb84d,
        emissive: isSoul ? 0x22d3ee : 0xff8c1a,
        emissiveIntensity: 0.72,
        roughness: 0.5,
      });
      const ironMat = new THREE.MeshStandardMaterial({ color: 0x3b404c, roughness: 0.65, metalness: 0.35 });
      const yOff = props.hanging === 'true' ? 0.06 : -0.28125;
      const body = new THREE.Mesh(bodyGeo, bodyMat); body.position.y = yOff; body.castShadow = true;
      const cap = new THREE.Mesh(capGeo, ironMat); cap.position.y = yOff + 0.28125;
      const rim = new THREE.Mesh(new THREE.BoxGeometry(0.41, 0.07, 0.41), ironMat);
      rim.geometry.userData.disposeGeo = true;
      rim.position.y = yOff - 0.19;
      const topRim = new THREE.Mesh(new THREE.BoxGeometry(0.41, 0.07, 0.41), ironMat);
      topRim.geometry.userData.disposeGeo = true;
      topRim.position.y = yOff + 0.19;
      grp.add(body, cap, rim, topRim);
      return grp;
    }

    // 16i. Chains, End Rods, Lightning Rods, Regular Torches, Candles
    if (shape === 'chain' || shape === 'rod' || shape === 'torch' || shape === 'candle') {
      const grp = new THREE.Group();
      const w = shape === 'chain' ? 0.16 : 0.14;
      const h = shape === 'torch' ? 0.625 : (shape === 'candle' ? 0.375 : 1.0);
      const geo = new THREE.BoxGeometry(w, h, w); geo.userData.disposeGeo = true;
      const isGlow = blockId === 'end_rod' || blockId.includes('torch');
      const mat = this._makeStdMat(faces[0], opacity, {
        emissive: isGlow ? (blockId.includes('soul') ? 0x38bdf8 : 0xffa838) : 0,
        emissiveIntensity: isGlow ? 0.55 : 0,
      });
      const m = new THREE.Mesh(geo, mat);
      m.position.y = -0.5 + h / 2;
      m.castShadow = true;
      grp.add(m);
      return grp;
    }

    // 16j. Anvil, Bed, Flower Pot, Skull, Cake, Sign, Campfire, Button, Enchanting Table, Stonecutter, End Portal Frame, Sculk Shrieker, Short Cubes, Cactus, Brewing Stand, Grindstone, Bell, Fluids!
    if (shape === 'anvil') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat('anvil', opacity);
      const topMat = this._makeStdMat(blockId === 'chipped_anvil' ? 'chipped_anvil_top' : (blockId === 'damaged_anvil' ? 'damaged_anvil_top' : 'anvil_top'), opacity);
      const b1 = new THREE.Mesh(new THREE.BoxGeometry(0.75, 0.25, 0.75), mat); b1.geometry.userData.disposeGeo = true; b1.position.y = -0.375;
      const b2 = new THREE.Mesh(new THREE.BoxGeometry(0.38, 0.32, 0.50), mat); b2.geometry.userData.disposeGeo = true; b2.position.y = -0.09;
      const b3 = new THREE.Mesh(new THREE.BoxGeometry(0.62, 0.375, 1.0), [mat, mat, topMat, mat, mat, mat]); b3.geometry.userData.disposeGeo = true; b3.position.y = 0.25;
      b1.castShadow = b2.castShadow = b3.castShadow = true;
      grp.add(b1, b2, b3);
      grp.rotation.y = FACING_NORTH_YAW[props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'button') {
      const grp = new THREE.Group();
      const h = (b.powered || props.powered === 'true') ? 0.0625 : 0.125;
      const geo = new THREE.BoxGeometry(0.375, h, 0.25); geo.userData.disposeGeo = true;
      const mesh = new THREE.Mesh(geo, this._makeStdMat(faces[0], opacity));
      mesh.position.y = -0.5 + h / 2; mesh.castShadow = true;
      grp.add(mesh);
      return grp;
    }
    if (shape === 'enchanting_table') {
      return this._makeMcElem([0, 0, 0], [16, 12, 16], {
        up:    { tex: 'enchanting_table_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'enchanting_table_bottom', uv: [0, 0, 16, 16] },
        north: { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
        south: { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
        east:  { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
        west:  { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
      }, opacity);
    }
    if (shape === 'stonecutter') {
      const grp = new THREE.Group();
      grp.add(this._makeMcElem([0, 0, 0], [16, 9, 16], {
        up:    { tex: 'stonecutter_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'stonecutter_bottom', uv: [0, 0, 16, 16] },
        north: { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
        south: { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
        east:  { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
        west:  { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
      }, opacity));
      grp.add(this._makeMcElem([1, 9, 8], [15, 16, 8], {
        north: { tex: 'stonecutter_saw', uv: [1, 9, 15, 16], opts: { cutout: true, side: THREE.DoubleSide } },
      }, opacity, null, { castShadow: false, receiveShadow: false }));
      grp.rotation.y = FACING_NORTH_YAW[props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'end_portal_frame') {
      const grp = new THREE.Group();
      grp.add(this._makeMcElem([0, 0, 0], [16, 13, 16], {
        up:    { tex: 'end_portal_frame_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'end_stone', uv: [0, 0, 16, 16] },
        north: { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
        south: { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
        east:  { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
        west:  { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
      }, opacity));
      if (props.eye === 'true') {
        grp.add(this._makeMcElem([4, 13, 4], [12, 16, 12], {
          up: { tex: 'end_portal_frame_eye', uv: [4, 4, 12, 12] },
          north: { tex: 'end_portal_frame_eye', uv: [4, 4, 12, 7] },
          south: { tex: 'end_portal_frame_eye', uv: [4, 4, 12, 7] },
          east: { tex: 'end_portal_frame_eye', uv: [4, 4, 12, 7] },
          west: { tex: 'end_portal_frame_eye', uv: [4, 4, 12, 7] },
        }, opacity));
      }
      return grp;
    }
    if (shape === 'sculk_shrieker') {
      const grp = new THREE.Group();
      grp.add(this._makeMcElem([0, 0, 0], [16, 8, 16], {
        up:    { tex: 'sculk_shrieker_top', uv: [0, 0, 16, 16], opts: { cutout: true } },
        down:  { tex: 'sculk_shrieker_bottom', uv: [0, 0, 16, 16] },
        north: { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: { cutout: true } },
        south: { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: { cutout: true } },
        east:  { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: { cutout: true } },
        west:  { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: { cutout: true } },
      }, opacity));
      grp.add(this._makeMcElem([1, 8, 1], [15, 16, 15], {
        up:    { tex: 'sculk_shrieker_inner_top', uv: [1, 1, 15, 15], opts: { cutout: true } },
        north: { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: { cutout: true } },
        south: { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: { cutout: true } },
        east:  { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: { cutout: true } },
        west:  { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: { cutout: true } },
      }, opacity));
      return grp;
    }
    if (shape === 'short_cube') {
      return this._makeMcElem([0, 0, 0], [16, 15, 16], {
        up:    { tex: faces[2], uv: [0, 0, 16, 16] },
        down:  { tex: faces[3], uv: [0, 0, 16, 16] },
        north: { tex: faces[5], uv: [0, 1, 16, 16] },
        south: { tex: faces[4], uv: [0, 1, 16, 16] },
        east:  { tex: faces[0], uv: [0, 1, 16, 16] },
        west:  { tex: faces[1], uv: [0, 1, 16, 16] },
      }, opacity);
    }
    if (shape === 'cactus') {
      return this._makeMcElem([1, 0, 1], [15, 16, 15], {
        up:    { tex: 'cactus_top', uv: [1, 1, 15, 15] },
        down:  { tex: 'cactus_bottom', uv: [1, 1, 15, 15] },
        north: { tex: 'cactus_side', uv: [1, 0, 15, 16] },
        south: { tex: 'cactus_side', uv: [1, 0, 15, 16] },
        east:  { tex: 'cactus_side', uv: [1, 0, 15, 16] },
        west:  { tex: 'cactus_side', uv: [1, 0, 15, 16] },
      }, opacity);
    }
    if (shape === 'brewing_stand') {
      const grp = new THREE.Group();
      grp.add(this._makeMcElem([1, 0, 1], [15, 2, 15], {
        up: { tex: 'brewing_stand_base' }, down: { tex: 'brewing_stand_base' },
        north: { tex: 'brewing_stand_base' }, south: { tex: 'brewing_stand_base' },
        east: { tex: 'brewing_stand_base' }, west: { tex: 'brewing_stand_base' },
      }, opacity));
      const standMat = this._makeStdMat('brewing_stand', opacity, { cutout: true, side: THREE.DoubleSide });
      for (const ang of [0, (2 * Math.PI) / 3, (4 * Math.PI) / 3]) {
        const pg = new THREE.PlaneGeometry(0.85, 0.88); pg.userData.disposeGeo = true;
        const pm = new THREE.Mesh(pg, standMat); pm.position.y = -0.02; pm.rotation.y = ang;
        grp.add(pm);
      }
      return grp;
    }
    if (shape === 'grindstone') {
      const grp = new THREE.Group();
      grp.add(this._makeMcElem([4, 4, 2], [12, 16, 14], {
        up: { tex: 'grindstone_round' }, down: { tex: 'grindstone_round' },
        north: { tex: 'grindstone_round' }, south: { tex: 'grindstone_round' },
        east: { tex: 'grindstone_side', uv: [0, 0, 12, 12] }, west: { tex: 'grindstone_side', uv: [0, 0, 12, 12] },
      }, opacity));
      const woodMat = this._makeStdMat('dark_oak_planks', opacity);
      for (const sx of [-0.3125, 0.3125]) {
        const leg = new THREE.Mesh(new THREE.BoxGeometry(0.125, 0.44, 0.25), woodMat);
        leg.geometry.userData.disposeGeo = true; leg.position.set(sx, -0.28, 0); leg.castShadow = true;
        grp.add(leg);
      }
      grp.rotation.y = FACING_NORTH_YAW[props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'bell') {
      const grp = new THREE.Group();
      const goldMat = new THREE.MeshStandardMaterial({ color: 0xf0c22e, roughness: 0.42, metalness: 0.45, transparent: opacity < 0.99, opacity });
      const stoneMat = this._makeStdMat('stone', opacity);
      const woodMat = this._makeStdMat('dark_oak_planks', opacity);
      const body = new THREE.Mesh(new THREE.BoxGeometry(0.38, 0.44, 0.38), goldMat); body.geometry.userData.disposeGeo = true; body.position.y = -0.06; body.castShadow = true;
      const lip = new THREE.Mesh(new THREE.BoxGeometry(0.50, 0.12, 0.50), goldMat); lip.geometry.userData.disposeGeo = true; lip.position.y = -0.32;
      const bar = new THREE.Mesh(new THREE.BoxGeometry(1.0, 0.12, 0.12), woodMat); bar.geometry.userData.disposeGeo = true; bar.position.y = 0.24;
      const pL = new THREE.Mesh(new THREE.BoxGeometry(0.14, 0.82, 0.18), stoneMat); pL.geometry.userData.disposeGeo = true; pL.position.set(-0.43, -0.09, 0);
      const pR = new THREE.Mesh(new THREE.BoxGeometry(0.14, 0.82, 0.18), stoneMat); pR.geometry.userData.disposeGeo = true; pR.position.set(0.43, -0.09, 0);
      grp.add(body, lip, bar, pL, pR);
      grp.rotation.y = FACING_NORTH_YAW[props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'camp') {
      const grp = new THREE.Group();
      const isSoul = blockId.includes('soul');
      const logMat = this._makeStdMat('campfire_log', opacity);
      for (const lz of [-0.3125, 0.3125]) {
        const lg = new THREE.BoxGeometry(1, 0.25, 0.25); lg.userData.disposeGeo = true;
        const lm = new THREE.Mesh(lg, logMat); lm.position.set(0, -0.375, lz); lm.castShadow = true; grp.add(lm);
      }
      for (const lx of [-0.3125, 0.3125]) {
        const lg = new THREE.BoxGeometry(0.25, 0.25, 1); lg.userData.disposeGeo = true;
        const lm = new THREE.Mesh(lg, logMat); lm.position.set(lx, -0.25, 0); lm.castShadow = true; grp.add(lm);
      }
      if (props.lit !== 'false') {
        const fireMat = this._makeStdMat(isSoul ? 'soul_campfire_fire' : 'campfire_fire', opacity, {
          cutout: true, side: THREE.DoubleSide,
          emissive: isSoul ? 0x22d3ee : 0xff7b1c, emissiveIntensity: 0.7,
        });
        for (const ang of [Math.PI / 4, -Math.PI / 4]) {
          const fg = new THREE.PlaneGeometry(0.75, 0.78); fg.userData.disposeGeo = true;
          const fm = new THREE.Mesh(fg, fireMat); fm.position.y = 0.08; fm.rotation.y = ang; grp.add(fm);
        }
      }
      return grp;
    }
    if (shape === 'sign') {
      const grp = new THREE.Group();
      const isBanner = blockId.endsWith('_banner');
      if (isBanner) {
        const col = blockId.replace(/_wall_banner$/, '').replace(/_banner$/, '');
        const clothMat = this._makeStdMat(`${col}_wool`, opacity);
        const pole = new THREE.Mesh(new THREE.BoxGeometry(0.10, 0.96, 0.10), this._makeStdMat('oak_planks', opacity));
        pole.geometry.userData.disposeGeo = true; pole.position.set(0, -0.02, -0.06);
        const cloth = new THREE.Mesh(new THREE.BoxGeometry(0.78, 0.92, 0.06), clothMat);
        cloth.geometry.userData.disposeGeo = true; cloth.position.set(0, 0.02, 0.04); cloth.castShadow = true;
        grp.add(pole, cloth);
      } else if (blockId.includes('wall_')) {
        const mat = this._makeStdMat(faces[0], opacity);
        const board = new THREE.Mesh(new THREE.BoxGeometry(0.88, 0.44, 0.09), mat);
        board.geometry.userData.disposeGeo = true; board.position.set(0, 0.0, 0.44); board.castShadow = true;
        grp.add(board);
      } else {
        const mat = this._makeStdMat(faces[0], opacity);
        const post = new THREE.Mesh(new THREE.BoxGeometry(0.11, 0.56, 0.11), mat);
        post.geometry.userData.disposeGeo = true; post.position.y = -0.22; post.castShadow = true;
        const board = new THREE.Mesh(new THREE.BoxGeometry(0.88, 0.44, 0.09), mat);
        board.geometry.userData.disposeGeo = true; board.position.y = 0.24; board.castShadow = true;
        grp.add(post, board);
      }
      grp.rotation.y = FACING_NORTH_YAW[props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'fluid' || blockId === 'bubble_column') {
      const isBubble = blockId === 'bubble_column';
      const lvl = isBubble ? 0 : Math.max(0, Math.min(8, Number(b.level ?? props.level ?? 0)));
      const hPx = isBubble ? 16 : (lvl === 0 || lvl === 8 ? 14 : Math.max(2, Math.round(((8 - lvl) / 8) * 14)));
      const isLava = blockId === 'lava';
      const waterMesh = this._makeMcElem([0, 0, 0], [16, hPx, 16], {
        up:    { tex: isLava ? 'lava' : 'water', opts: isLava ? { emissive: 0xff6a00, emissiveIntensity: 0.35 } : {} },
        down:  { tex: isLava ? 'lava' : 'water' },
        north: { tex: isLava ? 'lava' : 'water' },
        south: { tex: isLava ? 'lava' : 'water' },
        east:  { tex: isLava ? 'lava' : 'water' },
        west:  { tex: isLava ? 'lava' : 'water' },
      }, isBubble ? Math.min(opacity, 0.72) : opacity, null, { castShadow: false, receiveShadow: false });
      if (!isBubble) return waterMesh;
      const grp = new THREE.Group();
      grp.add(waterMesh);
      const bMat = new THREE.MeshStandardMaterial({
        color: 0xd9f6ff,
        emissive: 0x7dd3fc,
        emissiveIntensity: 0.35,
        transparent: true,
        opacity: 0.68,
        roughness: 0.2,
        depthWrite: false,
      });
      const bGeo = new THREE.BoxGeometry(0.11, 0.11, 0.11);
      bGeo.userData.disposeGeo = true;
      for (const [ox, oy, oz] of [[-0.22, -0.32, 0.16], [0.2, -0.05, -0.18], [-0.08, 0.24, -0.12], [0.16, 0.34, 0.2]]) {
        const dot = new THREE.Mesh(bGeo, bMat);
        dot.position.set(ox, oy, oz);
        grp.add(dot);
      }
      return grp;
    }
    if (shape === 'bed') {
      const geo = new THREE.BoxGeometry(1, 0.5625, 1); geo.userData.disposeGeo = true;
      const m = new THREE.Mesh(geo, this._makeSixFaceMats(faces, opacity));
      m.position.y = -0.21875; m.castShadow = true; m.receiveShadow = true;
      return m;
    }
    if (shape === 'pot' || shape === 'skull') {
      const s = shape === 'skull' ? 0.5 : 0.375;
      const geo = new THREE.BoxGeometry(s, s, s); geo.userData.disposeGeo = true;
      const m = new THREE.Mesh(geo, this._makeSixFaceMats(faces, opacity));
      m.position.y = -0.5 + s / 2; m.castShadow = true;
      return m;
    }
    if (shape === 'cake') {
      const geo = new THREE.BoxGeometry(0.875, 0.5, 0.875); geo.userData.disposeGeo = true;
      const m = new THREE.Mesh(geo, this._makeSixFaceMats(faces, opacity));
      m.position.y = -0.25; m.castShadow = true;
      return m;
    }

    // 16k. Full Minecraft Cube (ALL remaining blocks: Grass, Stone Bricks, Logs, Planks, Stained Glass,
    // Glazed Terracotta, Bookshelf, Crafting Table, Jack o'Lantern, Sea Lantern, Wool, Concrete, Copper, Ores, Leaves!)
    const isTrans = !!cat?.tr || blockId === 'glass' || blockId === 'slime_block' || blockId === 'honey_block' || blockId === 'water' || blockId.includes('stained_glass') || blockId.endsWith('_leaves');
    let rotY = 0;
    let rotZ = 0;
    let rotX = 0;
    if (props.axis === 'x') rotZ = Math.PI / 2;
    else if (props.axis === 'z') rotX = Math.PI / 2;
    else if ((b.facing || props.facing) && (b.facing || props.facing) in FACING_NORTH_YAW) {
      // Catalog 6-face orientable blocks have their front on -Z (north)
      rotY = FACING_NORTH_YAW[b.facing || props.facing] || 0;
    }

    const geo = isTrans ? this.geoCube : buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ, rotX);
    const matOpts = { vertexColors: !isTrans };
    if (blockId === 'glowstone' || blockId === 'sea_lantern' || blockId === 'shroomlight' || blockId === 'jack_o_lantern' || blockId === 'lava' || blockId === 'magma_block' || blockId.includes('froglight')) {
      matOpts.emissive = 0xffddaa;
      matOpts.emissiveIntensity = 0.22;
    }
    const mats = this._makeSixFaceMats(faces, opacity, matOpts);
    const m = new THREE.Mesh(geo, mats);
    m.rotation.set(rotX, rotY, rotZ);
    m.castShadow = !isTrans && opacity > 0.4;
    m.receiveShadow = !isTrans;
    return m;
  }

  /**
   * Render clean, architectural 3D Causal Backtrace Arcs.
   */
  setCausalEdges(edges) {
    this.lastCausalEdges = edges || [];
    this._clearGroup(this.causalGroup);
    if (!this.lastCausalEdges.length) return;

    for (let i = 0; i < this.lastCausalEdges.length; i++) {
      const e = this.lastCausalEdges[i];
      if (!e.from_pos || !e.to_pos) continue;
      const p1 = new THREE.Vector3(e.from_pos[0] + 0.5, e.from_pos[1] + 0.72, e.from_pos[2] + 0.5);
      const p2 = new THREE.Vector3(e.to_pos[0] + 0.5, e.to_pos[1] + 0.72, e.to_pos[2] + 0.5);
      if (p1.distanceTo(p2) < 0.05) continue;

      const mid = p1.clone().add(p2).multiplyScalar(0.5);
      mid.y += 0.36 + 0.07 * Math.min(4, p1.distanceTo(p2));

      const curve = new THREE.QuadraticBezierCurve3(p1, mid, p2);
      const tubeGeo = new THREE.TubeGeometry(curve, 20, 0.036, 8, false);
      const col = i === 0 ? 0xf59e0b : 0x7cc4fa;
      const mat = new THREE.MeshBasicMaterial({ color: col, transparent: true, opacity: 0.92 });
      const tube = new THREE.Mesh(tubeGeo, mat);
      tube.userData.disposeGeo = true;
      this.causalGroup.add(tube);

      const dir = p2.clone().sub(mid).normalize();
      const coneGeo = new THREE.ConeGeometry(0.11, 0.26, 10);
      const cone = new THREE.Mesh(coneGeo, mat.clone());
      cone.userData.disposeGeo = true;
      cone.position.copy(p2).addScaledVector(dir, -0.12);
      cone.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir);
      this.causalGroup.add(cone);

      const ringGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.03, 1.03, 1.03));
      const ring = new THREE.LineSegments(
        ringGeo,
        new THREE.LineBasicMaterial({ color: col, transparent: true, opacity: 0.85 })
      );
      ring.userData.disposeGeo = true;
      ring.position.set(e.to_pos[0] + 0.5, e.to_pos[1] + 0.5, e.to_pos[2] + 0.5);
      this.causalGroup.add(ring);
    }
  }

  // --- Camera Keyframe Spline & Deterministic WebM Recorder ---
  addKeyframe() {
    this.keyframes.push({
      pos: this.camera.position.clone(),
      target: this.controls.target.clone(),
    });
    return this.keyframes.length;
  }

  setOrbitPreset() {
    const tgt = this.controls.target.clone();
    const radius = Math.max(6, this.camera.position.distanceTo(tgt));
    const h = Math.max(3.5, this.camera.position.y - tgt.y);
    this.keyframes = [];
    for (let i = 0; i <= 4; i++) {
      const a = (i / 4) * Math.PI * 2;
      this.keyframes.push({
        pos: new THREE.Vector3(tgt.x + Math.cos(a) * radius, tgt.y + h, tgt.z + Math.sin(a) * radius),
        target: tgt.clone(),
      });
    }
    return this.keyframes.length;
  }

  clearKeyframes() {
    this.keyframes = [];
  }

  playSpline(durationSec = 6, onTick = null, onDone = null) {
    if (this.keyframes.length < 2) {
      this.setOrbitPreset();
    }
    const posCurve = new THREE.CatmullRomCurve3(this.keyframes.map((k) => k.pos));
    const tgtCurve = new THREE.CatmullRomCurve3(this.keyframes.map((k) => k.target));
    const start = performance.now();
    this.splineAnim = {
      posCurve,
      tgtCurve,
      start,
      durationMs: durationSec * 1000,
      lastStepTime: start,
      onTick,
      onDone,
    };
  }

  async recordWebM(durationSec = 6, stepSimCb = null) {
    if (typeof MediaRecorder === 'undefined' || !this.canvas.captureStream) {
      throw new Error('MediaRecorder / canvas.captureStream is not supported in this browser.');
    }
    const stream = this.canvas.captureStream(30);
    const mime = MediaRecorder.isTypeSupported('video/webm;codecs=vp9')
      ? 'video/webm;codecs=vp9'
      : 'video/webm';
    const recorder = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: 6_000_000 });
    const chunks = [];
    recorder.ondataavailable = (e) => { if (e.data && e.data.size > 0) chunks.push(e.data); };

    return await new Promise((resolve, reject) => {
      recorder.onerror = (e) => reject(e.error || new Error('Recording error'));
      recorder.onstop = () => resolve(new Blob(chunks, { type: mime }));
      recorder.start(100);
      this.playSpline(durationSec, stepSimCb, () => {
        setTimeout(() => {
          if (recorder.state !== 'inactive') recorder.stop();
        }, 120);
      });
    });
  }

  _applyKeyboardFly(dt) {
    if (!this.keysDown.size) return;
    const speed = 10 * dt;
    const forward = new THREE.Vector3();
    this.camera.getWorldDirection(forward);
    const right = new THREE.Vector3().crossVectors(forward, this.camera.up).normalize();
    const move = new THREE.Vector3();
    if (this.keysDown.has('KeyW')) move.add(forward);
    if (this.keysDown.has('KeyS')) move.sub(forward);
    if (this.keysDown.has('KeyD')) move.add(right);
    if (this.keysDown.has('KeyA')) move.sub(right);
    if (this.keysDown.has('KeyE')) move.y += 1;
    if (this.keysDown.has('KeyQ') || this.keysDown.has('ShiftLeft')) move.y -= 1;
    if (move.lengthSq() > 0) {
      move.normalize().multiplyScalar(speed);
      this.camera.position.add(move);
      this.controls.target.add(move);
    }
  }

  _animate() {
    let lastNow = performance.now();
    const loop = (now) => {
      requestAnimationFrame(loop);
      const dt = Math.min(0.1, (now - lastNow) / 1000);
      lastNow = now;

      this._applyKeyboardFly(dt);

      // Authentic Minecraft dropped item gentle spin & bob (ONLY for dropped items — never TNT/falling blocks/minecarts!)
      const t = now * 0.0022;
      for (const ch of this.entityGroup.children) {
        if (!ch.userData || !ch.userData.isDroppedItem) continue;
        ch.rotation.y = t;
        if (ch.children[0]) ch.children[0].position.y = Math.sin(t * 1.4) * 0.05;
      }

      if (this.splineAnim) {
        const s = this.splineAnim;
        const u = Math.min(1, (now - s.start) / s.durationMs);
        this.camera.position.copy(s.posCurve.getPoint(u));
        this.controls.target.copy(s.tgtCurve.getPoint(u));
        if (s.onTick && now - s.lastStepTime >= 80) {
          s.lastStepTime = now;
          s.onTick();
        }
        if (u >= 1) {
          const done = s.onDone;
          this.splineAnim = null;
          if (done) done();
        }
      }

      this.controls.update();

      if (this.callbacks.onCameraChange) {
        const q = this.camera.quaternion;
        const qk = `${q.x.toFixed(3)},${q.y.toFixed(3)},${q.z.toFixed(3)},${q.w.toFixed(3)}`;
        if (qk !== this._lastQuatKey) {
          this._lastQuatKey = qk;
          this.callbacks.onCameraChange({ x: q.x, y: q.y, z: q.z, w: q.w });
        }
      }

      this.renderer.render(this.scene, this.camera);

      this._frames++;
      if (now - this._fpsTime >= 500) {
        this.fps = Math.round((this._frames * 1000) / (now - this._fpsTime));
        this._frames = 0;
        this._fpsTime = now;
        if (this.callbacks.onFps) this.callbacks.onFps(this.fps);
      }
    };
    requestAnimationFrame(loop);
  }
}
