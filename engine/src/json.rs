use std::collections::BTreeMap;
use crate::storage::{default_max_stack, Inventory, ItemStack};
use crate::types::*;
use crate::versions::MinecraftVersion;

/// Minimal, strict, zero-dependency JSON AST for CLI / stdio JSON-RPC / serialization.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub fn obj() -> Self {
        Json::Obj(BTreeMap::new())
    }

    pub fn insert(&mut self, k: impl Into<String>, v: Json) {
        if let Json::Obj(map) = self {
            map.insert(k.into(), v);
        }
    }

    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(k),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Num(n) => Some(*n as i64),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Num(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&BTreeMap<String, Json>> {
        match self {
            Json::Obj(m) => Some(m),
            _ => None,
        }
    }

    pub fn to_json_string(&self) -> String {
        let mut out = String::with_capacity(1024);
        self.write_to(&mut out);
        out
    }

    fn write_escaped_str(s: &str, out: &mut String) {
        use std::fmt::Write as _;
        out.push('"');
        // Fast path: scan bytes for any char requiring JSON escaping (`"`, `\`, or < 0x20)
        let bytes = s.as_bytes();
        let mut start = 0usize;
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'"' || b == b'\\' || b < 0x20 {
                if i > start {
                    out.push_str(&s[start..i]);
                }
                match b {
                    b'"' => out.push_str("\\\""),
                    b'\\' => out.push_str("\\\\"),
                    b'\n' => out.push_str("\\n"),
                    b'\r' => out.push_str("\\r"),
                    b'\t' => out.push_str("\\t"),
                    c => {
                        let _ = write!(out, "\\u{:04x}", c as u32);
                    }
                }
                start = i + 1;
            }
        }
        if start < bytes.len() {
            out.push_str(&s[start..]);
        }
        out.push('"');
    }

    #[inline]
    fn write_i64(v: i64, out: &mut String) {
        if v == 0 {
            out.push('0');
            return;
        }
        let mut buf = [0u8; 24];
        let mut i = buf.len();
        let neg = v < 0;
        let mut u: u64 = if neg { v.wrapping_neg() as u64 } else { v as u64 };
        while u > 0 {
            i -= 1;
            buf[i] = b'0' + (u % 10) as u8;
            u /= 10;
        }
        if neg {
            i -= 1;
            buf[i] = b'-';
        }
        let _ = v;
        if let Ok(s) = std::str::from_utf8(&buf[i..]) {
            out.push_str(s);
        }
    }

    pub fn write_to(&self, out: &mut String) {
        use std::fmt::Write as _;
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => {
                if !n.is_finite() {
                    out.push_str("null");
                } else if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                    Self::write_i64(*n as i64, out);
                } else {
                    let _ = write!(out, "{}", n);
                }
            }
            Json::Str(s) => Self::write_escaped_str(s, out),
            Json::Arr(v) => {
                out.push('[');
                for (i, item) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_to(out);
                }
                out.push(']');
            }
            Json::Obj(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    Self::write_escaped_str(k, out);
                    out.push(':');
                    v.write_to(out);
                }
                out.push('}');
            }
        }
    }

    pub fn parse(input: &str) -> Result<Json, String> {
        let mut p = Parser::new(input);
        let val = p.parse_value()?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!("trailing characters at byte {}", p.pos));
        }
        Ok(val)
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'n') => self.parse_lit(b"null", Json::Null),
            Some(b't') => self.parse_lit(b"true", Json::Bool(true)),
            Some(b'f') => self.parse_lit(b"false", Json::Bool(false)),
            Some(b'"') => self.parse_str().map(Json::Str),
            Some(b'[') => self.parse_arr(),
            Some(b'{') => self.parse_obj(),
            Some(b'-' | b'0'..=b'9') => self.parse_num(),
            Some(c) => Err(format!("unexpected byte '{}' at {}", c as char, self.pos)),
            None => Err("unexpected EOF".to_string()),
        }
    }

    fn parse_lit(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at {}", self.pos))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut s = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(s);
            } else if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos).ok_or("unterminated escape")?;
                self.pos += 1;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    b'b' => s.push('\u{0008}'),
                    b'f' => s.push('\u{000C}'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err("short \\u escape".into());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|_| "invalid utf8")?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| "invalid hex in \\u")?;
                        self.pos += 4;
                        if let Some(ch) = char::from_u32(code) {
                            s.push(ch);
                        }
                    }
                    other => return Err(format!("unknown escape \\{}", other as char)),
                }
            } else {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && self.bytes[self.pos] != b'"'
                    && self.bytes[self.pos] != b'\\'
                {
                    self.pos += 1;
                }
                let chunk = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| "invalid utf8 in string")?;
                s.push_str(chunk);
            }
        }
        Err("unterminated string".into())
    }

    fn parse_num(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "utf8 num")?;
        let n: f64 = s.parse().map_err(|e| format!("bad number '{}': {}", s, e))?;
        Ok(Json::Num(n))
    }

    fn parse_arr(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut arr = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(arr));
        }
        loop {
            arr.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(arr));
                }
                _ => return Err(format!("expected ',' or ']' at {}", self.pos)),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected string key at {}", self.pos));
            }
            let k = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at {}", self.pos));
            }
            self.pos += 1;
            let v = self.parse_value()?;
            map.insert(k, v);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(map));
                }
                _ => return Err(format!("expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

// --- Circuit <-> JSON Conversion ---

pub fn pos_to_json(p: Pos) -> Json {
    Json::Arr(vec![
        Json::Num(p.x as f64),
        Json::Num(p.y as f64),
        Json::Num(p.z as f64),
    ])
}

pub fn pos_from_json(j: &Json) -> Result<Pos, String> {
    if let Some(arr) = j.as_arr() {
        if arr.len() == 3 {
            let x = arr[0].as_i64().ok_or("x not int")? as i32;
            let y = arr[1].as_i64().ok_or("y not int")? as i32;
            let z = arr[2].as_i64().ok_or("z not int")? as i32;
            return Ok(Pos::new(x, y, z));
        }
    }
    if let Some(m) = j.as_obj() {
        let x = m.get("x").and_then(Json::as_i64).ok_or("missing x")? as i32;
        let y = m.get("y").and_then(Json::as_i64).ok_or("missing y")? as i32;
        let z = m.get("z").and_then(Json::as_i64).ok_or("missing z")? as i32;
        return Ok(Pos::new(x, y, z));
    }
    Err("invalid pos json".into())
}

pub fn vec3_to_json(v: [f64; 3]) -> Json {
    Json::Arr(vec![Json::Num(v[0]), Json::Num(v[1]), Json::Num(v[2])])
}

pub fn vec3_from_json(j: &Json) -> Result<[f64; 3], String> {
    let arr = j.as_arr().ok_or("vec3 must be array")?;
    if arr.len() != 3 {
        return Err("vec3 must have 3 elements".into());
    }
    Ok([
        arr[0].as_f64().unwrap_or(0.0),
        arr[1].as_f64().unwrap_or(0.0),
        arr[2].as_f64().unwrap_or(0.0),
    ])
}

pub fn block_to_json(b: &Block) -> Json {
    let mut o = Json::obj();
    o.insert("type", Json::Str(b.kind_name()));
    match b {
        Block::Target { power } if *power != 0 => {
            o.insert("power", Json::Num(*power as f64));
        }
        Block::Dust { power, dot } => {
            if *power != 0 {
                o.insert("power", Json::Num(*power as f64));
            }
            if *dot {
                o.insert("dot", Json::Bool(true));
            }
        }
        Block::Torch { attached, lit } => {
            o.insert("attached", Json::Str(attached.as_str().into()));
            o.insert("lit", Json::Bool(*lit));
        }
        Block::Repeater {
            facing,
            delay,
            powered,
            locked,
        } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("delay", Json::Num(*delay as f64));
            if *powered {
                o.insert("powered", Json::Bool(true));
            }
            if *locked {
                o.insert("locked", Json::Bool(true));
            }
        }
        Block::Comparator {
            facing,
            mode,
            output,
        } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("mode", Json::Str(mode.as_str().into()));
            if *output != 0 {
                o.insert("output", Json::Num(*output as f64));
            }
        }
        Block::Observer { facing, powered } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            if *powered {
                o.insert("powered", Json::Bool(true));
            }
        }
        Block::Piston {
            facing, extended, ..
        } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            if *extended {
                o.insert("extended", Json::Bool(true));
            }
        }
        Block::PistonHead { facing, sticky } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("sticky", Json::Bool(*sticky));
        }
        Block::MovingPiston {
            moved,
            facing,
            extending,
            progress,
        } => {
            o.insert("moved", block_to_json(&moved.clone().into_block()));
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("extending", Json::Bool(*extending));
            o.insert("progress", Json::Num(*progress as f64));
        }
        Block::Lamp { lit } => {
            o.insert("lit", Json::Bool(*lit));
        }
        Block::CopperBulb { lit, powered } => {
            o.insert("lit", Json::Bool(*lit));
            if *powered {
                o.insert("powered", Json::Bool(true));
            }
        }
        Block::Lever { attached, powered } => {
            o.insert("attached", Json::Str(attached.as_str().into()));
            o.insert("powered", Json::Bool(*powered));
        }
        Block::Button {
            attached,
            wood,
            powered,
        } => {
            o.insert("attached", Json::Str(attached.as_str().into()));
            if *wood {
                o.insert("wood", Json::Bool(true));
            }
            if *powered {
                o.insert("powered", Json::Bool(true));
            }
        }
        Block::Container {
            kind,
            signal,
            items,
        } => {
            o.insert("kind", Json::Str(kind.as_str().into()));
            o.insert("signal", Json::Num(*signal as f64));
            if *items != 0 {
                o.insert("items", Json::Num(*items as f64));
            }
        }
        Block::Hopper {
            facing,
            items,
            cooldown,
            locked,
        } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("items", Json::Num(*items as f64));
            if *cooldown != 0 {
                o.insert("cooldown", Json::Num(*cooldown as f64));
            }
            if *locked {
                o.insert("locked", Json::Bool(true));
            }
        }
        Block::Dropper {
            facing,
            items,
            triggered,
        } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("items", Json::Num(*items as f64));
            if *triggered {
                o.insert("triggered", Json::Bool(true));
            }
        }
        Block::Dispenser {
            facing,
            payload,
            items,
            triggered,
        } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("payload", Json::Str(payload.as_str().into()));
            o.insert("items", Json::Num(*items as f64));
            if *triggered {
                o.insert("triggered", Json::Bool(true));
            }
        }
        Block::NoteBlock { powered, note } => {
            if *powered {
                o.insert("powered", Json::Bool(true));
            }
            if *note != 0 {
                o.insert("note", Json::Num(*note as f64));
            }
        }
        Block::Rail {
            kind,
            axis,
            powered,
        } => {
            o.insert("kind", Json::Str(kind.as_str().into()));
            o.insert("axis", Json::Str(axis.as_str().into()));
            if *powered {
                o.insert("powered", Json::Bool(true));
            }
        }
        Block::Trapdoor { open } => {
            o.insert("open", Json::Bool(*open));
        }
        Block::Door { iron, open } => {
            o.insert("iron", Json::Bool(*iron));
            o.insert("open", Json::Bool(*open));
        }
        Block::FenceGate { open } => {
            o.insert("open", Json::Bool(*open));
        }
        Block::Fluid { level, .. } => {
            o.insert("level", Json::Num(*level as f64));
        }
        Block::BubbleColumn { upward } => {
            o.insert("upward", Json::Bool(*upward));
        }
        Block::PressurePlate { power, .. } => {
            if *power != 0 {
                o.insert("power", Json::Num(*power as f64));
            }
        }
        Block::Tripwire { triggered } => {
            if *triggered {
                o.insert("triggered", Json::Bool(true));
            }
        }
        Block::SculkSensor {
            calibrated,
            facing,
            power,
            frequency,
            cooldown,
        } => {
            if *calibrated {
                o.insert("calibrated", Json::Bool(true));
                o.insert("facing", Json::Str(facing.as_str().into()));
            }
            if *power != 0 {
                o.insert("power", Json::Num(*power as f64));
            }
            if *frequency != 0 {
                o.insert("frequency", Json::Num(*frequency as f64));
            }
            if *cooldown != 0 {
                o.insert("cooldown", Json::Num(*cooldown as f64));
            }
        }
        Block::DaylightDetector { inverted, power } => {
            if *inverted {
                o.insert("inverted", Json::Bool(true));
            }
            if *power != 0 {
                o.insert("power", Json::Num(*power as f64));
            }
        }
        Block::Leaves {
            distance,
            persistent,
            waterlogged,
            ..
        } => {
            let mut pm = Json::obj();
            pm.insert("distance", Json::Str(distance.to_string()));
            pm.insert("persistent", Json::Str(if *persistent { "true" } else { "false" }.into()));
            if *waterlogged {
                pm.insert("waterlogged", Json::Str("true".into()));
            }
            o.insert("props", pm);
        }
        Block::Custom { props, .. } => {
            if !props.is_empty() {
                let mut pm = Json::obj();
                for (k, v) in props {
                    pm.insert(k.clone(), Json::Str(v.clone()));
                }
                o.insert("props", pm);
            }
        }
        _ => {}
    }
    o
}

pub fn block_from_json(j: &Json) -> Result<Block, String> {
    if let Some(s) = j.as_str() {
        let mut o = Json::obj();
        o.insert("type", Json::Str(s.to_string()));
        return block_from_json(&o);
    }
    let raw_kind = j
        .get("type")
        .and_then(Json::as_str)
        .ok_or("block missing 'type'")?;
    let low = raw_kind.to_ascii_lowercase();
    let kind = low.strip_prefix("minecraft:").unwrap_or(&low);

    let get_dir = |key: &str, default: Dir| -> Result<Dir, String> {
        match j.get(key).and_then(Json::as_str) {
            Some(s) => Dir::from_str(s).ok_or_else(|| format!("invalid dir '{}'", s)),
            None => Ok(default),
        }
    };
    let get_bool = |key: &str, default: bool| -> bool {
        j.get(key).and_then(Json::as_bool).unwrap_or(default)
    };
    let get_u8 = |key: &str, default: u8| -> u8 {
        j.get(key).and_then(Json::as_u64).map(|v| v as u8).unwrap_or(default)
    };
    let get_u16 = |key: &str, default: u16| -> u16 {
        j.get(key).and_then(Json::as_u64).map(|v| v as u16).unwrap_or(default)
    };

    // Check explicit legacy "solid" with optional color
    if kind == "solid" {
        if let Some(m) = j.get("material").and_then(Json::as_str).and_then(Material::from_str) {
            return Ok(Block::Solid { material: m });
        }
        let col = get_u8("color", 0);
        return Ok(Block::Solid {
            material: if col == 0 {
                Material::SmoothStone
            } else {
                Material::Wool((col - 1) % 16)
            },
        });
    }

    // Real Minecraft gravity blocks (preserve pointed_dripstone vertical_direction/thickness props!)
    if kind == "pointed_dripstone" {
        let mut props = BTreeMap::new();
        if let Some(pm) = j.get("props").and_then(Json::as_obj) {
            for (k, v) in pm {
                if let Some(s) = v.as_str() {
                    props.insert(k.clone(), s.to_string());
                }
            }
        }
        if let Some(vd) = j.get("vertical_direction").and_then(Json::as_str) {
            props.entry("vertical_direction".into()).or_insert_with(|| vd.to_string());
        }
        if let Some(th) = j.get("thickness").and_then(Json::as_str) {
            props.entry("thickness".into()).or_insert_with(|| th.to_string());
        }
        props.entry("vertical_direction".into()).or_insert_with(|| "up".into());
        props.entry("thickness".into()).or_insert_with(|| "tip".into());
        return Ok(Block::custom("pointed_dripstone", props));
    }
    if let Some(gk) = GravityKind::from_str(kind) {
        return Ok(Block::Falling { kind: gk });
    }
    // Real Minecraft fluids
    if let Some(fk) = FluidKind::from_str(kind) {
        return Ok(Block::Fluid {
            kind: fk,
            level: get_u8("level", 0).min(8),
        });
    }
    // Pressure plates
    if let Some(pk) = PlateKind::from_str(kind) {
        return Ok(Block::PressurePlate {
            kind: pk,
            power: get_u8("power", 0).min(15),
        });
    }
    // Real Minecraft structural/material blocks (stone, cobble, planks, wool, concrete, bedrock, blue_ice, soul_sand, magma_block, etc.)
    if let Some(mat) = Material::from_str(kind) {
        return Ok(Block::Solid { material: mat });
    }

    match kind {
        "air" => Ok(Block::Air),
        "glass" => Ok(Block::Glass),
        "top_slab" | "slab" => Ok(Block::TopSlab),
        "smooth_stone_slab" => {
            let slab_type = j
                .get("props")
                .and_then(|p| p.get("type"))
                .and_then(Json::as_str)
                .or_else(|| j.get("half").and_then(Json::as_str));
            match slab_type {
                Some("bottom") | Some("double") => {
                    let mut props = BTreeMap::new();
                    if let Some(pm) = j.get("props").and_then(Json::as_obj) {
                        for (k, v) in pm {
                            if let Some(s) = v.as_str() {
                                props.insert(k.clone(), s.to_string());
                            }
                        }
                    }
                    props.insert("type".into(), slab_type.unwrap().to_string());
                    Ok(Block::custom("smooth_stone_slab", props))
                }
                _ => Ok(Block::TopSlab),
            }
        }
        "glowstone" => Ok(Block::Glowstone),
        "target" => Ok(Block::Target {
            power: get_u8("power", 0),
        }),
        "redstone_block" => Ok(Block::RedstoneBlock),
        "obsidian" => Ok(Block::Obsidian),
        "glazed_terracotta" | "cyan_glazed_terracotta" => Ok(Block::GlazedTerracotta),
        "slime" | "slime_block" => Ok(Block::Slime),
        "honey" | "honey_block" => Ok(Block::Honey),
        "dust" | "wire" | "redstone_wire" => Ok(Block::Dust {
            power: get_u8("power", 0).min(15),
            dot: get_bool("dot", false),
        }),
        "torch" | "redstone_torch" | "redstone_wall_torch" => Ok(Block::Torch {
            attached: get_dir("attached", Dir::Down)?,
            lit: get_bool("lit", true),
        }),
        "repeater" => Ok(Block::Repeater {
            facing: get_dir("facing", Dir::East)?,
            delay: get_u8("delay", 1).clamp(1, 4),
            powered: get_bool("powered", false),
            locked: get_bool("locked", false),
        }),
        "comparator" => {
            let mode = match j.get("mode").and_then(Json::as_str) {
                Some(m) => ComparatorMode::from_str(m).ok_or("invalid comparator mode")?,
                None => ComparatorMode::Compare,
            };
            Ok(Block::Comparator {
                facing: get_dir("facing", Dir::East)?,
                mode,
                output: get_u8("output", 0).min(15),
            })
        }
        "observer" => Ok(Block::Observer {
            facing: get_dir("facing", Dir::West)?,
            powered: get_bool("powered", false),
        }),
        "piston" => Ok(Block::Piston {
            facing: get_dir("facing", Dir::East)?,
            sticky: get_bool("sticky", false),
            extended: get_bool("extended", false),
        }),
        "sticky_piston" => Ok(Block::Piston {
            facing: get_dir("facing", Dir::East)?,
            sticky: true,
            extended: get_bool("extended", false),
        }),
        "piston_head" => Ok(Block::PistonHead {
            facing: get_dir("facing", Dir::East)?,
            sticky: get_bool("sticky", false),
        }),
        "moving_piston" => {
            let moved = j
                .get("moved")
                .map(block_from_json)
                .transpose()?
                .unwrap_or(Block::solid());
            Ok(Block::MovingPiston {
                moved: MovedBlock::from_block(moved),
                facing: get_dir("facing", Dir::East)?,
                extending: get_bool("extending", true),
                progress: get_u8("progress", 0),
            })
        }
        "lamp" | "redstone_lamp" => Ok(Block::Lamp {
            lit: get_bool("lit", false),
        }),
        "copper_bulb" => Ok(Block::CopperBulb {
            lit: get_bool("lit", false),
            powered: get_bool("powered", false),
        }),
        // Oxidised and waxed bulbs work the same but glow less, and wax stops them from ageing.
        "exposed_copper_bulb" | "weathered_copper_bulb" | "oxidized_copper_bulb" | "waxed_copper_bulb"
        | "waxed_exposed_copper_bulb" | "waxed_weathered_copper_bulb" | "waxed_oxidized_copper_bulb" => {
            let on = |key: &str| {
                let nested = j.get("props").and_then(|p| p.get(key));
                let set = nested.is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"));
                (key.to_string(), (set || get_bool(key, false)).to_string())
            };
            Ok(Block::custom(kind, BTreeMap::from([on("lit"), on("powered")])))
        }
        "lever" => Ok(Block::Lever {
            attached: get_dir("attached", Dir::Down)?,
            powered: get_bool("powered", false),
        }),
        "button" | "stone_button" | "oak_button" => Ok(Block::Button {
            attached: get_dir("attached", Dir::Down)?,
            wood: get_bool("wood", kind == "oak_button"),
            powered: get_bool("powered", false),
        }),
        // Which way a crafter looks, as in its block state.
        "crafter" if j.get("orientation").or(j.get("facing")).is_some() => {
            let props = ["orientation", "facing", "crafting", "triggered"].into_iter().filter_map(|k| {
                let value = j.get(k)?;
                let text = value.as_str().map(str::to_string).or_else(|| value.as_bool().map(|b| b.to_string()))?;
                Some((k.to_string(), text))
            });
            Ok(Block::custom("crafter", props.collect()))
        }
        "container" | "barrel" | "chest" | "copper_chest" | "furnace" | "lectern" | "composter" | "cauldron" | "crafter" | "shulker_box" | "shelf"
        if true => {
            let ck = match j.get("kind").and_then(Json::as_str) {
                Some(k) => ContainerKind::from_str(k).ok_or("invalid container kind")?,
                None => ContainerKind::from_str(kind).unwrap_or(ContainerKind::Barrel),
            };
            Ok(Block::Container {
                kind: ck,
                signal: get_u8("signal", 0).min(ck.max_signal()),
                items: get_u16("items", 0),
            })
        }
        k if k.ends_with("_shelf") || k.ends_with("_copper_chest") || k.ends_with("_shulker_box") => {
            let ck = ContainerKind::from_str(k).unwrap_or(ContainerKind::Barrel);
            Ok(Block::Container {
                kind: ck,
                signal: get_u8("signal", 0).min(ck.max_signal()),
                items: get_u16("items", 0),
            })
        }
        "hopper" => Ok(Block::Hopper {
            facing: get_dir("facing", Dir::Down)?,
            items: get_u16("items", 0),
            cooldown: get_u8("cooldown", 0),
            locked: get_bool("locked", false),
        }),
        "dropper" => Ok(Block::Dropper {
            facing: get_dir("facing", Dir::East)?,
            items: get_u16("items", 0),
            triggered: get_bool("triggered", false),
        }),
        "dispenser" => {
            let payload = j
                .get("payload")
                .and_then(Json::as_str)
                .and_then(DispenserPayload::from_str)
                .unwrap_or(DispenserPayload::Items);
            Ok(Block::Dispenser {
                facing: get_dir("facing", Dir::East)?,
                payload,
                items: get_u16("items", 16),
                triggered: get_bool("triggered", false),
            })
        }
        "note_block" => Ok(Block::NoteBlock {
            powered: get_bool("powered", false),
            note: get_u8("note", 0).min(24),
        }),
        "rail" | "normal_rail" | "powered_rail" | "activator_rail" | "detector_rail" => {
            let rk = match j.get("kind").and_then(Json::as_str) {
                Some(k) => RailKind::from_str(k).ok_or("invalid rail kind")?,
                None => match kind {
                    "normal_rail" => RailKind::Normal,
                    "activator_rail" => RailKind::Activator,
                    "detector_rail" => RailKind::Detector,
                    _ => RailKind::Powered,
                },
            };
            let axis = match j.get("axis").or_else(|| j.get("shape")).and_then(Json::as_str) {
                Some(a) => RailAxis::from_str(a).ok_or("invalid rail axis")?,
                None => RailAxis::EastWest,
            };
            Ok(Block::Rail {
                kind: rk,
                axis,
                powered: get_bool("powered", false),
            })
        }
        "trapdoor" | "oak_trapdoor" => Ok(Block::Trapdoor {
            open: get_bool("open", false),
        }),
        "iron_trapdoor" => {
            let mut props = BTreeMap::new();
            if let Some(Json::Obj(pm)) = j.get("props") {
                for (k, v) in pm {
                    if let Some(s) = v.as_str() {
                        props.insert(k.clone(), s.to_string());
                    }
                }
            }
            props.entry("open".into()).or_insert_with(|| if get_bool("open", false) { "true".into() } else { "false".into() });
            Ok(Block::custom("iron_trapdoor", props))
        }
        "door" | "iron_door" | "oak_door" => Ok(Block::Door {
            iron: get_bool("iron", kind != "oak_door"),
            open: get_bool("open", false),
        }),
        "fence_gate" | "oak_fence_gate" => Ok(Block::FenceGate {
            open: get_bool("open", false),
        }),
        "bubble_column" => Ok(Block::BubbleColumn {
            upward: get_bool("upward", true),
        }),
        "tnt" => Ok(Block::Tnt),
        "pressure_plate" => {
            let pk = j
                .get("kind")
                .and_then(Json::as_str)
                .and_then(PlateKind::from_str)
                .unwrap_or(PlateKind::Wood);
            Ok(Block::PressurePlate {
                kind: pk,
                power: get_u8("power", 0).min(15),
            })
        }
        "tripwire" | "string" => Ok(Block::Tripwire {
            triggered: get_bool("triggered", false),
        }),
        "sculk_sensor" | "calibrated_sculk_sensor" => Ok(Block::SculkSensor {
            calibrated: get_bool("calibrated", kind == "calibrated_sculk_sensor"),
            facing: get_dir("facing", Dir::North)?,
            power: get_u8("power", 0).min(15),
            frequency: get_u8("frequency", 0).min(15),
            cooldown: get_u8("cooldown", 0),
        }),
        "daylight_detector" => Ok(Block::DaylightDetector {
            inverted: get_bool("inverted", false),
            power: get_u8("power", 0).min(15),
        }),
        "mc_block" => {
            let raw_id = j
                .get("id")
                .and_then(Json::as_str)
                .ok_or("mc_block missing 'id'")?;
            let mut props = BTreeMap::new();
            if let Some(pm) = j.get("props").and_then(Json::as_obj) {
                for (k, v) in pm {
                    if let Some(s) = v.as_str() {
                        props.insert(k.clone(), s.to_string());
                    } else if let Some(b) = v.as_bool() {
                        props.insert(k.clone(), b.to_string());
                    } else if let Some(n) = v.as_i64() {
                        props.insert(k.clone(), n.to_string());
                    }
                }
            }
            Ok(Block::custom(raw_id, props))
        }
        other => {
            // Accept ANY real Minecraft block identifier (all 1,097+ Minecraft 1.21.4 blocks!)
            if !other.is_empty()
                && other
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                let mut props = BTreeMap::new();
                if let Some(pm) = j.get("props").and_then(Json::as_obj) {
                    for (k, v) in pm {
                        if let Some(s) = v.as_str() {
                            props.insert(k.clone(), s.to_string());
                        } else if let Some(b) = v.as_bool() {
                            props.insert(k.clone(), b.to_string());
                        } else if let Some(n) = v.as_i64() {
                            props.insert(k.clone(), n.to_string());
                        }
                    }
                }
                if let Some(f) = j.get("facing").and_then(Json::as_str) {
                    props.entry("facing".to_string()).or_insert_with(|| f.to_string());
                }
                if let Some(h) = j.get("half").and_then(Json::as_str) {
                    props.entry("half".to_string()).or_insert_with(|| h.to_string());
                }
                if let Some(ax) = j.get("axis").and_then(Json::as_str) {
                    props.entry("axis".to_string()).or_insert_with(|| ax.to_string());
                }
                Ok(Block::custom(other, props))
            } else {
                Err(format!("unknown block type '{}'", other))
            }
        }
    }
}

pub fn entity_to_json(e: &Entity) -> Json {
    entity_to_json_with_meta(e, None)
}

pub fn entity_to_json_with_meta(e: &Entity, meta: Option<&EntityMeta>) -> Json {
    let mut o = Json::obj();
    o.insert("id", Json::Num(e.id as f64));
    o.insert("type", Json::Str(e.kind_name().into()));
    o.insert("pos", vec3_to_json(e.pos));
    o.insert("vel", vec3_to_json(e.vel));
    o.insert("age", Json::Num(e.age as f64));
    o.insert("on_ground", Json::Bool(e.on_ground));
    o.insert("alive", Json::Bool(e.alive));
    match &e.kind {
        EntityKind::FallingBlock { kind } => {
            o.insert("block", Json::Str(kind.as_str()));
        }
        EntityKind::PrimedTnt { fuse } => {
            o.insert("fuse", Json::Num(*fuse as f64));
        }
        EntityKind::Item { name, count } => {
            o.insert("item", Json::Str(name.clone()));
            o.insert("count", Json::Num(*count as f64));
        }
        EntityKind::Arrow { stuck } => {
            o.insert("stuck", Json::Bool(*stuck));
        }
        EntityKind::Projectile { kind, stuck } => {
            o.insert("projectile", Json::Str(kind.as_str().into()));
            o.insert("stuck", Json::Bool(*stuck));
        }
        EntityKind::Minecart {
            axis,
            variant,
            inventory,
            fuse,
        } => {
            o.insert("axis", Json::Str(axis.as_str().into()));
            o.insert("variant", Json::Str(variant.variant_str().into()));
            if let Some(inv) = inventory {
                o.insert("inventory", inventory_to_json(inv));
            }
            if let Some(f) = fuse {
                o.insert("fuse", Json::Num(*f as f64));
            }
        }
        EntityKind::Mob {
            mob_type,
            health,
            max_health,
            sheared,
            baby,
            ai_timer,
            fall_distance,
            hurt_cooldown,
            on_fire,
        } => {
            o.insert("mob", Json::Str(mob_type.as_str().into()));
            o.insert("health", Json::Num(*health as f64));
            o.insert("max_health", Json::Num(*max_health as f64));
            if *mob_type == MobKind::IronGolem {
                o.insert("crackiness", Json::Str(MobKind::iron_golem_crackiness(*health, *max_health).into()));
            }
            o.insert("sheared", Json::Bool(*sheared));
            o.insert("baby", Json::Bool(*baby));
            o.insert("ai_timer", Json::Num(*ai_timer as f64));
            o.insert("fall_distance", Json::Num(*fall_distance as f64));
            o.insert("hurt_cooldown", Json::Num(*hurt_cooldown as f64));
            o.insert("on_fire", Json::Num(*on_fire as f64));
        }
        EntityKind::Boat { wood, inventory } => {
            o.insert("wood", Json::Str(wood.clone()));
            if let Some(inv) = inventory {
                o.insert("inventory", inventory_to_json(inv));
            }
        }
        EntityKind::ItemFrame {
            facing,
            has_item,
            rotation,
            glow,
        } => {
            o.insert("facing", Json::Str(facing.as_str().into()));
            o.insert("has_item", Json::Bool(*has_item));
            o.insert("rotation", Json::Num(*rotation as f64));
            o.insert("glow", Json::Bool(*glow));
        }
        EntityKind::ArmorStand => {}
        EntityKind::XpOrb { value } => {
            o.insert("value", Json::Num(*value as f64));
        }
        EntityKind::EndCrystal { show_bottom, beam_target } => {
            o.insert("show_bottom", Json::Bool(*show_bottom));
            if let Some(bt) = beam_target {
                o.insert("beam_target", pos_to_json(*bt));
            }
        }
        EntityKind::AreaEffectCloud {
            effect,
            radius,
            radius_per_tick,
            radius_on_use,
            duration,
            wait_time,
            reapplication_delay,
            is_dragon_breath,
        } => {
            o.insert("effect", Json::Str(effect.clone()));
            o.insert("potion", Json::Str(effect.clone()));
            o.insert("radius", Json::Num(*radius as f64));
            o.insert("radius_per_tick", Json::Num(*radius_per_tick as f64));
            o.insert("radius_on_use", Json::Num(*radius_on_use as f64));
            o.insert("duration", Json::Num(*duration as f64));
            o.insert("wait_time", Json::Num(*wait_time as f64));
            o.insert("reapplication_delay", Json::Num(*reapplication_delay as f64));
            if *is_dragon_breath {
                o.insert("is_dragon_breath", Json::Bool(true));
            }
        }
        EntityKind::EvokerFangs { warmup, life, owner_id } => {
            o.insert("warmup", Json::Num(*warmup as f64));
            o.insert("life", Json::Num(*life as f64));
            o.insert("owner_id", Json::Num(*owner_id as f64));
        }
    }
    if let Some(m) = meta {
        if let Some(ref hi) = m.allay_held_item {
            o.insert("held_item", Json::Str(hi.clone()));
            o.insert("allay_held_item", Json::Str(hi.clone()));
        }
        if let Some((ref ci, cnt)) = m.allay_carrying {
            let mut co = Json::obj();
            co.insert("item", Json::Str(ci.clone()));
            co.insert("count", Json::Num(cnt as f64));
            o.insert("allay_carrying", co);
        }
        if let Some(np) = m.allay_note_pos {
            o.insert("allay_note_pos", pos_to_json(np));
        }
        if m.allay_note_timer > 0 {
            o.insert("allay_note_timer", Json::Num(m.allay_note_timer as f64));
        }
        if m.allay_throw_cooldown > 0 {
            o.insert("allay_throw_cooldown", Json::Num(m.allay_throw_cooldown as f64));
        }
        if m.charged {
            o.insert("charged", Json::Bool(true));
        }
        if m.mooshroom_brown {
            o.insert("mooshroom_brown", Json::Bool(true));
        }
        if m.armor > 0.0 {
            o.insert("armor", Json::Num(m.armor as f64));
        }
        if m.armor_toughness > 0.0 {
            o.insert("armor_toughness", Json::Num(m.armor_toughness as f64));
        }
        if m.infested_ticks > 0 {
            o.insert("infested_ticks", Json::Num(m.infested_ticks as f64));
        }
        if m.oozing_ticks > 0 {
            o.insert("oozing_ticks", Json::Num(m.oozing_ticks as f64));
        }
        if m.weaving_ticks > 0 {
            o.insert("weaving_ticks", Json::Num(m.weaving_ticks as f64));
        }
        if m.wind_charged_ticks > 0 {
            o.insert("wind_charged_ticks", Json::Num(m.wind_charged_ticks as f64));
        }
        if m.copper_oxidation > 0 {
            o.insert("copper_oxidation", Json::Num(m.copper_oxidation as f64));
            let ox_str = match m.copper_oxidation {
                1 => "exposed",
                2 => "weathered",
                _ => "oxidized",
            };
            o.insert("oxidation", Json::Str(ox_str.into()));
        }
        if m.copper_waxed {
            o.insert("copper_waxed", Json::Bool(true));
        }
        if let Some(p1) = m.passenger {
            o.insert("passenger", Json::Num(p1 as f64));
        }
        if let Some(p2) = m.passenger2 {
            o.insert("passenger2", Json::Num(p2 as f64));
        }
        if m.furnace_fuel > 0 {
            o.insert("furnace_fuel", Json::Num(m.furnace_fuel as f64));
        }
        if let Some(hp) = m.creaking_heart_pos {
            o.insert("creaking_heart_pos", pos_to_json(hp));
        }
        if m.wither_invuln_ticks > 0 {
            o.insert("wither_invuln_ticks", Json::Num(m.wither_invuln_ticks as f64));
        }
        if m.wither_skull_charged {
            o.insert("wither_skull_charged", Json::Bool(true));
        }
        if m.weakness_ticks > 0 {
            o.insert("weakness_ticks", Json::Num(m.weakness_ticks as f64));
        }
        if m.cure_ticks > 0 {
            o.insert("cure_ticks", Json::Num(m.cure_ticks as f64));
        }
        if m.cured_count > 0 {
            o.insert("cured_count", Json::Num(m.cured_count as f64));
        }
        if let Some(ref prof) = m.villager_profession {
            o.insert("villager_profession", Json::Str(prof.clone()));
        }
        if m.warden_anger > 0 {
            o.insert("warden_anger", Json::Num(m.warden_anger as f64));
        }
        if m.glowing_ticks > 0 {
            o.insert("glowing_ticks", Json::Num(m.glowing_ticks as f64));
        }
        if m.firework_lifetime > 0 {
            o.insert("firework_lifetime", Json::Num(m.firework_lifetime as f64));
        }
        if let Some(he) = m.hooked_entity {
            o.insert("hooked_entity", Json::Num(he as f64));
        }
        if let Some(ref helm) = m.helmet {
            o.insert("helmet", Json::Str(helm.clone()));
            if m.helmet_durability > 0 && m.helmet_durability < u16::MAX {
                o.insert("helmet_durability", Json::Num(m.helmet_durability as f64));
            }
        }
        if m.drown_converting {
            o.insert("drown_converting", Json::Bool(true));
        }
        if m.is_immune_to_zombification {
            o.insert("is_immune_to_zombification", Json::Bool(true));
        }
        if m.baby_grow_ticks > 0 {
            o.insert("baby_grow_ticks", Json::Num(m.baby_grow_ticks as f64));
        }
        if let Some(ref pe) = m.potion_effect {
            o.insert("potion", Json::Str(pe.clone()));
            o.insert("potion_effect", Json::Str(pe.clone()));
        }
        if m.guardian_beam_ticks > 0 {
            o.insert("guardian_beam_ticks", Json::Num(m.guardian_beam_ticks as f64));
        }
        if let Some(gtgt) = m.guardian_target {
            o.insert("guardian_target", Json::Num(gtgt as f64));
        }
        if let Some(wp) = m.workstation_pos {
            o.insert("workstation_pos", pos_to_json(wp));
        }
        if m.restocks_today > 0 {
            o.insert("restocks_today", Json::Num(m.restocks_today as f64));
        }
        if m.trade_uses > 0 {
            o.insert("trade_uses", Json::Num(m.trade_uses as f64));
        }
        if m.total_trades > 0 {
            o.insert("total_trades", Json::Num(m.total_trades as f64));
        }
        if let Some(ref b) = m.boots {
            o.insert("boots", Json::Str(b.clone()));
        }
        if m.leather_armor_pieces > 0 {
            o.insert("leather_armor_pieces", Json::Num(m.leather_armor_pieces as f64));
        }
        if m.arrow_on_fire {
            o.insert("arrow_on_fire", Json::Bool(true));
        }
        if let Some(sk) = m.arrow_shooter_kind {
            o.insert("arrow_shooter_kind", Json::Str(sk.as_str().into()));
        }
        if let Some(ref ae) = m.arrow_effect {
            o.insert("arrow_effect", Json::Str(ae.clone()));
        }
        if let Some(ak) = m.last_attacker_kind {
            o.insert("last_attacker_kind", Json::Str(ak.as_str().into()));
        }
        if m.slowness_ticks > 0 {
            o.insert("slowness_ticks", Json::Num(m.slowness_ticks as f64));
        }
        if m.poison_ticks > 0 {
            o.insert("poison_ticks", Json::Num(m.poison_ticks as f64));
        }
        if m.frost_walker_level > 0 {
            o.insert("frost_walker_level", Json::Num(m.frost_walker_level as f64));
        }
        if m.silverfish_call_ticks > 0 {
            o.insert("silverfish_call_ticks", Json::Num(m.silverfish_call_ticks as f64));
        }
        if m.gold_armor_pieces > 0 {
            o.insert("gold_armor_pieces", Json::Num(m.gold_armor_pieces as f64));
        }
        if m.piglin_angry_ticks > 0 {
            o.insert("piglin_angry_ticks", Json::Num(m.piglin_angry_ticks as f64));
        }
        if m.armadillo_rolled {
            o.insert("armadillo_rolled", Json::Bool(true));
        }
        if m.armadillo_unroll_timer > 0 {
            o.insert("armadillo_unroll_timer", Json::Num(m.armadillo_unroll_timer as f64));
        }
        if m.scute_shed_timer > 0 {
            o.insert("scute_shed_timer", Json::Num(m.scute_shed_timer as f64));
        }
        if m.fireball_reflected {
            o.insert("fireball_reflected", Json::Bool(true));
        }
        if let Some(fs) = m.fireball_source_id {
            o.insert("fireball_source_id", Json::Num(fs as f64));
        }
        if m.air_lost > 0 {
            o.insert("air_lost", Json::Num(m.air_lost as f64));
        }
        if m.water_breathing_ticks > 0 {
            o.insert("water_breathing_ticks", Json::Num(m.water_breathing_ticks as f64));
        }
        if m.fire_resistance_ticks > 0 {
            o.insert("fire_resistance_ticks", Json::Num(m.fire_resistance_ticks as f64));
        }
        if m.swiftness_ticks > 0 {
            o.insert("swiftness_ticks", Json::Num(m.swiftness_ticks as f64));
        }
        if m.levitation_ticks > 0 {
            o.insert("levitation_ticks", Json::Num(m.levitation_ticks as f64));
        }
        if m.dolphins_grace_ticks > 0 {
            o.insert("dolphins_grace_ticks", Json::Num(m.dolphins_grace_ticks as f64));
        }
        if m.witch_drink_ticks > 0 {
            o.insert("witch_drink_ticks", Json::Num(m.witch_drink_ticks as f64));
        }
        if let Some(ref wp) = m.witch_drinking_potion {
            o.insert("witch_drinking_potion", Json::Str(wp.clone()));
        }
        if m.blaze_attack_step > 0 {
            o.insert("blaze_attack_step", Json::Num(m.blaze_attack_step as f64));
        }
        if m.blaze_charge_ticks > 0 {
            o.insert("blaze_charge_ticks", Json::Num(m.blaze_charge_ticks as f64));
        }
        if m.zombified_piglin_anger > 0 {
            o.insert("zombified_piglin_anger", Json::Num(m.zombified_piglin_anger as f64));
        }
        if m.last_hurt_by_player_ticks > 0 {
            o.insert("last_hurt_by_player_ticks", Json::Num(m.last_hurt_by_player_ticks as f64));
        }
        if m.shulker_peek > 0 {
            o.insert("shulker_peek", Json::Num(m.shulker_peek as f64));
        }
        if let Some(st) = m.shulker_bullet_target {
            o.insert("shulker_bullet_target", Json::Num(st as f64));
        }
        if m.dolphin_dry_ticks > 0 {
            o.insert("dolphin_dry_ticks", Json::Num(m.dolphin_dry_ticks as f64));
        }
        if m.strider_shivering {
            o.insert("strider_shivering", Json::Bool(true));
        }
        if m.sniffer_dig_ticks > 0 {
            o.insert("sniffer_dig_ticks", Json::Num(m.sniffer_dig_ticks as f64));
        }
        if m.sniffer_cooldown > 0 {
            o.insert("sniffer_cooldown", Json::Num(m.sniffer_cooldown as f64));
        }
        if let Some(ref hb) = m.enderman_held_block {
            o.insert("enderman_held_block", Json::Str(hb.clone()));
        }
        if m.underwater_tnt {
            o.insert("underwater_tnt", Json::Bool(true));
        }
        if m.creeper_swell > 0 {
            o.insert("creeper_swell", Json::Num(m.creeper_swell as f64));
        }
        if m.creeper_ignited {
            o.insert("creeper_ignited", Json::Bool(true));
        }
        if let Some(vl) = m.vex_life_ticks {
            o.insert("vex_life_ticks", Json::Num(vl as f64));
        }
        if let Some(ref oh) = m.offhand_item {
            o.insert("offhand_item", Json::Str(oh.clone()));
        }
        if m.regeneration_ticks > 0 {
            o.insert("regeneration_ticks", Json::Num(m.regeneration_ticks as f64));
            o.insert("regeneration_amp", Json::Num(m.regeneration_amp as f64));
        }
        if m.absorption_hp > 0.0 {
            o.insert("absorption_hp", Json::Num(m.absorption_hp as f64));
        }
        if m.absorption_ticks > 0 {
            o.insert("absorption_ticks", Json::Num(m.absorption_ticks as f64));
        }
        if m.strength_ticks > 0 {
            o.insert("strength_ticks", Json::Num(m.strength_ticks as f64));
            o.insert("strength_amp", Json::Num(m.strength_amp as f64));
        }
        if m.resistance_ticks > 0 {
            o.insert("resistance_ticks", Json::Num(m.resistance_ticks as f64));
            o.insert("resistance_amp", Json::Num(m.resistance_amp as f64));
        }
        if m.bee_crops_grown > 0 {
            o.insert("bee_crops_grown", Json::Num(m.bee_crops_grown as f64));
        }
        if m.bee_angry_ticks > 0 {
            o.insert("bee_angry_ticks", Json::Num(m.bee_angry_ticks as f64));
        }
        if m.bee_has_stung {
            o.insert("bee_has_stung", Json::Bool(true));
        }
        if m.bee_death_timer > 0 {
            o.insert("bee_death_timer", Json::Num(m.bee_death_timer as f64));
        }
        if m.ravager_stun_ticks > 0 {
            o.insert("ravager_stun_ticks", Json::Num(m.ravager_stun_ticks as f64));
        }
        if m.ravager_roar_ticks > 0 {
            o.insert("ravager_roar_ticks", Json::Num(m.ravager_roar_ticks as f64));
        }
        if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Goat, .. }) {
            o.insert("goat_left_horn", Json::Bool(!m.goat_left_horn_lost));
            o.insert("goat_right_horn", Json::Bool(!m.goat_right_horn_lost));
            if m.goat_screaming {
                o.insert("goat_screaming", Json::Bool(true));
            }
            if let Some(rt) = m.goat_ram_target {
                o.insert("goat_ram_target", Json::Arr(vec![Json::Num(rt[0]), Json::Num(rt[1]), Json::Num(rt[2])]));
            }
        }
        if m.breed_cooldown > 0 {
            o.insert("breed_cooldown", Json::Num(m.breed_cooldown as f64));
        }
        if m.last_slept_gt > 0 {
            o.insert("last_slept_gt", Json::Num(m.last_slept_gt as f64));
        }
        if m.sheep_color > 0 {
            o.insert("sheep_color", Json::Num(m.sheep_color as f64));
        }
        if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Pufferfish, .. }) || m.puffer_state > 0 {
            o.insert("puffer_state", Json::Num(m.puffer_state as f64));
        }
        // Wave 20 EntityMeta serialization
        if m.allay_dancing { o.insert("allay_dancing", Json::Bool(true)); }
        if m.allay_duplication_cooldown > 0 { o.insert("allay_duplication_cooldown", Json::Num(m.allay_duplication_cooldown as f64)); }
        if m.parrot_dancing { o.insert("parrot_dancing", Json::Bool(true)); }
        if m.parrot_tamed { o.insert("parrot_tamed", Json::Bool(true)); }
        if let Some(mk) = m.parrot_mimic_kind { o.insert("parrot_mimic_kind", Json::Str(mk.as_str().into())); }
        if m.fatal_poison_ticks > 0 { o.insert("fatal_poison_ticks", Json::Num(m.fatal_poison_ticks as f64)); }
        if m.hunger_ticks > 0 { o.insert("hunger_ticks", Json::Num(m.hunger_ticks as f64)); }
        if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Axolotl, .. }) || m.axolotl_variant > 0 {
            o.insert("axolotl_variant", Json::Num(m.axolotl_variant as f64));
        }
        if m.axolotl_dry_ticks > 0 { o.insert("axolotl_dry_ticks", Json::Num(m.axolotl_dry_ticks as f64)); }
        if m.play_dead_ticks > 0 { o.insert("play_dead_ticks", Json::Num(m.play_dead_ticks as f64)); }
        if m.mining_fatigue_ticks > 0 { o.insert("mining_fatigue_ticks", Json::Num(m.mining_fatigue_ticks as f64)); }
        if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Rabbit, .. }) || m.rabbit_variant > 0 {
            o.insert("rabbit_variant", Json::Num(m.rabbit_variant as f64));
        }
        if m.rabbit_more_carrot_ticks > 0 { o.insert("rabbit_more_carrot_ticks", Json::Num(m.rabbit_more_carrot_ticks as f64)); }
        if m.arrow_piercing > 0 { o.insert("arrow_piercing", Json::Num(m.arrow_piercing as f64)); }
        if m.arrow_is_spectral { o.insert("arrow_is_spectral", Json::Bool(true)); }
        if m.shield_raised_ticks > 0 { o.insert("shield_raised_ticks", Json::Num(m.shield_raised_ticks as f64)); }
        if m.shield_disabled_ticks > 0 { o.insert("shield_disabled_ticks", Json::Num(m.shield_disabled_ticks as f64)); }
        if m.trident_impaling > 0 { o.insert("trident_impaling", Json::Num(m.trident_impaling as f64)); }
        if m.trident_loyalty > 0 { o.insert("trident_loyalty", Json::Num(m.trident_loyalty as f64)); }
        if let Some(op) = m.trident_owner_pos {
            o.insert("trident_owner_pos", Json::Arr(vec![Json::Num(op[0]), Json::Num(op[1]), Json::Num(op[2])]));
        }
        if m.trident_returning { o.insert("trident_returning", Json::Bool(true)); }
        if m.trident_returned { o.insert("trident_returned", Json::Bool(true)); }
        // Wave 21: mounts, tadpole, wandering trader, name tags, vindicator, channeling, fishing
        if m.tamed { o.insert("tamed", Json::Bool(true)); }
        if m.saddled { o.insert("saddled", Json::Bool(true)); }
        if m.has_chest { o.insert("has_chest", Json::Bool(true)); }
        if m.camel_sitting { o.insert("camel_sitting", Json::Bool(true)); }
        if m.vindicator_johnny { o.insert("vindicator_johnny", Json::Bool(true)); }
        if m.trident_channeling { o.insert("trident_channeling", Json::Bool(true)); }
        if m.fishing_open_water { o.insert("fishing_open_water", Json::Bool(true)); }
        if m.horse_jump_strength > 0.0 { o.insert("horse_jump_strength", Json::Num(((m.horse_jump_strength as f64) * 1e4).round() / 1e4)); }
        if m.horse_speed > 0.0 { o.insert("horse_speed", Json::Num(((m.horse_speed as f64) * 1e4).round() / 1e4)); }
        if m.horse_variant > 0 { o.insert("horse_variant", Json::Num(m.horse_variant as f64)); }
        if m.camel_pose_ticks > 0 { o.insert("camel_pose_ticks", Json::Num(m.camel_pose_ticks as f64)); }
        if m.camel_dash_cooldown > 0 { o.insert("camel_dash_cooldown", Json::Num(m.camel_dash_cooldown as f64)); }
        if m.camel_rest_ticks > 0 { o.insert("camel_rest_ticks", Json::Num(m.camel_rest_ticks as f64)); }
        if m.pet_sitting { o.insert("pet_sitting", Json::Bool(true)); }
        if m.owner_offline { o.insert("owner_offline", Json::Bool(true)); }
        if m.tadpole_age > 0 { o.insert("tadpole_age", Json::Num(m.tadpole_age as f64)); }
        if m.invisibility_ticks > 0 { o.insert("invisibility_ticks", Json::Num(m.invisibility_ticks as f64)); }
        if m.drink_timer > 0 { o.insert("drink_timer", Json::Num(m.drink_timer as f64)); }
        if m.trader_despawn_ticks > 0 { o.insert("trader_despawn_ticks", Json::Num(m.trader_despawn_ticks as f64)); }
        if m.in_love_ticks > 0 { o.insert("in_love_ticks", Json::Num(m.in_love_ticks as f64)); }
        if m.court_ticks > 0 { o.insert("court_ticks", Json::Num(m.court_ticks as f64)); }
        // Wave 23: llamas, leads, bats, turtle and frog eggs
        if m.temper > 0 { o.insert("temper", Json::Num(m.temper as f64)); }
        if m.llama_strength > 0 { o.insert("llama_strength", Json::Num(m.llama_strength as f64)); }
        if m.llama_variant > 0 { o.insert("llama_variant", Json::Num(m.llama_variant as f64)); }
        if m.spit_cooldown > 0 { o.insert("spit_cooldown", Json::Num(m.spit_cooldown as f64)); }
        if m.lay_egg_ticks > 0 { o.insert("lay_egg_ticks", Json::Num(m.lay_egg_ticks as f64)); }
        if m.bat_flying { o.insert("bat_flying", Json::Bool(true)); }
        if m.no_ai { o.insert("no_ai", Json::Bool(true)); }
        if m.has_egg { o.insert("has_egg", Json::Bool(true)); }
        if m.frog_pregnant { o.insert("frog_pregnant", Json::Bool(true)); }
        if let Some(id) = m.leash_holder { o.insert("leash_holder", Json::Num(id as f64)); }
        if let Some(id) = m.caravan_head { o.insert("caravan_head", Json::Num(id as f64)); }
        if let Some(id) = m.caravan_tail { o.insert("caravan_tail", Json::Num(id as f64)); }
        if let Some(id) = m.spit_target { o.insert("spit_target", Json::Num(id as f64)); }
        if let Some(p) = m.leash_knot { o.insert("leash_knot", pos_to_json(p)); }
        if let Some(p) = m.walk_target { o.insert("walk_target", pos_to_json(p)); }
        if let Some(p) = m.home_pos { o.insert("home_pos", pos_to_json(p)); }
        if let Some(s) = &m.llama_carpet { o.insert("llama_carpet", Json::Str(s.clone())); }
        if let Some(mate) = m.mate { o.insert("mate", Json::Num(mate as f64)); }
        if !m.trader_offers.is_empty() { o.insert("trader_offers", Json::Arr(m.trader_offers.iter().map(trade_offer_to_json).collect())); }
        if m.door_break_ticks > 0 { o.insert("door_break_ticks", Json::Num(m.door_break_ticks as f64)); }
        if m.fishing_lure > 0 { o.insert("fishing_lure", Json::Num(m.fishing_lure as f64)); }
        if m.fishing_luck > 0 { o.insert("fishing_luck", Json::Num(m.fishing_luck as f64)); }
        if m.fishing_wait_ticks > 0 { o.insert("fishing_wait_ticks", Json::Num(m.fishing_wait_ticks as f64)); }
        if m.fishing_hook_ticks > 0 { o.insert("fishing_hook_ticks", Json::Num(m.fishing_hook_ticks as f64)); }
        if m.fishing_bite_ticks > 0 { o.insert("fishing_bite_ticks", Json::Num(m.fishing_bite_ticks as f64)); }
        if let Some(s) = &m.horse_armor { o.insert("horse_armor", Json::Str(s.clone())); }
        if let Some(s) = &m.drinking_item { o.insert("drinking_item", Json::Str(s.clone())); }
        if let Some(s) = &m.custom_name { o.insert("custom_name", Json::Str(s.clone())); }
        if let Some(inv) = &m.mob_inventory { o.insert("mob_inventory", inventory_to_json(inv)); }
        if m.vehicle.is_some() { o.insert("vehicle", Json::Num(m.vehicle.unwrap_or(0) as f64)); }
        if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Frog, .. }) || m.frog_variant > 0 {
            o.insert("frog_variant", Json::Num(m.frog_variant as f64));
        }
        // State that outlives one tick but has no key above. Left out on purpose: `cloud_victims` and
        // `last_golem_seen_gt` hold absolute ticks of the running simulation, which mean nothing in a new one.
        if m.portal_cooldown > 0 { o.insert("portal_cooldown", Json::Num(m.portal_cooldown as f64)); }
        if m.wither_ticks > 0 { o.insert("wither_ticks", Json::Num(m.wither_ticks as f64)); }
        if m.freeze_ticks > 0 { o.insert("freeze_ticks", Json::Num(m.freeze_ticks as f64)); }
        if m.stray_convert_ticks > 0 { o.insert("stray_convert_ticks", Json::Num(m.stray_convert_ticks as f64)); }
        if m.barter_timer > 0 { o.insert("barter_timer", Json::Num(m.barter_timer as f64)); }
        if m.protection_points > 0 { o.insert("protection_points", Json::Num(m.protection_points as f64)); }
        if m.slime_size > 0 { o.insert("slime_size", Json::Num(m.slime_size as f64)); }
        if m.copper_ox_timer > 0 { o.insert("copper_ox_timer", Json::Num(m.copper_ox_timer as f64)); }
        if m.dismount_cooldown > 0 { o.insert("dismount_cooldown", Json::Num(m.dismount_cooldown as f64)); }
        if m.boat_bubble_ticks > 0 { o.insert("boat_bubble_ticks", Json::Num(m.boat_bubble_ticks as f64)); }
        if m.drown_ticks > 0 { o.insert("drown_ticks", Json::Num(m.drown_ticks as f64)); }
        if m.zombify_ticks > 0 { o.insert("zombify_ticks", Json::Num(m.zombify_ticks as f64)); }
        if m.cart_suction_cooldown > 0 { o.insert("cart_suction_cooldown", Json::Num(m.cart_suction_cooldown as f64)); }
        if m.resin_cooldown > 0 { o.insert("resin_cooldown", Json::Num(m.resin_cooldown as f64)); }
        if m.weakness_amp > 0 { o.insert("weakness_amp", Json::Num(m.weakness_amp as f64)); }
        if m.villager_food > 0 { o.insert("villager_food", Json::Num(m.villager_food as f64)); }
        if m.warden_calm_ticks > 0 { o.insert("warden_calm_ticks", Json::Num(m.warden_calm_ticks as f64)); }
        if m.warden_sonic_cd > 0 { o.insert("warden_sonic_cd", Json::Num(m.warden_sonic_cd as f64)); }
        if m.warden_sonic_charge > 0 { o.insert("warden_sonic_charge", Json::Num(m.warden_sonic_charge as f64)); }
        if m.firework_life > 0 { o.insert("firework_life", Json::Num(m.firework_life as f64)); }
        if m.last_restock_day > 0 { o.insert("last_restock_day", Json::Num(m.last_restock_day as f64)); }
        if m.max_trade_uses > 0 { o.insert("max_trade_uses", Json::Num(m.max_trade_uses as f64)); }
        if m.drown_dmg_timer > 0 { o.insert("drown_dmg_timer", Json::Num(m.drown_dmg_timer as f64)); }
        if m.evoker_spell_cd > 0 { o.insert("evoker_spell_cd", Json::Num(m.evoker_spell_cd as f64)); }
        if m.evoker_vex_cd > 0 { o.insert("evoker_vex_cd", Json::Num(m.evoker_vex_cd as f64)); }
        if m.evoker_wololo_cd > 0 { o.insert("evoker_wololo_cd", Json::Num(m.evoker_wololo_cd as f64)); }
        if m.ravager_attack_cd > 0 { o.insert("ravager_attack_cd", Json::Num(m.ravager_attack_cd as f64)); }
        if m.goat_ram_cd > 0 { o.insert("goat_ram_cd", Json::Num(m.goat_ram_cd as f64)); }
        if m.puffer_inflate_ticks > 0 { o.insert("puffer_inflate_ticks", Json::Num(m.puffer_inflate_ticks as f64)); }
        if m.puffer_deflate_ticks > 0 { o.insert("puffer_deflate_ticks", Json::Num(m.puffer_deflate_ticks as f64)); }
        if m.melee_cooldown > 0 { o.insert("melee_cooldown", Json::Num(m.melee_cooldown as f64)); }
        if m.trade_demand != 0 { o.insert("trade_demand", Json::Num(m.trade_demand as f64)); }
        if m.wind_burst_radius > 0.0 { o.insert("wind_burst_radius", Json::Num(m.wind_burst_radius as f64)); }
        if m.fall_distance > 0.0 && !matches!(e.kind, EntityKind::Mob { .. }) { o.insert("fall_distance", Json::Num(m.fall_distance as f64)); }
        if m.bee_pollen { o.insert("bee_pollen", Json::Bool(true)); }
        if m.hopper_disabled { o.insert("hopper_disabled", Json::Bool(true)); }
        if let Some(y) = m.wind_launch_y { o.insert("wind_launch_y", Json::Num(y)); }
        if let Some(id) = m.warden_target { o.insert("warden_target", Json::Num(id as f64)); }
        if let Some(p) = m.door_break_pos { o.insert("door_break_pos", pos_to_json(p)); }
        if let Some(s) = &m.owner { o.insert("owner", Json::Str(s.clone())); }
        if let Some(inv) = &m.shulker_contents { o.insert("shulker_contents", inventory_to_json(inv)); }
        if m.boat_thrust != [0.0, 0.0] { o.insert("boat_thrust", Json::Arr(m.boat_thrust.iter().map(|v| Json::Num(*v as f64)).collect())); }
        if !m.sniffer_dug_history.is_empty() { o.insert("sniffer_dug_history", Json::Arr(m.sniffer_dug_history.iter().map(|p| pos_to_json(*p)).collect())); }
        if !m.arrow_pierced_ids.is_empty() { o.insert("arrow_pierced_ids", Json::Arr(m.arrow_pierced_ids.iter().map(|id| Json::Num(*id as f64)).collect())); }
    } else if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Goat, .. }) {
        o.insert("goat_left_horn", Json::Bool(true));
        o.insert("goat_right_horn", Json::Bool(true));
    } else if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Pufferfish, .. }) {
        o.insert("puffer_state", Json::Num(0.0));
    } else if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Axolotl, .. }) {
        o.insert("axolotl_variant", Json::Num(0.0));
    } else if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Rabbit, .. }) {
        o.insert("rabbit_variant", Json::Num(0.0));
    } else if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Frog, .. }) {
        o.insert("frog_variant", Json::Num(0.0));
    }
    o
}

/// An item given by name or as a stack `{"item": "shield", "count": 1}`.
fn item_name(j: &Json) -> Option<&str> {
    j.as_str().or_else(|| j.get("item").and_then(Json::as_str))
}

pub fn entity_meta_from_json(j: &Json) -> Option<EntityMeta> {
    let mut m = EntityMeta::default();
    let mut any = false;
    if let Some(s) = j
        .get("allay_held_item")
        .or_else(|| j.get("held_item"))
        .and_then(item_name)
    {
        let clean = s.strip_prefix("minecraft:").unwrap_or(s).to_ascii_lowercase();
        if !clean.is_empty() {
            m.allay_held_item = Some(clean);
            any = true;
        }
    }
    if let Some(co) = j.get("allay_carrying") {
        if let Some(it) = co.get("item").and_then(Json::as_str) {
            let cnt = co.get("count").and_then(Json::as_u64).unwrap_or(1) as u16;
            m.allay_carrying = Some((it.strip_prefix("minecraft:").unwrap_or(it).to_ascii_lowercase(), cnt));
            any = true;
        }
    }
    if let Some(np) = j.get("allay_note_pos").and_then(|v| pos_from_json(v).ok()) {
        m.allay_note_pos = Some(np);
        any = true;
    }
    if let Some(nt) = j.get("allay_note_timer").and_then(Json::as_u64) {
        if nt > 0 {
            m.allay_note_timer = nt as u16;
            any = true;
        }
    }
    if let Some(cd) = j.get("allay_throw_cooldown").and_then(Json::as_u64) {
        if cd > 0 {
            m.allay_throw_cooldown = cd as u16;
            any = true;
        }
    }
    if j.get("charged").and_then(Json::as_bool).unwrap_or(false) {
        // Schematic loaders use the short name for blue wither skulls too.
        if j.get("type").and_then(Json::as_str).is_some_and(|t| t.ends_with("wither_skull")) {
            m.wither_skull_charged = true;
        } else {
            m.charged = true;
        }
        any = true;
    }
    if j.get("mooshroom_brown").and_then(Json::as_bool).unwrap_or(false) {
        m.mooshroom_brown = true;
        any = true;
    }
    if let Some(a) = j.get("armor").and_then(Json::as_f64) {
        if a > 0.0 {
            m.armor = a as f32;
            any = true;
        }
    }
    if let Some(at) = j.get("armor_toughness").and_then(Json::as_f64) {
        if at > 0.0 {
            m.armor_toughness = at as f32;
            any = true;
        }
    }
    if let Some(it) = j.get("infested_ticks").and_then(Json::as_u64) {
        if it > 0 {
            m.infested_ticks = it as u16;
            any = true;
        }
    }
    if let Some(ot) = j.get("oozing_ticks").and_then(Json::as_u64) {
        if ot > 0 {
            m.oozing_ticks = ot as u16;
            any = true;
        }
    }
    if let Some(wt) = j.get("weaving_ticks").and_then(Json::as_u64) {
        if wt > 0 {
            m.weaving_ticks = wt as u16;
            any = true;
        }
    }
    if let Some(wct) = j.get("wind_charged_ticks").and_then(Json::as_u64) {
        if wct > 0 {
            m.wind_charged_ticks = wct as u16;
            any = true;
        }
    }
    if let Some(co) = j.get("copper_oxidation").and_then(Json::as_u64) {
        m.copper_oxidation = (co as u8).min(3);
        any = true;
    } else if let Some(os) = j.get("oxidation").and_then(Json::as_str) {
        m.copper_oxidation = match os.to_ascii_lowercase().as_str() {
            "exposed" => 1,
            "weathered" => 2,
            "oxidized" => 3,
            _ => 0,
        };
        if m.copper_oxidation > 0 {
            any = true;
        }
    }
    if j.get("copper_waxed").and_then(Json::as_bool).unwrap_or(false) {
        m.copper_waxed = true;
        any = true;
    }
    if let Some(ff) = j.get("furnace_fuel").and_then(Json::as_u64) {
        if ff > 0 {
            m.furnace_fuel = ff as u32;
            any = true;
        }
    }
    if let Some(hp) = j.get("creaking_heart_pos").and_then(|v| pos_from_json(v).ok()) {
        m.creaking_heart_pos = Some(hp);
        any = true;
    }
    if let Some(wi) = j.get("wither_invuln_ticks").and_then(Json::as_u64) {
        if wi > 0 { m.wither_invuln_ticks = wi as u16; any = true; }
    }
    if j.get("wither_skull_charged").and_then(Json::as_bool).unwrap_or(false) {
        m.wither_skull_charged = true;
        any = true;
    }
    if let Some(wt) = j.get("weakness_ticks").and_then(Json::as_u64) {
        if wt > 0 { m.weakness_ticks = wt as u16; any = true; }
    }
    if let Some(ct) = j.get("cure_ticks").and_then(Json::as_u64) {
        if ct > 0 { m.cure_ticks = ct as u16; any = true; }
    }
    if let Some(cc) = j.get("cured_count").and_then(Json::as_u64) {
        if cc > 0 { m.cured_count = cc as u8; any = true; }
    }
    if let Some(prof) = j.get("villager_profession").and_then(Json::as_str) {
        if !prof.is_empty() { m.villager_profession = Some(prof.to_string()); any = true; }
    }
    if let Some(wa) = j.get("warden_anger").and_then(Json::as_u64) {
        if wa > 0 { m.warden_anger = (wa as u8).min(150); any = true; }
    }
    if let Some(gt) = j.get("glowing_ticks").and_then(Json::as_u64) {
        if gt > 0 { m.glowing_ticks = gt as u16; any = true; }
    }
    if let Some(fl) = j.get("firework_lifetime").and_then(Json::as_u64) {
        if fl > 0 { m.firework_lifetime = fl as u16; any = true; }
    }
    if let Some(he) = j.get("hooked_entity").and_then(Json::as_u64) {
        m.hooked_entity = Some(he as u32);
        any = true;
    }
    if let Some(h) = j.get("helmet").and_then(Json::as_str) {
        let clean = h.strip_prefix("minecraft:").unwrap_or(h).to_ascii_lowercase();
        if !clean.is_empty() {
            m.helmet_durability = j
                .get("helmet_durability")
                .and_then(Json::as_u64)
                .map(|v| v.min(u16::MAX as u64) as u16)
                .unwrap_or_else(|| match clean.as_str() {
                    "leather_helmet" => 55,
                    "golden_helmet" => 77,
                    "chainmail_helmet" | "iron_helmet" => 165,
                    "turtle_helmet" => 275,
                    "diamond_helmet" => 363,
                    "netherite_helmet" => 407,
                    _ => u16::MAX,
                });
            m.helmet = Some(clean);
            any = true;
        }
    }
    if j.get("drown_converting").and_then(Json::as_bool).unwrap_or(false) {
        m.drown_converting = true;
        any = true;
    }
    if j.get("is_immune_to_zombification").and_then(Json::as_bool).unwrap_or(false) {
        m.is_immune_to_zombification = true;
        any = true;
    }
    if let Some(bg) = j.get("baby_grow_ticks").and_then(Json::as_u64) {
        if bg > 0 { m.baby_grow_ticks = bg as u32; any = true; }
    }
    if let Some(pe) = j.get("potion_effect").or_else(|| j.get("potion")).and_then(Json::as_str) {
        let clean = pe.strip_prefix("minecraft:").unwrap_or(pe).to_ascii_lowercase();
        if !clean.is_empty() { m.potion_effect = Some(clean); any = true; }
    }
    if let Some(gb) = j.get("guardian_beam_ticks").and_then(Json::as_u64) {
        if gb > 0 { m.guardian_beam_ticks = gb.min(255) as u8; any = true; }
    }
    if let Some(gtgt) = j.get("guardian_target").and_then(Json::as_u64) {
        m.guardian_target = Some(gtgt as u32);
        any = true;
    }
    if let Some(ss) = j.get("slime_size").or_else(|| j.get("size")).and_then(Json::as_u64) {
        if ss > 0 { m.slime_size = (ss as u8).min(4); any = true; }
    }
    if let Some(wp) = j.get("workstation_pos").and_then(|v| pos_from_json(v).ok()) {
        m.workstation_pos = Some(wp);
        any = true;
    }
    if let Some(rt) = j.get("restocks_today").and_then(Json::as_u64) {
        if rt > 0 { m.restocks_today = rt.min(255) as u8; any = true; }
    }
    if let Some(tu) = j.get("trade_uses").and_then(Json::as_u64) {
        if tu > 0 { m.trade_uses = tu.min(255) as u8; any = true; }
    }
    if let Some(tt) = j.get("total_trades").and_then(Json::as_u64) {
        if tt > 0 { m.total_trades = tt.min(65535) as u16; any = true; }
    }
    if let Some(bs) = j.get("boots").and_then(Json::as_str) {
        let clean = bs.strip_prefix("minecraft:").unwrap_or(bs).to_ascii_lowercase();
        if !clean.is_empty() {
            if clean == "leather_boots" && m.leather_armor_pieces == 0 {
                m.leather_armor_pieces = 1;
            }
            m.boots = Some(clean);
            any = true;
        }
    }
    if let Some(lp) = j.get("leather_armor_pieces").and_then(Json::as_u64) {
        if lp > 0 { m.leather_armor_pieces = lp.min(4) as u8; any = true; }
    }
    if j.get("arrow_on_fire").and_then(Json::as_bool).unwrap_or(false) {
        m.arrow_on_fire = true;
        any = true;
    }
    if let Some(sk) = j.get("arrow_shooter_kind").and_then(Json::as_str).and_then(MobKind::from_str) {
        m.arrow_shooter_kind = Some(sk);
        any = true;
    }
    if let Some(ae) = j.get("arrow_effect").and_then(Json::as_str) {
        let clean = ae.strip_prefix("minecraft:").unwrap_or(ae).to_ascii_lowercase();
        if !clean.is_empty() { m.arrow_effect = Some(clean); any = true; }
    }
    if let Some(ak) = j.get("last_attacker_kind").and_then(Json::as_str).and_then(MobKind::from_str) {
        m.last_attacker_kind = Some(ak);
        any = true;
    }
    if let Some(st) = j.get("slowness_ticks").and_then(Json::as_u64) {
        if st > 0 { m.slowness_ticks = st.min(65535) as u16; any = true; }
    }
    if let Some(pt) = j.get("poison_ticks").and_then(Json::as_u64) {
        if pt > 0 { m.poison_ticks = pt.min(65535) as u16; any = true; }
    }
    if let Some(fw) = j.get("frost_walker_level").and_then(Json::as_u64) {
        if fw > 0 { m.frost_walker_level = fw.min(2) as u8; any = true; }
    }
    if let Some(sc) = j.get("silverfish_call_ticks").and_then(Json::as_u64) {
        if sc > 0 { m.silverfish_call_ticks = sc.min(255) as u8; any = true; }
    }
    if let Some(gp) = j.get("gold_armor_pieces").and_then(Json::as_u64) {
        if gp > 0 { m.gold_armor_pieces = gp.min(4) as u8; any = true; }
    }
    if let Some(pa) = j.get("piglin_angry_ticks").and_then(Json::as_u64) {
        if pa > 0 { m.piglin_angry_ticks = pa.min(65535) as u16; any = true; }
    }
    if j.get("armadillo_rolled").and_then(Json::as_bool).unwrap_or(false) {
        m.armadillo_rolled = true;
        any = true;
    }
    if let Some(au) = j.get("armadillo_unroll_timer").and_then(Json::as_u64) {
        if au > 0 { m.armadillo_unroll_timer = au.min(255) as u8; any = true; }
    }
    if let Some(ss) = j.get("scute_shed_timer").and_then(Json::as_u64) {
        if ss > 0 { m.scute_shed_timer = ss.min(65535) as u16; any = true; }
    }
    if j.get("fireball_reflected").and_then(Json::as_bool).unwrap_or(false) {
        m.fireball_reflected = true;
        any = true;
    }
    if let Some(fs) = j.get("fireball_source_id").and_then(Json::as_u64) {
        m.fireball_source_id = Some(fs as u32);
        any = true;
    }
    if let Some(v) = j.get("air_lost").and_then(Json::as_u64) {
        if v > 0 { m.air_lost = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("water_breathing_ticks").and_then(Json::as_u64) {
        if v > 0 { m.water_breathing_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("fire_resistance_ticks").and_then(Json::as_u64) {
        if v > 0 { m.fire_resistance_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("swiftness_ticks").and_then(Json::as_u64) {
        if v > 0 { m.swiftness_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("levitation_ticks").and_then(Json::as_u64) {
        if v > 0 { m.levitation_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("dolphins_grace_ticks").and_then(Json::as_u64) {
        if v > 0 { m.dolphins_grace_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("witch_drink_ticks").and_then(Json::as_u64) {
        if v > 0 { m.witch_drink_ticks = v.min(255) as u8; any = true; }
    }
    if let Some(s) = j.get("witch_drinking_potion").and_then(Json::as_str) {
        if !s.is_empty() { m.witch_drinking_potion = Some(s.to_string()); any = true; }
    }
    if let Some(v) = j.get("blaze_attack_step").and_then(Json::as_u64) {
        if v > 0 { m.blaze_attack_step = v.min(255) as u8; any = true; }
    }
    if let Some(v) = j.get("blaze_charge_ticks").and_then(Json::as_u64) {
        if v > 0 { m.blaze_charge_ticks = v.min(255) as u8; any = true; }
    }
    if let Some(v) = j.get("zombified_piglin_anger").and_then(Json::as_u64) {
        if v > 0 { m.zombified_piglin_anger = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("last_hurt_by_player_ticks").and_then(Json::as_u64) {
        if v > 0 { m.last_hurt_by_player_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("shulker_peek").and_then(Json::as_u64) {
        if v > 0 { m.shulker_peek = v.min(100) as u8; any = true; }
    }
    if let Some(v) = j.get("shulker_bullet_target").and_then(Json::as_u64) {
        m.shulker_bullet_target = Some(v as u32);
        any = true;
    }
    if let Some(v) = j.get("dolphin_dry_ticks").and_then(Json::as_u64) {
        if v > 0 { m.dolphin_dry_ticks = v.min(65535) as u16; any = true; }
    }
    if j.get("strider_shivering").and_then(Json::as_bool).unwrap_or(false) {
        m.strider_shivering = true;
        any = true;
    }
    if let Some(v) = j.get("sniffer_dig_ticks").and_then(Json::as_u64) {
        if v > 0 { m.sniffer_dig_ticks = v.min(255) as u8; any = true; }
    }
    if let Some(v) = j.get("sniffer_cooldown").and_then(Json::as_u64) {
        if v > 0 { m.sniffer_cooldown = v.min(65535) as u16; any = true; }
    }
    if let Some(s) = j.get("enderman_held_block").and_then(Json::as_str) {
        if !s.is_empty() { m.enderman_held_block = Some(s.to_string()); any = true; }
    }
    if j.get("underwater_tnt").and_then(Json::as_bool).unwrap_or(false) {
        m.underwater_tnt = true;
        any = true;
    }
    if let Some(v) = j.get("creeper_swell").and_then(Json::as_u64) {
        if v > 0 { m.creeper_swell = v.min(30) as u8; any = true; }
    }
    if j.get("creeper_ignited").and_then(Json::as_bool).unwrap_or(false) {
        m.creeper_ignited = true;
        any = true;
    }
    if let Some(v) = j.get("vex_life_ticks").and_then(Json::as_u64) {
        m.vex_life_ticks = Some(v.min(65535) as u16);
        any = true;
    }
    if let Some(s) = j.get("offhand_item").and_then(item_name) {
        let clean = s.strip_prefix("minecraft:").unwrap_or(s).to_ascii_lowercase();
        if !clean.is_empty() { m.offhand_item = Some(clean); any = true; }
    }
    if let Some(v) = j.get("regeneration_ticks").and_then(Json::as_u64) {
        if v > 0 { m.regeneration_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("regeneration_amp").and_then(Json::as_u64) {
        if v > 0 { m.regeneration_amp = v.min(255) as u8; any = true; }
    }
    if let Some(v) = j.get("absorption_hp").and_then(Json::as_f64) {
        if v > 0.0 { m.absorption_hp = v as f32; any = true; }
    }
    if let Some(v) = j.get("absorption_ticks").and_then(Json::as_u64) {
        if v > 0 { m.absorption_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("strength_ticks").and_then(Json::as_u64) {
        if v > 0 { m.strength_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("strength_amp").and_then(Json::as_u64) {
        if v > 0 { m.strength_amp = v.min(255) as u8; any = true; }
    }
    if let Some(v) = j.get("resistance_ticks").and_then(Json::as_u64) {
        if v > 0 { m.resistance_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("resistance_amp").and_then(Json::as_u64) {
        if v > 0 { m.resistance_amp = v.min(255) as u8; any = true; }
    }
    if let Some(v) = j.get("bee_angry_ticks").and_then(Json::as_u64) {
        if v > 0 { m.bee_angry_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("ravager_stun_ticks").and_then(Json::as_u64) {
        if v > 0 { m.ravager_stun_ticks = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("ravager_roar_ticks").and_then(Json::as_u64) {
        if v > 0 { m.ravager_roar_ticks = v.min(65535) as u16; any = true; }
    }
    if j.get("goat_left_horn").and_then(Json::as_bool) == Some(false) {
        m.goat_left_horn_lost = true;
        any = true;
    }
    if j.get("goat_right_horn").and_then(Json::as_bool) == Some(false) {
        m.goat_right_horn_lost = true;
        any = true;
    }
    if j.get("goat_screaming").and_then(Json::as_bool).unwrap_or(false) {
        m.goat_screaming = true;
        any = true;
    }
    if let Some(v) = j.get("breed_cooldown").and_then(Json::as_u64) {
        if v > 0 { m.breed_cooldown = v.min(65535) as u16; any = true; }
    }
    if let Some(v) = j.get("last_slept_gt").and_then(Json::as_u64) {
        if v > 0 { m.last_slept_gt = v; any = true; }
    }
    if let Some(v) = j.get("sheep_color").and_then(Json::as_u64) {
        if v > 0 { m.sheep_color = v.min(15) as u8; any = true; }
    }
    if let Some(v) = j.get("puffer_state").and_then(Json::as_u64) {
        if v > 0 { m.puffer_state = v.min(2) as u8; any = true; }
    }
    // Wave 20 EntityMeta deserialization
    if j.get("allay_dancing").and_then(Json::as_bool) == Some(true) { m.allay_dancing = true; any = true; }
    if let Some(v) = j.get("allay_duplication_cooldown").and_then(Json::as_u64) {
        if v > 0 { m.allay_duplication_cooldown = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if j.get("parrot_dancing").and_then(Json::as_bool) == Some(true) { m.parrot_dancing = true; any = true; }
    if j.get("parrot_tamed").and_then(Json::as_bool) == Some(true) { m.parrot_tamed = true; any = true; }
    if let Some(s) = j.get("parrot_mimic_kind").and_then(Json::as_str) {
        if let Some(mk) = MobKind::from_str(s) { m.parrot_mimic_kind = Some(mk); any = true; }
    }
    if let Some(v) = j.get("fatal_poison_ticks").and_then(Json::as_u64) {
        if v > 0 { m.fatal_poison_ticks = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if let Some(v) = j.get("hunger_ticks").and_then(Json::as_u64) {
        if v > 0 { m.hunger_ticks = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if let Some(v) = j.get("axolotl_variant").and_then(Json::as_u64) {
        if v > 0 { m.axolotl_variant = v.min(4) as u8; any = true; }
    }
    if let Some(v) = j.get("axolotl_dry_ticks").and_then(Json::as_u64) {
        if v > 0 { m.axolotl_dry_ticks = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if let Some(v) = j.get("play_dead_ticks").and_then(Json::as_u64) {
        if v > 0 { m.play_dead_ticks = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if let Some(v) = j.get("mining_fatigue_ticks").and_then(Json::as_u64) {
        if v > 0 { m.mining_fatigue_ticks = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if let Some(v) = j.get("rabbit_variant").and_then(Json::as_u64) {
        if v > 0 { m.rabbit_variant = if v == 99 { 99 } else { v.min(5) as u8 }; any = true; }
    }
    if let Some(v) = j.get("rabbit_more_carrot_ticks").and_then(Json::as_u64) {
        if v > 0 { m.rabbit_more_carrot_ticks = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if let Some(v) = j.get("arrow_piercing").and_then(Json::as_u64) {
        if v > 0 { m.arrow_piercing = v.min(4) as u8; any = true; }
    }
    if j.get("arrow_is_spectral").and_then(Json::as_bool) == Some(true) { m.arrow_is_spectral = true; any = true; }
    if let Some(v) = j.get("shield_raised_ticks").and_then(Json::as_u64) {
        if v > 0 { m.shield_raised_ticks = v.min(255) as u8; any = true; }
    }
    if let Some(v) = j.get("shield_disabled_ticks").and_then(Json::as_u64) {
        if v > 0 { m.shield_disabled_ticks = v.min(u16::MAX as u64) as u16; any = true; }
    }
    if let Some(v) = j.get("trident_impaling").and_then(Json::as_u64) {
        if v > 0 { m.trident_impaling = v.min(5) as u8; any = true; }
    }
    if let Some(v) = j.get("trident_loyalty").and_then(Json::as_u64) {
        if v > 0 { m.trident_loyalty = v.min(3) as u8; any = true; }
    }
    if let Some(op) = j.get("trident_owner_pos").and_then(|v| vec3_from_json(v).ok()) {
        m.trident_owner_pos = Some(op); any = true;
    }
    if j.get("trident_returning").and_then(Json::as_bool) == Some(true) { m.trident_returning = true; any = true; }
    if j.get("trident_returned").and_then(Json::as_bool) == Some(true) { m.trident_returned = true; any = true; }
    // Wave 21 fields
    if j.get("tamed").and_then(Json::as_bool) == Some(true) {
        m.tamed = true;
        any = true;
    }
    if j.get("saddled").and_then(Json::as_bool) == Some(true) {
        m.saddled = true;
        any = true;
    }
    if j.get("has_chest").and_then(Json::as_bool) == Some(true) {
        m.has_chest = true;
        any = true;
    }
    if let Some(v) = j.get("camel_rest_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.camel_rest_ticks = v.min(u16::MAX as u64) as u16;
        any = true;
    }
    if j.get("pet_sitting").and_then(Json::as_bool) == Some(true) {
        m.pet_sitting = true;
        any = true;
    }
    if j.get("owner_offline").and_then(Json::as_bool) == Some(true) {
        m.owner_offline = true;
        any = true;
    }
    if j.get("camel_sitting").and_then(Json::as_bool) == Some(true) {
        m.camel_sitting = true;
        any = true;
    }
    if j.get("vindicator_johnny").and_then(Json::as_bool) == Some(true) {
        m.vindicator_johnny = true;
        any = true;
    }
    if j.get("trident_channeling").and_then(Json::as_bool) == Some(true) {
        m.trident_channeling = true;
        any = true;
    }
    if j.get("fishing_open_water").and_then(Json::as_bool) == Some(true) {
        m.fishing_open_water = true;
        any = true;
    }
    if let Some(v) = j.get("horse_jump_strength").and_then(Json::as_f64).filter(|v| *v > 0.0) {
        m.horse_jump_strength = v as f32;
        any = true;
    }
    if let Some(v) = j.get("horse_speed").and_then(Json::as_f64).filter(|v| *v > 0.0) {
        m.horse_speed = v as f32;
        any = true;
    }
    if let Some(v) = j.get("horse_variant").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.horse_variant = v.min(u16::MAX as u64) as u16;
        any = true;
    }
    if let Some(v) = j.get("camel_pose_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.camel_pose_ticks = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    if let Some(v) = j.get("camel_dash_cooldown").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.camel_dash_cooldown = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    if let Some(v) = j.get("tadpole_age").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.tadpole_age = v.min(u16::MAX as u64) as u16;
        any = true;
    }
    if let Some(v) = j.get("invisibility_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.invisibility_ticks = v.min(u16::MAX as u64) as u16;
        any = true;
    }
    if let Some(v) = j.get("drink_timer").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.drink_timer = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    if let Some(v) = j.get("trader_despawn_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.trader_despawn_ticks = v.min(u32::MAX as u64) as u32;
        any = true;
    }
    if let Some(v) = j.get("in_love_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.in_love_ticks = v.min(u16::MAX as u64) as u16;
        any = true;
    }
    if let Some(v) = j.get("court_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.court_ticks = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    for (key, slot, max) in [
        ("temper", &mut m.temper, 100),
        ("llama_strength", &mut m.llama_strength, 5),
        ("llama_variant", &mut m.llama_variant, 3),
        ("spit_cooldown", &mut m.spit_cooldown, 41),
        ("lay_egg_ticks", &mut m.lay_egg_ticks, 200),
    ] {
        if let Some(v) = j.get(key).and_then(Json::as_u64).filter(|v| *v > 0) {
            *slot = v.min(max) as u8;
            any = true;
        }
    }
    for (key, slot) in [
        ("bat_flying", &mut m.bat_flying),
        ("no_ai", &mut m.no_ai),
        ("has_egg", &mut m.has_egg),
        ("frog_pregnant", &mut m.frog_pregnant),
    ] {
        if j.get(key).and_then(Json::as_bool) == Some(true) {
            *slot = true;
            any = true;
        }
    }
    for (key, slot) in [
        ("leash_knot", &mut m.leash_knot),
        ("walk_target", &mut m.walk_target),
        ("home_pos", &mut m.home_pos),
    ] {
        if let Some(p) = j.get(key).and_then(|v| pos_from_json(v).ok()) {
            *slot = Some(p);
            any = true;
        }
    }
    if let Some(Json::Arr(list)) = j.get("trader_offers") {
        m.trader_offers = list.iter().filter_map(trade_offer_from_json).collect();
        any |= !m.trader_offers.is_empty();
    }
    if let Some(v) = j.get("door_break_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.door_break_ticks = v.min(u16::MAX as u64) as u16;
        any = true;
    }
    if let Some(v) = j.get("fishing_lure").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.fishing_lure = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    if let Some(v) = j.get("fishing_luck").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.fishing_luck = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    if let Some(v) = j.get("fishing_wait_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.fishing_wait_ticks = v.min(u16::MAX as u64) as u16;
        any = true;
    }
    if let Some(v) = j.get("fishing_hook_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.fishing_hook_ticks = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    if let Some(v) = j.get("fishing_bite_ticks").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.fishing_bite_ticks = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    if let Some(v) = j.get("frog_variant").and_then(Json::as_u64).filter(|v| *v > 0) {
        m.frog_variant = v.min(u8::MAX as u64) as u8;
        any = true;
    }
    for (key, slot) in [
        ("horse_armor", &mut m.horse_armor),
        ("drinking_item", &mut m.drinking_item),
        ("llama_carpet", &mut m.llama_carpet),
    ] {
        if let Some(v) = j.get(key).and_then(Json::as_str).filter(|v| !v.is_empty()) {
            *slot = Some(v.strip_prefix("minecraft:").unwrap_or(v).to_ascii_lowercase());
            any = true;
        }
    }
    if let Some((points, toughness)) = m.horse_armor.as_deref().and_then(horse_armor_points) {
        m.armor = points;
        m.armor_toughness = toughness;
    }
    if let Some(v) = j.get("custom_name").and_then(Json::as_str).filter(|v| !v.is_empty()) {
        m.custom_name = Some(v.to_string());
        any = true;
    }
    if let Some(mut inv) = j.get("mob_inventory").and_then(|v| inventory_from_json(v).ok()) {
        let llama = j.get("mob_type").and_then(Json::as_str).is_some_and(|s| s.ends_with("llama"));
        let slots = if llama { 3 * crate::sim::llama_strength(Some(&m)) as usize } else { 15 };
        inv.slots.resize(slots, None);
        m.mob_inventory = Some(inv);
        any = true;
    }
    macro_rules! counters {
        ($($field:ident: $ty:ty),* $(,)?) => {$(
            if let Some(v) = j.get(stringify!($field)).and_then(Json::as_u64).filter(|v| *v > 0) {
                m.$field = v.min(<$ty>::MAX as u64) as $ty;
                any = true;
            }
        )*};
    }
    counters! {
        portal_cooldown: u16,
        wither_ticks: u16,
        freeze_ticks: u16,
        stray_convert_ticks: u16,
        barter_timer: u16,
        protection_points: u8,
        copper_ox_timer: u32,
        dismount_cooldown: u8,
        boat_bubble_ticks: u16,
        drown_ticks: u16,
        zombify_ticks: u16,
        cart_suction_cooldown: u8,
        resin_cooldown: u16,
        weakness_amp: u8,
        villager_food: u16,
        warden_calm_ticks: u16,
        warden_sonic_cd: u16,
        warden_sonic_charge: u8,
        firework_life: u16,
        last_restock_day: u32,
        max_trade_uses: u8,
        drown_dmg_timer: u8,
        evoker_spell_cd: u16,
        evoker_vex_cd: u16,
        evoker_wololo_cd: u16,
        ravager_attack_cd: u8,
        goat_ram_cd: u16,
        puffer_inflate_ticks: u16,
        puffer_deflate_ticks: u16,
        melee_cooldown: u8,
        bee_crops_grown: u8,
        bee_death_timer: u16,
    }
    for (key, flag) in [
        ("bee_pollen", &mut m.bee_pollen),
        ("bee_has_stung", &mut m.bee_has_stung),
        ("hopper_disabled", &mut m.hopper_disabled),
    ] {
        if j.get(key).and_then(Json::as_bool) == Some(true) {
            *flag = true;
            any = true;
        }
    }
    if let Some(v) = j.get("trade_demand").and_then(Json::as_i64).filter(|v| *v != 0) {
        m.trade_demand = v.clamp(i16::MIN as i64, i16::MAX as i64) as i16;
        any = true;
    }
    // A mob's fall distance is part of its kind.
    for (key, slot) in [("wind_burst_radius", &mut m.wind_burst_radius), ("fall_distance", &mut m.fall_distance)] {
        let of_mob = key == "fall_distance" && j.get("mob").is_some();
        if let Some(v) = j.get(key).and_then(Json::as_f64).filter(|v| *v > 0.0 && !of_mob) {
            *slot = v as f32;
            any = true;
        }
    }
    if let Some(y) = j.get("wind_launch_y").and_then(Json::as_f64) {
        m.wind_launch_y = Some(y);
        any = true;
    }
    if let Some(id) = j.get("warden_target").and_then(Json::as_u64) {
        m.warden_target = Some(id as u32);
        any = true;
    }
    if let Some(p) = j.get("door_break_pos").and_then(|v| pos_from_json(v).ok()) {
        m.door_break_pos = Some(p);
        any = true;
    }
    if let Some(p) = j.get("goat_ram_target").and_then(|v| vec3_from_json(v).ok()) {
        m.goat_ram_target = Some(p);
        any = true;
    }
    if let Some(s) = j.get("owner").and_then(Json::as_str).filter(|s| !s.is_empty()) {
        m.owner = Some(s.to_string());
        any = true;
    }
    if let Some(inv) = j.get("shulker_contents").and_then(|v| inventory_from_json(v).ok()) {
        m.shulker_contents = Some(inv);
        any = true;
    }
    if let Some([x, z]) = j.get("boat_thrust").and_then(Json::as_arr) {
        m.boat_thrust = [x.as_f64().unwrap_or(0.0) as f32, z.as_f64().unwrap_or(0.0) as f32];
        any = true;
    }
    if let Some(arr) = j.get("sniffer_dug_history").and_then(Json::as_arr) {
        m.sniffer_dug_history = arr.iter().filter_map(|p| pos_from_json(p).ok()).collect();
        any = true;
    }
    if let Some(arr) = j.get("arrow_pierced_ids").and_then(Json::as_arr) {
        m.arrow_pierced_ids = arr.iter().filter_map(Json::as_u64).map(|id| id as u32).collect();
        any = true;
    }
    for (key, seat) in [
        ("passenger", &mut m.passenger),
        ("passenger2", &mut m.passenger2),
        ("vehicle", &mut m.vehicle),
        ("mate", &mut m.mate),
        ("leash_holder", &mut m.leash_holder),
        ("caravan_head", &mut m.caravan_head),
        ("caravan_tail", &mut m.caravan_tail),
        ("spit_target", &mut m.spit_target),
    ] {
        if let Some(id) = j.get(key).and_then(Json::as_u64) {
            *seat = Some(id as u32);
            any = true;
        }
    }
    if any { Some(m) } else { None }
}

pub fn trade_offer_to_json(t: &crate::trades::TradeOffer) -> Json {
    let stack = |item: &str, count: u8| {
        let mut o = Json::obj();
        o.insert("item", Json::Str(item.into()));
        o.insert("count", Json::Num(count as f64));
        o
    };
    let mut sell = stack(&t.sell, t.sell_count);
    if t.enchant_level > 0 {
        sell.insert("enchant_level", Json::Num(t.enchant_level as f64));
    }
    let mut o = Json::obj();
    o.insert("buy", stack(&t.buy, t.buy_count));
    o.insert("sell", sell);
    o.insert("uses", Json::Num(t.uses as f64));
    o.insert("max_uses", Json::Num(t.max_uses as f64));
    o.insert("price_multiplier", Json::Num(((t.price_multiplier as f64) * 1e4).round() / 1e4));
    o.insert("sold_out", Json::Bool(t.sold_out()));
    o
}

fn trade_offer_from_json(j: &Json) -> Option<crate::trades::TradeOffer> {
    let num = |j: &Json, key: &str, default: u64| j.get(key).and_then(Json::as_u64).unwrap_or(default).min(255) as u8;
    let (buy, sell) = (j.get("buy")?, j.get("sell")?);
    let item = |j: &Json| {
        let id = j.get("item").and_then(Json::as_str)?;
        Some(id.strip_prefix("minecraft:").unwrap_or(id).to_string())
    };
    Some(crate::trades::TradeOffer {
        buy: item(buy)?,
        buy_count: num(buy, "count", 1),
        sell: item(sell)?,
        sell_count: num(sell, "count", 1),
        uses: num(j, "uses", 0),
        max_uses: num(j, "max_uses", 1),
        enchant_level: num(sell, "enchant_level", 0),
        price_multiplier: j.get("price_multiplier").and_then(Json::as_f64).unwrap_or(0.05) as f32,
    })
}

pub fn entity_from_json(j: &Json, default_id: u32) -> Result<Entity, String> {
    let kind_str = j.get("type").and_then(Json::as_str).ok_or("entity missing type")?;
    let pos = vec3_from_json(j.get("pos").ok_or("entity missing pos")?)?;
    let vel = j
        .get("vel")
        .map(vec3_from_json)
        .transpose()?
        .unwrap_or([0.0, 0.0, 0.0]);
    let low = kind_str.to_ascii_lowercase();
    let clean = low.strip_prefix("minecraft:").unwrap_or(&low);

    let parse_minecart = |default_variant: MinecartKind| -> Result<EntityKind, String> {
        let variant = j
            .get("variant")
            .and_then(Json::as_str)
            .and_then(MinecartKind::from_str)
            .unwrap_or(default_variant);
        let axis = j
            .get("axis")
            .and_then(Json::as_str)
            .and_then(RailAxis::from_str)
            .unwrap_or(RailAxis::EastWest);
        let mut inventory = if let Some(inv_j) = j.get("inventory") {
            Some(inventory_from_json(inv_j)?)
        } else {
            variant.default_inventory()
        };
        // Ergonomic shorthand: `"items": [{"item": "iron_ingot", "count": 16}]`
        if let (Some(inv), Some(arr)) = (inventory.as_mut(), j.get("items").and_then(Json::as_arr)) {
            fill_from_items(inv, arr);
        }
        let fuse = j.get("fuse").and_then(Json::as_u64).map(|f| f as u16);
        Ok(EntityKind::Minecart {
            axis,
            variant,
            inventory,
            fuse,
        })
    };

    let parse_mob = |mob_type: MobKind| -> EntityKind {
        let mh = j
            .get("max_health")
            .and_then(Json::as_f64)
            .map(|v| v as f32)
            .unwrap_or_else(|| mob_type.max_health());
        let health = j
            .get("health")
            .and_then(Json::as_f64)
            .map(|v| v as f32)
            .unwrap_or(mh);
        EntityKind::Mob {
            mob_type,
            health,
            max_health: mh,
            sheared: j.get("sheared").and_then(Json::as_bool).unwrap_or(false),
            baby: j.get("baby").and_then(Json::as_bool).unwrap_or(false),
            ai_timer: j
                .get("ai_timer")
                .and_then(Json::as_u64)
                .unwrap_or(if mob_type == MobKind::Sheep { 0 } else { 10 }) as u16,
            fall_distance: j.get("fall_distance").and_then(Json::as_f64).unwrap_or(0.0) as f32,
            hurt_cooldown: j.get("hurt_cooldown").and_then(Json::as_u64).unwrap_or(0) as u8,
            on_fire: j.get("on_fire").and_then(Json::as_u64).unwrap_or(0) as u16,
        }
    };

    let kind = match clean {
        "falling_block" => {
            let gk = j
                .get("block")
                .and_then(Json::as_str)
                .and_then(GravityKind::from_str)
                .unwrap_or(GravityKind::Sand);
            EntityKind::FallingBlock { kind: gk }
        }
        "primed_tnt" | "tnt" => EntityKind::PrimedTnt {
            fuse: j.get("fuse").and_then(Json::as_u64).unwrap_or(80) as u16,
        },
        "item" => EntityKind::Item {
            name: j.get("item").and_then(Json::as_str).unwrap_or("stone").into(),
            count: j.get("count").and_then(Json::as_u64).unwrap_or(1) as u16,
        },
        "arrow" => EntityKind::Arrow {
            stuck: j.get("stuck").and_then(Json::as_bool).unwrap_or(false),
        },
        "projectile" => {
            let pk = j
                .get("projectile")
                .and_then(Json::as_str)
                .and_then(ProjectileKind::from_str)
                .unwrap_or(ProjectileKind::Snowball);
            EntityKind::Projectile {
                kind: pk,
                stuck: j.get("stuck").and_then(Json::as_bool).unwrap_or(false),
            }
        }
        "trident" | "egg" | "snowball" | "ender_pearl" | "wind_charge" | "small_fireball" | "fire_charge" | "large_fireball" | "fireball" | "shulker_bullet" | "dragon_fireball" | "llama_spit" => EntityKind::Projectile {
            kind: ProjectileKind::from_str(clean).unwrap(),
            stuck: j.get("stuck").and_then(Json::as_bool).unwrap_or(false),
        },
        "minecart" => parse_minecart(MinecartKind::Normal)?,
        "hopper_minecart" | "minecart_hopper" => parse_minecart(MinecartKind::Hopper)?,
        "chest_minecart" | "minecart_chest" => parse_minecart(MinecartKind::Chest)?,
        "tnt_minecart" | "minecart_tnt" => parse_minecart(MinecartKind::Tnt)?,
        "furnace_minecart" | "minecart_furnace" => parse_minecart(MinecartKind::Furnace)?,
        "mob" => {
            parse_mob(match j.get("mob").and_then(Json::as_str) {
                Some(name) => MobKind::from_str(name).ok_or_else(|| format!("unknown mob '{}'", name))?,
                None => MobKind::Sheep,
            })
        }
        "boat" | "oak_boat" | "spruce_boat" | "birch_boat" | "jungle_boat" | "acacia_boat" | "dark_oak_boat"
        | "chest_boat" | "oak_chest_boat" | "spruce_chest_boat" | "birch_chest_boat" | "jungle_chest_boat" | "acacia_chest_boat" | "dark_oak_chest_boat" => {
            let is_chest = clean.contains("chest_boat") || j.get("inventory").is_some() || j.get("items").is_some();
            let wood = j
                .get("wood")
                .and_then(Json::as_str)
                .map(String::from)
                .unwrap_or_else(|| {
                    clean
                        .strip_suffix("_chest_boat")
                        .or_else(|| clean.strip_suffix("_boat"))
                        .unwrap_or("oak")
                        .to_string()
                });
            let mut inventory = if let Some(inv_j) = j.get("inventory") {
                Some(inventory_from_json(inv_j)?)
            } else if is_chest {
                Some(Inventory::new(27))
            } else {
                None
            };
            if let (Some(inv), Some(arr)) = (inventory.as_mut(), j.get("items").and_then(Json::as_arr)) {
                fill_from_items(inv, arr);
            }
            EntityKind::Boat { wood, inventory }
        }
        "item_frame" | "glow_item_frame" => {
            let facing = j
                .get("facing")
                .and_then(Json::as_str)
                .and_then(Dir::from_str)
                .unwrap_or(Dir::North);
            EntityKind::ItemFrame {
                facing,
                has_item: j.get("has_item").and_then(Json::as_bool).unwrap_or(true),
                rotation: j.get("rotation").and_then(Json::as_u64).unwrap_or(0) as u8 % 8,
                glow: j.get("glow").and_then(Json::as_bool).unwrap_or(clean == "glow_item_frame"),
            }
        }
        "armor_stand" => EntityKind::ArmorStand,
        "xp_orb" | "experience_orb" => EntityKind::XpOrb {
            value: j.get("value").and_then(Json::as_u64).unwrap_or(5) as u16,
        },
        "end_crystal" | "ender_crystal" => EntityKind::EndCrystal {
            show_bottom: j.get("show_bottom").and_then(Json::as_bool).unwrap_or(true),
            beam_target: j.get("beam_target").and_then(|v| pos_from_json(v).ok()),
        },
        "area_effect_cloud" => {
            let eff = j
                .get("effect")
                .or_else(|| j.get("potion"))
                .and_then(Json::as_str)
                .unwrap_or("poison")
                .to_string();
            let radius = j.get("radius").and_then(Json::as_f64).unwrap_or(3.0) as f32;
            let duration = j.get("duration").and_then(Json::as_u64).unwrap_or(600) as u16;
            let is_db = j.get("is_dragon_breath").and_then(Json::as_bool).unwrap_or(false);
            let rpt = j
                .get("radius_per_tick")
                .and_then(Json::as_f64)
                .map(|v| v as f32)
                .unwrap_or_else(|| if is_db { 4.0 / 600.0 } else { -radius / (duration.max(1) as f32) });
            EntityKind::AreaEffectCloud {
                effect: eff,
                radius,
                radius_per_tick: rpt,
                radius_on_use: j.get("radius_on_use").and_then(Json::as_f64).unwrap_or(-0.5) as f32,
                duration,
                wait_time: j.get("wait_time").and_then(Json::as_u64).unwrap_or(if is_db { 0 } else { 10 }) as u16,
                reapplication_delay: j.get("reapplication_delay").and_then(Json::as_u64).unwrap_or(if is_db { 10 } else { 20 }) as u16,
                is_dragon_breath: is_db,
            }
        }
        "evoker_fangs" => EntityKind::EvokerFangs {
            warmup: j.get("warmup").and_then(Json::as_u64).unwrap_or(0).min(255) as u8,
            life: j.get("life").and_then(Json::as_u64).unwrap_or(22).min(255) as u8,
            owner_id: j.get("owner_id").and_then(Json::as_u64).unwrap_or(0) as u32,
        },
        other => {
            if let Some(pk) = ProjectileKind::from_str(other) {
                EntityKind::Projectile {
                    kind: pk,
                    stuck: j.get("stuck").and_then(Json::as_bool).unwrap_or(false),
                }
            } else if let Some(mk) = MobKind::from_str(other) {
                parse_mob(mk)
            } else {
                return Err(format!("unknown entity type '{}'", other));
            }
        }
    };
    Ok(Entity {
        id: j.get("id").and_then(Json::as_u64).unwrap_or(default_id as u64) as u32,
        pos,
        vel,
        kind,
        age: j.get("age").and_then(Json::as_u64).unwrap_or(0),
        on_ground: j.get("on_ground").and_then(Json::as_bool).unwrap_or(false),
        alive: j.get("alive").and_then(Json::as_bool).unwrap_or(true),
    })
}

pub fn circuit_to_json(c: &Circuit) -> Json {
    let mut o = Json::obj();
    o.insert("name", Json::Str(c.name.clone()));
    o.insert("version", Json::Str(c.version.as_str().into()));
    o.insert("world_time", Json::Num(c.world_time as f64));
    if let Some(env) = &c.environment {
        o.insert("environment", crate::world_logic::env_to_json(env));
    }
    let mut blocks = Vec::with_capacity(c.blocks.len());
    for (&pos, blk) in &c.blocks {
        let mut entry = block_to_json(blk);
        entry.insert("pos", pos_to_json(pos));
        if !c.waterlogged.is_empty() && c.waterlogged.contains(&pos) && !blk.is_waterlogged() {
            entry.insert("waterlogged", Json::Bool(true));
        }
        blocks.push(entry);
    }
    o.insert("blocks", Json::Arr(blocks));
    if !c.waterlogged.is_empty() {
        o.insert(
            "waterlogged",
            Json::Arr(c.waterlogged.iter().map(|&p| pos_to_json(p)).collect()),
        );
    }
    if !c.entities.is_empty() {
        o.insert(
            "entities",
            Json::Arr(
                c.entities
                    .iter()
                    .map(|e| entity_to_json_with_meta(e, c.entity_meta.get(&e.id)))
                    .collect(),
            ),
        );
    }
    if !c.inventories.is_empty() {
        let invs: Vec<Json> = c
            .inventories
            .iter()
            .map(|(&pos, inv)| {
                let mut io = inventory_to_json(inv);
                io.insert("pos", pos_to_json(pos));
                io
            })
            .collect();
        o.insert("inventories", Json::Arr(invs));
    }
    let port_json = |p: &Port| {
        let mut po = Json::obj();
        po.insert("name", Json::Str(p.name.clone()));
        po.insert("pos", pos_to_json(p.pos));
        po.insert("kind", Json::Str(p.kind.as_str().into()));
        po
    };
    o.insert("inputs", Json::Arr(c.inputs.iter().map(port_json).collect()));
    o.insert(
        "outputs",
        Json::Arr(c.outputs.iter().map(port_json).collect()),
    );
    o
}

pub fn circuit_from_json(j: &Json) -> Result<Circuit, String> {
    let name = j
        .get("name")
        .and_then(Json::as_str)
        .unwrap_or("unnamed")
        .to_string();
    let version = j
        .get("version")
        .and_then(Json::as_str)
        .and_then(MinecraftVersion::from_str)
        .unwrap_or(MinecraftVersion::Java1_21);
    let mut c = Circuit::new(name).with_version(version);
    if let Some(wt) = j.get("world_time").and_then(Json::as_u64) {
        c.world_time = wt;
    }
    if let Some(env_j) = j.get("environment") {
        if matches!(env_j, Json::Obj(_)) {
            let env = crate::world_logic::env_from_json(env_j);
            c.set_environment(env);
        }
    }
    if let Some(arr) = j.get("blocks").and_then(Json::as_arr) {
        for item in arr {
            let pos_j = item.get("pos").ok_or("block entry missing 'pos'")?;
            let pos = pos_from_json(pos_j)?;
            let blk = block_from_json(item)?;
            let wl = item.get("waterlogged").and_then(Json::as_bool).unwrap_or(false)
                && blk.is_waterloggable()
                && !blk.is_waterlogged();
            c.set(pos, blk);
            if wl {
                c.waterlog(pos);
            }
        }
    }
    if let Some(arr) = j.get("waterlogged").and_then(Json::as_arr) {
        for item in arr {
            let pos = pos_from_json(item)?;
            c.waterlog(pos);
        }
    }
    if let Some(arr) = j.get("entities").and_then(Json::as_arr) {
        for (i, item) in arr.iter().enumerate() {
            let ent = entity_from_json(item, (i + 1) as u32)?;
            if let Some(meta) = entity_meta_from_json(item) {
                c.entity_meta.insert(ent.id, meta);
            }
            c.entities.push(ent);
        }
    }
    if let Some(arr) = j.get("inventories").and_then(Json::as_arr) {
        for item in arr {
            let pos = pos_from_json(item.get("pos").ok_or("inventory missing 'pos'")?)?;
            let inv = inventory_from_json(item)?;
            c.set_inventory(pos, inv);
        }
    }
    if let Some(arr) = j.get("inputs").and_then(Json::as_arr) {
        for item in arr {
            let pname = item
                .get("name")
                .and_then(Json::as_str)
                .ok_or("input missing name")?;
            let pos = pos_from_json(item.get("pos").ok_or("input missing pos")?)?;
            let kind = item
                .get("kind")
                .and_then(Json::as_str)
                .and_then(PortKind::from_str)
                .unwrap_or(PortKind::Digital);
            c.add_input(pname, pos, kind);
        }
    }
    if let Some(arr) = j.get("outputs").and_then(Json::as_arr) {
        for item in arr {
            let pname = item
                .get("name")
                .and_then(Json::as_str)
                .ok_or("output missing name")?;
            let pos = pos_from_json(item.get("pos").ok_or("output missing pos")?)?;
            let kind = item
                .get("kind")
                .and_then(Json::as_str)
                .and_then(PortKind::from_str)
                .unwrap_or(PortKind::Digital);
            c.add_output(pname, pos, kind);
        }
    }
    Ok(c)
}

/// `"items": [{"item": "iron_ingot", "count": 16, "slot": 3}]` of carts and boats. Without `slot` an item goes
/// where it fits.
fn fill_from_items(inv: &mut Inventory, items: &[Json]) {
    for entry in items {
        let it = entry.get("item").and_then(Json::as_str).unwrap_or("stone");
        let cnt = entry.get("count").and_then(Json::as_u64).unwrap_or(1) as u16;
        let ms = entry
            .get("max_stack")
            .and_then(Json::as_u64)
            .map(|v| v.clamp(1, 64) as u8)
            .unwrap_or_else(|| default_max_stack(it));
        match entry.get("slot").and_then(Json::as_u64).map(|v| v as usize) {
            Some(slot) if slot < inv.slots.len() && inv.slots[slot].is_none() && cnt <= 64 => {
                inv.set_slot(slot, Some(ItemStack::with_max_stack(it, cnt as u8, ms)));
            }
            _ => {
                inv.insert_many(it, cnt, ms);
            }
        }
    }
}

pub fn inventory_to_json(inv: &Inventory) -> Json {
    let mut o = Json::obj();
    o.insert("size", Json::Num(inv.slots.len() as f64));
    if inv.locked_slots != 0 {
        o.insert("locked_slots", Json::Num(inv.locked_slots as f64));
    }
    if inv.is_shulker {
        o.insert("is_shulker", Json::Bool(true));
    }
    let mut slots = Vec::new();
    for (idx, s) in inv.slots.iter().enumerate() {
        if let Some(st) = s {
            let mut so = Json::obj();
            so.insert("slot", Json::Num(idx as f64));
            so.insert("item", Json::Str(st.item.clone()));
            so.insert("count", Json::Num(st.count as f64));
            so.insert("max_stack", Json::Num(st.max_stack as f64));
            slots.push(so);
        }
    }
    o.insert("slots", Json::Arr(slots));
    o.insert("total_items", Json::Num(inv.total_items() as f64));
    o.insert("signal", Json::Num(inv.comparator_signal(false) as f64));
    o
}

pub fn inventory_from_json(j: &Json) -> Result<Inventory, String> {
    let size = j.get("size").and_then(Json::as_u64).unwrap_or(27).clamp(1, 54) as usize;
    let mut inv = Inventory::new(size);
    inv.locked_slots = j.get("locked_slots").and_then(Json::as_u64).unwrap_or(0) as u16;
    inv.is_shulker = j.get("is_shulker").and_then(Json::as_bool).unwrap_or(false);
    if let Some(arr) = j.get("slots").and_then(Json::as_arr) {
        for s in arr {
            let slot = s.get("slot").and_then(Json::as_u64).unwrap_or(0) as usize;
            let item = s.get("item").and_then(Json::as_str).unwrap_or("stone");
            let count = s.get("count").and_then(Json::as_u64).unwrap_or(1).min(64) as u8;
            let ms = s
                .get("max_stack")
                .and_then(Json::as_u64)
                .map(|v| v.clamp(1, 64) as u8)
                .unwrap_or_else(|| default_max_stack(item));
            inv.set_slot(slot, Some(ItemStack::with_max_stack(item, count, ms)));
        }
    }
    Ok(inv)
}

#[cfg(test)]
mod entity_contract_tests {
    use super::*;

    /// Body of `name`, up to the next top-level function.
    fn function_source(name: &str) -> &'static str {
        let src = include_str!("json.rs");
        let start = src.find(name).expect("function");
        let end = src[start + 1..].find("\npub fn ").map_or(src.len(), |i| start + 1 + i);
        &src[start..end]
    }

    #[test]
    fn every_entity_meta_field_is_written_and_read() {
        // `cloud_victims` and `last_golem_seen_gt` hold absolute ticks of the running simulation.
        let transient = ["cloud_victims", "last_golem_seen_gt"];
        let types = include_str!("types.rs");
        let start = types.find("pub struct EntityMeta {").expect("struct");
        let body = &types[start..start + types[start..].find("\n}").expect("end")];
        let writer = function_source("pub fn entity_to_json_with_meta");
        let reader = function_source("pub fn entity_meta_from_json");
        let has_word = |text: &str, word: &str| {
            text.match_indices(word).any(|(i, _)| {
                !text[i + word.len()..].starts_with(|c: char| c == '_' || c.is_ascii_alphanumeric())
                    && !text[..i].ends_with(|c: char| c == '_' || c.is_ascii_alphanumeric())
            })
        };
        let fields: Vec<&str> = body
            .lines()
            .filter_map(|l| l.trim().strip_prefix("pub ")?.split_once(':').map(|(name, _)| name))
            .collect();
        assert!(fields.len() >= 200);
        for field in fields.into_iter().filter(|f| !transient.contains(f)) {
            assert!(has_word(writer, field), "{field} is not written to JSON");
            assert!(has_word(reader, field), "{field} is not read from JSON");
        }
    }

    #[test]
    fn cart_items_keep_their_slots() {
        let j = Json::parse(
            r#"{"type": "hopper_minecart", "pos": [0, 0, 0],
                "items": [{"item": "redstone", "count": 5, "slot": 3}, {"item": "stone", "count": 2}]}"#,
        )
        .unwrap();
        let EntityKind::Minecart { inventory: Some(inv), .. } = entity_from_json(&j, 1).unwrap().kind else {
            panic!("not a cart with an inventory");
        };
        let count = |i: usize| inv.slots[i].as_ref().map(|s| (s.item.as_str(), s.count));
        assert_eq!((count(0), count(3)), (Some(("stone", 2)), Some(("redstone", 5))));
    }
}
