//! `SignHistorian` (Stardust).
use super::CATEGORY;
use super::signs::{self, Blacklist, Side, Sign};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::modules::render::block_esp::EspData;
use meteor_client::modules::render::esp;
use meteor_client::modules::world::auto_sign::sign_update;
use meteor_client::renderer::{Color, Renderer3D, ShapeMode, rgba, with_alpha};
use meteor_client::settings::{Generic, Setting, Settings, boolean, double, generic, int};
use meteor_client::{chat, client, gui, interact, inv, modules, motion, player, rotations, utils};
use mod_api::{ClientHost, ClipBlock, ClipFluid, Compound, Identifier, ServerboundPlayPacket, SoundPlay, SoundSource, SubmitCustomGeometryEvent, Tag};
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::rc::Rc;

const NAME: &str = "sign-historian";
const TITLE: &str = "Sign Historian";
const FOLDER: &str = "meteor-client/sign-historian";
const MARK: &str = "**Pre-1.19 sign restored by 0xTas' SignHistorian**";
const SPLIT: &str = " -|- ";

struct SignHistorian {
    show: Setting<bool>,
    range: Setting<i32>,
    dynamic: Setting<bool>,
    destroyed_look: Setting<Generic>,
    modified_look: Setting<Generic>,
    strict: Setting<bool>,
    persist: Setting<bool>,
    ignore_broken: Setting<bool>,
    wax: Setting<bool>,
    delay: Setting<i32>,
    use_blacklist: Setting<bool>,
    alarm: Setting<bool>,
    alarm_chat: Setting<bool>,
    volume: Setting<f64>,
    danger_look: Setting<Generic>,
    blacklist: Blacklist,
    /// `persistence` was switched on.
    persist_now: Rc<Cell<bool>>,

    timer: i32,
    dye_slot: Option<i32>,
    ping: i32,
    grace: i32,
    packet_timer: i32,
    priority: i32,
    stopped_wax_aura: bool,
    /// The sign looked at last, and its block.
    targeted: Option<([i32; 3], String)>,
    dimension: Option<String>,
    broken_by_me: HashSet<[i32; 3]>,
    modified: HashSet<[i32; 3]>,
    destroyed: HashSet<[i32; 3]>,
    to_wax: Vec<[i32; 3]>,
    to_glow: Vec<[i32; 3]>,
    to_color: Vec<([i32; 3], String)>,
    /// The signs as they were first seen.
    records: HashMap<[i32; 3], Sign>,
    packets: VecDeque<([i32; 3], Vec<u8>)>,
    tracked: HashMap<u32, [f64; 3]>,
    approaching: HashSet<u32>,
    line_of_sight: HashMap<u32, (bool, i64)>,
}

pub fn register() {
    modules::add(
        Info::new(CATEGORY, NAME, "Records & restores broken or modified signs. (Stardust by 0xTas)"),
        SignHistorian::new,
    );
}

fn look(line: Color, side: Color, tracer: Color) -> Generic {
    Generic(EspData::new(ShapeMode::Both, line, side, true, tracer).to_tag())
}

impl SignHistorian {
    fn new(settings: &Settings) -> Self {
        let esp = settings.group("ESP Settings");
        let sign = settings.group("Signs Settings");
        let words = settings.group("Content Blacklist");
        let grief = settings.group("Grief Prevention");
        let blacklist = Blacklist::new("meteor-client/sign-historian/content-blacklist.txt", TITLE);

        let show = esp.add(boolean("ESP-signs", "Quick toggle for broken/modified ESP.", true));
        let range =
            esp.add(int("ESP-range", "Range in blocks to render broken or modified signs.", 128).range(16, 512).slider(16, 256));
        let dynamic = esp.add(boolean("dynamic-color", "Derive ESP side color from the sign's wood type.", true));
        let destroyed_look = esp.add(generic(
            "destroyed/Missing-signs-ESP",
            "Tip: left-click on the block a ghost sign is rendered on to view its original text content in your chat.",
            look(rgba(255, 42, 0, 255), rgba(255, 42, 0, 69), rgba(255, 42, 0, 137)),
        ));
        let modified_look = esp.add(generic(
            "modified-signs-ESP",
            "Tip: right-click on a modified sign to view its original text content in your chat.",
            look(rgba(237, 255, 42, 255), rgba(237, 255, 42, 44), rgba(237, 255, 42, 137)),
        ));

        let strict = sign.add(boolean(
            "strict-mode",
            "Only consider signs to be restored if they have the same dye color and glow ink values as the original.",
            false,
        ));
        let persist_now = Rc::new(Cell::new(false));
        let now = persist_now.clone();
        let persist = sign.add(
            boolean(
                "persistence",
                "Save sign data to a file in order to persist SignHistorian's powers across play-sessions.",
                false,
            )
            .on_changed(move |on| now.set(*on)),
        );
        let ignore_broken = sign.add(boolean(
            "ignore-purposefully-broken",
            "Ignores signs you break on purpose (but still tracks them in case you change your mind later.)",
            false,
        ));
        let wax = sign.add(boolean("wax-restored-signs", "Automatically waxes signs that SignHistorian has restored.", true));
        let delay = sign.add(
            int(
                "packet-delay",
                "How many ticks to delay before sending the UpdateSign packet. Lower values have a higher chance of being rejected by the AC.",
                20,
            )
            .range(0, 500)
            .slider(0, 50),
        );

        let b = blacklist.clone();
        let use_blacklist = words.add(
            boolean(
                "content-blacklist",
                "Ignore signs that contain specific words or phrases (line-separated list in sign-historian/content-blacklist.txt)",
                false,
            )
            .on_changed(move |on| {
                if *on {
                    b.enabled("You must toggle this setting or the module after updating the file's contents.");
                }
            }),
        );
        let b = blacklist.clone();
        super::button_setting(&words, "open-blacklist-file", "Open the content-blacklist.txt file.", move || b.open());

        let alarm = grief.add(boolean(
            "mob-grief-alarm",
            "Warns you when nearby signs are in danger of an approaching creeper or wither.",
            true,
        ));
        let alarm_chat = grief.add(boolean(
            "chat-notification",
            "Warns you in chat when nearby signs are in danger of an approaching creeper.",
            true,
        ));
        let volume = grief.add(double("volume", "", 0.0).slider_max(200));
        let red = rgba(255, 0, 25, 255);
        let danger_look = grief.add(generic("grief-prevention-ESP", "", look(red, red, red)));
        SignHistorian {
            show,
            range,
            dynamic,
            destroyed_look,
            modified_look,
            strict,
            persist,
            ignore_broken,
            wax,
            delay,
            use_blacklist,
            alarm,
            alarm_chat,
            volume,
            danger_look,
            blacklist,
            persist_now,
            timer: 0,
            dye_slot: None,
            ping: 0,
            grace: 0,
            packet_timer: 0,
            priority: 69420,
            stopped_wax_aura: false,
            targeted: None,
            dimension: None,
            broken_by_me: HashSet::new(),
            modified: HashSet::new(),
            destroyed: HashSet::new(),
            to_wax: Vec::new(),
            to_glow: Vec::new(),
            to_color: Vec::new(),
            records: HashMap::new(),
            packets: VecDeque::new(),
            tracked: HashMap::new(),
            approaching: HashSet::new(),
            line_of_sight: HashMap::new(),
        }
    }

    fn ignored(&self, sign: &Sign) -> bool {
        self.use_blacklist.get() && self.blacklist.has(sign)
    }

    /// The file of this server and dimension. The addon keeps none for a world of one's own.
    fn file(&self, host: &dyn ClientHost) -> Option<std::path::PathBuf> {
        let server = host.client_session().client_server().filter(|s| !s.integrated_local)?;
        let address = server.address?.replace(':', "_");
        let dimension = self.dimension.clone().unwrap_or_else(|| dimension(host)).replace("minecraft:", "");
        std::fs::create_dir_all(FOLDER).ok()?;
        Some(std::path::Path::new(FOLDER).join(format!("{dimension}.{address}.signs")))
    }

    /// `initOrLoadFromSignFile`.
    fn load(&mut self, host: &mut dyn ClientHost) {
        let Some(path) = self.file(host) else { return };
        if !path.exists() {
            if let Err(e) = std::fs::write(&path, "") {
                eprintln!("[meteor-addons] {}: {e}", path.display());
                return;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            say(host, &format!("Sign data will be saved to §2§o{name} §7in your §7§ometeor-client/sign-historian §7folder."));
            return;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => return eprintln!("[meteor-addons] {}: {e}", path.display()),
        };
        for line in text.lines() {
            if let Some(sign) = parse(host, line) {
                self.records.entry(sign.pos).or_insert(sign);
            }
        }
    }

    /// `saveSignToFile`.
    fn save(&self, host: &dyn ClientHost, sign: &Sign) {
        let Some(path) = self.file(host) else { return };
        let Some(line) = written(host, sign) else { return };
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&path);
        if let Err(e) = file.and_then(|mut f| writeln!(f, "{line}")) {
            eprintln!("[meteor-addons] {}: {e}", path.display());
        }
    }

    /// `processSign`.
    fn process(&mut self, host: &dyn ClientHost, sign: Sign) {
        if sign.is_empty() || self.ignored(&sign) {
            return;
        }
        let pos = sign.pos;
        let strict = self.strict.get();
        let Some(record) = self.records.get_mut(&pos) else {
            if self.persist.get() {
                self.save(host, &sign);
            }
            self.records.insert(pos, sign);
            return;
        };
        // the addon keeps the block entity itself, which follows what is written on it
        if record.entity.is_some() && record.entity == sign.entity {
            *record = sign;
            self.modified.remove(&pos);
        } else if same_sign((&sign.front, sign.wood()), (&record.front, record.wood()), strict) {
            self.modified.remove(&pos);
        } else {
            self.modified.insert(pos);
        }
        self.destroyed.remove(&pos);
    }

    /// `getRestoration`: the lines for a new sign where one was destroyed.
    fn restoration(&mut self, pos: [i32; 3]) -> Option<[String; 4]> {
        let record = self.records.get(&pos).filter(|_| self.destroyed.contains(&pos))?;
        if self.ignored(record) || self.ignore_broken.get() && self.broken_by_me.contains(&pos) {
            return None;
        }
        let mut lines = record.front.lines.clone();
        if record.front.old {
            lines[3] = watermarked(&lines[3], &gui::vanilla_width);
        }
        if record.front.color != "black" {
            self.to_color.push((pos, record.front.color.clone()));
        }
        if record.front.glowing {
            self.to_glow.push(pos);
        }
        if self.wax.get() {
            self.to_wax.push(pos);
        }
        self.destroyed.remove(&pos);
        Some(lines)
    }

    /// `interactSign`.
    fn interact(&mut self, host: &mut dyn ClientHost, pos: [i32; 3], dye: &str) {
        let current = inv::main_hand(host);
        if !inv::is(host, current.as_ref(), dye) {
            let found = inv::find_range(host, &|s| inv::is(host, s, dye), 0, 35);
            if found.found() {
                let sign = current.as_ref().is_some_and(|c| c.count() > 1 && inv::id_of(host, c.item()).is_some_and(|id| signs::is_sign(&id)));
                if sign {
                    self.dye_slot = Some(found.slot);
                }
                if found.slot < 9 {
                    inv::swap(host, found.slot, true);
                } else {
                    let selected = inv::selected(host);
                    inv::move_(host, found.slot, selected);
                }
                self.timer = 3;
                return;
            }
        } else {
            let (point, face) = (player::center(pos), signs::facing_back());
            let (yaw, pitch) = interact::angles_to_point(host, point).unwrap_or_default();
            rotations::rotate_then(yaw, pitch, self.priority, move |_| {
                interact::use_item_on(pos, face, point, false);
            });
            self.priority += 1;
        }
        match dye {
            "minecraft:glow_ink_sac" => self.to_glow.retain(|p| *p != pos),
            "minecraft:honeycomb" => self.to_wax.retain(|p| *p != pos),
            _ => self.to_color.retain(|p| p.0 != pos),
        }
        if !self.to_glow.contains(&pos) && !self.to_wax.contains(&pos) && !self.to_color.iter().any(|p| p.0 == pos) {
            self.timer = -1;
        }
    }

    /// `isMobAThreat`.
    fn threat(&mut self, host: &dyn ClientHost, id: u32) -> bool {
        let Some(mob) = host.entity(id) else { return false };
        let (Some(now), Some(last)) = (mob.position(host), self.tracked.get(&id)) else { return false };
        let me = player::position(host);
        let (distance, before) = (utils::squared_distance(me, now), utils::squared_distance(me, *last));
        let sees = mob.eye_position(host).is_some_and(|eye| line_of_sight(eye, player::eye(host)));
        let time = utils::millis();
        let seen = self.line_of_sight.entry(id).or_insert((sees, time));
        if sees || time - seen.1 >= 7000 {
            *seen = (sees, time);
        }
        threatens(&utils::kind(host, mob), distance, distance < before, sees, seen.0)
    }

    /// `hasNearbySigns`.
    fn nearby_signs(host: &dyn ClientHost) -> bool {
        let mut found = false;
        utils::block_iterator(host, 6, 6, |pos, _| found = found || Sign::read(host, pos).is_some_and(|s| !s.is_empty()));
        found
    }

    fn watch_mobs(&mut self, host: &mut dyn ClientHost) {
        for e in utils::entities(host) {
            if is_griefer(&utils::kind(host, e))
                && let Some(at) = e.position(host)
            {
                self.tracked.entry(e.id()).or_insert(at);
            }
        }
        if !Self::nearby_signs(host) {
            self.approaching.clear();
            return;
        }
        for id in self.approaching.clone() {
            if !self.threat(host, id) {
                self.approaching.remove(&id);
            }
        }
        self.ping += 1;
        if !self.approaching.is_empty() && self.ping >= 60 {
            self.ping = 0;
            let mut sound = SoundPlay::at("minecraft:entity.phantom.hurt", SoundSource::Players, player::position(host));
            sound.volume = self.volume.get() as f32;
            if sound.volume > 0.0 {
                host.play_local_sound(&sound, 0);
            }
            if self.alarm_chat.get() {
                let text = "§c§lNEARBY SIGNS IN DANGER OF MOB GRIEFING§8§l.";
                chat::send_msg(host, "MobGriefAlarm", Some((TITLE, "light_purple")), "gray", text);
            }
        }
        for id in self.tracked.keys().copied().collect::<Vec<_>>() {
            let at = host.entity(id).filter(|e| is_griefer(&utils::kind(host, *e))).and_then(|e| e.position(host));
            let Some(at) = at else {
                self.line_of_sight.remove(&id);
                self.tracked.remove(&id);
                continue;
            };
            if self.threat(host, id) {
                self.approaching.insert(id);
            }
            self.tracked.insert(id, at);
        }
    }

    /// `getTargetedSign`, and the two ticks it is remembered after looking away.
    fn look_at(&mut self, host: &dyn ClientHost) {
        let target = motion::me().and_then(|me| {
            let [yaw, pitch] = meteor_client::game::look();
            let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
            let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
            let eye = player::eye(host);
            let to = [0, 1, 2].map(|i| eye[i] + look[i] * 7.0);
            let hit = me.clip(eye, to, ClipBlock::Outline, ClipFluid::None)?;
            Some((hit.block, Sign::read(host, hit.block)?.block))
        });
        if target.is_some() || self.targeted.is_none() {
            self.targeted = target;
        } else if self.grace < 2 {
            self.grace += 1;
        } else {
            self.grace = 0;
            self.targeted = None;
        }
    }

    /// The dye, the glow ink and the honeycomb of the restored signs.
    fn finish_signs(&mut self, host: &mut dyn ClientHost) {
        let near = |host: &dyn ClientHost, p: [i32; 3]| signs::near(host, p, 6.0);
        self.to_wax.retain(|p| near(host, *p));
        self.to_glow.retain(|p| near(host, *p));
        // The addon does not wait for the text, which comes 20 ticks later: a sign it waxed first refuses it and stays blank.
        let written = |p: [i32; 3]| !self.packets.iter().any(|w| w.0 == p);
        if let Some((pos, color)) = self.to_color.iter().find(|p| near(host, p.0) && written(p.0)).cloned() {
            self.interact(host, pos, &format!("minecraft:{color}_dye"));
        } else if let Some(pos) = self.to_glow.iter().copied().find(|p| written(*p)) {
            self.interact(host, pos, "minecraft:glow_ink_sac");
        } else if let Some(pos) = self.to_wax.iter().copied().find(|p| written(*p)) {
            self.interact(host, pos, "minecraft:honeycomb");
        } else if !self.to_wax.is_empty() || !self.to_glow.is_empty() || !self.to_color.is_empty() {
            // one of them still waits for its text
        } else if self.stopped_wax_aura
            && let Some(aura) = modules::get("wax-aura").filter(|m| !m.is_active())
        {
            aura.queue_toggle();
            self.stopped_wax_aura = false;
        }
    }

    /// `colorFromWoodType`. The addon takes the danger colour's side, opaque red, for the signs of both lists and
    /// leaves their own side colours unused.
    fn side_color(&self, wood: &str, side: Color) -> Color {
        let c = match wood {
            _ if !self.dynamic.get() => return side,
            "oak" => rgba(181, 146, 94, 255),
            "birch" => rgba(212, 200, 139, 255),
            "spruce" => rgba(126, 93, 53, 255),
            "jungle" => rgba(181, 133, 98, 255),
            "acacia" => rgba(170, 92, 49, 255),
            "bamboo" => rgba(133, 124, 53, 255),
            "cherry" => rgba(227, 191, 184, 255),
            "warped" => rgba(57, 140, 138, 255),
            "crimson" => rgba(124, 57, 85, 255),
            "mangrove" => rgba(109, 41, 44, 255),
            "dark_oak" => rgba(72, 46, 23, 255),
            _ => return side,
        };
        with_alpha(c, i32::from(side.a))
    }

    /// What was on the sign, in the chat.
    fn tell(record: &Sign) {
        let front = &record.front;
        let text = format!("§e§lOriginal§7§l: §7§o{}", front.joined());
        let more = format!(
            "§6§lWoodType§7§l: {} | §3§lColor§7§l: {} | §f§lGlow Ink§7§l: {}",
            record.wood(),
            front.color,
            front.glowing
        );
        gui::later_quietly(move |host| {
            say(host, &text);
            say(host, &more);
        });
    }
}

fn say(host: &mut dyn ClientHost, message: &str) {
    chat::info_prefix(host, TITLE, message);
}

fn dimension(host: &dyn ClientHost) -> String {
    host.client_session().client_level().and_then(|l| l.dimension().id(host)).map(|d| d.to_string()).unwrap_or_default()
}

fn is_griefer(kind: &str) -> bool {
    matches!(kind, "minecraft:creeper" | "minecraft:wither")
}

/// `mobHasLineOfSight`: water is in the way too.
fn line_of_sight(from: [f64; 3], to: [f64; 3]) -> bool {
    let Some(me) = motion::me() else { return false };
    me.clip(from, to, ClipBlock::Collider, ClipFluid::Any)
        .is_none_or(|hit| me.block(hit.block) == "minecraft:lava" && me.clip(from, to, ClipBlock::Collider, ClipFluid::None).is_none())
}

/// The distances of `isMobAThreat`, squared; `lately`: it saw the player in the last seven seconds.
fn threatens(kind: &str, distance: f64, closer: bool, sees: bool, lately: bool) -> bool {
    let within = |d: f64| distance <= d * d;
    let (certain, near, far) = if kind == "minecraft:wither" { (16.0, 32.0, 48.0) } else { (-1.0, 10.0, 20.0) };
    if certain > 0.0 && within(certain) {
        true
    } else if within(near) {
        sees || closer && lately
    } else {
        within(far) && closer && sees
    }
}

/// `isSameSign`.
fn same_sign((a, wood_a): (&Side, &str), (b, wood_b): (&Side, &str), strict: bool) -> bool {
    a.lines.iter().zip(&b.lines).all(|(a, b)| a.replace(MARK, "").trim() == b.trim())
        && (!strict || a.color == b.color && a.glowing == b.glowing)
        && wood_a == wood_b
}

/// The last line of a sign from before 1.19, with the addon's mark where nobody sees it.
fn watermarked(line: &str, width: &dyn Fn(&str) -> f64) -> String {
    let mut out = String::new();
    let left = (90 - width(line) as i32) / 2;
    while (width(&out) as i32) < left {
        out.push(' ');
    }
    out.push_str(line);
    while (width(&out) as i32) < 91 {
        out.push(' ');
    }
    out + MARK
}

fn string(text: &str) -> Tag {
    Tag::String(text.into())
}

/// A line of the file: the block entity and the block state, as text.
fn written(host: &dyn ClientHost, sign: &Sign) -> Option<String> {
    let mut data = sign.data.clone();
    data.insert("id".into(), string(if sign.is_hanging() { "minecraft:hanging_sign" } else { "minecraft:sign" }));
    for (key, at) in ["x", "y", "z"].into_iter().zip(sign.pos) {
        data.insert(key.into(), Tag::Int(at));
    }
    let state = host.block_state_string(sign.state)?;
    let mut block = Compound::default();
    let (name, properties) = split_state(&state);
    block.insert("Name".into(), string(name));
    if !properties.is_empty() {
        let mut all = Compound::default();
        for (key, value) in properties {
            all.insert(key.into(), string(value));
        }
        block.insert("Properties".into(), Tag::Compound(all));
    }
    Some(format!("{}{SPLIT}{}", client::to_snbt(&Tag::Compound(data)), client::to_snbt(&Tag::Compound(block))))
}

/// `name[a=b,c=d]`.
fn split_state(state: &str) -> (&str, Vec<(&str, &str)>) {
    match state.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).collect()),
        None => (state, Vec::new()),
    }
}

fn parse(host: &dyn ClientHost, line: &str) -> Option<Sign> {
    let parts: Vec<&str> = line.split(SPLIT).collect();
    let [data, block] = parts[..] else { return None };
    let (Tag::Compound(data), Tag::Compound(block)) = (client::parse_snbt(data.trim())?, client::parse_snbt(block.trim())?) else {
        return None;
    };
    let int = |key: &str| if let Some(Tag::Int(n)) = signs::field(&data, key) { Some(n) } else { None };
    let pos = [int("x")?, int("y")?, int("z")?];
    let Some(Tag::String(name)) = signs::field(&block, "Name") else { return None };
    let name = name.to_string_lossy().to_string();
    let mut state = name.clone();
    if let Some(Tag::Compound(properties)) = signs::field(&block, "Properties") {
        let all = properties.iter().filter_map(|(k, v)| {
            if let Tag::String(v) = v { Some(format!("{}={}", k.to_string_lossy(), v.to_string_lossy())) } else { None }
        });
        state = format!("{name}[{}]", all.collect::<Vec<_>>().join(","));
    }
    signs::is_sign(&name).then_some(())?;
    Some(Sign::from_data(pos, host.block_state_id(&state)?, name, None, data))
}

impl Behaviour for SignHistorian {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.persist_now.set(false);
        if self.persist.get() {
            self.load(host);
        }
        if self.use_blacklist.get() {
            self.blacklist.load();
        }
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.timer = 0;
        self.ping = 0;
        self.grace = 0;
        self.dimension = None;
        self.to_wax.clear();
        self.records.clear();
        self.packets.clear();
        self.to_color.clear();
        self.modified.clear();
        self.destroyed.clear();
        self.to_glow.clear();
        self.tracked.clear();
        self.targeted = None;
        self.priority = 69420;
        self.stopped_wax_aura = false;
        self.approaching.clear();
        self.broken_by_me.clear();
        self.line_of_sight.clear();
        esp::set_wired(NAME, HashSet::new());
    }

    fn block_used(&mut self, _m: &Module, pos: [i32; 3]) {
        if let Some(record) = self.records.get(&pos).filter(|_| self.modified.contains(&pos)) {
            Self::tell(record);
        }
    }

    fn start_breaking(&mut self, _m: &Module, pos: [i32; 3], _face: [i32; 3], _breakable: bool) -> bool {
        for ghost in &self.destroyed {
            if signs::apart(pos, *ghost) < 1.5 * 1.5
                && let Some(record) = self.records.get(ghost)
            {
                Self::tell(record);
            }
        }
        false
    }

    fn block_changed(&mut self, _m: &Module, host: &dyn ClientHost, pos: [i32; 3]) {
        let Some((at, block)) = &self.targeted else { return };
        // `SignBlock`, `WallSignBlock` and the two hanging ones
        let class = |b: &str| (signs::is_sign(b), b.contains("_wall_"), b.contains("_hanging_"));
        if *at == pos && class(&player::block_id(host, pos)) != class(block) {
            self.broken_by_me.insert(pos);
        }
    }

    fn sign_opening(&mut self, _m: &Module, pos: [i32; 3]) -> bool {
        let Some(lines) = self.restoration(pos) else { return false };
        if self.packets.is_empty() {
            self.packet_timer = 0;
        }
        self.packets.push_back((pos, sign_update(pos, &lines, true)));
        true
    }

    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let here = dimension(host);
        match &self.dimension {
            None => self.dimension = Some(here),
            Some(last) if *last != here => {
                self.records.clear();
                // the addon goes on showing the other dimension's
                self.modified.clear();
                self.destroyed.clear();
                self.dimension = Some(here);
                if self.persist.get() {
                    self.load(host);
                }
            }
            Some(_) => {}
        }
        if self.persist_now.take() && self.persist.get() {
            for sign in self.records.values() {
                self.save(host, sign);
            }
            self.load(host);
        }
        if !self.packets.is_empty() {
            self.packet_timer += 1;
            if self.packet_timer >= self.delay.get() {
                self.packet_timer = 0;
                if let (Some((_, body)), Ok(id)) = (self.packets.pop_front(), Identifier::parse("minecraft:sign_update")) {
                    let _ = host.send_packet(ServerboundPlayPacket::new(id, body));
                }
            }
        }
        self.look_at(host);
        if host.current_screen().is_some_and(|s| s.id.contains("sign")) {
            return;
        }
        if self.timer == -1
            && let Some(slot) = self.dye_slot.take()
        {
            if slot < 9 {
                inv::swap_back(host);
            } else {
                let selected = inv::selected(host);
                inv::move_(host, selected, slot);
            }
            self.timer = 3;
        }
        if !(self.to_color.is_empty() && self.to_glow.is_empty() && self.to_wax.is_empty())
            && let Some(aura) = modules::get("wax-aura").filter(|m| m.is_active())
        {
            aura.queue_toggle();
            self.stopped_wax_aura = true;
        }
        if self.timer % 2 == 0 {
            // a sign of a chunk that is not loaded is not a broken one, which it is to the addon
            let level = host.client_session().client_level();
            let gone: Vec<[i32; 3]> = self
                .records
                .keys()
                .copied()
                .filter(|p| signs::near(host, *p, f64::from(self.range.get())))
                .filter(|p| level.and_then(|l| l.block_state(host, *p)).is_some() && Sign::read(host, *p).is_none())
                .collect();
            for pos in gone {
                self.destroyed.insert(pos);
                self.modified.remove(&pos);
            }
            for sign in signs::all(host) {
                self.process(host, sign);
            }
        } else if self.alarm.get() {
            self.watch_mobs(host);
        }
        let wired = if self.alarm.get() { self.approaching.clone() } else { HashSet::new() };
        esp::set_wired(NAME, wired);
        self.timer += 1;
        if self.timer > 4 {
            self.timer = 0;
            self.finish_signs(host);
        }
    }

    fn entity_outline(&mut self, _m: &Module, _host: &dyn ClientHost, id: u32, _kind: &str, outline: &mut Option<u32>) {
        esp::wire(id, outline);
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        // ignore queue
        if host.client_session().client_tab_list().is_none_or(|l| l.entries.len() <= 1) {
            return;
        }
        let center = utils::screen_center(host, event.view);
        let mut r = Renderer3D::default();
        if self.show.get() {
            for (list, look) in [(&self.destroyed, &self.destroyed_look), (&self.modified, &self.modified_look)] {
                let look = signs::esp(look);
                for sign in list.iter().filter_map(|p| self.records.get(p)) {
                    if self.ignored(sign)
                        || self.ignore_broken.get() && self.broken_by_me.contains(&sign.pos)
                        || !signs::near(host, sign.pos, f64::from(self.range.get()))
                    {
                        continue;
                    }
                    let side = self.side_color(sign.wood(), look.side);
                    signs::draw(&mut r, host, center, (sign.pos, sign.state), &look, side);
                }
            }
        }
        if self.alarm.get() {
            let look = signs::esp(&self.danger_look);
            for id in &self.approaching {
                for face in esp::wire_faces(*id) {
                    r.side(face, look.side, look.line, ShapeMode::Both);
                }
                if look.tracer
                    && let Some([low, high]) = host.entity(*id).and_then(|e| e.bounding_box(host))
                {
                    let middle = [0, 1, 2].map(|i| (low[i] + high[i]) / 2.0);
                    r.line(center, middle, look.tracer_color);
                }
            }
        }
        r.flush(&mut *event.draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(lines: [&str; 4]) -> Side {
        Side { lines: lines.map(str::to_owned), ..Side::default() }
    }

    #[test]
    fn mark_does_not_make_another_sign() {
        let old = side(["a", "", " b ", "end"]);
        let mut new = side(["a", "", "b", ""]);
        new.lines[3] = watermarked("end", &|t| t.chars().count() as f64 * 4.0);
        assert!(new.lines[3].ends_with(MARK) && new.lines[3].starts_with("     "));
        assert!(same_sign((&new, "oak"), (&old, "oak"), true));
        assert!(!same_sign((&new, "birch"), (&old, "oak"), false));
        new.color = "red".to_owned();
        assert!(same_sign((&new, "oak"), (&old, "oak"), false));
        assert!(!same_sign((&new, "oak"), (&old, "oak"), true));
    }

    #[test]
    fn who_is_a_threat() {
        let (creeper, wither) = ("minecraft:creeper", "minecraft:wither");
        assert!(threatens(creeper, 81.0, false, true, true));
        assert!(!threatens(creeper, 81.0, false, false, true));
        assert!(threatens(creeper, 81.0, true, false, true));
        assert!(!threatens(creeper, 225.0, true, false, true));
        assert!(threatens(creeper, 225.0, true, true, true));
        assert!(!threatens(creeper, 401.0, true, true, true));
        assert!(threatens(wither, 256.0, false, false, false));
        assert!(!threatens(wither, 2305.0, true, true, true));
    }

    #[test]
    fn states_come_apart() {
        assert_eq!(split_state("minecraft:oak_sign"), ("minecraft:oak_sign", vec![]));
        assert_eq!(
            split_state("minecraft:oak_sign[rotation=8,waterlogged=false]"),
            ("minecraft:oak_sign", vec![("rotation", "8"), ("waterlogged", "false")])
        );
    }
}
