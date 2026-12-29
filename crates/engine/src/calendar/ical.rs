//! iCalendar text (RFC 5545) as a tree that writes back what it read: lines that are not
//! changed come out byte for byte, whether we understand them or not.

const MAX_DEPTH: usize = 8;
const MAX_LINES: usize = 100_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prop {
    /// The line as read, folding included; `None` for one made here.
    raw: Option<String>,
    /// Upper case; empty for a line that could not be read.
    pub name: String,
    pub params: Vec<(String, String)>,
    /// Still escaped.
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Prop(Prop),
    Child(Component),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Component {
    pub name: String,
    pub items: Vec<Item>,
}

impl Prop {
    pub fn new(name: &str, value: impl Into<String>) -> Self {
        Self {
            raw: None,
            name: name.to_owned(),
            params: Vec::new(),
            value: value.into(),
        }
    }

    pub fn with(mut self, param: &str, value: &str) -> Self {
        self.params.push((param.to_owned(), value.to_owned()));
        self
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The value as text.
    pub fn text(&self) -> String {
        unescape(&self.value)
    }

    fn write(&self, out: &mut String) {
        if let Some(raw) = &self.raw {
            out.push_str(raw);
            out.push_str("\r\n");
            return;
        }
        let mut line = self.name.clone();
        for (k, v) in &self.params {
            line.push(';');
            line.push_str(k);
            line.push('=');
            let v: String = v.chars().filter(|c| *c != '"' && !c.is_control()).collect();
            if v.contains([':', ';', ',']) {
                line.push('"');
                line.push_str(&v);
                line.push('"');
            } else {
                line.push_str(&v);
            }
        }
        line.push(':');
        line.extend(self.value.chars().filter(|c| *c != '\r' && *c != '\n'));
        fold(&line, out);
    }
}

/// Lines of at most 75 bytes, never splitting a character.
fn fold(line: &str, out: &mut String) {
    let mut used = 0;
    for c in line.chars() {
        if used + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(c) => out.push(c),
            None => out.push('\\'),
        }
    }
    out
}

/// Splits `NAME;PARAM=value;P2="a:b":value`.
type Line = (String, Vec<(String, String)>, String);

fn parse_line(line: &str) -> Option<Line> {
    let mut quoted = false;
    let mut start = 0;
    let mut parts = Vec::new();
    let mut value = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(&line[start..i]);
                start = i + 1;
            }
            ':' if !quoted => {
                parts.push(&line[start..i]);
                value = Some(&line[i + 1..]);
                break;
            }
            _ => {}
        }
    }
    let value = value?;
    let mut parts = parts.into_iter();
    let name = parts.next()?;
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return None;
    }
    let params = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.replace('"', "")))
        .collect();
    Some((name.to_ascii_uppercase(), params, value.to_owned()))
}

/// The first component of `text`, normally `VCALENDAR`. Tolerant: what cannot be read is
/// kept as it is, and unclosed components are closed.
pub fn parse(text: &str) -> Option<Component> {
    // Logical lines: the unfolded text and the original.
    let mut lines: Vec<(String, String)> = Vec::new();
    for physical in text.split('\n') {
        let physical = physical.strip_suffix('\r').unwrap_or(physical);
        match (physical.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some((joined, raw))) => {
                joined.push_str(rest);
                raw.push_str("\r\n");
                raw.push_str(physical);
            }
            _ if physical.is_empty() => {}
            _ => {
                if lines.len() >= MAX_LINES {
                    return None;
                }
                lines.push((physical.to_owned(), physical.to_owned()));
            }
        }
    }
    let mut stack: Vec<Component> = Vec::new();
    for (joined, raw) in lines {
        let parsed = parse_line(&joined);
        match &parsed {
            Some((name, _, value)) if name == "BEGIN" => {
                if stack.len() >= MAX_DEPTH {
                    return None;
                }
                stack.push(Component::new(&value.trim().to_ascii_uppercase()));
                continue;
            }
            Some((name, _, _)) if name == "END" => {
                let done = stack.pop()?;
                match stack.last_mut() {
                    Some(parent) => parent.items.push(Item::Child(done)),
                    None => return Some(done),
                }
                continue;
            }
            _ => {}
        }
        let Some(current) = stack.last_mut() else {
            continue;
        };
        let (name, params, value) = parsed.unwrap_or_default();
        current.items.push(Item::Prop(Prop {
            raw: Some(raw),
            name,
            params,
            value,
        }));
    }
    while let Some(done) = stack.pop() {
        match stack.last_mut() {
            Some(parent) => parent.items.push(Item::Child(done)),
            None => return Some(done),
        }
    }
    None
}

impl Component {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            items: Vec::new(),
        }
    }

    pub fn write(&self) -> String {
        let mut out = String::new();
        self.write_to(&mut out);
        out
    }

    fn write_to(&self, out: &mut String) {
        out.push_str("BEGIN:");
        out.push_str(&self.name);
        out.push_str("\r\n");
        for item in &self.items {
            match item {
                Item::Prop(p) => p.write(out),
                Item::Child(c) => c.write_to(out),
            }
        }
        out.push_str("END:");
        out.push_str(&self.name);
        out.push_str("\r\n");
    }

    pub fn props<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Prop> {
        self.items.iter().filter_map(move |i| match i {
            Item::Prop(p) if p.name == name => Some(p),
            _ => None,
        })
    }

    pub fn prop(&self, name: &str) -> Option<&Prop> {
        self.items.iter().find_map(|i| match i {
            Item::Prop(p) if p.name == name => Some(p),
            _ => None,
        })
    }

    pub fn text(&self, name: &str) -> String {
        self.prop(name).map(Prop::text).unwrap_or_default()
    }

    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Component> {
        self.items.iter().filter_map(move |i| match i {
            Item::Child(c) if c.name == name => Some(c),
            _ => None,
        })
    }

    /// Adds a property before the first sub-component.
    pub fn add(&mut self, prop: Prop) {
        let at = self
            .items
            .iter()
            .position(|i| matches!(i, Item::Child(_)))
            .unwrap_or(self.items.len());
        self.items.insert(at, Item::Prop(prop));
    }

    /// Replaces every property of that name with `prop`, where the first one was.
    pub fn set(&mut self, prop: Prop) {
        let name = prop.name.clone();
        let at = self
            .items
            .iter()
            .position(|i| matches!(i, Item::Prop(p) if p.name == name));
        match at {
            Some(at) => {
                self.remove(&name);
                self.items.insert(at, Item::Prop(prop));
            }
            None => self.add(prop),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.items
            .retain(|i| !matches!(i, Item::Prop(p) if p.name == name));
    }

    /// Sets a text property, removing it when empty.
    pub fn set_text(&mut self, name: &str, text: &str) {
        if text.is_empty() {
            self.remove(name);
        } else {
            self.set(Prop::new(name, escape(text)));
        }
    }
}
