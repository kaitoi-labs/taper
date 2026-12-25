//! Compile named scalar fields and RGB expressions into an acyclic register list.
use super::{id, Vars};
use crate::{
    material::{Field, Op, Program, Rgb, Slot, LIMIT},
    Result,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
enum Value {
    Scalar(Slot),
    Color(Rgb),
}
use Value::*;
impl Value {
    fn scalar(self) -> Result<Slot> {
        match self {
            Scalar(a) => Ok(a),
            _ => Err("expected a scalar material field".into()),
        }
    }
    fn rgb(self) -> Result<Rgb> {
        match self {
            Color(c) => Ok(c),
            _ => Err("expected an RGB color, use #RRGGBB or rgb(r,g,b)".into()),
        }
    }
}

#[derive(Default)]
pub(super) struct Builder {
    program: Program,
    bindings: BTreeMap<String, Value>,
}
impl Builder {
    pub(super) fn bind(&mut self, line: &str, vars: &Vars) -> Result<()> {
        // Keep ordinary bindings (including a field named detail) unchanged.
        if !line.contains('=') {
            if let ("detail", size) = super::assembly::call(line)? {
                if self.program.detail.is_some() {
                    return Err("duplicate material detail".into());
                }
                self.program.detail =
                    Some(super::math::length(size.trim(), vars)?.positive("material detail")?);
                return Ok(());
            }
        }
        let (name, expr) = line
            .split_once('=')
            .ok_or("expected name = expression in material")?;
        let name = id(name.trim())?;
        if crate::material::ATTRS.contains(&name.as_str())
            || matches!(name.as_str(), "u" | "v")
            || self.bindings.contains_key(&name)
        {
            return Err(format!("duplicate or reserved material field {name}"));
        }
        if self.bindings.len() >= 32 {
            return Err("at most 32 assignments per material".into());
        }
        let mut parser = Parser {
            rest: expr,
            builder: self,
            vars,
        };
        let value = parser.expr(0, 0)?;
        if !parser.rest.trim().is_empty() {
            return Err(format!("unexpected text in material field {name}"));
        }
        match name.as_str() {
            "color" => self.program.color = Some(value.rgb()?),
            "roughness" => self.program.roughness = Some(value.scalar()?),
            "metallic" => self.program.metallic = Some(value.scalar()?),
            "height" => self.program.height = Some(value.scalar()?),
            "emission" => self.program.emission = Some(value.rgb()?),
            _ => (),
        }
        self.bindings.insert(name, value);
        Ok(())
    }
    pub(super) fn finish(self) -> Result<Program> {
        let p = self.program;
        if p.color.is_none()
            && p.roughness.is_none()
            && p.metallic.is_none()
            && p.height.is_none()
            && p.emission.is_none()
        {
            return Err("material must set color, roughness, metallic, height or emission".into());
        }
        Ok(p)
    }
    fn push(&mut self, op: Op) -> Result<Slot> {
        let steps = &mut self.program.steps;
        if let Some(i) = steps.iter().position(|s| *s == op) {
            return Ok((i + 2) as Slot);
        }
        if steps.len() >= LIMIT {
            return Err(format!("material exceeds {LIMIT} operations"));
        }
        steps.push(op);
        Ok((steps.len() + 1) as Slot)
    }
    fn number(&mut self, x: f64) -> Result<Slot> {
        if !x.is_finite() || x.abs() > 1e6 {
            return Err("material number outside ±1000000".into());
        }
        self.push(Op::Constant(x.to_bits()))
    }
    fn call(&mut self, fun: &str, args: &[Value]) -> Result<Value> {
        use Op::*;
        let op = match (fun, args) {
            ("noise3", &[Scalar(a), Scalar(b), Scalar(c)]) => Noise3(a, b, c),
            ("rgb", &[Scalar(a), Scalar(b), Scalar(c)]) => return Ok(Color([a, b, c])),
            ("mix", &[Color(a), Color(b), Scalar(t)]) => {
                return Ok(Color([
                    self.push(Mix(a[0], b[0], t))?,
                    self.push(Mix(a[1], b[1], t))?,
                    self.push(Mix(a[2], b[2], t))?,
                ]))
            }
            ("mix", &[Scalar(a), Scalar(b), Scalar(t)]) => Mix(a, b, t),
            ("smoothstep" | "remap", &[Scalar(lo), Scalar(hi), Scalar(t)]) => {
                Ramp(lo, hi, t, fun == "smoothstep")
            }
            ("atan2", &[Scalar(a), Scalar(b)]) => Atan2(a, b),
            ("min", &[Scalar(a), Scalar(b)]) => Min(a, b),
            ("max", &[Scalar(a), Scalar(b)]) => Max(a, b),
            ("step", &[Scalar(a), Scalar(b)]) => Step(a, b),
            ("noise" | "cells" | "edge", _) => {
                let hint =
                    "use noise, cells or edge with (period) or (x,y,period), whole period 1..128";
                let (a, b, n) = match *args {
                    [Scalar(n)] => {
                        self.program.uses_uv = true;
                        (0, 1, n)
                    }
                    [Scalar(a), Scalar(b), Scalar(n)] => (a, b, n),
                    _ => return Err(hint.into()),
                };
                let Some(Constant(bits)) = self.program.steps.get(usize::from(n).wrapping_sub(2))
                else {
                    return Err(hint.into());
                };
                let n = f64::from_bits(*bits);
                if n.fract() != 0. || !(1. ..=128.).contains(&n) {
                    return Err(hint.into());
                }
                let field = match fun {
                    "noise" => Field::Noise,
                    "cells" => Field::Cells,
                    _ => Field::Edge,
                };
                Sample(field, a, b, n as u8)
            }
            (_, &[Scalar(x)]) => match fun {
                "abs" => Abs(x),
                "sqrt" => Sqrt(x),
                "floor" => Floor(x),
                "fract" => Fract(x),
                "clamp" => Clamp(x),
                "sin" => Sin(x),
                "cos" => Cos(x),
                "wave" => Wave(x),
                _ => {
                    return Err(format!(
                        "unknown material function or wrong argument count for {fun}"
                    ))
                }
            },
            _ => {
                return Err(format!(
                    "invalid material call {fun}, check argument count and types"
                ))
            }
        };
        self.push(op).map(Scalar)
    }
}

struct Parser<'a> {
    rest: &'a str,
    builder: &'a mut Builder,
    vars: &'a Vars,
}
impl<'a> Parser<'a> {
    fn take(&mut self, c: char) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(tail) = self.rest.strip_prefix(c) {
            self.rest = tail;
            true
        } else {
            false
        }
    }
    fn word(&mut self) -> &'a str {
        let n = self
            .rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
            .count();
        let (token, rest) = self.rest.split_at(n);
        self.rest = rest;
        token
    }
    fn atom(&mut self, depth: u8) -> Result<Value> {
        if self.take('-') {
            let a = self.expr(3, depth + 1)?.scalar()?;
            let zero = self.builder.number(0.)?;
            return self.builder.push(Op::Sub(zero, a)).map(Scalar);
        }
        if self.take('(') {
            let x = self.expr(0, depth + 1)?;
            if !self.take(')') {
                return Err("expected ) after material expression".into());
            }
            return Ok(x);
        }
        if self.take('#') {
            let token = self.word();
            let color = super::decode(&super::COLOR, &[token], |_| unreachable!())?.color;
            let mut rgb = [0; 3];
            for (i, c) in color.into_iter().enumerate() {
                rgb[i] = self.builder.number(f64::from(c) / 255.)?;
            }
            return Ok(Color(rgb));
        }
        let name = self.word();
        if name.is_empty() {
            return Err("expected a material field, number or color".into());
        }
        if self.take('(') {
            if name == "mm" {
                let (expr, rest) = self.rest.split_once(')').ok_or("expected mm(length)")?;
                self.rest = rest;
                let length = super::math::length(expr, self.vars)?;
                return self.builder.number(length.mm()).map(Scalar);
            }
            let mut args = Vec::new();
            loop {
                if args.len() >= 3 {
                    return Err("material functions take at most three arguments".into());
                }
                args.push(self.expr(0, depth + 1)?);
                if self.take(')') {
                    break;
                }
                if !self.take(',') {
                    return Err("expected comma or ) in material function".into());
                }
            }
            return self.builder.call(name, &args);
        }
        match name {
            "u" | "v" => {
                self.builder.program.uses_uv = true;
                Ok(Scalar(u8::from(name == "v")))
            }
            _ if crate::material::ATTRS.contains(&name) => {
                self.builder.program.spatial = true;
                let index = crate::material::ATTRS
                    .iter()
                    .position(|s| *s == name)
                    .unwrap();
                self.builder.push(Op::Attribute(index as u8)).map(Scalar)
            }
            _ if name.starts_with(|c: char| c.is_ascii_digit() || c == '.') => {
                let x = name
                    .parse()
                    .map_err(|_| "expected a decimal material number")?;
                self.builder.number(x).map(Scalar)
            }
            _ => self
                .builder
                .bindings
                .get(name)
                .copied()
                .ok_or_else(|| format!("undefined material field {name}")),
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Result<Value> {
        if depth > 20 {
            return Err("material expression nesting exceeds 20".into());
        }
        let mut lhs = self.atom(depth)?;
        loop {
            self.rest = self.rest.trim_start();
            let Some(&op) = self.rest.as_bytes().first() else {
                break;
            };
            let prec = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.rest = &self.rest[1..];
            let a = lhs.scalar()?;
            let b = self.expr(prec + 1, depth + 1)?.scalar()?;
            lhs = Scalar(self.builder.push(match op {
                b'+' => Op::Add(a, b),
                b'-' => Op::Sub(a, b),
                b'*' => Op::Mul(a, b),
                _ => Op::Div(a, b),
            })?);
        }
        Ok(lhs)
    }
}
