//! A strict reader for the `.usda` text that msc writes, to check that an
//! output is well-formed and consistent whatever the input was.
//!
//! It reads only the part of the format that msc uses and rejects everything
//! else. It is not a USD implementation (ADR 0002).

use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Word(String),
    Text(String),
    Asset(String),
    Path(String),
    List(Vec<Value>),
    Tuple(Vec<Value>),
}

impl Value {
    pub fn items(&self) -> &[Value] {
        match self {
            Self::List(v) | Self::Tuple(v) => v,
            _ => &[],
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    fn walk(&self, visit: &mut impl FnMut(&Value)) {
        visit(self);
        for item in self.items() {
            item.walk(visit);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Property {
    pub type_name: String,
    /// With `.connect` or `.timeSamples` when it is one of those.
    pub name: String,
    pub value: Option<Value>,
    pub samples: Vec<(f64, Value)>,
    pub metadata: Vec<(String, Value)>,
}

#[derive(Debug, Clone, Default)]
pub struct Prim {
    pub type_name: String,
    pub name: String,
    pub properties: Vec<Property>,
    pub children: Vec<Prim>,
}

impl Prim {
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.properties
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| p.value.as_ref())
    }

    pub fn numbers(&self, name: &str) -> Vec<f64> {
        self.value(name)
            .map(|v| v.items().iter().filter_map(Value::number).collect())
            .unwrap_or_default()
    }

    /// This prim and those below it, with their paths.
    pub fn walk<'a>(&'a self, parent: &str, visit: &mut impl FnMut(&'a Prim, &str)) {
        let path = format!("{parent}/{}", self.name);
        visit(self, &path);
        for child in &self.children {
            child.walk(&path, visit);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Layer {
    pub metadata: Vec<(String, Value)>,
    pub prims: Vec<Prim>,
}

impl Layer {
    /// All prims with their paths.
    pub fn all(&self) -> Vec<(String, &Prim)> {
        let mut out = Vec::new();
        for prim in &self.prims {
            prim.walk("", &mut |p, path| out.push((path.to_string(), p)));
        }
        out
    }

    pub fn of_type(&self, type_name: &str) -> Vec<&Prim> {
        self.all()
            .into_iter()
            .map(|(_, p)| p)
            .filter(|p| p.type_name == type_name)
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Punct(char),
    Word(String),
    Text(String),
    Asset(String),
    Path(String),
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let body = text
        .strip_prefix("#usda 1.0\n")
        .ok_or("no `#usda 1.0` header")?;
    let mut out = Vec::new();
    let mut rest = body;
    let until = |s: &str, end: &str, what: &str| {
        s.find(end)
            .ok_or_else(|| format!("unterminated {what}: {}", head(s)))
    };
    while let Some(c) = rest.chars().next() {
        match c {
            ' ' | '\n' => rest = &rest[1..],
            '(' | ')' | '[' | ']' | '{' | '}' | '=' | ',' => {
                out.push(Token::Punct(c));
                rest = &rest[1..];
            }
            '"' => {
                let mut end = None;
                let mut escaped = false;
                for (i, c) in rest.char_indices().skip(1) {
                    if c.is_ascii_control() {
                        return Err(format!("control character {c:?} in a string"));
                    }
                    match c {
                        _ if escaped => escaped = false,
                        '\\' => escaped = true,
                        '"' => {
                            end = Some(i);
                            break;
                        }
                        _ => {}
                    }
                }
                let end = end.ok_or_else(|| format!("unterminated string: {}", head(rest)))?;
                out.push(Token::Text(rest[1..end].to_string()));
                rest = &rest[end + 1..];
            }
            '@' => {
                let (open, inner) = match rest.strip_prefix("@@@") {
                    Some(inner) => ("@@@", inner),
                    None => ("@", &rest[1..]),
                };
                let end = if open == "@" {
                    until(inner, open, "asset path")?
                } else {
                    // `\@@@` stands for `@@@` inside the path.
                    let hidden = inner.replace("\\@@@", "____");
                    until(&hidden, open, "asset path")?
                };
                let path = &inner[..end];
                if path.chars().any(char::is_control) {
                    return Err(format!("control character in the asset path {path:?}"));
                }
                out.push(Token::Asset(path.to_string()));
                rest = &inner[end + open.len()..];
            }
            '<' => {
                let end = until(rest, ">", "path")?;
                out.push(Token::Path(rest[1..end].to_string()));
                rest = &rest[end + 1..];
            }
            _ => {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || "_:.+-!".contains(c)))
                    .unwrap_or(rest.len());
                if end == 0 {
                    return Err(format!("unexpected character: {}", head(rest)));
                }
                out.push(Token::Word(rest[..end].to_string()));
                rest = &rest[end..];
            }
        }
    }
    Ok(out)
}

fn head(s: &str) -> String {
    s.chars().take(60).collect()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Result<Token, String> {
        let token = self.peek().cloned().ok_or("unexpected end of the file")?;
        self.pos += 1;
        Ok(token)
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(&Token::Punct(c));
        self.pos += usize::from(found);
        found
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        match self.next()? {
            Token::Punct(p) if p == c => Ok(()),
            other => Err(format!("expected {c:?}, found {other:?}")),
        }
    }

    fn word(&mut self) -> Result<String, String> {
        match self.next()? {
            Token::Word(w) => Ok(w),
            other => Err(format!("expected a word, found {other:?}")),
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        Ok(match self.next()? {
            Token::Text(s) => Value::Text(s),
            Token::Asset(s) => Value::Asset(s),
            Token::Path(s) => Value::Path(s),
            Token::Word(w) => match w.as_str() {
                "true" | "false" => Value::Word(w),
                _ => Value::Number(
                    w.parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .ok_or_else(|| format!("{w:?} is not a finite number"))?,
                ),
            },
            Token::Punct('[') => Value::List(self.items(']')?),
            Token::Punct('(') => Value::Tuple(self.items(')')?),
            other => return Err(format!("expected a value, found {other:?}")),
        })
    }

    fn items(&mut self, end: char) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        while !self.eat(end) {
            out.push(self.value()?);
            if !self.eat(',') {
                self.expect(end)?;
                break;
            }
        }
        Ok(out)
    }

    /// `( [prepend] key = value ... )`, when there is one.
    fn metadata(&mut self) -> Result<Vec<(String, Value)>, String> {
        let mut out = Vec::new();
        if self.eat('(') {
            while !self.eat(')') {
                let mut key = self.word()?;
                if key == "prepend" {
                    key = self.word()?;
                }
                self.expect('=')?;
                out.push((key, self.value()?));
            }
        }
        Ok(out)
    }

    fn property(&mut self) -> Result<Property, String> {
        let mut type_name = self.word()?;
        while type_name == "uniform" || type_name == "custom" {
            type_name = self.word()?;
        }
        if self.eat('[') {
            self.expect(']')?;
            type_name += "[]";
        }
        let mut property = Property {
            type_name,
            name: self.word()?,
            ..Property::default()
        };
        if self.eat('=') {
            if property.name.ends_with(".timeSamples") {
                self.expect('{')?;
                while !self.eat('}') {
                    let key = self.word()?;
                    let time = key
                        .strip_suffix(':')
                        .and_then(|t| t.parse::<f64>().ok())
                        .filter(|t| t.is_finite())
                        .ok_or_else(|| format!("bad time {key:?}"))?;
                    property.samples.push((time, self.value()?));
                    self.expect(',')?;
                }
            } else {
                property.value = Some(self.value()?);
            }
        }
        property.metadata = self.metadata()?;
        Ok(property)
    }

    fn prim(&mut self) -> Result<Prim, String> {
        let type_name = self.word()?;
        let Token::Text(name) = self.next()? else {
            return Err(format!("a {type_name} prim without a name"));
        };
        let mut prim = Prim {
            type_name,
            name,
            ..Prim::default()
        };
        self.metadata()?;
        self.expect('{')?;
        while !self.eat('}') {
            if self.peek() == Some(&Token::Word("def".into())) {
                self.pos += 1;
                prim.children.push(self.prim()?);
            } else {
                prim.properties.push(self.property()?);
            }
        }
        Ok(prim)
    }
}

/// Reads `text`.
pub fn parse(text: &str) -> Result<Layer, String> {
    let mut p = Parser {
        tokens: tokens(text)?,
        pos: 0,
    };
    let mut layer = Layer {
        metadata: p.metadata()?,
        prims: Vec::new(),
    };
    while p.peek().is_some() {
        match p.word()?.as_str() {
            "def" => layer.prims.push(p.prim()?),
            other => return Err(format!("expected `def`, found {other:?}")),
        }
    }
    Ok(layer)
}

/// Reads `text` and checks what a USD reader relies on: valid and unique
/// names, targets that exist, and arrays that fit together.
pub fn check(text: &str) -> Result<Layer, String> {
    let layer = parse(text)?;
    let time = |key: &str| {
        let value = layer.metadata.iter().find(|(k, _)| k == key);
        value.and_then(|(_, v)| v.number())
    };
    if time("startTimeCode") > time("endTimeCode") {
        return Err("startTimeCode is after endTimeCode".into());
    }
    let all = layer.all();
    let mut paths = HashSet::new();
    for (path, prim) in &all {
        let valid = prim
            .name
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && prim
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err(format!("{path}: bad prim name"));
        }
        if !paths.insert(path.as_str()) {
            return Err(format!("{path}: two prims with this path"));
        }
    }
    for (path, prim) in &all {
        let in_prim = |message: String| format!("{path}: {message}");
        for p in &prim.properties {
            let mut problem = None;
            for v in p.value.iter().chain(p.samples.iter().map(|(_, v)| v)) {
                v.walk(&mut |v| match v {
                    Value::Path(target) => {
                        let prim = target.split('.').next().unwrap_or_default();
                        if !paths.contains(prim) {
                            problem = Some(format!("{} points at nothing: <{target}>", p.name));
                        }
                    }
                    Value::Number(n)
                        if p.type_name.starts_with("int")
                            && (n.fract() != 0.0 || i32::try_from(*n as i64).is_err()) =>
                    {
                        problem = Some(format!("{} has {n}, which is not an int", p.name));
                    }
                    _ => {}
                });
            }
            if !p.samples.windows(2).all(|w| w[0].0 < w[1].0) {
                problem = Some(format!("{} times are not increasing", p.name));
            }
            if let Some(problem) = problem {
                return Err(in_prim(problem));
            }
        }
        if prim.type_name == "Mesh" {
            check_mesh(prim).map_err(in_prim)?;
        }
    }
    // Joint indices fit the skeleton they are bound to.
    for (path, prim) in &all {
        let Some(Value::Path(target)) = prim.value("skel:skeleton") else {
            continue;
        };
        let skeleton = all.iter().find(|(p, _)| p == target).map(|(_, s)| *s);
        let joints = skeleton.map_or(0, |s| s.value("joints").map_or(0, |v| v.items().len()));
        if prim
            .numbers("primvars:skel:jointIndices")
            .iter()
            .any(|&j| j < 0.0 || j as usize >= joints)
        {
            return Err(format!("{path}: a joint index is not in the skeleton"));
        }
    }
    drop(all);
    Ok(layer)
}

fn check_mesh(mesh: &Prim) -> Result<(), String> {
    let points = mesh.value("points").map_or(0, |v| v.items().len());
    let counts = mesh.numbers("faceVertexCounts");
    let indices = mesh.numbers("faceVertexIndices");
    if counts.iter().any(|&c| c < 3.0) {
        return Err("a face has fewer than 3 vertices".into());
    }
    if counts.iter().sum::<f64>() as usize != indices.len() {
        return Err("faceVertexCounts do not add up to faceVertexIndices".into());
    }
    let within = |values: &[f64], n: usize| values.iter().all(|&i| i >= 0.0 && (i as usize) < n);
    if !within(&indices, points) {
        return Err("faceVertexIndices use a missing point".into());
    }
    if mesh.value("normals").map_or(0, |v| v.items().len()) != indices.len() {
        return Err("normals do not match the face corners".into());
    }
    for p in &mesh.properties {
        let Some(name) = p.name.strip_suffix(":indices") else {
            continue;
        };
        let uvs = mesh.value(name).map_or(0, |v| v.items().len());
        let ids = mesh.numbers(&p.name);
        if ids.len() != indices.len() || !within(&ids, uvs) {
            return Err(format!("{} do not fit {name}", p.name));
        }
    }
    for subset in mesh.children.iter().filter(|c| c.type_name == "GeomSubset") {
        if !within(&subset.numbers("indices"), counts.len()) {
            return Err(format!("{} uses a missing face", subset.name));
        }
    }
    if let Some(p) = mesh
        .properties
        .iter()
        .find(|p| p.name == "primvars:skel:jointWeights")
    {
        let size = p
            .metadata
            .iter()
            .find(|(k, _)| k == "elementSize")
            .and_then(|(_, v)| v.number())
            .ok_or("no elementSize")? as usize;
        let weights = mesh.numbers(&p.name);
        if weights.len() != points * size
            || mesh.numbers("primvars:skel:jointIndices").len() != weights.len()
        {
            return Err("skin weights do not match the points".into());
        }
        if weights
            .chunks(size.max(1))
            .any(|w| w.iter().any(|w| *w < 0.0) || (w.iter().sum::<f64>() - 1.0).abs() > 1e-4)
        {
            return Err("the weights of a point do not add up to 1".into());
        }
    }
    Ok(())
}
