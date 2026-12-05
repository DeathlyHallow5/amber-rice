//! Мини-калькулятор для лаунчера: + - * / % ^, скобки, sqrt/sin/cos/tan/ln/log/abs/round, pi, e.
//! Запятая тоже считается десятичным разделителем.

pub fn looks_like_math(s: &str) -> bool {
    let s = s.trim();
    if let Some(r) = s.strip_prefix('=') {
        return !r.trim().is_empty();
    }
    s.chars().any(|c| c.is_ascii_digit())
        && s.chars().any(|c| "+-*/%^()".contains(c) || c == '×' || c == '÷')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || " .,+-*/%^()×÷".contains(c))
}

pub fn eval(s: &str) -> Option<f64> {
    let s = s.trim().trim_start_matches('=');
    let src: Vec<char> = s.replace(',', ".").replace('×', "*").replace('÷', "/").chars().collect();
    let mut p = P { s: src, i: 0 };
    let v = p.expr()?;
    p.ws();
    (p.i == p.s.len() && v.is_finite()).then_some(v)
}

pub fn format(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{:.10}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

struct P {
    s: Vec<char>,
    i: usize,
}

impl P {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: char) -> bool {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat('+') {
                v += self.term()?;
            } else if self.eat('-') {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        loop {
            if self.eat('*') {
                v *= self.power()?;
            } else if self.eat('/') {
                v /= self.power()?;
            } else if self.eat('%') {
                v %= self.power()?;
            } else {
                return Some(v);
            }
        }
    }
    fn power(&mut self) -> Option<f64> {
        let b = self.unary()?;
        if self.eat('^') {
            let e = self.power()?; // правоассоциативно
            Some(b.powf(e))
        } else {
            Some(b)
        }
    }
    fn unary(&mut self) -> Option<f64> {
        if self.eat('-') {
            return Some(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        self.atom()
    }
    fn atom(&mut self) -> Option<f64> {
        self.ws();
        if self.eat('(') {
            let v = self.expr()?;
            return self.eat(')').then_some(v);
        }
        let start = self.i;
        let c = *self.s.get(self.i)?;
        if c.is_ascii_digit() || c == '.' {
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                self.i += 1;
            }
            let n: String = self.s[start..self.i].iter().collect();
            return n.parse().ok();
        }
        if c.is_ascii_alphabetic() {
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphabetic()) {
                self.i += 1;
            }
            let name: String = self.s[start..self.i].iter().collect::<String>().to_lowercase();
            match name.as_str() {
                "pi" => return Some(std::f64::consts::PI),
                "e" => return Some(std::f64::consts::E),
                _ => {}
            }
            let f: fn(f64) -> f64 = match name.as_str() {
                "sqrt" => f64::sqrt,
                "sin" => f64::sin,
                "cos" => f64::cos,
                "tan" => f64::tan,
                "ln" => f64::ln,
                "log" => f64::log10,
                "abs" => f64::abs,
                "round" => f64::round,
                "floor" => f64::floor,
                "ceil" => f64::ceil,
                _ => return None,
            };
            if !self.eat('(') {
                return None;
            }
            let v = self.expr()?;
            return self.eat(')').then(|| f(v));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic() {
        assert_eq!(eval("2+2*2"), Some(6.0));
        assert_eq!(eval("(2+2)*2"), Some(8.0));
        assert_eq!(eval("2^3^2"), Some(512.0));
        assert_eq!(eval("1,5*2"), Some(3.0));
        assert_eq!(eval("-3+5"), Some(2.0));
        assert_eq!(eval("sqrt(16)+1"), Some(5.0));
        assert_eq!(eval("2+"), None);
        assert!(looks_like_math("12*7"));
        assert!(!looks_like_math("firefox"));
        assert_eq!(format(0.1 + 0.2), "0.3");
    }
}
