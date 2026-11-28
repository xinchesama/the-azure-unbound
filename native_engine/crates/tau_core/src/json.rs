//! Minimal zero-dependency JSON reader for the two embedded data files.
//!
//! Only the subset needed by `p1a_registry.json` / `trade_topology.json` is
//! supported: objects, arrays, strings, finite numbers, booleans and null.
//! No external crate is used so `tau_core` builds fully offline.

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        self.as_f64().map(|v| v as u64)
    }

    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Obj(o) => Some(o.as_slice()),
            _ => None,
        }
    }
}

pub fn parse(input: &str) -> Result<Json, String> {
    let mut p = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    p.ws();
    let value = p.value()?;
    p.ws();
    if p.pos != p.bytes.len() {
        return Err(format!("trailing JSON bytes at {}", p.pos));
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn take(&mut self) -> Result<u8, String> {
        let b = self.peek().ok_or_else(|| format!("unexpected EOF at {}", self.pos))?;
        self.pos += 1;
        Ok(b)
    }

    fn expect(&mut self, b: u8) -> Result<(), String> {
        let got = self.take()?;
        if got == b {
            Ok(())
        } else {
            Err(format!("expected '{}' at {}, got '{}'", b as char, self.pos - 1, got as char))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.ws();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => {
                self.literal(b"true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal(b"false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.literal(b"null")?;
                Ok(Json::Null)
            }
            Some(b'-') | Some(b'0'..=b'9') => self.number(),
            other => Err(format!("unexpected JSON token {:?} at {}", other, self.pos)),
        }
    }

    fn literal(&mut self, word: &[u8]) -> Result<(), String> {
        if self.bytes.get(self.pos..self.pos + word.len()) == Some(word) {
            self.pos += word.len();
            Ok(())
        } else {
            Err(format!("bad literal at {}", self.pos))
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.expect(b'{')?;
        let mut out = Vec::new();
        loop {
            self.ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(Json::Obj(out));
            }
            let key = self.string()?;
            self.ws();
            self.expect(b':')?;
            let value = self.value()?;
            out.push((key, value));
            self.ws();
            match self.take()? {
                b',' => continue,
                b'}' => return Ok(Json::Obj(out)),
                other => return Err(format!("expected ',' or '}}' at {}, got '{}'", self.pos - 1, other as char)),
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.expect(b'[')?;
        let mut out = Vec::new();
        loop {
            self.ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(Json::Arr(out));
            }
            out.push(self.value()?);
            self.ws();
            match self.take()? {
                b',' => continue,
                b']' => return Ok(Json::Arr(out)),
                other => return Err(format!("expected ',' or ']' at {}, got '{}'", self.pos - 1, other as char)),
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        let mut start = self.pos;
        loop {
            let b = self.take()?;
            match b {
                b'"' => {
                    out.push_str(std::str::from_utf8(&self.bytes[start..self.pos - 1])
                        .map_err(|e| format!("invalid UTF-8 at {}: {}", start, e))?);
                    return Ok(out);
                }
                b'\\' => {
                    out.push_str(std::str::from_utf8(&self.bytes[start..self.pos - 1])
                        .map_err(|e| format!("invalid UTF-8 at {}: {}", start, e))?);
                    let esc = self.take()?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xD800..=0xDBFF).contains(&hi)
                                && self.bytes.get(self.pos) == Some(&b'\\')
                                && self.bytes.get(self.pos + 1) == Some(&b'u')
                            {
                                self.pos += 2;
                                let lo = self.hex4()?;
                                if (0xDC00..=0xDFFF).contains(&lo) {
                                    0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                                } else {
                                    '\u{FFFD}' as u32
                                }
                            } else {
                                hi
                            };
                            out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                        }
                        other => return Err(format!("bad JSON escape '{}' at {}", other as char, self.pos - 1)),
                    }
                    start = self.pos;
                }
                _ => {}
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let mut v = 0u32;
        for _ in 0..4 {
            let b = self.take()?;
            let d = (b as char).to_digit(16).ok_or_else(|| format!("bad \\u escape at {}", self.pos - 1))?;
            v = v * 16 + d;
        }
        Ok(v)
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9') | Some(b'.') | Some(b'e') | Some(b'E') | Some(b'+') | Some(b'-')) {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let v: f64 = s.parse().map_err(|e| format!("bad number '{}': {}", s, e))?;
        if !v.is_finite() {
            return Err(format!("non-finite number '{}'", s));
        }
        Ok(Json::Num(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_objects_and_arrays() {
        let v = parse(r#"{"a":[1,-2.5,{"b":"x\ny"}],"c":true,"d":null}"#).unwrap();
        let arr = v.get("a").unwrap().as_arr().unwrap();
        assert_eq!(arr[0].as_f64().unwrap(), 1.0);
        assert_eq!(arr[1].as_f64().unwrap(), -2.5);
        assert_eq!(arr[2].get("b").unwrap().as_str().unwrap(), "x\ny");
        assert_eq!(v.get("c").unwrap().as_bool(), Some(true));
        assert!(v.get("c").unwrap().as_str().is_none());
        assert!(v.get("d").unwrap().as_bool().is_none());
        assert!(matches!(v.get("d"), Some(Json::Null)));
        assert_eq!(parse(r#"{"f":false}"#).unwrap().get("f").unwrap().as_bool(), Some(false));
    }
}
