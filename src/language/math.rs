//! Bounded, typed arithmetic. Bind global lengths when compiling a formula and
//! leave only formal arguments and the integer comprehension variable open.
use super::{dim, Argument, Length, Result, Vars};

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Length,
    Integer,
}
#[derive(Clone)]
enum Op {
    Value(i64),
    Param(usize),
    Index,
    Enter(usize),
    Local(usize),
    Leave,
    IfLess,
    Min,
    Max,
    Negate,
    Sine,
    Cosine,
    RaisedCos,
    Scale,
    Binary(u8),
}

pub(super) const GUIDE:&str = "fn span(r,margin) = max(1mm,cosDeg(r,tilt)-margin)\nDefine before use. Length functions accept length arguments and return one length. sinDeg(r,angle) and cosDeg(r,angle) take a degree literal or angle parameter. min(a,b), max(a,b) and ifLess(a,b,lower,otherwise) evaluate all length arguments. Calls expand within the 256 operation limit.\n";

pub(super) struct Function {
    arity: usize,
    body: Formula,
}
impl Function {
    pub fn compile(name: &str, body: &str, vars: &Vars) -> Result<Self> {
        if matches!(
            name,
            "cosTurn"
                | "sinTurn"
                | "raisedCos"
                | "scale"
                | "min"
                | "max"
                | "ifLess"
                | "cosDeg"
                | "sinDeg"
        ) {
            return Err(format!("reserved function name {name}"));
        }
        let (head, expr) = body
            .split_once('=')
            .ok_or("use fn name(x,y) = length expression")?;
        let params = super::assembly::params(head.trim())?;
        if params.is_empty() {
            return Err("use length for a constant".into());
        }
        Ok(Self {
            arity: params.len(),
            body: Formula::compile(expr, vars, &params, None)?,
        })
    }
}

#[derive(Clone)]
pub(super) struct Formula(Vec<(Op, Unit)>);
impl Formula {
    pub fn constant(x: Length) -> Self {
        Self(vec![(Op::Value(x.nm()), Unit::Length)])
    }
    pub fn compile(
        text: &str,
        vars: &Vars,
        params: &[String],
        index: Option<&str>,
    ) -> Result<Self> {
        let mut p = Parser {
            rest: text,
            vars,
            params,
            index,
            code: Vec::new(),
        };
        let unit = p.parse(0, 0)?;
        if !p.rest.is_empty() {
            return Err(format!("unexpected expression tail {:?}", p.rest));
        }
        if unit != Unit::Length {
            return Err(format!("expected a length with mm or um units, got {text:?}. Even zero requires units, e.g. 0mm"));
        }
        Ok(Self(p.code))
    }
    pub fn value(&self, args: &[Argument], index: i64) -> Result<Length> {
        let mut stack: Vec<i64> = Vec::with_capacity(8);
        let mut bases = Vec::new();
        for (op, unit) in &self.0 {
            let n = match op {
                Op::Value(x) => *x,
                Op::Param(i) => match args[*i] {
                    Argument::Length(x) => x.nm(),
                    Argument::Color(_) => return Err("color parameter used as a length".into()),
                },
                Op::Index => index,
                Op::Enter(count) => {
                    bases.push(stack.len() - count);
                    continue;
                }
                Op::Local(i) => stack[bases.last().expect("function arguments") + i],
                Op::Leave => {
                    let value = stack.pop().expect("function result");
                    stack.truncate(bases.pop().expect("function arguments"));
                    value
                }
                Op::IfLess => {
                    let [a, b, yes, no] =
                        stack[stack.len() - 4..].try_into().expect("four lengths");
                    stack.truncate(stack.len() - 4);
                    if a < b {
                        yes
                    } else {
                        no
                    }
                }
                Op::Min | Op::Max => {
                    let b = stack.pop().expect("second length");
                    let a = stack.pop().expect("first length");
                    if matches!(op, Op::Min) {
                        a.min(b)
                    } else {
                        a.max(b)
                    }
                }
                Op::Scale => {
                    // An explicit rounded ratio. Ordinary division stays exact.
                    let d = i128::from(stack.pop().expect("scale denominator"));
                    let n = i128::from(stack.pop().expect("scale numerator"));
                    let x = i128::from(stack.pop().expect("length")) * n;
                    if d <= 0 {
                        return Err("scale needs a positive denominator".into());
                    }
                    i64::try_from((x + x.signum() * (d / 2)) / d).map_err(|_| "length overflow")?
                }
                Op::Sine | Op::Cosine | Op::RaisedCos => {
                    let power = if matches!(op, Op::RaisedCos) {
                        let p = stack.pop().expect("cosine exponent");
                        if !(1..=128).contains(&p) {
                            return Err("raisedCos needs an integer power from 1 to 128".into());
                        }
                        p as i32
                    } else {
                        1
                    };
                    let denominator = stack.pop().expect("turn denominator");
                    let numerator = stack.pop().expect("turn numerator");
                    let radius = Length::nanometres(stack.pop().expect("amplitude"))?.nm();
                    if denominator <= 0 {
                        return Err("turn denominator must be positive".into());
                    }
                    let angle = std::f64::consts::TAU * numerator.rem_euclid(denominator) as f64
                        / denominator as f64;
                    let scale = match op {
                        Op::Sine => angle.sin(),
                        Op::RaisedCos => ((1. + angle.cos()) * 0.5).powi(power),
                        _ => angle.cos(),
                    };
                    (radius as f64 * scale).round() as i64
                }
                Op::Negate => -stack.pop().expect("unary operand"),
                Op::Binary(op) => {
                    let b = stack.pop().expect("right operand");
                    let a: i64 = stack.pop().expect("left operand");
                    match op {
                        b'+' => a + b,
                        b'-' => a - b,
                        b'*' => a.checked_mul(b).ok_or("length overflow")?,
                        b'/' => {
                            if b == 0 {
                                return Err("division by zero".into());
                            }
                            if a % b != 0 {
                                return Err(if *unit == Unit::Length {
                                    format!("{a} nm / {b} requires a fractional nanometre. Use scale(length,{}, {}) to round explicitly", b.signum(), b.unsigned_abs())
                                } else {
                                    "integer division requires a whole result".into()
                                });
                            }
                            a / b
                        }
                        _ => unreachable!(),
                    }
                }
            };
            match unit {
                Unit::Length => {
                    // A ratio such as w*999/1000 can temporarily exceed the design
                    // extent. Bound intermediates before the next add, sub or neg.
                    if n.unsigned_abs() >= 1 << 53 {
                        return Err("length overflow".into());
                    }
                }
                Unit::Integer => {
                    i32::try_from(n).map_err(|_| "integer scale out of bounds")?;
                }
            }
            stack.push(n);
        }
        Length::nanometres(stack[0])
    }
}
pub(super) fn length(s: &str, vars: &Vars) -> Result<Length> {
    Formula::compile(s, vars, &[], None)?.value(&[], 0)
}

struct Parser<'a> {
    rest: &'a str,
    vars: &'a Vars,
    params: &'a [String],
    index: Option<&'a str>,
    code: Vec<(Op, Unit)>,
}
impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        self.rest = self.rest.trim_start();
        self.rest.as_bytes().first().copied()
    }
    fn push(&mut self, op: Op, unit: Unit) -> Result<Unit> {
        if self.code.len() >= 256 {
            return Err("expression exceeds 256 operations".into());
        }
        self.code.push((op, unit));
        Ok(unit)
    }
    // Expand previous declarations through push() to bound work even when a
    // function calls another one many times. Evaluate each argument once.
    fn call(&mut self, name: &str, depth: usize) -> Result<Unit> {
        use Unit::Length;
        if matches!(name, "sinDeg" | "cosDeg") {
            self.rest = &self.rest[1..];
            if self.parse(0, depth + 1)? != Length || self.peek() != Some(b',') {
                return Err(format!("use {name}(length, angle)"));
            }
            let (angle, tail) = self.rest[1..]
                .split_once(')')
                .ok_or("missing angle or closing parenthesis")?;
            let angle = super::fields::rotation_angle(angle.trim(), self.vars)?;
            self.rest = tail;
            self.push(Op::Value(i64::from(angle)), Unit::Integer)?;
            self.push(Op::Value(360_000), Unit::Integer)?;
            return self.push(
                if name == "sinDeg" {
                    Op::Sine
                } else {
                    Op::Cosine
                },
                Length,
            );
        }
        let count = match name {
            "ifLess" => 4,
            "min" | "max" => 2,
            _ => {
                self.vars
                    .functions
                    .get(name)
                    .ok_or_else(|| format!("unknown length function {name}. Define it before use"))?
                    .arity
            }
        };
        for i in 0..count {
            self.rest = &self.rest[1..];
            let sep = if i + 1 == count { b')' } else { b',' };
            if self.parse(0, depth + 1)? != Length || self.peek() != Some(sep) {
                return Err(format!("{name} expects {count} lengths"));
            }
        }
        self.rest = &self.rest[1..];
        match name {
            "ifLess" => self.push(Op::IfLess, Length),
            "min" => self.push(Op::Min, Length),
            "max" => self.push(Op::Max, Length),
            _ => {
                self.push(Op::Enter(count), Length)?;
                for (op, unit) in &self.vars.functions[name].body.0 {
                    let op = match op {
                        Op::Param(i) => Op::Local(*i),
                        _ => op.clone(),
                    };
                    self.push(op, *unit)?;
                }
                self.push(Op::Leave, Length)
            }
        }
    }

    fn parse(&mut self, min: u8, depth: usize) -> Result<Unit> {
        use Unit::*;
        if depth > 32 {
            return Err("expression nesting exceeds 32".into());
        }
        let mut lhs = match self.peek().ok_or("missing operand")? {
            sign @ (b'-' | b'+') => {
                self.rest = &self.rest[1..];
                let k = self.parse(3, depth + 1)?;
                if sign == b'-' {
                    self.push(Op::Negate, k)?;
                }
                k
            }
            b'(' => {
                self.rest = &self.rest[1..];
                let k = self.parse(0, depth + 1)?;
                self.rest = self
                    .rest
                    .strip_prefix(')')
                    .ok_or("missing closing parenthesis")?;
                k
            }
            _ => {
                let n = self
                    .rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
                    .count();
                if n == 0 {
                    return Err("expected an expression operand".into());
                }
                let (token, tail) = self.rest.split_at(n);
                self.rest = tail;
                if matches!(token, "cosTurn" | "sinTurn" | "raisedCos" | "scale")
                    && self.peek() == Some(b'(')
                {
                    let hint="use scale(length,i,n), cosTurn(length,i,n), sinTurn(length,i,n) or raisedCos(length,i,n,power) with integer fractions";
                    let op = match token {
                        "scale" => Op::Scale,
                        "sinTurn" => Op::Sine,
                        "raisedCos" => Op::RaisedCos,
                        _ => Op::Cosine,
                    };
                    let n = if matches!(op, Op::RaisedCos) { 4 } else { 3 };
                    for i in 0..n {
                        self.rest = &self.rest[1..];
                        let unit = if i == 0 { Length } else { Integer };
                        let sep = if i + 1 == n { b')' } else { b',' };
                        if self.parse(0, depth + 1)? != unit || self.peek() != Some(sep) {
                            return Err(hint.into());
                        }
                    }
                    self.rest = &self.rest[1..];
                    self.push(op, Length)?
                } else if self.peek() == Some(b'(') {
                    self.call(token, depth)?
                } else if Some(token) == self.index {
                    self.push(Op::Index, Integer)?
                } else if let Some(i) = self.params.iter().position(|s| s == token) {
                    self.push(Op::Param(i), Length)?
                } else if token.bytes().all(|b| b.is_ascii_digit()) {
                    self.push(Op::Value(token.parse::<i32>().map_err(|_|"invalid integer scale")? as i64),Integer)?
                } else {
                    self.push(Op::Value(dim(token, self.vars)?.nm()), Length)?
                }
            }
        };
        while let Some(op) = self.peek() {
            let prec = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.rest = &self.rest[1..];
            let rhs = self.parse(prec + 1, depth + 1)?;
            let result = match op {
                b'+' | b'-' if lhs == rhs => lhs,
                b'*' if lhs == Integer => rhs,
                b'*' | b'/' if rhs == Integer => lhs,
                _ => return Err(
                    "incompatible units: add or subtract like units, scale a length by an integer"
                        .into(),
                ),
            };
            lhs = self.push(Op::Binary(op), result)?;
        }
        Ok(lhs)
    }
}
