//! The fittings a takeoff can name (`data/fittings.json`): each type's name, shape, the
//! size fields a table row fills, the takeoff tile's presets, the size copies and the
//! words that name it. [`catalog`] is what other programs read of it (`GET
//! /api/fittings`): names and presets only, never a shop number.

use serde_json::{Map, Value, json};
use std::sync::OnceLock;

/// The port's fittings table, as shipped.
pub const TABLE: &str = include_str!("../data/fittings.json");

fn doc() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| serde_json::from_str(TABLE).expect("data/fittings.json is valid JSON"))
}

/// Every fitting of the table, in its order.
pub fn table() -> &'static [Value] {
    doc()["fittings"].as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// The fitting types a table row cannot build yet.
pub fn not_built() -> Vec<&'static str> {
    doc()["not_built"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// One fitting of the table by its type.
pub fn by_type(typ: &str) -> Option<&'static Map<String, Value>> {
    table().iter().filter_map(Value::as_object).find(|f| f.get("type").and_then(Value::as_str) == Some(typ))
}

fn list<'a>(f: &'a Map<String, Value>, k: &str) -> &'a [Value] {
    f.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// A preset's value as other programs read it: a plain word or number as it is, anything
/// else as text.
fn plain(v: &Value) -> Value {
    match v {
        Value::Array(_) | Value::Object(_) => json!(crate::pipeline::py_str(v)),
        v => v.clone(),
    }
}

/// `GET /api/fittings` (without the program's version): every fitting a takeoff can
/// name - type, name, shape, the second batch's piece mark, its size fields (role ->
/// item key), the tile's presets, the size copies, its words.
pub fn catalog() -> Value {
    let skip = not_built();
    let mut out = Vec::new();
    for f in table().iter().filter_map(Value::as_object) {
        let typ = f.get("type").and_then(Value::as_str).unwrap_or("");
        if skip.contains(&typ) {
            continue;
        }
        let g2 = crate::patterns::gap2::lookup(typ);
        let mut row = Map::new();
        row.insert("type".into(), json!(typ));
        row.insert("label".into(), f.get("label").cloned().unwrap_or(Value::Null));
        row.insert("shape".into(), f.get("shape").cloned().unwrap_or(Value::Null));
        row.insert("mark".into(), json!(g2.map_or("", |g| g.mark)));
        row.insert("gap2".into(), json!(g2.is_some()));
        row.insert(
            "fields".into(),
            Value::Array(list(f, "fields").iter().map(|x| json!({"role": x[0], "key": x[1], "label": x[2], "required": crate::standards::truthy(x.get(3))})).collect()),
        );
        row.insert("defaults".into(), Value::Array(list(f, "defaults").iter().map(|x| json!({"key": x[0], "value": plain(&x[1]), "label": x[2]})).collect()));
        row.insert(
            "copy".into(),
            Value::Array(list(f, "copy").iter().map(|x| json!({"from": x[0], "to": x[1], "label": x.get(2).cloned().unwrap_or(json!(""))})).collect()),
        );
        row.insert("words".into(), Value::Array(list(f, "words").to_vec()));
        row.insert("generic".into(), Value::Array(list(f, "generic").to_vec()));
        if let Some(z) = f.get("zero_ok").filter(|v| crate::standards::truthy(Some(v))) {
            row.insert("zero_ok".into(), z.clone());
        }
        if f.get("zero_auto").is_some_and(|v| crate::standards::truthy(Some(v))) {
            row.insert("zero_auto".into(), json!(true));
        }
        if let Some(b) = f.get("bl_default") {
            row.insert("bl_default".into(), b.clone());
        }
        out.push(Value::Object(row));
    }
    json!({"fittings": out})
}

// ---------------------------------------------------------------------------------------
// Fitting descriptors: one file per fitting (`data/descriptors/<id>.json`) stating what
// the dialog asks for (inputs), what combinations are legal (constraints), what may sit
// on each end and how many pieces of what shape each construction cuts, and WHEN it
// applies. Constraints and `applies_when` are short Python-like expressions over the
// fitting's own inputs, read by a small evaluator that cannot call out: no attribute
// access, no subscripts, no names but the inputs and abs / min / max.
// ---------------------------------------------------------------------------------------

/// The descriptors the port ships: (id, file text).
const DESCRIPTORS: [(&str, &str); 2] = [
    ("offset_boot_rect", include_str!("../data/descriptors/offset_boot_rect.json")),
    ("transition_rect", include_str!("../data/descriptors/transition_rect.json")),
];

pub const SCHEMA_VERSION: i64 = 1;

/// A value an expression works with.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Num(f64),
    Bool(bool),
    Str(String),
    None,
}

impl V {
    pub fn truthy(&self) -> bool {
        match self {
            V::Num(x) => *x != 0.0,
            V::Bool(b) => *b,
            V::Str(s) => !s.is_empty(),
            V::None => false,
        }
    }
    fn num(&self) -> Option<f64> {
        match self {
            V::Num(x) => Some(*x),
            V::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }
    /// A JSON value as an expression reads it.
    pub fn of(v: &Value) -> V {
        match v {
            Value::Number(n) => V::Num(n.as_f64().unwrap_or(0.0)),
            Value::Bool(b) => V::Bool(*b),
            Value::String(s) => V::Str(s.clone()),
            _ => V::None,
        }
    }
    pub fn to_json(&self) -> Value {
        match self {
            V::Num(x) => crate::job::num_value(*x),
            V::Bool(b) => json!(b),
            V::Str(s) => json!(s),
            V::None => Value::Null,
        }
    }
}

/// One node of an expression, named as the Python parser names it (a refusal names the
/// node a descriptor may not use).
#[derive(Clone, Debug)]
enum Node {
    Const(V),
    Name(String),
    BoolOp(bool, Vec<Node>),
    Not(Box<Node>),
    Unary(&'static str, Box<Node>),
    Bin(Box<Node>, &'static str, Box<Node>),
    Compare(Box<Node>, Vec<(&'static str, Node)>),
    Call(Box<Node>, Vec<Node>, bool),
    IfExp(Box<Node>, Box<Node>, Box<Node>),
    /// A construct a descriptor may not use, by its Python node name.
    Other(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Name(String),
    Op(String),
}

fn lex(s: &str) -> Option<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == '_') {
                i += 1;
            }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                i += 1;
                if i < c.len() && (c[i] == '+' || c[i] == '-') {
                    i += 1;
                }
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let t: String = c[st..i].iter().filter(|x| **x != '_').collect();
            out.push(Tok::Num(t.parse().ok()?));
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Name(c[st..i].iter().collect()));
        } else if ch == '\'' || ch == '"' {
            let mut j = i + 1;
            let mut t = String::new();
            while j < c.len() && c[j] != ch {
                if c[j] == '\\' && j + 1 < c.len() {
                    j += 1;
                }
                t.push(c[j]);
                j += 1;
            }
            if j >= c.len() {
                return None;
            }
            out.push(Tok::Str(t));
            i = j + 1;
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if ["**", "//", "==", "!=", "<=", ">=", "<<", ">>"].contains(&two.as_str()) {
                out.push(Tok::Op(two));
                i += 2;
            } else if "+-*/%()<>,.[]{}~&|^:@=".contains(ch) {
                out.push(Tok::Op(ch.to_string()));
                i += 1;
            } else {
                return None;
            }
        }
    }
    Some(out)
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn is_op(&self, o: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(x)) if x == o)
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Some(Tok::Name(x)) if x == k)
    }
    fn eat_op(&mut self, o: &str) -> bool {
        let y = self.is_op(o);
        if y {
            self.i += 1;
        }
        y
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        let y = self.is_kw(k);
        if y {
            self.i += 1;
        }
        y
    }
    fn expr(&mut self) -> Option<Node> {
        let body = self.or_test()?;
        if self.eat_kw("if") {
            let test = self.or_test()?;
            if !self.eat_kw("else") {
                return None;
            }
            let orelse = self.expr()?;
            return Some(Node::IfExp(Box::new(test), Box::new(body), Box::new(orelse)));
        }
        Some(body)
    }
    /// A comma list at the top or in brackets is a tuple.
    fn tuple_or_expr(&mut self) -> Option<Node> {
        let first = self.expr()?;
        if !self.is_op(",") {
            return Some(first);
        }
        let mut xs = vec![first];
        while self.eat_op(",") {
            if self.is_op(")") || self.peek().is_none() {
                break;
            }
            xs.push(self.expr()?);
        }
        Some(Node::Other("Tuple"))
    }
    fn or_test(&mut self) -> Option<Node> {
        let mut xs = vec![self.and_test()?];
        while self.eat_kw("or") {
            xs.push(self.and_test()?);
        }
        Some(if xs.len() == 1 { xs.pop().unwrap() } else { Node::BoolOp(false, xs) })
    }
    fn and_test(&mut self) -> Option<Node> {
        let mut xs = vec![self.not_test()?];
        while self.eat_kw("and") {
            xs.push(self.not_test()?);
        }
        Some(if xs.len() == 1 { xs.pop().unwrap() } else { Node::BoolOp(true, xs) })
    }
    fn not_test(&mut self) -> Option<Node> {
        if self.eat_kw("not") {
            return Some(Node::Not(Box::new(self.not_test()?)));
        }
        self.comparison()
    }
    fn comp_op(&mut self) -> Option<&'static str> {
        for (o, n) in [("==", "Eq"), ("!=", "NotEq"), ("<=", "LtE"), (">=", "GtE"), ("<", "Lt"), (">", "Gt")] {
            if self.eat_op(o) {
                return Some(n);
            }
        }
        if self.eat_kw("in") {
            return Some("In");
        }
        if self.is_kw("not") && matches!(self.t.get(self.i + 1), Some(Tok::Name(x)) if x == "in") {
            self.i += 2;
            return Some("NotIn");
        }
        if self.eat_kw("is") {
            return Some(if self.eat_kw("not") { "IsNot" } else { "Is" });
        }
        None
    }
    fn comparison(&mut self) -> Option<Node> {
        let left = self.bitor()?;
        let mut rest = Vec::new();
        while let Some(op) = self.comp_op() {
            rest.push((op, self.bitor()?));
        }
        Some(if rest.is_empty() { left } else { Node::Compare(Box::new(left), rest) })
    }
    fn bin_level(&mut self, ops: &[(&str, &'static str)], next: fn(&mut Self) -> Option<Node>) -> Option<Node> {
        let mut left = next(self)?;
        'outer: loop {
            for (o, n) in ops {
                if self.eat_op(o) {
                    let right = next(self)?;
                    left = Node::Bin(Box::new(left), n, Box::new(right));
                    continue 'outer;
                }
            }
            return Some(left);
        }
    }
    fn bitor(&mut self) -> Option<Node> {
        self.bin_level(&[("|", "BitOr")], Self::bitxor)
    }
    fn bitxor(&mut self) -> Option<Node> {
        self.bin_level(&[("^", "BitXor")], Self::bitand)
    }
    fn bitand(&mut self) -> Option<Node> {
        self.bin_level(&[("&", "BitAnd")], Self::shift)
    }
    fn shift(&mut self) -> Option<Node> {
        self.bin_level(&[("<<", "LShift"), (">>", "RShift")], Self::arith)
    }
    fn arith(&mut self) -> Option<Node> {
        self.bin_level(&[("+", "Add"), ("-", "Sub")], Self::term)
    }
    fn term(&mut self) -> Option<Node> {
        self.bin_level(&[("*", "Mult"), ("//", "FloorDiv"), ("/", "Div"), ("%", "Mod"), ("@", "MatMult")], Self::factor)
    }
    fn factor(&mut self) -> Option<Node> {
        for (o, n) in [("-", "USub"), ("+", "UAdd"), ("~", "Invert")] {
            if self.eat_op(o) {
                return Some(Node::Unary(n, Box::new(self.factor()?)));
            }
        }
        self.power()
    }
    fn power(&mut self) -> Option<Node> {
        let base = self.atom_expr()?;
        if self.eat_op("**") {
            let exp = self.factor()?;
            return Some(Node::Bin(Box::new(base), "Pow", Box::new(exp)));
        }
        Some(base)
    }
    fn atom_expr(&mut self) -> Option<Node> {
        let mut a = self.atom()?;
        loop {
            if self.eat_op("(") {
                let (mut args, mut kw) = (Vec::new(), false);
                while !self.is_op(")") {
                    if matches!(self.peek(), Some(Tok::Name(_))) && matches!(self.t.get(self.i + 1), Some(Tok::Op(x)) if x == "=") {
                        self.i += 2;
                        kw = true;
                    }
                    args.push(self.expr()?);
                    if !self.eat_op(",") {
                        break;
                    }
                }
                if !self.eat_op(")") {
                    return None;
                }
                a = Node::Call(Box::new(a), args, kw);
            } else if self.eat_op(".") {
                let Some(Tok::Name(_)) = self.peek() else { return None };
                self.i += 1;
                a = Node::Other("Attribute");
            } else if self.eat_op("[") {
                let idx = self.tuple_or_expr()?;
                if !self.eat_op("]") {
                    return None;
                }
                let _ = (a, idx);
                a = Node::Other("Subscript");
            } else {
                return Some(a);
            }
        }
    }
    fn atom(&mut self) -> Option<Node> {
        let t = self.peek()?.clone();
        self.i += 1;
        match t {
            Tok::Num(x) => Some(Node::Const(V::Num(x))),
            Tok::Str(s) => {
                let mut s = s;
                while let Some(Tok::Str(more)) = self.peek().cloned() {
                    self.i += 1;
                    s += &more;
                }
                Some(Node::Const(V::Str(s)))
            }
            Tok::Name(n) => match n.as_str() {
                "True" => Some(Node::Const(V::Bool(true))),
                "False" => Some(Node::Const(V::Bool(false))),
                "None" => Some(Node::Const(V::None)),
                "lambda" => {
                    // lambda [parameters]: body
                    while !self.eat_op(":") {
                        self.peek()?;
                        self.i += 1;
                    }
                    self.expr()?;
                    Some(Node::Other("Lambda"))
                }
                "and" | "or" | "not" | "if" | "else" | "in" | "is" | "for" => None,
                _ => Some(Node::Name(n)),
            },
            Tok::Op(o) if o == "(" => {
                if self.eat_op(")") {
                    return Some(Node::Other("Tuple"));
                }
                let e = self.tuple_or_expr()?;
                if !self.eat_op(")") {
                    return None;
                }
                Some(e)
            }
            Tok::Op(o) if o == "[" => {
                let mut xs = Vec::new();
                while !self.is_op("]") {
                    xs.push(self.expr()?);
                    if !self.eat_op(",") {
                        break;
                    }
                }
                if !self.eat_op("]") {
                    return None;
                }
                Some(Node::Other("List"))
            }
            _ => None,
        }
    }
}

const FUNCS: [&str; 3] = ["abs", "min", "max"];

/// The whitelist walk, node before its parts in the parser's field order.
fn check(n: &Node, names: &[&str]) -> Result<(), String> {
    let bad = |what: &str| Err(format!("{what} is not allowed in a descriptor expression"));
    match n {
        Node::Const(_) => Ok(()),
        Node::Name(x) => {
            if names.contains(&x.as_str()) {
                Ok(())
            } else {
                Err(format!("unknown name {} in expression", repr(x)))
            }
        }
        Node::BoolOp(_, xs) => xs.iter().try_for_each(|x| check(x, names)),
        Node::Not(x) => check(x, names),
        Node::Unary(op, x) => {
            if *op == "Invert" {
                return bad(op);
            }
            check(x, names)
        }
        Node::Bin(a, op, b) => {
            check(a, names)?;
            if !["Add", "Sub", "Mult", "Div", "Mod", "Pow"].contains(op) {
                return bad(op);
            }
            check(b, names)
        }
        Node::Compare(a, rest) => {
            check(a, names)?;
            if let Some((op, _)) = rest.iter().find(|(op, _)| !["Eq", "NotEq", "Lt", "LtE", "Gt", "GtE"].contains(op)) {
                return bad(op);
            }
            rest.iter().try_for_each(|(_, x)| check(x, names))
        }
        Node::Call(f, args, kw) => {
            match f.as_ref() {
                Node::Name(x) if FUNCS.contains(&x.as_str()) => {}
                _ => return Err("only abs(), min() and max() may be called".into()),
            }
            if *kw {
                return Err("keyword arguments are not allowed".into());
            }
            check(f, names)?;
            args.iter().try_for_each(|x| check(x, names))
        }
        Node::IfExp(t, b, e) => {
            check(t, names)?;
            check(b, names)?;
            check(e, names)
        }
        Node::Other(what) => bad(what),
    }
}

fn type_err<T>(what: &str) -> Result<T, String> {
    Err(format!("unsupported operand: {what}"))
}

fn cmp(a: &V, op: &str, b: &V) -> Result<bool, String> {
    if let (Some(x), Some(y)) = (a.num(), b.num()) {
        return Ok(match op {
            "Eq" => x == y,
            "NotEq" => x != y,
            "Lt" => x < y,
            "LtE" => x <= y,
            "Gt" => x > y,
            _ => x >= y,
        });
    }
    if let (V::Str(x), V::Str(y)) = (a, b) {
        return Ok(match op {
            "Eq" => x == y,
            "NotEq" => x != y,
            "Lt" => x < y,
            "LtE" => x <= y,
            "Gt" => x > y,
            _ => x >= y,
        });
    }
    match op {
        "Eq" => Ok(a == b),
        "NotEq" => Ok(a != b),
        _ => type_err("an order between a word and a number"),
    }
}

fn eval(n: &Node, env: &Map<String, Value>) -> Result<V, String> {
    Ok(match n {
        Node::Const(v) => v.clone(),
        Node::Name(x) => V::of(&env[x]),
        Node::BoolOp(and, xs) => {
            let mut last = V::None;
            for x in xs {
                last = eval(x, env)?;
                if last.truthy() != *and {
                    return Ok(last);
                }
            }
            last
        }
        Node::Not(x) => V::Bool(!eval(x, env)?.truthy()),
        Node::Unary(op, x) => {
            let v = eval(x, env)?.num().map_or_else(|| type_err("a word"), Ok)?;
            V::Num(if *op == "USub" { -v } else { v })
        }
        Node::Bin(a, op, b) => {
            let (x, y) = (eval(a, env)?, eval(b, env)?);
            let (Some(p), Some(q)) = (x.num(), y.num()) else { return type_err("a word") };
            V::Num(match *op {
                "Add" => p + q,
                "Sub" => p - q,
                "Mult" => p * q,
                "Div" => {
                    if q == 0.0 {
                        return Err("division by zero".into());
                    }
                    p / q
                }
                "Mod" => {
                    if q == 0.0 {
                        return Err("modulo by zero".into());
                    }
                    let r = p % q;
                    if r != 0.0 && (r < 0.0) != (q < 0.0) { r + q } else { r }
                }
                _ => p.powf(q),
            })
        }
        Node::Compare(a, rest) => {
            let mut left = eval(a, env)?;
            for (op, x) in rest {
                let right = eval(x, env)?;
                if !cmp(&left, op, &right)? {
                    return Ok(V::Bool(false));
                }
                left = right;
            }
            V::Bool(true)
        }
        Node::Call(f, args, _) => {
            let Node::Name(fname) = f.as_ref() else { return Err("only abs(), min() and max() may be called".into()) };
            let vals = args.iter().map(|x| eval(x, env)).collect::<Result<Vec<_>, _>>()?;
            match fname.as_str() {
                "abs" => match vals.as_slice() {
                    [v] => V::Num(v.num().map_or_else(|| type_err("a word"), Ok)?.abs()),
                    _ => return Err("abs() takes exactly one argument".into()),
                },
                f => {
                    if vals.len() < 2 {
                        return Err(format!("{f}() needs two values or more here"));
                    }
                    let mut best = vals[0].clone();
                    for v in &vals[1..] {
                        let better = if f == "min" { cmp(v, "Lt", &best)? } else { cmp(v, "Gt", &best)? };
                        if better {
                            best = v.clone();
                        }
                    }
                    best
                }
            }
        }
        Node::IfExp(t, b, e) => {
            if eval(t, env)?.truthy() {
                eval(b, env)?
            } else {
                eval(e, env)?
            }
        }
        Node::Other(what) => return Err(format!("{what} is not allowed in a descriptor expression")),
    })
}

/// Python's `repr` of a text (the single-quoted form a descriptor error quotes).
fn repr(s: &str) -> String {
    crate::patterns::face_split::py_repr(&json!(s))
}

/// Evaluate a descriptor expression against the inputs' values: a name the fitting
/// does not declare, a call but abs / min / max or any construct the whitelist leaves
/// out is refused (the descriptor fails loudly at load, not as a constraint that never
/// fires).
pub fn eval_expr(expr: &str, values: &Map<String, Value>) -> Result<V, String> {
    let tree = lex(expr)
        .and_then(|t| {
            let mut p = Parser { t, i: 0 };
            let n = p.tuple_or_expr()?;
            (p.i == p.t.len()).then_some(n)
        })
        .ok_or_else(|| format!("cannot parse {}: invalid syntax (<unknown>, line 1)", repr(expr)))?;
    let mut names: Vec<&str> = values.keys().map(String::as_str).collect();
    names.extend(FUNCS);
    check(&tree, &names)?;
    eval(&tree, values)
}

/// The descriptor ids the port ships, sorted.
pub fn available() -> Vec<&'static str> {
    DESCRIPTORS.iter().map(|d| d.0).collect()
}

fn known() -> String {
    available().join(", ")
}

/// One descriptor by id, checked ([`validate`]). An id names a descriptor only when it is
/// one of the shipped ones (lower-case letters, digits and `_`); anything else is unknown.
pub fn load(fitting_id: &str) -> Result<Map<String, Value>, String> {
    let ok = fitting_id.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && fitting_id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    let text = DESCRIPTORS.iter().find(|d| ok && d.0 == fitting_id).map(|d| d.1);
    let Some(text) = text else {
        return Err(format!("no fitting descriptor {} - known: {}", repr(fitting_id), known()));
    };
    let d: Map<String, Value> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    validate(&d, Some(fitting_id))?;
    Ok(d)
}

fn s(v: Option<&Value>) -> &str {
    v.and_then(Value::as_str).unwrap_or("")
}

/// Structural checks, and every expression must compile against the declared inputs.
pub fn validate(d: &Map<String, Value>, fitting_id: Option<&str>) -> Result<(), String> {
    let where_ = fitting_id.map(str::to_string).unwrap_or_else(|| d.get("id").map(crate::pipeline::py_str).unwrap_or_else(|| "?".into()));
    if d.get("schema_version").and_then(Value::as_i64) != Some(SCHEMA_VERSION) || d.get("schema_version").is_some_and(Value::is_boolean) {
        return Err(format!("{where_}: schema_version must be {SCHEMA_VERSION}"));
    }
    if let Some(fid) = fitting_id
        && d.get("id").and_then(Value::as_str) != Some(fid)
    {
        return Err(format!("{where_}: id field {} does not match its filename", crate::patterns::face_split::py_repr(d.get("id").unwrap_or(&Value::Null))));
    }
    for key in ["id", "family", "engine", "inputs", "constructions"] {
        if !d.contains_key(key) {
            return Err(format!("{where_}: missing required key {}", repr(key)));
        }
    }
    let mut keys: Vec<String> = Vec::new();
    for inp in d["inputs"].as_array().into_iter().flatten() {
        for k in ["key", "letter", "label", "units"] {
            if inp.get(k).is_none() {
                return Err(format!("{where_}: input missing {}: {}", repr(k), crate::patterns::face_split::py_repr(inp)));
            }
        }
        let k = crate::pipeline::py_str(&inp["key"]);
        if keys.contains(&k) {
            return Err(format!("{where_}: duplicate input key {}", repr(&k)));
        }
        keys.push(k);
    }
    let probe: Map<String, Value> = keys.iter().map(|k| (k.clone(), json!(1.0))).collect();
    for c in d.get("constraints").and_then(Value::as_array).into_iter().flatten() {
        if c.get("expr").is_none() || c.get("message").is_none() {
            return Err(format!("{where_}: constraint needs expr and message"));
        }
        eval_expr(s(c.get("expr")), &probe)?;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut n_default = 0;
    for con in d["constructions"].as_array().into_iter().flatten() {
        for k in ["id", "pieces", "piece_shapes", "seam"] {
            if con.get(k).is_none() {
                return Err(format!("{where_}: construction missing {}", repr(k)));
            }
        }
        let id = crate::pipeline::py_str(&con["id"]);
        if seen.contains(&id) {
            return Err(format!("{where_}: duplicate construction {}", repr(&id)));
        }
        seen.push(id.clone());
        let n = con["piece_shapes"].as_array().map_or(0, Vec::len);
        if Some(n as f64) != con["pieces"].as_f64() {
            return Err(format!("{where_}/{id}: pieces={} but {n} piece_shapes listed", crate::patterns::face_split::py_repr(&con["pieces"])));
        }
        if let Some(aw) = con.get("applies_when").filter(|v| crate::standards::truthy(Some(v))) {
            eval_expr(s(Some(aw)), &probe)?;
        }
        if crate::standards::truthy(con.get("default")) {
            n_default += 1;
        }
    }
    if n_default != 1 {
        return Err(format!("{where_}: exactly one construction must be default (found {n_default})"));
    }
    Ok(())
}

/// Python's `float()` of an input's value, with its refusal.
fn to_float(v: &Value) -> Result<f64, String> {
    match v {
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0)),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::String(t) => t.trim().parse::<f64>().map_err(|_| format!("could not convert string to float: {}", repr(t))),
        o => Err(format!("float() argument must be a string or a real number, not '{}'", if o.is_array() { "list" } else { "dict" })),
    }
}

/// The fitting's declared inputs read off a job item: a missing optional one takes its
/// default, a missing required one is refused naming the shop's letter.
pub fn input_values(d: &Map<String, Value>, item: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for inp in d["inputs"].as_array().into_iter().flatten() {
        let k = s(inp.get("key"));
        let mut v = item.get(k).cloned().unwrap_or(Value::Null);
        if v.is_null() || v.as_str() == Some("") {
            if inp.get("required").is_none_or(|r| crate::standards::truthy(Some(r))) && inp.get("default").is_none() {
                return Err(format!("{}: missing required input {} ({}, item key {})", s(d.get("id")), s(inp.get("letter")), s(inp.get("label")), repr(k)));
            }
            v = inp.get("default").cloned().unwrap_or(json!(0.0));
        }
        if matches!(s(inp.get("units")), "in" | "deg") {
            v = json!(to_float(&v)?);
        }
        out.insert(k.to_string(), v);
    }
    Ok(out)
}

fn constraint_messages(d: &Map<String, Value>, values: &Map<String, Value>, level: Option<&str>) -> Result<Vec<String>, String> {
    let mut bad = Vec::new();
    for c in d.get("constraints").and_then(Value::as_array).into_iter().flatten() {
        let lv = c.get("level").and_then(Value::as_str);
        let hit = match level {
            None => lv.unwrap_or("error") == "error",
            Some(l) => lv == Some(l),
        };
        if hit && !eval_expr(s(c.get("expr")), values)?.truthy() {
            bad.push(s(c.get("message")).to_string());
        }
    }
    Ok(bad)
}

/// The messages of every broken constraint at level "error".
pub fn check_constraints(d: &Map<String, Value>, values: &Map<String, Value>) -> Result<Vec<String>, String> {
    constraint_messages(d, values, None)
}

/// The messages of every broken constraint at level "warn".
pub fn warnings_for(d: &Map<String, Value>, values: &Map<String, Value>) -> Result<Vec<String>, String> {
    constraint_messages(d, values, Some("warn"))
}

/// Which construction to build: the one asked for (still checked against when it
/// applies), else the first whose `applies_when` holds in file order, else the default.
pub fn pick_construction(d: &Map<String, Value>, values: &Map<String, Value>, requested: Option<&str>) -> Result<Map<String, Value>, String> {
    let cons: Vec<&Map<String, Value>> = d["constructions"].as_array().into_iter().flatten().filter_map(Value::as_object).collect();
    let id = s(d.get("id"));
    let aw_of = |c: &Map<String, Value>| c.get("applies_when").filter(|v| crate::standards::truthy(Some(v))).map(|v| s(Some(v)).to_string());
    if let Some(r) = requested.filter(|r| !r.is_empty()) {
        for c in &cons {
            if s(c.get("id")) == r {
                if let Some(aw) = aw_of(c)
                    && !eval_expr(&aw, values)?.truthy()
                {
                    let why = c.get("applies_when_message").filter(|v| crate::standards::truthy(Some(v))).map(|v| s(Some(v)).to_string()).unwrap_or(aw);
                    return Err(format!("{id}: construction {} does not apply here ({why})", repr(r)));
                }
                return Ok((*c).clone());
            }
        }
        return Err(format!("{id}: unknown construction {}; have {}", repr(r), cons.iter().map(|c| repr(s(c.get("id")))).collect::<Vec<_>>().join(", ")));
    }
    for c in &cons {
        if let Some(aw) = aw_of(c)
            && eval_expr(&aw, values)?.truthy()
        {
            return Ok((*c).clone());
        }
    }
    cons.iter().find(|c| crate::standards::truthy(c.get("default"))).map(|c| (*c).clone()).ok_or_else(|| format!("{id}: no construction applies and none is default"))
}
