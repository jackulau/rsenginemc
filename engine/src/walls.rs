//! Shape of stone walls since Java 1.16 (`WallBlock`): which sides connect, how tall, and when the middle post shows.

use std::collections::BTreeMap;

use crate::fluids::collision_face_mask;
use crate::mechanics::get_block;
use crate::types::{Block, ContainerKind, Dir, Pos};
use crate::versions::VersionRules;
use crate::world_logic::face_mask;

pub const WALL_SIDES: [&str; 4] = ["north", "east", "south", "west"];

/// `up` and the four sides (north, east, south, west) of a wall: 0 none, 1 low, 2 tall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallShape {
    pub up: bool,
    pub sides: [u8; 4],
}

impl WallShape {
    pub fn side_str(side: u8) -> &'static str {
        ["none", "low", "tall"][side.min(2) as usize]
    }

    /// The shape written in the block state. What is missing there is taken from `rest`.
    pub fn from_props(props: &BTreeMap<String, String>, rest: WallShape) -> WallShape {
        let mut out = rest;
        if let Some(up) = props.get("up") {
            out.up = up == "true";
        }
        for (i, name) in WALL_SIDES.iter().enumerate() {
            match props.get(*name).map(String::as_str) {
                Some("none" | "false") => out.sides[i] = 0,
                Some("low" | "true") => out.sides[i] = 1,
                Some("tall") => out.sides[i] = 2,
                _ => {}
            }
        }
        out
    }

    pub fn write(self, props: &mut BTreeMap<String, String>) {
        props.insert("up".into(), if self.up { "true" } else { "false" }.into());
        for (i, name) in WALL_SIDES.iter().enumerate() {
            props.insert((*name).into(), Self::side_str(self.sides[i]).into());
        }
    }
}

pub fn is_wall(block: &Block) -> bool {
    matches!(block, Block::Custom { id, .. } if id.ends_with("_wall"))
}

/// Does `block` fill its whole face `face`?
fn full_face(block: &Block, face: Dir, rules: VersionRules) -> bool {
    match block {
        Block::PistonHead { facing, .. } => return *facing == face,
        Block::Hopper { .. } | Block::MovingPiston { .. } | Block::FenceGate { .. } => return false,
        Block::Container { kind: ContainerKind::Lectern | ContainerKind::Cauldron, .. } => return face == Dir::Down && matches!(block, Block::Container { kind: ContainerKind::Lectern, .. }),
        Block::Custom { id, .. } => {
            if id.ends_with("cauldron")
                || id.ends_with("anvil")
                || id.ends_with("_fence_gate")
                || id.ends_with("lantern") && id != "sea_lantern" && id != "jack_o_lantern"
                || matches!(
                    id.as_str(),
                    "hopper" | "bell" | "grindstone" | "brewing_stand" | "conduit" | "end_rod" | "lightning_rod"
                        | "pointed_dripstone" | "bamboo" | "turtle_egg" | "sniffer_egg" | "dragon_egg" | "decorated_pot"
                        | "scaffolding" | "moving_piston" | "cobweb"
                )
            {
                return false;
            }
            if matches!(id.as_str(), "stonecutter" | "end_portal_frame" | "lectern") {
                return face == Dir::Down;
            }
        }
        _ => {}
    }
    if block.has_sturdy_face_in(face, rules) || collision_face_mask(block, rules) & face_mask(face) == face_mask(face) {
        return true;
    }
    if matches!(block, Block::Custom { id, .. } if id.ends_with("_stairs")) {
        return false;
    }
    let Some((lo, hi)) = block.collision_aabb() else { return false };
    let axis = match face {
        Dir::West | Dir::East => 0,
        Dir::Down | Dir::Up => 1,
        Dir::North | Dir::South => 2,
    };
    let touches = match face {
        Dir::West | Dir::Down | Dir::North => lo[axis] <= 0.0,
        _ => hi[axis] >= 1.0,
    };
    touches && (0..3).all(|i| i == axis || (lo[i] <= 0.0 && hi[i] >= 1.0))
}

fn connects(neighbor: &Block, towards_wall: Dir, rules: VersionRules) -> bool {
    match neighbor {
        Block::Air | Block::Leaves { .. } | Block::Container { kind: ContainerKind::ShulkerBox, .. } => return false,
        // Without a stored direction a gate faces north, so its ends are east and west.
        Block::FenceGate { .. } => return matches!(towards_wall, Dir::East | Dir::West),
        Block::Custom { id, props, .. } => {
            if id.ends_with("_wall") || id.ends_with("glass_pane") || id.ends_with("_bars") {
                return true;
            }
            if id.ends_with("_fence_gate") {
                let along_x = matches!(
                    props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North),
                    Dir::North | Dir::South
                );
                return along_x == matches!(towards_wall, Dir::East | Dir::West);
            }
            if id.ends_with("_leaves")
                || id.ends_with("shulker_box")
                || matches!(id.as_str(), "barrier" | "melon" | "pumpkin" | "carved_pumpkin" | "jack_o_lantern")
            {
                return false;
            }
        }
        _ => {}
    }
    full_face(neighbor, towards_wall, rules)
}

/// Does the underside of `above` cover the post, and which sides does it cover?
fn covered(above: &Block, rules: VersionRules) -> (bool, [bool; 4]) {
    if full_face(above, Dir::Down, rules) {
        return (true, [true; 4]);
    }
    let post_only = (true, [false; 4]);
    match above {
        Block::Hopper { facing: Dir::Down, .. } => return post_only,
        Block::Hopper { .. } | Block::PistonHead { .. } | Block::MovingPiston { .. } => return (false, [false; 4]),
        Block::Container { kind: ContainerKind::Cauldron, .. } => return (false, [false; 4]),
        Block::Custom { id, .. } => {
            if id.ends_with("lantern")
                || id.ends_with("anvil")
                || id.ends_with("_head")
                || id.ends_with("_skull")
                || id.starts_with("potted_")
                || matches!(id.as_str(), "flower_pot" | "brewing_stand" | "cake" | "decorated_pot" | "conduit" | "dragon_egg")
            {
                return post_only;
            }
            if id.ends_with("_stairs")
                || id.ends_with("cauldron")
                || matches!(id.as_str(), "bell" | "grindstone" | "hopper" | "scaffolding" | "moving_piston" | "piston_head")
            {
                return (false, [false; 4]);
            }
        }
        _ => {}
    }
    let Some((lo, hi)) = above.collision_aabb() else { return (false, [false; 4]) };
    let (near, far) = (7.0 / 16.0, 9.0 / 16.0);
    let covers = |x0: f64, x1: f64, z0: f64, z1: f64| {
        lo[1] <= 0.0 && lo[0] <= x0 && hi[0] >= x1 && lo[2] <= z0 && hi[2] >= z1
    };
    (
        covers(near, far, near, far),
        [
            covers(near, far, 0.0, far),
            covers(near, 1.0, near, far),
            covers(near, far, near, 1.0),
            covers(0.0, far, near, far),
        ],
    )
}

/// Blocks that always keep the post below them, although they have no shape of their own to cover it.
fn keeps_post(above: &Block) -> bool {
    match above {
        Block::Torch { attached: Dir::Down, .. } | Block::Tripwire { .. } | Block::PressurePlate { .. } => true,
        Block::Custom { id, .. } => {
            matches!(id.as_str(), "torch" | "soul_torch" | "redstone_torch" | "copper_torch" | "tripwire" | "cactus_flower")
                || id.ends_with("_sign")
                || id.ends_with("_banner")
                || id.ends_with("_pressure_plate")
        }
        _ => false,
    }
}

/// The shape a wall at `pos` takes among its neighbours.
pub fn wall_shape(blocks: &BTreeMap<Pos, Block>, pos: Pos, rules: VersionRules) -> WallShape {
    let above = get_block(blocks, pos.offset(Dir::Up));
    let (post_covered, side_covered) = covered(above, rules);
    let mut sides = [0u8; 4];
    for (i, d) in [Dir::North, Dir::East, Dir::South, Dir::West].into_iter().enumerate() {
        if connects(get_block(blocks, pos.offset(d)), d.opposite(), rules) {
            sides[i] = 1 + side_covered[i] as u8;
        }
    }
    let [n, e, s, w] = sides;
    let post_above = matches!(above, Block::Custom { props, .. }
        if is_wall(above) && props.get("up").map(String::as_str) != Some("false"));
    let uneven = sides == [0; 4] || (n == 0) != (s == 0) || (e == 0) != (w == 0);
    let all_tall = (n == 2 && s == 2) || (e == 2 && w == 2);
    WallShape { up: post_above || uneven || (!all_tall && (keeps_post(above) || post_covered)), sides }
}
