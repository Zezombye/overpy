//! JavaScript built-in semantics needed by the port (no external crates).
//!
//! - Numbers: `String(n)` / `Number.prototype.toString` ([`num_to_str`]), `Number(s)` ([`str_to_num`]), `parseInt`,
//!   `parseFloat`, `Number.isInteger`, `Math.round`, `toFixed`, `toPrecision`, `toString(radix)`.
//! - Strings: JS strings are UTF-16 while Rust strings are UTF-8. The helpers below take and return UTF-16 code unit
//!   indices/lengths, like the JS methods they emulate. A Rust string cannot hold a lone surrogate: wherever JS would
//!   produce one (e.g. cutting an astral character such as an emoji in half), the result contains U+FFFD instead.

use std::cmp::Ordering;

// =====================================================================================================================
// Numbers
// =====================================================================================================================

fn digits_to_string(digits: &[u8]) -> String {
    digits.iter().map(|d| (b'0' + *d) as char).collect()
}

/// Shortest round-trip decimal digits of a finite, strictly positive number.
/// Returns `(digits, n)` such that the value is `0.d1d2...dk × 10^n` (the `k` digits and the `n` of the ECMAScript
/// Number::toString algorithm). The digits have no trailing zeros.
fn shortest_digits(v: f64) -> (Vec<u8>, i32) {
    //`{:e}` without precision gives the shortest representation that round-trips, e.g. "1.2345e3".
    let repr = format!("{:e}", v);
    let (mantissa, exponent) = repr.split_once('e').expect("LowerExp output of a finite f64 always contains 'e'");
    let exponent: i32 = exponent.parse().expect("LowerExp output has an integer exponent");
    let mut digits: Vec<u8> = mantissa.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    while digits.len() > 1 && *digits.last().unwrap() == 0 {
        digits.pop();
    }
    (digits, exponent + 1)
}

/// `String(n)` / `n.toString()` / `"" + n`: exact JavaScript number formatting.
/// `1` -> "1", `0.1` -> "0.1", `1e21` -> "1e+21", `1.5e-7` -> "1.5e-7", `-0` -> "0", NaN -> "NaN", infinities -> "Infinity"/"-Infinity".
pub fn num_to_str(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n == 0.0 {
        return "0".to_string();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    if n < 0.0 {
        return format!("-{}", num_to_str(-n));
    }
    let (digits, e) = shortest_digits(n);
    let k = digits.len() as i32;
    if k <= e && e <= 21 {
        let mut out = digits_to_string(&digits);
        for _ in 0..(e - k) {
            out.push('0');
        }
        out
    } else if 0 < e && e <= 21 {
        let e = e as usize;
        format!("{}.{}", digits_to_string(&digits[..e]), digits_to_string(&digits[e..]))
    } else if -6 < e && e <= 0 {
        format!("0.{}{}", "0".repeat((-e) as usize), digits_to_string(&digits))
    } else {
        let exp = e - 1;
        let sign = if exp >= 0 { '+' } else { '-' };
        if k == 1 {
            format!("{}e{}{}", digits_to_string(&digits), sign, exp.abs())
        } else {
            format!("{}.{}e{}{}", digits_to_string(&digits[..1]), digits_to_string(&digits[1..]), sign, exp.abs())
        }
    }
}

/// Value of a non-empty string of digits that are all valid in `radix`.
fn digits_value(digits: &str, radix: u32) -> f64 {
    if radix == 10 {
        //Correctly rounded conversion.
        return digits.parse::<f64>().expect("digits_value: invalid decimal digits");
    }
    let mut acc: u128 = 0;
    let mut overflow = false;
    for c in digits.chars() {
        let d = c.to_digit(radix).expect("digits_value: invalid digit") as u128;
        match acc.checked_mul(radix as u128).and_then(|v| v.checked_add(d)) {
            Some(v) => acc = v,
            None => {
                overflow = true;
                break;
            }
        }
    }
    if !overflow {
        return acc as f64;
    }
    let mut v = 0.0f64;
    for c in digits.chars() {
        v = v * radix as f64 + c.to_digit(radix).expect("digits_value: invalid digit") as f64;
    }
    v
}

/// Whether `s` (already trimmed) matches the JS StrDecimalLiteral grammar without "Infinity":
/// `[+-]? (digits [. digits?] | . digits) ([eE] [+-]? digits)?`
fn is_str_decimal_literal(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - frac_start;
    }
    if int_digits + frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            return false;
        }
    }
    i == b.len()
}

/// `Number(s)` (StringToNumber): trims JS whitespace, "" -> 0, "0x"/"0o"/"0b" prefixes (unsigned only),
/// "Infinity"/"+Infinity"/"-Infinity", decimal literals ("1.", ".5", "1e3"); anything else is NaN.
pub fn str_to_num(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    let b = t.as_bytes();
    if b.len() >= 2 && b[0] == b'0' {
        let radix = match b[1] {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            b'b' | b'B' => 2,
            _ => 0,
        };
        if radix != 0 {
            let digits = &t[2..];
            if !digits.is_empty() && digits.chars().all(|c| c.to_digit(radix).is_some()) {
                return digits_value(digits, radix);
            }
            return f64::NAN;
        }
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    if is_str_decimal_literal(t) {
        //The JS grammar validated above is a subset of what Rust's f64 parser accepts.
        return t.parse::<f64>().expect("str_to_num: Rust rejected a valid decimal literal");
    }
    f64::NAN
}

/// `parseInt(s, radix)`. `radix` 0 means "not specified" (16 if the string starts with "0x"/"0X", else 10).
pub fn parse_int(s: &str, radix: u32) -> f64 {
    let mut rest = trim_start(s);
    let mut sign = 1.0;
    if let Some(r) = rest.strip_prefix('-') {
        sign = -1.0;
        rest = r;
    } else if let Some(r) = rest.strip_prefix('+') {
        rest = r;
    }
    let mut r = radix;
    let mut strip_prefix = true;
    if r != 0 {
        if !(2..=36).contains(&r) {
            return f64::NAN;
        }
        if r != 16 {
            strip_prefix = false;
        }
    } else {
        r = 10;
    }
    if strip_prefix && (rest.starts_with("0x") || rest.starts_with("0X")) {
        rest = &rest[2..];
        r = 16;
    }
    let end = rest.find(|c: char| c.to_digit(r).is_none()).unwrap_or(rest.len());
    let digits = &rest[..end];
    if digits.is_empty() {
        return f64::NAN;
    }
    sign * digits_value(digits, r)
}

/// `parseFloat(s)`: longest prefix (after leading whitespace) that is a decimal literal or "Infinity".
pub fn parse_float(s: &str) -> f64 {
    let t = trim_start(s);
    let b = t.as_bytes();
    let mut i = 0;
    let negative = !b.is_empty() && b[0] == b'-';
    if !b.is_empty() && (b[0] == b'+' || b[0] == b'-') {
        i = 1;
    }
    if t[i..].starts_with("Infinity") {
        return if negative { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut end = i;
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        let frac_digits = j - i - 1;
        if int_digits + frac_digits > 0 {
            end = j;
        }
    }
    if end == int_start {
        return f64::NAN;
    }
    if end < b.len() && (b[end] == b'e' || b[end] == b'E') {
        let mut j = end + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            end = j;
        }
    }
    t[..end].parse::<f64>().expect("parse_float: Rust rejected a valid decimal literal")
}

/// `Number.isInteger(n)`
pub fn is_integer(n: f64) -> bool {
    n.is_finite() && n.trunc() == n
}

/// `Math.round(n)`: rounds half toward +Infinity (2.5 -> 3, -2.5 -> -2, -0.5 -> -0).
pub fn round(n: f64) -> f64 {
    if !n.is_finite() || n == 0.0 {
        return n;
    }
    let f = n.floor();
    let r = if n - f >= 0.5 { f + 1.0 } else { f };
    if r == 0.0 && n < 0.0 {
        -0.0
    } else {
        r
    }
}

/// Minimal arbitrary-precision unsigned integer (little-endian base 2^32 limbs), used for the exact decimal
/// expansion of doubles.
struct BigUint {
    limbs: Vec<u32>,
}

impl BigUint {
    fn from_u64(v: u64) -> BigUint {
        let mut b = BigUint { limbs: vec![v as u32, (v >> 32) as u32] };
        b.trim();
        b
    }
    fn trim(&mut self) {
        while let Some(&0) = self.limbs.last() {
            self.limbs.pop();
        }
    }
    fn is_zero(&self) -> bool {
        self.limbs.iter().all(|&l| l == 0)
    }
    fn mul_small(&mut self, m: u32) {
        let mut carry: u64 = 0;
        for limb in self.limbs.iter_mut() {
            let p = (*limb as u64) * (m as u64) + carry;
            *limb = p as u32;
            carry = p >> 32;
        }
        if carry > 0 {
            self.limbs.push(carry as u32);
        }
    }
    fn mul_pow2(&mut self, mut k: u32) {
        while k >= 31 {
            self.mul_small(1u32 << 31);
            k -= 31;
        }
        if k > 0 {
            self.mul_small(1u32 << k);
        }
    }
    fn mul_pow5(&mut self, mut k: u32) {
        //5^13 is the largest power of 5 that fits in a u32.
        while k >= 13 {
            self.mul_small(1_220_703_125);
            k -= 13;
        }
        for _ in 0..k {
            self.mul_small(5);
        }
    }
    fn divmod_small(&mut self, d: u32) -> u32 {
        let mut rem: u64 = 0;
        for limb in self.limbs.iter_mut().rev() {
            let cur = (rem << 32) | (*limb as u64);
            *limb = (cur / d as u64) as u32;
            rem = cur % d as u64;
        }
        self.trim();
        rem as u32
    }
    /// Decimal digits (most significant first, no leading zeros; `[0]` for zero).
    fn into_digits(mut self) -> Vec<u8> {
        if self.is_zero() {
            return vec![0];
        }
        let mut chunks: Vec<u32> = Vec::new();
        while !self.is_zero() {
            chunks.push(self.divmod_small(1_000_000_000));
        }
        let mut digits = Vec::new();
        for (i, chunk) in chunks.iter().rev().enumerate() {
            let s = if i == 0 { chunk.to_string() } else { format!("{:09}", chunk) };
            digits.extend(s.bytes().map(|b| b - b'0'));
        }
        digits
    }
}

/// Exact decimal expansion of a finite, strictly positive double: returns `(digits, scale)` such that
/// `x == digits × 10^-scale` exactly (digits most significant first, without leading zeros).
fn exact_decimal(x: f64) -> (Vec<u8>, usize) {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    let (mant, exp) = if biased == 0 { (frac, -1074) } else { (frac | (1u64 << 52), biased - 1075) };
    //x = mant × 2^exp
    let mut big = BigUint::from_u64(mant);
    if exp >= 0 {
        big.mul_pow2(exp as u32);
        (big.into_digits(), 0)
    } else {
        //mant × 2^exp = mant × 5^-exp × 10^exp
        big.mul_pow5((-exp) as u32);
        (big.into_digits(), (-exp) as usize)
    }
}

/// Adds 1 to a decimal digit vector. Returns true if a new leading digit was added (999 -> 1000).
fn increment_digits(d: &mut Vec<u8>) -> bool {
    for i in (0..d.len()).rev() {
        if d[i] == 9 {
            d[i] = 0;
        } else {
            d[i] += 1;
            return false;
        }
    }
    d.insert(0, 1);
    true
}

/// `n.toFixed(digits)`: rounds the exact binary value half up (away from zero), like JS:
/// `(1.005).toFixed(2)` == "1.00", `(2.5).toFixed(0)` == "3". For |n| >= 1e21, returns `num_to_str(n)`.
pub fn to_fixed(n: f64, digits: usize) -> String {
    if digits > 100 {
        panic!("RangeError: toFixed() digits argument must be between 0 and 100");
    }
    if n.is_nan() {
        return "NaN".to_string();
    }
    if !n.is_finite() || n.abs() >= 1e21 {
        return num_to_str(n);
    }
    let mut out = String::new();
    if n < 0.0 {
        out.push('-');
    }
    let x = n.abs();
    let mut m: Vec<u8> = if x == 0.0 {
        vec![0]
    } else {
        let (ds, scale) = exact_decimal(x);
        if digits >= scale {
            let mut v = ds;
            v.extend(std::iter::repeat(0u8).take(digits - scale));
            v
        } else {
            //Drop the last (scale - digits) digits, rounding half up.
            let drop = scale - digits;
            let len = ds.len();
            let (mut kept, round_digit) = if drop <= len { (ds[..len - drop].to_vec(), ds[len - drop]) } else { (Vec::new(), 0) };
            if round_digit >= 5 {
                increment_digits(&mut kept);
            }
            if kept.is_empty() {
                kept.push(0);
            }
            kept
        }
    };
    if digits > 0 {
        if m.len() <= digits {
            let mut padded = vec![0u8; digits + 1 - m.len()];
            padded.extend_from_slice(&m);
            m = padded;
        }
        let int_len = m.len() - digits;
        out.push_str(&digits_to_string(&m[..int_len]));
        out.push('.');
        out.push_str(&digits_to_string(&m[int_len..]));
    } else {
        out.push_str(&digits_to_string(&m));
    }
    out
}

/// `n.toPrecision(precision)` (precision in 1..=100), rounding the exact binary value half up.
pub fn to_precision(n: f64, precision: usize) -> String {
    if !n.is_finite() {
        return num_to_str(n);
    }
    if !(1..=100).contains(&precision) {
        panic!("RangeError: toPrecision() argument must be between 1 and 100");
    }
    let p = precision;
    let mut out = String::new();
    if n < 0.0 {
        out.push('-');
    }
    let x = n.abs();
    let (m, e): (Vec<u8>, i64) = if x == 0.0 {
        (vec![0; p], 0)
    } else {
        let (ds, scale) = exact_decimal(x);
        let mut e = ds.len() as i64 - scale as i64 - 1;
        let mut m: Vec<u8> = ds.iter().copied().take(p).collect();
        while m.len() < p {
            m.push(0);
        }
        if ds.len() > p && ds[p] >= 5 {
            let overflowed = increment_digits(&mut m);
            if overflowed {
                m.truncate(p);
                e += 1;
            }
        }
        (m, e)
    };
    if e < -6 || e >= p as i64 {
        out.push_str(&digits_to_string(&m[..1]));
        if p > 1 {
            out.push('.');
            out.push_str(&digits_to_string(&m[1..]));
        }
        out.push('e');
        out.push(if e >= 0 { '+' } else { '-' });
        out.push_str(&e.abs().to_string());
        return out;
    }
    if e == p as i64 - 1 {
        out.push_str(&digits_to_string(&m));
        return out;
    }
    if e >= 0 {
        let i = (e + 1) as usize;
        out.push_str(&digits_to_string(&m[..i]));
        out.push('.');
        out.push_str(&digits_to_string(&m[i..]));
    } else {
        out.push_str("0.");
        out.push_str(&"0".repeat((-(e + 1)) as usize));
        out.push_str(&digits_to_string(&m));
    }
    out
}

fn next_double(v: f64) -> f64 {
    //Only called with finite, non-negative values.
    f64::from_bits(v.to_bits() + 1)
}

/// V8's `Double::Exponent()`: the exponent of the value written as a 53-bit integer significand × 2^exponent.
fn double_exponent(d: f64) -> i32 {
    let biased = ((d.to_bits() >> 52) & 0x7ff) as i32;
    if biased == 0 {
        -1074
    } else {
        biased - 1075
    }
}

/// `n.toString(radix)` (radix 2..=36). Port of V8's DoubleToRadixCString (fractional digits included).
pub fn to_string_radix(n: f64, radix: u32) -> String {
    if !(2..=36).contains(&radix) {
        panic!("RangeError: toString() radix must be between 2 and 36");
    }
    if radix == 10 || !n.is_finite() {
        return num_to_str(n);
    }
    if n == 0.0 {
        return "0".to_string();
    }
    const CHARS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let negative = n < 0.0;
    let value = n.abs();
    let r = radix as f64;
    let mut integer = value.floor();
    let mut fraction = value - integer;
    //We only compute fractional digits up to the input double's precision.
    let mut delta = 0.5 * (next_double(value) - value);
    delta = delta.max(next_double(0.0));
    let mut frac_digits: Vec<u32> = Vec::new();
    if fraction >= delta {
        loop {
            //Shift up by one digit.
            fraction *= r;
            delta *= r;
            //Write digit.
            let digit = fraction as u32;
            frac_digits.push(digit);
            //Calculate remainder.
            fraction -= digit as f64;
            //Round to even.
            if (fraction > 0.5 || (fraction == 0.5 && (digit & 1) == 1)) && fraction + delta > 1.0 {
                //We need to back trace already written digits in case of carry-over.
                loop {
                    match frac_digits.pop() {
                        None => {
                            //Carry over to the integer part.
                            integer += 1.0;
                            break;
                        }
                        Some(d) => {
                            if d + 1 < radix {
                                frac_digits.push(d + 1);
                                break;
                            }
                        }
                    }
                }
                break;
            }
            if fraction < delta {
                break;
            }
        }
    }
    //Compute integer digits (reversed). Fill unrepresented digits with zero.
    let mut int_digits: Vec<u32> = Vec::new();
    while double_exponent(integer / r) > 0 {
        integer /= r;
        int_digits.push(0);
    }
    loop {
        let remainder = integer % r;
        int_digits.push(remainder as u32);
        integer = (integer - remainder) / r;
        if integer <= 0.0 {
            break;
        }
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    for d in int_digits.iter().rev() {
        out.push(CHARS[*d as usize] as char);
    }
    if !frac_digits.is_empty() {
        out.push('.');
        for d in &frac_digits {
            out.push(CHARS[*d as usize] as char);
        }
    }
    out
}

// =====================================================================================================================
// Strings (UTF-16 semantics)
// =====================================================================================================================

/// `s.length` (number of UTF-16 code units).
pub fn utf16_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

/// Converts a UTF-16 index to a byte offset. Indices past the end map to `s.len()`.
/// Returns `Err(b)` if the index falls between the two halves of a surrogate pair, `b` being the byte offset of
/// that (astral) character.
fn utf16_to_byte_raw(s: &str, idx: usize) -> Result<usize, usize> {
    let bytes = s.as_bytes();
    if idx <= bytes.len() && bytes[..idx].is_ascii() {
        return Ok(idx);
    }
    let mut u = 0;
    for (b, c) in s.char_indices() {
        if u == idx {
            return Ok(b);
        }
        let l = c.len_utf16();
        if u + l > idx {
            return Err(b);
        }
        u += l;
    }
    Ok(s.len())
}

/// Byte offset corresponding to the UTF-16 index `idx` (indices past the end map to `s.len()`).
/// None if `idx` falls in the middle of a surrogate pair (inside an astral character).
pub fn utf16_index_to_byte(s: &str, idx: usize) -> Option<usize> {
    utf16_to_byte_raw(s, idx).ok()
}

/// UTF-16 index corresponding to the byte offset `byte` (must be a char boundary).
pub fn byte_index_to_utf16(s: &str, byte: usize) -> usize {
    let prefix = &s[..byte];
    if prefix.is_ascii() {
        byte
    } else {
        prefix.encode_utf16().count()
    }
}

/// UTF-16 code units `a..b` (with `a <= b <= utf16_len(s)`) as a String (cut surrogate pairs become U+FFFD).
fn utf16_range(s: &str, a: usize, b: usize) -> String {
    match (utf16_to_byte_raw(s, a), utf16_to_byte_raw(s, b)) {
        (Ok(x), Ok(y)) => s[x..y].to_string(),
        _ => {
            let units: Vec<u16> = s.encode_utf16().collect();
            String::from_utf16_lossy(&units[a..b])
        }
    }
}

/// `s.substring(start, end)`: clamps both indices to the length and swaps them if start > end.
pub fn substring(s: &str, start: usize, end: usize) -> String {
    let len = utf16_len(s);
    let a = start.min(len);
    let b = end.min(len);
    let (a, b) = if a > b { (b, a) } else { (a, b) };
    utf16_range(s, a, b)
}

/// `s.substring(start)`
pub fn substring_from(s: &str, start: usize) -> String {
    let len = utf16_len(s);
    let a = start.min(len);
    utf16_range(s, a, len)
}

/// `s.slice(start, end)`: negative indices count from the end.
pub fn slice(s: &str, start: i64, end: Option<i64>) -> String {
    let len = utf16_len(s) as i64;
    let from = if start < 0 { (len + start).max(0) } else { start.min(len) };
    let to = match end {
        None => len,
        Some(e) => {
            if e < 0 {
                (len + e).max(0)
            } else {
                e.min(len)
            }
        }
    };
    if from >= to {
        return String::new();
    }
    utf16_range(s, from as usize, to as usize)
}

/// `s.charAt(i)` / `s[i]` ("" if out of range; U+FFFD if `i` points to half of a surrogate pair).
pub fn char_at(s: &str, i: usize) -> String {
    match utf16_to_byte_raw(s, i) {
        Ok(b) => match s[b..].chars().next() {
            None => String::new(),
            Some(c) => {
                if c.len_utf16() == 1 {
                    c.to_string()
                } else {
                    //High surrogate of an astral character.
                    "\u{FFFD}".to_string()
                }
            }
        },
        Err(_) => "\u{FFFD}".to_string(),
    }
}

/// `s.charCodeAt(i)` (None = NaN, i.e. out of range). Returns surrogate halves for astral characters, like JS.
pub fn char_code_at(s: &str, i: usize) -> Option<u16> {
    let mut buf = [0u16; 2];
    match utf16_to_byte_raw(s, i) {
        Ok(b) => {
            let c = s[b..].chars().next()?;
            Some(c.encode_utf16(&mut buf)[0])
        }
        Err(b) => {
            let c = s[b..].chars().next().expect("utf16_to_byte_raw returned the offset of a char");
            Some(c.encode_utf16(&mut buf)[1])
        }
    }
}

/// `s.codePointAt(i)` (None = undefined). Returns the low surrogate if `i` points to the second half of a pair.
pub fn code_point_at(s: &str, i: usize) -> Option<u32> {
    match utf16_to_byte_raw(s, i) {
        Ok(b) => s[b..].chars().next().map(|c| c as u32),
        Err(b) => {
            let mut buf = [0u16; 2];
            let c = s[b..].chars().next().expect("utf16_to_byte_raw returned the offset of a char");
            Some(c.encode_utf16(&mut buf)[1] as u32)
        }
    }
}

/// `s.indexOf(search, from)`: UTF-16 index of the first occurrence at or after `from`, or -1.
pub fn index_of(s: &str, search: &str, from: usize) -> i64 {
    let len = utf16_len(s);
    let start = from.min(len);
    if search.is_empty() {
        return start as i64;
    }
    //A (valid UTF-8) search string cannot start with a low surrogate, so starting in the middle of a surrogate pair
    //is equivalent to starting at the next character.
    let byte_start = match utf16_to_byte_raw(s, start) {
        Ok(b) => b,
        Err(b) => b + s[b..].chars().next().map_or(0, |c| c.len_utf8()),
    };
    match s[byte_start..].find(search) {
        Some(off) => byte_index_to_utf16(s, byte_start + off) as i64,
        None => -1,
    }
}

/// `s.lastIndexOf(search)`: UTF-16 index of the last occurrence, or -1.
pub fn last_index_of(s: &str, search: &str) -> i64 {
    match s.rfind(search) {
        Some(b) => byte_index_to_utf16(s, b) as i64,
        None => -1,
    }
}

/// `String.fromCharCode(code)` / `String.fromCodePoint(code)`. Lone surrogates (0xD800..=0xDFFF) become U+FFFD
/// (they cannot be stored in a Rust string). Panics with a RangeError for code points above 0x10FFFF (like fromCodePoint).
pub fn from_char_code(code: u32) -> String {
    if code > 0x10FFFF {
        panic!("RangeError: Invalid code point {}", code);
    }
    match char::from_u32(code) {
        Some(c) => c.to_string(),
        None => "\u{FFFD}".to_string(),
    }
}

/// `s.split(sep)` with a string separator. With `sep == ""`, splits into characters: note that an astral character
/// is emitted whole (JS would emit its two surrogate halves as separate strings).
pub fn split(s: &str, sep: &str) -> Vec<String> {
    if sep.is_empty() {
        return s.chars().map(|c| c.to_string()).collect();
    }
    s.split(sep).map(|x| x.to_string()).collect()
}

/// GetSubstitution (the replacement-pattern expansion of `String.prototype.replace`):
/// `$$`, `$&`, `` $` ``, `$'`, `$n`/`$nn` (1-based indices into `captures`, None = undefined -> ""), and `$<name>`
/// (only if `named_captures` is Some, i.e. the regex has named groups; the lookup returns None for undefined).
/// `position` is the byte offset of `matched` in `s`.
pub fn get_substitution(
    matched: &str,
    s: &str,
    position: usize,
    captures: &[Option<&str>],
    named_captures: Option<&dyn Fn(&str) -> Option<String>>,
    replacement: &str,
) -> String {
    let r = replacement.as_bytes();
    let m = captures.len();
    let tail_pos = (position + matched.len()).min(s.len());
    let mut out = String::with_capacity(replacement.len() + matched.len());
    let mut i = 0;
    while i < r.len() {
        if r[i] != b'$' {
            let next = replacement[i..].find('$').map_or(r.len(), |off| i + off);
            out.push_str(&replacement[i..next]);
            i = next;
            continue;
        }
        let n = match r.get(i + 1) {
            Some(&n) => n,
            None => {
                out.push('$');
                i += 1;
                continue;
            }
        };
        match n {
            b'$' => {
                out.push('$');
                i += 2;
            }
            b'&' => {
                out.push_str(matched);
                i += 2;
            }
            b'`' => {
                out.push_str(&s[..position]);
                i += 2;
            }
            b'\'' => {
                out.push_str(&s[tail_pos..]);
                i += 2;
            }
            b'0'..=b'9' => {
                let d1 = (n - b'0') as usize;
                let two = match r.get(i + 2) {
                    Some(&d) if d.is_ascii_digit() => Some(d1 * 10 + (d - b'0') as usize),
                    _ => None,
                };
                if let Some(nn) = two.filter(|&nn| nn >= 1 && nn <= m) {
                    if let Some(c) = captures[nn - 1] {
                        out.push_str(c);
                    }
                    i += 3;
                } else if d1 >= 1 && d1 <= m {
                    if let Some(c) = captures[d1 - 1] {
                        out.push_str(c);
                    }
                    i += 2;
                } else {
                    out.push('$');
                    i += 1;
                }
            }
            b'<' => match named_captures {
                None => {
                    out.push_str("$<");
                    i += 2;
                }
                Some(lookup) => match replacement[i + 2..].find('>') {
                    None => {
                        out.push_str("$<");
                        i += 2;
                    }
                    Some(off) => {
                        let name = &replacement[i + 2..i + 2 + off];
                        if let Some(v) = lookup(name) {
                            out.push_str(&v);
                        }
                        i += 2 + off + 1;
                    }
                },
            },
            _ => {
                out.push('$');
                i += 1;
            }
        }
    }
    out
}

/// `s.replace(stringPattern, replacementString)`: replaces the FIRST occurrence only; the replacement patterns
/// `$$`, `$&`, `` $` `` and `$'` are interpreted (`$1` etc. stay literal, as there are no captures).
pub fn replace_str(s: &str, pattern: &str, replacement: &str) -> String {
    match s.find(pattern) {
        None => s.to_string(),
        Some(pos) => {
            let end = pos + pattern.len();
            let mut out = String::with_capacity(s.len() + replacement.len());
            out.push_str(&s[..pos]);
            out.push_str(&get_substitution(&s[pos..end], s, pos, &[], None, replacement));
            out.push_str(&s[end..]);
            out
        }
    }
}

/// JS WhiteSpace + LineTerminator (the set used by `String.prototype.trim` and regex `\s`).
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{9}'
            | '\u{A}'
            | '\u{B}'
            | '\u{C}'
            | '\u{D}'
            | '\u{20}'
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

/// `s.trim()`
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// `s.trimStart()`
pub fn trim_start(s: &str) -> &str {
    s.trim_start_matches(is_js_whitespace)
}

/// `s.trimEnd()`
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_whitespace)
}

/// Builds the filler of padStart/padEnd: `pad` repeated and truncated to `n` UTF-16 code units.
fn pad_filler(pad: &str, n: usize) -> String {
    let pad_len = utf16_len(pad);
    let repeated = pad.repeat(n / pad_len + 1);
    substring(&repeated, 0, n)
}

/// `s.padStart(len, pad)` (UTF-16 lengths).
pub fn pad_start(s: &str, len: usize, pad: &str) -> String {
    let cur = utf16_len(s);
    if len <= cur || pad.is_empty() {
        return s.to_string();
    }
    let mut out = pad_filler(pad, len - cur);
    out.push_str(s);
    out
}

/// `s.padEnd(len, pad)` (UTF-16 lengths).
pub fn pad_end(s: &str, len: usize, pad: &str) -> String {
    let cur = utf16_len(s);
    if len <= cur || pad.is_empty() {
        return s.to_string();
    }
    let mut out = s.to_string();
    out.push_str(&pad_filler(pad, len - cur));
    out
}

/// JS default string comparison (`<`, `>`, default `sort()`): compares UTF-16 code units.
/// Differs from Rust's `str` ordering for astral characters vs U+E000..=U+FFFF.
pub fn compare_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `Array.prototype.sort()` without comparator on strings (stable, UTF-16 code unit order).
pub fn sort_strings(v: &mut Vec<String>) {
    v.sort_by(|a, b| compare_utf16(a, b));
}

/// Convenience to pass a `Vec<String>` to `&[&str]` parameters: `f(&js::strs(&v))`.
pub fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(|s| s.as_str()).collect()
}

/// `JSON.stringify(string)`
pub fn json_stringify_str(s: &str) -> String {
    crate::json::json_quote(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_to_str_formats_like_js() {
        assert_eq!(num_to_str(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(num_to_str(1e21), "1e+21");
        assert_eq!(num_to_str(1e20), "100000000000000000000");
        assert_eq!(num_to_str(123e-20), "1.23e-18");
        assert_eq!(num_to_str(1e-7), "1e-7");
        assert_eq!(num_to_str(1.5e-7), "1.5e-7");
        assert_eq!(num_to_str(100.0), "100");
        assert_eq!(num_to_str(1.0), "1");
        assert_eq!(num_to_str(0.000001), "0.000001");
        assert_eq!(num_to_str(0.5), "0.5");
        assert_eq!(num_to_str(-1.5), "-1.5");
        assert_eq!(num_to_str(123456.789), "123456.789");
        assert_eq!(num_to_str(2f64.powi(53)), "9007199254740992");
        assert_eq!(num_to_str(-0.0), "0");
        assert_eq!(num_to_str(0.0), "0");
        assert_eq!(num_to_str(f64::NAN), "NaN");
        assert_eq!(num_to_str(f64::INFINITY), "Infinity");
        assert_eq!(num_to_str(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(num_to_str(5e-324), "5e-324");
        assert_eq!(num_to_str(f64::MAX), "1.7976931348623157e+308");
        assert_eq!(num_to_str(1.2345e25), "1.2345e+25");
        assert_eq!(num_to_str(-4294967295.0), "-4294967295");
    }

    #[test]
    fn str_to_num_like_js_number() {
        assert_eq!(str_to_num(""), 0.0);
        assert_eq!(str_to_num("   "), 0.0);
        assert_eq!(str_to_num("  12  "), 12.0);
        assert_eq!(str_to_num("\u{A0}7\u{FEFF}"), 7.0);
        assert_eq!(str_to_num("0x1F"), 31.0);
        assert_eq!(str_to_num("0b101"), 5.0);
        assert_eq!(str_to_num("0o17"), 15.0);
        assert_eq!(str_to_num("1."), 1.0);
        assert_eq!(str_to_num(".5"), 0.5);
        assert_eq!(str_to_num("+.5"), 0.5);
        assert_eq!(str_to_num("1e3"), 1000.0);
        assert_eq!(str_to_num("-2.5E-1"), -0.25);
        assert_eq!(str_to_num("Infinity"), f64::INFINITY);
        assert_eq!(str_to_num("-Infinity"), f64::NEG_INFINITY);
        assert!(str_to_num("-0").is_sign_negative());
        for bad in ["inf", "nan", "NaN", "infinity", "12px", "1e", ".", "0x", "-0x1", "1_000", "1 2", "e5"] {
            assert!(str_to_num(bad).is_nan(), "{}", bad);
        }
    }

    #[test]
    fn parse_int_and_float() {
        assert_eq!(parse_int("  42px", 10), 42.0);
        assert_eq!(parse_int("0x1F", 0), 31.0);
        assert_eq!(parse_int("0x1F", 16), 31.0);
        assert_eq!(parse_int("1F", 16), 31.0);
        assert_eq!(parse_int("ff", 16), 255.0);
        assert_eq!(parse_int("-12", 10), -12.0);
        assert_eq!(parse_int("12.9", 10), 12.0);
        assert_eq!(parse_int("0x1F", 10), 0.0);
        assert_eq!(parse_int("101", 2), 5.0);
        assert!(parse_int("z", 10).is_nan());
        assert!(parse_int("", 10).is_nan());
        assert!(parse_int("10", 1).is_nan());
        assert_eq!(parse_float("2.75abc"), 2.75);
        assert_eq!(parse_float("-.5e1x"), -5.0);
        assert_eq!(parse_float("  1e"), 1.0);
        assert_eq!(parse_float("1.e2"), 100.0);
        assert_eq!(parse_float("Infinityx"), f64::INFINITY);
        assert!(parse_float("e5").is_nan());
        assert!(parse_float(".").is_nan());
        assert!(parse_float("-").is_nan());
    }

    #[test]
    fn integer_and_round() {
        assert!(is_integer(5.0));
        assert!(is_integer(-0.0));
        assert!(!is_integer(5.5));
        assert!(!is_integer(f64::INFINITY));
        assert!(!is_integer(f64::NAN));
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(2.4), 2.0);
        assert_eq!(round(0.49999999999999994), 0.0);
        assert!(round(-0.5).is_sign_negative());
        assert!(round(-0.2).is_sign_negative());
    }

    #[test]
    fn to_fixed_like_js() {
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(to_fixed(2.5, 0), "3");
        assert_eq!(to_fixed(0.5, 0), "1");
        assert_eq!(to_fixed(-1.5, 0), "-2");
        assert_eq!(to_fixed(1.45, 1), "1.4");
        assert_eq!(to_fixed(0.05, 1), "0.1");
        assert_eq!(to_fixed(123.456, 2), "123.46");
        assert_eq!(to_fixed(0.0, 2), "0.00");
        assert_eq!(to_fixed(-0.0, 2), "0.00");
        assert_eq!(to_fixed(-0.0001, 2), "-0.00");
        assert_eq!(to_fixed(0.000001, 2), "0.00");
        assert_eq!(to_fixed(1.0, 3), "1.000");
        assert_eq!(to_fixed(10.0 / 3.0, 5), "3.33333");
        assert_eq!(to_fixed(9.995, 2), "9.99");
        assert_eq!(to_fixed(99.996, 2), "100.00");
        assert_eq!(to_fixed(1e21, 2), "1e+21");
        assert_eq!(to_fixed(f64::NAN, 2), "NaN");
        assert_eq!(to_fixed(1234.5678, 0), "1235");
    }

    #[test]
    fn to_precision_like_js() {
        assert_eq!(to_precision(123.456, 4), "123.5");
        assert_eq!(to_precision(0.000123, 2), "0.00012");
        assert_eq!(to_precision(1e21, 3), "1.00e+21");
        assert_eq!(to_precision(123456.0, 2), "1.2e+5");
        assert_eq!(to_precision(1.0, 1), "1");
        assert_eq!(to_precision(0.0, 3), "0.00");
        assert_eq!(to_precision(99.99, 3), "100");
        assert_eq!(to_precision(0.00001, 1), "0.00001");
        assert_eq!(to_precision(1e-7, 1), "1e-7");
        assert_eq!(to_precision(-1.5, 3), "-1.50");
    }

    #[test]
    fn to_string_radix_like_js() {
        assert_eq!(to_string_radix(255.0, 16), "ff");
        assert_eq!(to_string_radix(-255.0, 2), "-11111111");
        assert_eq!(to_string_radix(0.5, 2), "0.1");
        assert_eq!(to_string_radix(3.75, 2), "11.11");
        assert_eq!(to_string_radix(35.0, 36), "z");
        assert_eq!(to_string_radix(12648430.0, 16), "c0ffee");
        assert_eq!(to_string_radix(0.0, 16), "0");
        assert_eq!(to_string_radix(12.5, 10), "12.5");
    }

    #[test]
    fn utf16_helpers() {
        let s = "a\u{1F600}b";
        assert_eq!(utf16_len(s), 4);
        assert_eq!(utf16_len("abc"), 3);
        assert_eq!(substring(s, 1, 3), "\u{1F600}");
        assert_eq!(substring(s, 3, 1), "\u{1F600}");
        assert_eq!(substring(s, 0, 2), "a\u{FFFD}");
        assert_eq!(substring(s, 3, 100), "b");
        assert_eq!(substring_from(s, 1), "\u{1F600}b");
        assert_eq!(substring_from("hello", 10), "");
        assert_eq!(slice("hello", -3, None), "llo");
        assert_eq!(slice("hello", 1, Some(-1)), "ell");
        assert_eq!(slice("hello", 4, Some(2)), "");
        assert_eq!(char_at(s, 3), "b");
        assert_eq!(char_at(s, 0), "a");
        assert_eq!(char_at(s, 1), "\u{FFFD}");
        assert_eq!(char_at(s, 4), "");
        assert_eq!(char_code_at(s, 1), Some(0xD83D));
        assert_eq!(char_code_at(s, 2), Some(0xDE00));
        assert_eq!(char_code_at(s, 3), Some(b'b' as u16));
        assert_eq!(char_code_at(s, 4), None);
        assert_eq!(code_point_at(s, 1), Some(0x1F600));
        assert_eq!(code_point_at(s, 2), Some(0xDE00));
        assert_eq!(index_of("a\u{1F600}b\u{1F600}", "\u{1F600}", 2), 4);
        assert_eq!(index_of("a\u{1F600}b\u{1F600}", "b", 0), 3);
        assert_eq!(index_of("abc", "", 10), 3);
        assert_eq!(index_of("abc", "d", 0), -1);
        assert_eq!(last_index_of("a\u{1F600}b\u{1F600}", "\u{1F600}"), 4);
        assert_eq!(last_index_of("abc", ""), 3);
        assert_eq!(last_index_of("abc", "x"), -1);
        assert_eq!(utf16_index_to_byte(s, 3), Some(5));
        assert_eq!(utf16_index_to_byte(s, 2), None);
        assert_eq!(byte_index_to_utf16(s, 5), 3);
    }

    #[test]
    fn string_functions() {
        assert_eq!(from_char_code(0x41), "A");
        assert_eq!(from_char_code(0x3000), "\u{3000}");
        assert_eq!(from_char_code(0xD800), "\u{FFFD}");
        assert_eq!(from_char_code(0x1F600), "\u{1F600}");
        assert_eq!(split("a,b,,c", ","), vec!["a", "b", "", "c"]);
        assert_eq!(split("", ","), vec![""]);
        assert_eq!(split("ab", ""), vec!["a", "b"]);
        assert!(split("", "").is_empty());
        assert_eq!(replace_str("aXbX", "X", "[$&]"), "a[X]bX");
        assert_eq!(replace_str("abc", "b", "$`$'"), "aacc");
        assert_eq!(replace_str("abc", "b", "$1"), "a$1c");
        assert_eq!(replace_str("abc", "b", "$$"), "a$c");
        assert_eq!(replace_str("abc", "b", "$<x>"), "a$<x>c");
        assert_eq!(replace_str("abc", "", "-"), "-abc");
        assert_eq!(replace_str("abc", "z", "-"), "abc");
        assert_eq!(trim("\u{FEFF} x \u{3000}\n"), "x");
        assert_eq!(trim_start("  x "), "x ");
        assert_eq!(trim_end("  x "), "  x");
        assert!(is_js_whitespace('\u{2028}'));
        assert!(!is_js_whitespace('\u{180E}'));
        assert!(!is_js_whitespace('\u{200B}'));
        assert_eq!(pad_start("5", 3, "0"), "005");
        assert_eq!(pad_start("abc", 2, "0"), "abc");
        assert_eq!(pad_end("ab", 5, "xy"), "abxyx");
        assert_eq!(compare_utf16("\u{FF5E}", "\u{1F600}"), Ordering::Greater);
        assert_eq!(compare_utf16("a", "b"), Ordering::Less);
        assert_eq!(compare_utf16("ab", "a"), Ordering::Greater);
        let mut v = vec!["b".to_string(), "a".to_string(), "B".to_string(), "\u{1F600}".to_string(), "\u{FF5E}".to_string()];
        sort_strings(&mut v);
        assert_eq!(v, vec!["B", "a", "b", "\u{1F600}", "\u{FF5E}"]);
        let owned = vec!["x".to_string(), "y".to_string()];
        assert_eq!(strs(&owned), vec!["x", "y"]);
        assert_eq!(json_stringify_str("a\"b\n"), "\"a\\\"b\\n\"");
    }

    #[test]
    fn substitution_patterns() {
        let caps = [Some("A"), None];
        assert_eq!(get_substitution("Ab", "xAby", 1, &caps, None, "[$1|$2|$3|$01|$10|$0]"), "[A||$3|A|A0|$0]");
        let lookup = |name: &str| if name == "n" { Some("N".to_string()) } else { None };
        let f: &dyn Fn(&str) -> Option<String> = &lookup;
        assert_eq!(get_substitution("Ab", "xAby", 1, &caps, Some(f), "<$<n>|$<m>|$<n"), "<N||$<n");
    }
}
