/**
 * Optional Mineflayer JSON-RPC stdio in-world actor bridge for RedstoneForge.
 * Connects to a local Minecraft Java server (`127.0.0.1:25565`) alongside the headed player so Python / MCP agents can:
 *   - inspect live vanilla block names & exact blockstate properties (`bot.blockAt`)
 *   - physically flip levers / press buttons (`bot.activateBlock`)
 *   - walk / teleport / look around the circuit
 *   - read live entities (primed TNT, falling sand, items, minecarts)
 */

const mineflayer = require('mineflayer');
const { Vec3 } = require('vec3');
const readline = require('readline');

let bot = null;
let ready = false;

function send(obj) {
  process.stdout.write(JSON.stringify(obj) + '\n');
}

async function handle(req) {
  const { id, method, params = {} } = req;
  try {
    if (method === 'connect') {
      if (bot) {
        try { bot.quit(); } catch (_) {}
        bot = null;
        ready = false;
      }
      const host = params.host || '127.0.0.1';
      const port = params.port || 25565;
      const username = params.username || 'RedstoneAgent';
      const version = params.version || '1.21.4';

      await new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('Mineflayer connect timeout')), 25000);
        bot = mineflayer.createBot({ host, port, username, version, auth: 'offline' });
        bot.once('spawn', async () => {
          try {
            await bot.waitForChunksToLoad();
          } catch (_) {}
          clearTimeout(timer);
          ready = true;
          resolve();
        });
        bot.once('error', (err) => {
          clearTimeout(timer);
          reject(err);
        });
        bot.once('kicked', (reason) => {
          clearTimeout(timer);
          reject(new Error('Kicked: ' + JSON.stringify(reason)));
        });
      });

      const pos = bot.entity.position;
      return send({
        id,
        ok: true,
        result: {
          connected: true,
          username: bot.username,
          version: bot.version,
          pos: [pos.x, pos.y, pos.z],
        },
      });
    }

    if (!bot || !ready) {
      throw new Error('Mineflayer bot is not connected');
    }

    if (method === 'status') {
      const pos = bot.entity.position;
      return send({
        id,
        ok: true,
        result: {
          connected: true,
          username: bot.username,
          version: bot.version,
          pos: [Number(pos.x.toFixed(2)), Number(pos.y.toFixed(2)), Number(pos.z.toFixed(2))],
          gameMode: bot.game.gameMode,
          timeOfDay: bot.time.timeOfDay,
        },
      });
    }

    if (method === 'block_at') {
      const [x, y, z] = params.pos;
      const blk = bot.blockAt(new Vec3(x, y, z));
      if (!blk) {
        return send({ id, ok: true, result: { loaded: false, name: null, properties: {} } });
      }
      return send({
        id,
        ok: true,
        result: {
          loaded: true,
          name: blk.name,
          stateId: blk.stateId,
          properties: blk.getProperties ? blk.getProperties() : {},
        },
      });
    }

    if (method === 'blocks_at') {
      const positions = params.positions || [];
      const out = positions.map(([x, y, z]) => {
        const blk = bot.blockAt(new Vec3(x, y, z));
        return blk
          ? {
              pos: [x, y, z],
              loaded: true,
              name: blk.name,
              properties: blk.getProperties ? blk.getProperties() : {},
            }
          : { pos: [x, y, z], loaded: false, name: null, properties: {} };
      });
      return send({ id, ok: true, result: out });
    }

    if (method === 'activate_block') {
      const [x, y, z] = params.pos;
      const blk = bot.blockAt(new Vec3(x, y, z));
      if (!blk) throw new Error(`No loaded block at (${x},${y},${z})`);
      await bot.activateBlock(blk);
      return send({ id, ok: true, result: { activated: [x, y, z], block: blk.name } });
    }

    if (method === 'chat') {
      bot.chat(String(params.message || ''));
      return send({ id, ok: true, result: { sent: true } });
    }

    if (method === 'entities') {
      const list = Object.values(bot.entities)
        .filter((e) => e !== bot.entity)
        .map((e) => ({
          id: e.id,
          name: e.name || e.type,
          type: e.type,
          pos: [Number(e.position.x.toFixed(3)), Number(e.position.y.toFixed(3)), Number(e.position.z.toFixed(3))],
        }));
      return send({ id, ok: true, result: list });
    }

    if (method === 'disconnect') {
      bot.quit();
      bot = null;
      ready = false;
      return send({ id, ok: true, result: { disconnected: true } });
    }

    throw new Error(`Unknown method: ${method}`);
  } catch (err) {
    return send({ id, ok: false, error: err && err.message ? err.message : String(err) });
  }
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  try {
    const req = JSON.parse(trimmed);
    handle(req);
  } catch (e) {
    send({ id: null, ok: false, error: 'JSON parse error: ' + e.message });
  }
});
rl.on('close', () => {
  if (bot) {
    try { bot.quit(); } catch (_) {}
  }
  process.exit(0);
});
