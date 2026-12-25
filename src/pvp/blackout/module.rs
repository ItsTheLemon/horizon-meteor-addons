//! `BlackOutModule`: the packets its modules place, use and swing with, and its chat lines.
use super::facing::PlaceData;
use super::geometry::{B, P, center, corner};
use super::{managers, rotation};
use super::swing::{SwingHand, SwingType};
use meteor_client::game::{self, SwingMode};
use meteor_client::chat::styled;
use meteor_client::module::Module;
use meteor_client::motion::{self, Move, Out};
use meteor_client::{inv, place, player, systems};
use mod_api::{ClientHost, ItemKey, ItemStack, Text};

/// `placeBlock` and `interactBlock`: a use of the block's face, with the swing between which settings it is.
pub fn use_block(host: &dyn ClientHost, offhand: bool, point: P, face: B, pos: B) {
    let eye = player::eye(host);
    let at = corner(pos);
    let inside = (0..3).all(|i| eye[i] > at[i] && eye[i] < at[i] + 1.0);
    if inside {
        game::send_use_on_inside(pos, face, point, offhand);
    } else {
        game::send_use_on(pos, face, point, offhand);
    }
}

/// `placeBlock(hand, Vec3.atCenterOf(data.pos()), data.dir(), data.pos())`.
pub fn place_against(host: &dyn ClientHost, offhand: bool, data: PlaceData) {
    use_block(host, offhand, center(data.pos), data.dir, data.pos);
}

/// A movement packet of the module's own, that says what the server last heard about the ground.
pub fn send_move(pos: Option<P>, rot: Option<[f32; 2]>) {
    if let Some(me) = motion::me() {
        me.send(Out::Move(Move { pos, rot, on_ground: managers::on_ground(), h_collision: false }));
    }
}

/// `useItem`.
pub fn use_item(offhand: bool) {
    game::send_use(offhand, rotation::last());
}

/// `sendPacket(new ServerboundAttackPacket(id))` with its swing.
pub fn attack(id: u32) {
    super::swing::swing(true, SwingType::Attacking);
    game::send_attack(id);
    super::swing::swing(false, SwingType::Attacking);
}

/// `clientSwing`.
pub fn client_swing(hand: SwingHand, offhand: bool) {
    let offhand = match hand {
        SwingHand::MainHand => false,
        SwingHand::OffHand => true,
        SwingHand::RealHand => offhand,
    };
    game::interact_swing(offhand, SwingMode::Client);
}

/// The items the player carries that place one of these blocks; of any block for `None`.
pub fn block_items(host: &dyn ClientHost, blocks: Option<&[String]>) -> Vec<ItemKey> {
    let places = |s: &ItemStack| place::block_of(host, s).is_some_and(|b| blocks.is_none_or(|all| all.contains(&b)));
    (0..=inv::OFFHAND).filter_map(|i| inv::stack(host, i)).filter(places).map(|s| s.item()).collect()
}
/// Whether a stack is one of these items.
pub fn one_of(items: &[ItemKey]) -> impl Fn(Option<&ItemStack>) -> bool + '_ {
    |stack| stack.is_some_and(|s| items.contains(&s.item()))
}

fn off_line(m: &Module, why: &str) -> Text {
    styled("[BlackOut] ", "dark_red")
        .append(styled(&format!("{} ", m.title), "white"))
        .append(styled("OFF ", "red"))
        .append(styled(why, "gray"))
}

/// `toggle()` and `sendDisableMsg`.
pub fn disable(m: &Module, host: &mut dyn ClientHost, why: &str) {
    m.queue_toggle();
    host.chat_line(off_line(m, why));
}
/// `toggle()` and `sendToggledMsg(message)`, which chat feedback has a say in.
pub fn toggle(m: &Module, host: &mut dyn ClientHost, why: &str) {
    m.queue_toggle();
    if systems::config::get().chat_feedback.get() && m.chat_feedback.get() {
        host.chat_line(off_line(m, why));
    }
}
