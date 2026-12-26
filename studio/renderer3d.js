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

const CONTAINER_TYPES = new Set(['container', 'hopper', 'dropper', 'dispenser']);

const FULL_OCCLUDER_EXCLUDE = new Set([
  'air', 'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'hopper',
  'glass', 'slime', 'honey', 'water', 'top_slab', 'piston_head', 'rail', 'trapdoor',
  'oak_pressure_plate', 'stone_pressure_plate', 'light_weighted_pressure_plate',
  'heavy_weighted_pressure_plate', 'tripwire',
]);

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
  { matIdx: 0, n: [1, 0, 0], u: [0, 0, -1], v: [0, 1, 0], shade: 0.78 },
  { matIdx: 1, n: [-1, 0, 0], u: [0, 0, 1], v: [0, 1, 0], shade: 0.78 },
  { matIdx: 2, n: [0, 1, 0], u: [1, 0, 0], v: [0, 0, -1], shade: 1.0 },
  { matIdx: 3, n: [0, -1, 0], u: [1, 0, 0], v: [0, 0, 1], shade: 0.56 },
  { matIdx: 4, n: [0, 0, 1], u: [1, 0, 0], v: [0, 1, 0], shade: 0.88 },
  { matIdx: 5, n: [0, 0, -1], u: [-1, 0, 0], v: [0, 1, 0], shade: 0.88 },
];

const AO_CURVE = [1.0, 0.82, 0.66, 0.50];

/**
 * Build a unit BoxGeometry with per-vertex Minecraft voxel Ambient Occlusion + directional face shading.
 * Automatically flips quad triangulation diagonal so AO interpolates symmetrically.
 */
function buildAoCubeGeometry(bx, by, bz, isSolidAt, localRotY = 0, localRotZ = 0) {
  const positions = [];
  const normals = [];
  const uvs = [];
  const colors = [];
  const groups = [];

  const quat = new THREE.Quaternion();
  if (localRotY !== 0) quat.multiply(new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), localRotY));
  if (localRotZ !== 0) quat.multiply(new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, 1), localRotZ));
  const rotInt = (vec) => {
    const v = new THREE.Vector3(vec[0], vec[1], vec[2]).applyQuaternion(quat);
    return [Math.round(v.x), Math.round(v.y), Math.round(v.z)];
  };

  let vertCursor = 0;
  for (const f of CUBE_FACES) {
    const wn = rotInt(f.n);
    const wu = rotInt(f.u);
    const wv = rotInt(f.v);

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
      cornerAO.push(AO_CURVE[occ] * f.shade);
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
    if (mode === 'daylight') {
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
        if (cat.shape !== 'cube' && cat.shape !== 'shulker' && cat.shape !== 'chest') return false;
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
        } else if (b.type === 'container' && (b.signal | 0) > 0) {
          const sp = this._makeSignalSprite(b.signal, 'rgba(20, 24, 34, 0.92)', '#f59e0b');
          sp.position.set(x + 0.5, y + 1.18, z + 0.5);
          this.labelGroup.add(sp);
        }
      }
    }

    // Authentic Minecraft Floating Dropped Items / TNT / Falling Blocks / Minecarts
    for (const ent of this.lastEntities) {
      const grp = new THREE.Group();
      const [ex, ey, ez] = ent.pos || [0, 0, 0];
      grp.position.set(ex, ey + 0.28, ez);
      const et = ent.type || ent.kind;

      if (et === 'item') {
        const nm = String(ent.item || 'diamond').toLowerCase().replace(/^minecraft:/, '');
        if (nm.includes('shulker') || nm.includes('cobble') || nm.includes('stone')) {
          const key = nm.includes('shulker') ? 'shulker_box' : (nm.includes('cobble') ? 'cobblestone' : 'smooth_stone');
          const m = new THREE.Mesh(this.geoCube, this._makeStdMat(key, 1.0));
          m.scale.setScalar(nm.includes('shulker') ? 0.34 : 0.26);
          m.castShadow = true;
          grp.add(m);
        } else {
          // Crisp pixel-art Minecraft dropped item sprite (always clearly visible from any camera angle)
          const entry = this.textures.getTexture(`item_${nm}`);
          const mat = new THREE.SpriteMaterial({
            map: entry.tex,
            transparent: true,
            alphaTest: 0.15,
          });
          const sp = new THREE.Sprite(mat);
          sp.scale.set(0.46, 0.46, 1);
          grp.add(sp);
        }
      } else if (et === 'primed_tnt') {
        const m = new THREE.Mesh(this.geoCube, this._makeStdMat('tnt', 1.0));
        m.scale.setScalar(0.92);
        m.castShadow = true;
        grp.add(m);
      } else if (et === 'minecart') {
        const bodyGeo = new THREE.BoxGeometry(0.86, 0.56, 0.72);
        bodyGeo.userData.disposeGeo = true;
        const m = new THREE.Mesh(bodyGeo, this._makeStdMat('hopper', 1.0));
        m.castShadow = true;
        grp.add(m);
      } else if (et === 'falling_block') {
        const m = new THREE.Mesh(this.geoCube, this._makeStdMat('sand', 1.0));
        m.scale.setScalar(0.96);
        m.castShadow = true;
        grp.add(m);
      }
      this.entityGroup.add(grp);
    }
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
      const topMat = this._makeStdMat(lit ? 'repeater_top_on' : 'repeater_top_off', opacity);
      const sideMat = this._makeStdMat('diode_side', opacity);
      const base = new THREE.Mesh(this.geoDiodeBase, [sideMat, sideMat, topMat, sideMat, sideMat, sideMat]);
      base.position.y = -0.4375;
      base.castShadow = true;
      base.receiveShadow = true;
      grp.add(base);

      const frontTorch = this._buildTorchAssembly(lit, true, opacity);
      frontTorch.position.set(0.3125, -0.375, 0);
      grp.add(frontTorch);

      const delay = Math.max(1, Math.min(4, b.delay || 1));
      const rearX = 0.0625 - (delay - 1) * 0.125;
      if (b.locked) {
        const barGeo = new THREE.BoxGeometry(0.125, 0.125, 0.75);
        barGeo.userData.disposeGeo = true;
        const bar = new THREE.Mesh(barGeo, this._makeStdMat('deepslate', opacity));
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
      const topMat = this._makeStdMat(outLit ? 'comparator_top_on' : 'comparator_top_off', opacity);
      const sideMat = this._makeStdMat('diode_side', opacity);
      const base = new THREE.Mesh(this.geoDiodeBase, [sideMat, sideMat, topMat, sideMat, sideMat, sideMat]);
      base.position.y = -0.4375;
      base.castShadow = true;
      base.receiveShadow = true;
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

    // 7. Tapered Iron Hopper
    if (t === 'hopper') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat('hopper', opacity);
      const rimMat = new THREE.MeshStandardMaterial({ color: 0x26282e, roughness: 0.9, transparent: opacity < 0.99, opacity });
      const topGeo = new THREE.BoxGeometry(1.0, 0.375, 1.0);
      const wellGeo = new THREE.BoxGeometry(0.75, 0.05, 0.75);
      const midGeo = new THREE.BoxGeometry(0.5, 0.375, 0.5);
      const spoutGeo = new THREE.BoxGeometry(0.25, 0.25, 0.25);
      topGeo.userData.disposeGeo = true;
      wellGeo.userData.disposeGeo = true;
      midGeo.userData.disposeGeo = true;
      spoutGeo.userData.disposeGeo = true;

      const top = new THREE.Mesh(topGeo, mat); top.position.y = 0.3125; top.castShadow = true; top.receiveShadow = true;
      const well = new THREE.Mesh(wellGeo, rimMat); well.position.y = 0.49;
      const mid = new THREE.Mesh(midGeo, mat); mid.position.y = -0.0625; mid.castShadow = true;
      const spout = new THREE.Mesh(spoutGeo, mat); spout.castShadow = true;
      const dv = DIR_VEC[b.facing || 'down'] || [0, -1, 0];
      spout.position.set(dv[0] * 0.375, dv[1] === -1 ? -0.375 : -0.125, dv[2] * 0.375);
      grp.add(top, well, mid, spout);

      if (b.locked) {
        const ringGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.02, 0.39, 1.02));
        ringGeo.userData.disposeGeo = true;
        const ring = new THREE.LineSegments(ringGeo, new THREE.LineBasicMaterial({ color: 0xd9463e }));
        ring.position.y = 0.3125;
        grp.add(ring);
      }
      return grp;
    }

    // 8. Piston & Sticky Piston (Retracted full cube OR Extended 12px recessed base with inner cavity!)
    if (t === 'piston' || t === 'sticky_piston') {
      const f = b.facing || 'east';
      const rotY = (f === 'up' || f === 'down') ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      const sideMat = this._makeStdMat('piston_side_x', opacity, { vertexColors: !b.extended });
      const sideFlipMat = this._makeStdMat('piston_side_x_flip', opacity, { vertexColors: !b.extended });
      const backMat = this._makeStdMat('piston_back', opacity, { vertexColors: !b.extended });

      if (b.extended) {
        // Real Minecraft: extended piston base is 12px deep with dark recessed inner cavity facing +X
        const grp = new THREE.Group();
        const bodyGeo = new THREE.BoxGeometry(0.75, 1, 1);
        bodyGeo.userData.disposeGeo = true;
        const innerMat = this._makeStdMat('piston_inner', opacity);
        const body = new THREE.Mesh(bodyGeo, [innerMat, backMat, sideMat, sideMat, sideMat, sideFlipMat]);
        body.position.x = -0.125;
        body.castShadow = true;
        body.receiveShadow = true;
        const rodGeo = new THREE.BoxGeometry(0.25, 0.25, 0.25);
        rodGeo.userData.disposeGeo = true;
        const rod = new THREE.Mesh(rodGeo, this._makeStdMat('oak_planks', opacity));
        rod.position.x = 0.375;
        grp.add(body, rod);
        grp.rotation.y = rotY;
        grp.rotation.z = rotZ;
        return grp;
      }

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

    // 9. Piston Head
    if (t === 'piston_head') {
      const grp = new THREE.Group();
      const plateGeo = new THREE.BoxGeometry(0.25, 1, 1);
      const rodGeo = new THREE.BoxGeometry(0.75, 0.25, 0.25);
      plateGeo.userData.disposeGeo = true; rodGeo.userData.disposeGeo = true;
      const plate = new THREE.Mesh(plateGeo, this._makeStdMat(b.sticky ? 'sticky_piston_face' : 'piston_face', opacity));
      const rod = new THREE.Mesh(rodGeo, this._makeStdMat('oak_planks', opacity));
      plate.position.x = 0.375; rod.position.x = -0.125;
      plate.castShadow = true; rod.castShadow = true;
      grp.add(plate, rod);
      const f = b.facing || 'east';
      if (f === 'up') grp.rotation.z = Math.PI / 2;
      else if (f === 'down') grp.rotation.z = -Math.PI / 2;
      else grp.rotation.y = DIR_YAW[f] ?? 0;
      return grp;
    }

    // 10. Observer (AO Cube + Oriented Grumpy Face, Arrow -> Output Top, Red Dot Back)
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
      const mesh = new THREE.Mesh(geo, [faceMat, backMat, topMat, sideMat, sideMat, sideMat]);
      mesh.rotation.y = rotY;
      mesh.rotation.z = rotZ;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      return mesh;
    }

    // 11. Dropper & Dispenser (Front mouth only on facing face!)
    if (t === 'dropper' || t === 'dispenser') {
      const f = b.facing || 'east';
      const rotY = (f === 'up' || f === 'down') ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      const frontMat = this._makeStdMat(t, opacity, { vertexColors: true });
      const sideMat = this._makeStdMat('cobblestone', opacity, { vertexColors: true });
      const topMat = this._makeStdMat('furnace_top', opacity, { vertexColors: true });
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

    // 14. Containers (Multi-Face Barrel, Chest, Shulker Box, Crafter, Furnace + 3D Lectern!)
    if (t === 'container') {
      const ck = b.kind || 'barrel';
      if (ck === 'lectern') {
        const grp = new THREE.Group();
        const woodMat = this._makeStdMat('oak_planks', opacity);
        const baseGeo = new THREE.BoxGeometry(0.88, 0.14, 0.88);
        const postGeo = new THREE.BoxGeometry(0.44, 0.62, 0.44);
        const deskGeo = new THREE.BoxGeometry(0.92, 0.12, 0.78);
        const bookGeo = new THREE.BoxGeometry(0.68, 0.08, 0.52);
        baseGeo.userData.disposeGeo = true;
        postGeo.userData.disposeGeo = true;
        deskGeo.userData.disposeGeo = true;
        bookGeo.userData.disposeGeo = true;
        const base = new THREE.Mesh(baseGeo, woodMat); base.position.y = -0.43; base.castShadow = true; base.receiveShadow = true;
        const post = new THREE.Mesh(postGeo, woodMat); post.position.y = -0.08; post.castShadow = true;
        const desk = new THREE.Mesh(deskGeo, woodMat); desk.position.set(0, 0.30, 0); desk.rotation.z = -0.36; desk.castShadow = true;
        const book = new THREE.Mesh(bookGeo, this._makeStdMat('lectern', opacity)); book.position.set(0.03, 0.39, 0); book.rotation.z = -0.36;
        grp.add(base, post, desk, book);
        return grp;
      }

      const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt);
      let mats;
      if (ck === 'barrel') {
        const side = this._makeStdMat('barrel', opacity, { vertexColors: true });
        const top = this._makeStdMat('barrel_top', opacity, { vertexColors: true });
        mats = [side, side, top, top, side, side];
      } else if (ck === 'chest') {
        const front = this._makeStdMat('chest', opacity, { vertexColors: true });
        const side = this._makeStdMat('chest_side', opacity, { vertexColors: true });
        const top = this._makeStdMat('chest_top', opacity, { vertexColors: true });
        mats = [side, side, top, top, front, side];
      } else if (ck === 'shulker_box') {
        const side = this._makeStdMat('shulker_box', opacity, { vertexColors: true });
        const top = this._makeStdMat('shulker_top', opacity, { vertexColors: true });
        mats = [side, side, top, top, side, side];
      } else if (ck === 'crafter') {
        const front = this._makeStdMat('crafter', opacity, { vertexColors: true });
        const top = this._makeStdMat('crafter_top', opacity, { vertexColors: true });
        const side = this._makeStdMat('furnace_top', opacity, { vertexColors: true });
        mats = [front, side, top, side, side, side];
      } else if (ck === 'furnace') {
        const front = this._makeStdMat('furnace', opacity, { vertexColors: true });
        const side = this._makeStdMat('furnace_side', opacity, { vertexColors: true });
        const top = this._makeStdMat('furnace_top', opacity, { vertexColors: true });
        mats = [side, side, top, top, front, side];
      } else {
        mats = this._makeStdMat(ck, opacity, { vertexColors: true });
      }
      const m = new THREE.Mesh(geo, mats);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }

    // 15. Thin Interactive Plates / Trapdoors / Doors / Fence Gates / Rails / Sculk / Target / TNT
    if (t === 'trapdoor') {
      const geo = new THREE.BoxGeometry(1, 0.1875, 1);
      geo.userData.disposeGeo = true;
      const texKey = b.props?._mc_id || 'iron_trapdoor';
      const m = new THREE.Mesh(geo, this._makeStdMat(texKey, opacity, { cutout: true }));
      m.position.y = b.open ? 0 : -0.40625;
      if (b.open) { m.rotation.z = Math.PI / 2; m.position.x = -0.40625; }
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }
    if (t === 'iron_door' || t === 'oak_door') {
      const grp = new THREE.Group();
      const geo = new THREE.BoxGeometry(1, 1, 0.1875);
      geo.userData.disposeGeo = true;
      const texKey = t === 'iron_door' ? 'iron_door_bottom' : 'oak_door_bottom';
      const m = new THREE.Mesh(geo, this._makeStdMat(texKey, opacity, { cutout: true }));
      if (b.open) { m.rotation.y = Math.PI / 2; m.position.x = -0.40625; }
      else { m.position.z = -0.40625; }
      m.castShadow = true; m.receiveShadow = true;
      grp.add(m);
      return grp;
    }
    if (t === 'oak_fence_gate') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat('oak_planks', opacity);
      for (const sx of [-0.4375, 0.4375]) {
        const postGeo = new THREE.BoxGeometry(0.125, 0.6875, 0.125); postGeo.userData.disposeGeo = true;
        const post = new THREE.Mesh(postGeo, mat); post.position.set(sx, -0.09, 0); post.castShadow = true;
        grp.add(post);
      }
      if (!b.open) {
        for (const sy of [-0.18, 0.16]) {
          const barGeo = new THREE.BoxGeometry(0.75, 0.1875, 0.125); barGeo.userData.disposeGeo = true;
          const bar = new THREE.Mesh(barGeo, mat); bar.position.set(0, sy, 0); bar.castShadow = true;
          grp.add(bar);
        }
      }
      return grp;
    }
    if (t.endsWith('_pressure_plate')) {
      const geo = new THREE.BoxGeometry(0.875, (b.power | 0) > 0 || b.powered ? 0.03 : 0.0625, 0.875);
      geo.userData.disposeGeo = true;
      const tex = t.includes('oak') ? 'oak_planks' : (t.includes('light_weighted') ? 'gold_block' : (t.includes('heavy_weighted') ? 'iron_block' : 'stone'));
      const m = new THREE.Mesh(geo, this._makeStdMat(tex, opacity));
      m.position.y = -0.47;
      m.receiveShadow = true;
      return m;
    }
    if (t === 'rail') {
      const geo = new THREE.PlaneGeometry(1, 1);
      geo.rotateX(-Math.PI / 2);
      geo.userData.disposeGeo = true;
      const rTex = b.kind === 'powered'
        ? (b.powered ? 'powered_rail_on' : 'powered_rail')
        : (b.kind === 'detector' ? (b.powered ? 'detector_rail_on' : 'detector_rail') : (b.kind === 'activator' ? (b.powered ? 'activator_rail_on' : 'activator_rail') : 'rail'));
      const m = new THREE.Mesh(geo, this._makeStdMat(rTex, opacity, { cutout: true, side: THREE.DoubleSide }));
      m.position.y = -0.485;
      if (b.axis === 'east_west') m.rotation.y = Math.PI / 2;
      return m;
    }
    if (t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') {
      const grp = new THREE.Group();
      const baseGeo = new THREE.BoxGeometry(1, 0.5, 1); baseGeo.userData.disposeGeo = true;
      const top = this._makeStdMat('sculk_sensor_top', opacity);
      const bot = this._makeStdMat('sculk_sensor_bottom', opacity);
      const side = this._makeStdMat('sculk_sensor_side', opacity);
      const base = new THREE.Mesh(baseGeo, [side, side, top, bot, side, side]);
      base.position.y = -0.25; base.castShadow = true; base.receiveShadow = true;
      grp.add(base);
      const lit = (b.power | 0) > 0;
      const tendrilMat = this._makeStdMat(lit ? 'sculk_sensor_tendril_active' : 'sculk_sensor_tendril_inactive', opacity, {
        cutout: true, side: THREE.DoubleSide, emissive: lit ? 0x22d3ee : 0, emissiveIntensity: lit ? 0.45 : 0,
      });
      for (const [tx, tz] of [[-0.28, -0.28], [0.28, -0.28], [-0.28, 0.28], [0.28, 0.28]]) {
        const tg = new THREE.PlaneGeometry(0.45, 0.5); tg.userData.disposeGeo = true;
        const tm = new THREE.Mesh(tg, tendrilMat);
        tm.position.set(tx, 0.24, tz);
        tm.rotation.y = Math.PI / 4;
        grp.add(tm);
      }
      return grp;
    }
    if (t === 'daylight_detector') {
      const geo = new THREE.BoxGeometry(1, 0.375, 1); geo.userData.disposeGeo = true;
      const top = this._makeStdMat(b.inverted ? 'daylight_detector_inverted_top' : 'daylight_detector_top', opacity);
      const side = this._makeStdMat('daylight_detector_side', opacity);
      const m = new THREE.Mesh(geo, [side, side, top, side, side, side]);
      m.position.y = -0.3125; m.castShadow = true; m.receiveShadow = true;
      return m;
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

    // 16j. Anvil, Composter, Cauldron, Bed, Flower Pot, Cake, Head/Skull, Sign
    if (shape === 'anvil') {
      const grp = new THREE.Group();
      const mat = this._makeStdMat('anvil', opacity);
      const b1 = new THREE.Mesh(new THREE.BoxGeometry(0.75, 0.25, 0.75), mat); b1.geometry.userData.disposeGeo = true; b1.position.y = -0.375;
      const b2 = new THREE.Mesh(new THREE.BoxGeometry(0.38, 0.32, 0.50), mat); b2.geometry.userData.disposeGeo = true; b2.position.y = -0.09;
      const b3 = new THREE.Mesh(new THREE.BoxGeometry(0.62, 0.375, 1.0), mat); b3.geometry.userData.disposeGeo = true; b3.position.y = 0.25;
      b1.castShadow = b2.castShadow = b3.castShadow = true;
      grp.add(b1, b2, b3);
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
    // Glazed Terracotta, Bookshelf, Crafting Table, Shulker Boxes, Wool, Concrete, Copper, Ores, Leaves, Water, Lava!)
    const isTrans = !!cat?.tr || blockId === 'glass' || blockId === 'slime_block' || blockId === 'honey_block' || blockId === 'water' || blockId.includes('stained_glass') || blockId.endsWith('_leaves');
    let rotY = 0;
    let rotZ = 0;
    let rotX = 0;
    if (props.axis === 'x') rotZ = Math.PI / 2;
    else if (props.axis === 'z') rotX = Math.PI / 2;
    else if (props.facing && props.facing in DIR_YAW) {
      // Catalog 6-face orientable blocks have their front on -Z (north)
      const facingYaw = { north: 0, west: Math.PI / 2, south: Math.PI, east: -Math.PI / 2 };
      rotY = facingYaw[props.facing] || 0;
    }

    const geo = (isTrans || rotX !== 0) ? this.geoCube : buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ);
    const matOpts = { vertexColors: !isTrans && rotX === 0 };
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

      // Authentic Minecraft dropped item gentle spin & bob
      const t = now * 0.0022;
      for (const ch of this.entityGroup.children) {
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
