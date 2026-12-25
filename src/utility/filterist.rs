//! `Filterist` (Meteorist): the `item` variable of Meteor's Starscript, for expressions that say whether a stack
//! matches by id, count and NBT.
use meteor_client::fancy_regex::Regex;
use meteor_client::starscript::meteor::{compile, run, ss};
use meteor_client::starscript::{Script, Value, ValueMap, Vm};
use meteor_client::{client, inv, utils};
use mod_api::{ClientHost, Compound, ItemStack, Tag};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

thread_local! {
    static CURRENT: RefCell<Option<ItemStack>> = const { RefCell::new(None) };
    /// The NBT of the stacks looked at in this pass; the flag is `standard`.
    static NBT: RefCell<Vec<(ItemStack, bool, Tag)>> = const { RefCell::new(Vec::new()) };
    static PATTERNS: RefCell<HashMap<String, Rc<Regex>>> = RefCell::default();
}

/// The stack an expression is asked about; None outside one, and for an empty stack.
fn current() -> Option<ItemStack> {
    CURRENT.with_borrow(Clone::clone)
}

fn name(host: &dyn ClientHost, stack: &ItemStack) -> String {
    inv::id_of(host, stack.item()).map(|id| utils::names::item(host, &id)).unwrap_or_default()
}

/// `MeteorStarscript.ss.set("item", ..)`.
pub fn init() {
    let item = ValueMap::default();
    item.supply("_toString", |h| match current() {
        None => "null".to_owned().into(),
        Some(s) if s.count() <= 1 => name(h, &s).into(),
        Some(s) => format!("{} {}x", name(h, &s), s.count()).into(),
    });
    item.supply("id", |h| current().and_then(|s| inv::id_of(h, s.item())).unwrap_or_default().into());
    item.supply("name", |h| current().map(|s| name(h, &s)).unwrap_or_default().into());
    item.supply("count", |_| Value::Number(current().map_or(0.0, |s| f64::from(s.count()))));
    item.supply("durability", |h| Value::Number(current().and_then(|s| inv::durability_left(h, &s)).map_or(0.0, f64::from)));
    item.supply("max_durability", |h| Value::Number(current().map_or(0.0, |s| f64::from(inv::max_damage(h, &s)))));
    item.set("nbt", view(true));
    item.set("nbt_verbose", view(false));
    item.function("matches", |vm, args| matches_nbt(vm, args, true));
    ss().set("item", item);
}

fn view(standard: bool) -> ValueMap {
    let map = ValueMap::default();
    map.supply("_toString", move |h| text(h, standard).into());
    map.function("path", move |vm, args| lookup(vm, args, standard));
    map.function("matches", move |vm, args| matches_nbt(vm, args, standard));
    map
}

/// The script must give exactly "true" for the stack to match.
pub fn evaluate(host: &dyn ClientHost, script: &Script, stack: Option<&ItemStack>, caller: &'static str) -> bool {
    CURRENT.set(stack.cloned());
    let result = run(host, script, caller);
    CURRENT.set(None);
    result.as_deref() == Some("true")
}

/// An expression with its compiled script, made again when the text changes.
#[derive(Default)]
pub struct Expression(RefCell<Option<(String, Option<Rc<Script>>)>>);

impl Expression {
    pub fn matches(&self, host: &dyn ClientHost, source: &str, stack: Option<&ItemStack>, caller: &'static str) -> bool {
        if source.trim().is_empty() {
            return false;
        }
        let known = self.0.borrow().as_ref().filter(|c| c.0 == source).map(|c| c.1.clone());
        let script = known.unwrap_or_else(|| {
            let script = compile(source, caller);
            *self.0.borrow_mut() = Some((source.to_owned(), script.clone()));
            script
        });
        script.is_some_and(|s| evaluate(host, &s, stack, caller))
    }
}

/// To be called at the start of each matching pass.
pub fn clear_nbt_cache() {
    NBT.with_borrow_mut(Vec::clear);
}

fn text(host: &dyn ClientHost, standard: bool) -> String {
    nbt(host, standard).map(|t| client::to_snbt(&t)).unwrap_or_default()
}

/// `getNbtTag`: as `ItemStack.CODEC` writes the stack, or with every component it has, its item's own included.
fn nbt(host: &dyn ClientHost, standard: bool) -> Option<Tag> {
    let stack = current()?;
    let known = NBT.with_borrow(|n| n.iter().find(|(s, st, _)| *st == standard && *s == stack).map(|(_, _, t)| t.clone()));
    if known.is_some() {
        return known;
    }
    let tag = if standard {
        client::parse_snbt(&host.item_to_snbt(&stack)?)?
    } else {
        let mut components = Compound::new();
        for id in client::component_ids() {
            if let Some(tag) = inv::component(host, &stack, id) {
                components.insert((*id).into(), tag);
            }
        }
        // what a mod added
        if let Some(own) = stack.components() {
            for (k, v) in own.as_nbt().iter() {
                if !k.to_string_lossy().starts_with('!') && components.get(k).is_none() {
                    components.insert(k.clone(), v.clone());
                }
            }
        }
        let mut whole = Compound::new();
        whole.insert("id".into(), Tag::String(inv::id_of(host, stack.item())?.as_str().into()));
        whole.insert("count".into(), Tag::Int(stack.count() as i32));
        whole.insert("components".into(), Tag::Compound(components));
        Tag::Compound(whole)
    };
    NBT.with_borrow_mut(|n| n.push((stack, standard, tag.clone())));
    Some(tag)
}

fn lookup(vm: &mut Vm, args: usize, standard: bool) -> Result<Value, String> {
    if args != 1 {
        return Err(format!("item.nbt.path()/item.nbt_verbose.path() requires 1 argument, got {args}."));
    }
    let path = vm.pop_string(
        "Argument to item.nbt.path()/item.nbt_verbose.path() needs to be a string, e.g. \"components.\"minecraft:food\".\"",
    )?;
    let Some(tag) = nbt(vm.host, standard) else { return Ok(Value::Null) };
    let found = client::nbt_path(&path, &tag).map_err(|(key, args, at)| {
        let reason = fill(&vm.host.translate(key).unwrap_or_else(|| key.to_owned()), &args);
        format!("Invalid NBT path: {}", syntax_error(&reason, &path, at))
    })?;
    let Some(first) = found.first().cloned() else { return Ok(Value::Null) };
    let map = ValueMap::default();
    let texts: Rc<[String]> = found.iter().map(client::to_snbt).collect();
    map.set("_toString", texts.join(", "));
    map.set("number", number(&first).map_or(Value::Null, Value::Number));
    map.set("string", if let Tag::String(s) = &first { s.to_string_lossy().to_string().into() } else { Value::Null });
    map.function("matches", move |vm, args| {
        if args != 1 {
            return Err(format!("item.nbt.path().matches() requires 1 argument, got {args}."));
        }
        let regex = pattern(&vm.pop_string("Argument to item.nbt.path().matches() needs to be a string.")?)?;
        Ok(Value::Bool(texts.iter().any(|t| regex.is_match(t).unwrap_or(false))))
    });
    Ok(map.into())
}

fn number(tag: &Tag) -> Option<f64> {
    Some(match tag {
        Tag::Byte(v) => f64::from(*v as i8),
        Tag::Short(v) => f64::from(*v),
        Tag::Int(v) => f64::from(*v),
        Tag::Long(v) => *v as f64,
        Tag::Float(bits) => f64::from(f32::from_bits(*bits)),
        Tag::Double(bits) => f64::from_bits(*bits),
        _ => return None,
    })
}

fn matches_nbt(vm: &mut Vm, args: usize, standard: bool) -> Result<Value, String> {
    if args != 1 {
        return Err(format!("item.nbt.matches() requires 1 argument, got {args}."));
    }
    let regex = pattern(&vm.pop_string("Argument to item.nbt.matches() needs to be a string.")?)?;
    Ok(Value::Bool(regex.is_match(&text(vm.host, standard)).unwrap_or(false)))
}

/// `Pattern.compile(regex, CASE_INSENSITIVE | DOTALL)`.
fn pattern(source: &str) -> Result<Rc<Regex>, String> {
    if let Some(known) = PATTERNS.with_borrow(|p| p.get(source).cloned()) {
        return Ok(known);
    }
    let regex = Regex::new(&format!("(?is){source}")).map_err(|e| format!("Invalid regex: {e}"))?;
    let regex = Rc::new(regex);
    PATTERNS.with_borrow_mut(|p| p.insert(source.to_owned(), regex.clone()));
    Ok(regex)
}

/// A translation's `%s`, one after the other.
fn fill(text: &str, args: &[String]) -> String {
    args.iter().fold(text.to_owned(), |t, a| t.replacen("%s", a, 1))
}

/// `CommandSyntaxException.getMessage`: the reason, and the ten characters before the place.
fn syntax_error(reason: &str, input: &str, at: usize) -> String {
    let before: Vec<char> = input.get(..at).unwrap_or(input).chars().collect();
    let start = before.len().saturating_sub(10);
    let dots = if start > 0 { "..." } else { "" };
    let context: String = before[start..].iter().collect();
    format!("{reason} at position {}: {dots}{context}<--[HERE]", before.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_error_shows_the_place() {
        assert_eq!(syntax_error("Bad", "a.b", 2), "Bad at position 2: a.<--[HERE]");
        assert_eq!(syntax_error("Bad", "components.food", 11), "Bad at position 11: ...omponents.<--[HERE]");
    }
    #[test]
    fn fill_puts_the_arguments_in_order() {
        assert_eq!(fill("Expected '%s' or '%s'", &["a".to_owned(), "b".to_owned()]), "Expected 'a' or 'b'");
        assert_eq!(fill("Plain", &[]), "Plain");
    }
}
