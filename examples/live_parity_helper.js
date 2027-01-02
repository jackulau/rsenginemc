// Helper player for live_parity_recorder.py: the few actions server commands cannot do.
// It is not a rendered client and never counts for the headed check.
// stdin: one JSON request per line {id, action, ...}; stdout: one JSON answer per line {id, result | error}.
const mineflayer = require('mineflayer');
const { Vec3 } = require('vec3');
const readline = require('readline');

const [port, username, version] = process.argv.slice(2);
const say = (o) => process.stdout.write(JSON.stringify(o) + '\n');
const bot = mineflayer.createBot({ host: '127.0.0.1', port: Number(port), username, version, auth: 'offline', physicsEnabled: false });
let enchantments = []; // names in the order of the numbers the game uses in its messages
bot._client.on('registry_data', (p) => { if (p.id === 'minecraft:enchantment') enchantments = p.entries.map((e) => e.key); });
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
// A mob summoned a moment ago may not have reached the client yet.
const seen = async (type) => {
  for (let i = 0; i < 40 && !nearest(type); i++) await pause(50);
  await pause(150);
  return nearest(type);
};
const nearest = (name) => bot.nearestEntity((e) => e.name === name);
let sounds = [];
bot.on('soundEffectHeard', (name) => sounds.push(name));
bot.on('hardcodedSoundEffectHeard', (id) => sounds.push(bot.registry.sounds?.[id]?.name ?? String(id)));

const actions = {
  // Names and properties of every block in a box, in x, y, z order.
  async box({ from, to }) {
    const out = [];
    for (let x = from[0]; x <= to[0]; x++)
      for (let y = from[1]; y <= to[1]; y++)
        for (let z = from[2]; z <= to[2]; z++) {
          const b = bot.blockAt(new Vec3(x, y, z), false);
          out.push(b ? [b.name, b.getProperties()] : null);
        }
    return out;
  },
  // Buy offer number `offer` once with plain clicks. True when the game put a result in the output slot.
  async trade({ offer }) {
    const w = await bot.openEntity(await seen('wandering_trader'));
    w.selectedTrade = { tradeDisabled: true }; // stops Mineflayer from waiting for a trade update that it only knows for villagers
    try {
      bot._client.write('select_trade', { slot: offer });
      await pause(150);
      if (!w.slots[2]) return false;
      await bot.clickWindow(2, 0, 0); // take one result
      await pause(50);
      await bot.clickWindow(w.firstEmptyInventorySlot(), 0, 0); // and put it into the inventory
      await pause(50);
      return true;
    } finally {
      w.close();
      await pause(100);
    }
  },
  // Put `first` (and `second`) from the inventory into the nearest anvil, type `name`, take the result.
  async anvil({ first, second, name }) {
    const block = bot.findBlock({ matching: (b) => b.name.endsWith('anvil'), maxDistance: 6 });
    const w = await bot.openBlock(block);
    const put = async (item, slot) => {
      const from = w.slots.findIndex((s, i) => i > 2 && s && s.name === item);
      await bot.clickWindow(from, 0, 0);
      await bot.clickWindow(slot, 0, 0);
    };
    try {
      await put(first, 0);
      if (second) await put(second, 1);
      if (name && bot.registry.version['<']('1.13')) bot._client.writeChannel('MC|ItemName', name);
      else if (name) bot._client.write('name_item', { name });
      await pause(60);
      if (!w.slots[2]) return false;
      await bot.clickWindow(2, 0, 0);
      await bot.clickWindow(w.firstEmptyInventorySlot(), 0, 0);
      await pause(40);
      return true;
    } finally {
      w.close();
      await pause(30);
    }
  },
  // Put `item` and lapis from the inventory into the nearest enchanting table, note the three offers and buy offer `slot`
  // (1 to 3), or the best one below it if the game does not make that offer.
  async enchant({ item, slot, lapis = 'lapis_lazuli' }) {
    const data = {};
    const note = (p) => { data[p.property] = p.value; };
    bot._client.on('craft_progress_bar', note);
    const w = await bot.openBlock(bot.findBlock({ matching: (b) => b.name === 'enchanting_table', maxDistance: 6 }));
    const put = async (name, to) => {
      await bot.clickWindow(w.slots.findIndex((s, i) => i > 1 && s && s.name === name), 0, 0);
      await bot.clickWindow(to, 0, 0);
    };
    try {
      await put(lapis, 1);
      await put(item, 0);
      await pause(80);
      const clue = (n) => enchantments[n] || (n >= 0 && bot.registry.enchantments[n] && 'minecraft:' + bot.registry.enchantments[n].name) || null;
      const packed = bot.registry.version['<']('1.9'); // 1.8 sends the enchantment and its level as one number, -1 for none
      const offers = [0, 1, 2].map((i) => {
        const n = data[4 + i];
        return packed ? [data[i], clue(n < 0 ? -1 : n & 255), n < 0 ? -1 : n >> 8] : [data[i], clue(n), data[7 + i]];
      });
      const seed = data[3];
      let clicked = slot;
      while (clicked > 0 && !offers[clicked - 1][0]) clicked--;
      if (clicked) bot._client.write('enchant_item', { windowId: w.id, enchantment: clicked - 1 });
      await pause(80);
      return { offers, seed, clicked };
    } finally {
      bot._client.removeListener('craft_progress_bar', note);
      w.close();
      await pause(50);
    }
  },
  // Right click a mob with the item in the hand.
  async use_on({ type }) {
    await bot.activateEntity(await seen(type));
    await pause(150);
    return true;
  },
  async mount({ type }) {
    bot.mount(await seen(type));
    await pause(50);
    return true;
  },
  // What the game tells clients about every mob of a type: [x, y, z, value of a metadata field that commands cannot read].
  async metadata({ type, key }) {
    await pause(40);
    const index = bot.registry.entitiesByName[type].metadataKeys.indexOf(key);
    return Object.values(bot.entities).filter((e) => e.name === type).map((e) => [e.position.x, e.position.y, e.position.z, e.metadata[index]]);
  },
  // Names of the sounds heard since the last call.
  async sounds() {
    await pause(40);
    const heard = sounds;
    sounds = [];
    return heard;
  },
  // The jump key with a full charge while riding.
  async riding_jump() {
    bot._client.write('entity_action', { entityId: bot.entity.id, actionId: 'start_riding_jump', jumpBoost: 100 });
    await pause(50);
    return true;
  },
  async dismount() {
    bot.dismount();
    await pause(50);
    return true;
  },
  // Hold movement keys down, as the client reports them to the server.
  async keys(k) {
    bot._client.write('player_input', { inputs: { forward: !!k.forward, backward: false, left: false, right: false, jump: !!k.jump, shift: !!k.shift, sprint: false } });
    await pause(20);
    return true;
  },
};

bot.once('spawn', async () => {
  if (bot.registry.version['<']('1.13')) bot._client.registerChannel('MC|ItemName', 'string');
  await bot.waitForChunksToLoad();
  say({ ready: true });
});
bot.on('error', (e) => say({ ready: true, error: String(e) }));
bot.on('kicked', () => process.exit(1));
readline.createInterface({ input: process.stdin }).on('line', async (line) => {
  const { id, action, ...params } = JSON.parse(line);
  try {
    say({ id, result: await actions[action](params) });
  } catch (e) {
    say({ id, error: String((e && e.message) || e) });
  }
}).on('close', () => { bot.quit(); setTimeout(() => process.exit(0), 200); });
