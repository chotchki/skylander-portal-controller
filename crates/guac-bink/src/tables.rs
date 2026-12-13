//! The `.tables` text format of docs/native/bink/tables/ (design decision 7)
//! and the check that a decoder's array equals a named table, so a retyped
//! digit can't survive.
//!
//! The format: `table <name> <type> <dims>` opens a table, numbers follow over
//! any number of lines (separated by spaces, tabs or commas; decimal or `0x`
//! hex, either with a sign), `end` closes it. A line whose first non-blank
//! character is `#` is a comment, inside a table or out. `<type>` is one of
//! `u8 i8 u16 i16 u32 i32 f32`; `<dims>` is one count or several joined by `x`
//! (`64`, `16x64`, `2x13x2`), row-major. Each value must fit its type and a
//! table must hold exactly the product of its dims.

use std::fmt;

use crate::error::{Error, Kind, Layer};

/// The largest table the parser takes: well past any codec table, small
/// enough that a typo in the dims can't ask for gigabytes.
pub const MAX_VALUES: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElemType {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    F32,
}

impl ElemType {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "u8" => ElemType::U8,
            "i8" => ElemType::I8,
            "u16" => ElemType::U16,
            "i16" => ElemType::I16,
            "u32" => ElemType::U32,
            "i32" => ElemType::I32,
            "f32" => ElemType::F32,
            _ => return None,
        })
    }

    fn int_range(self) -> Option<(i64, i64)> {
        Some(match self {
            ElemType::U8 => (0, u8::MAX.into()),
            ElemType::I8 => (i8::MIN.into(), i8::MAX.into()),
            ElemType::U16 => (0, u16::MAX.into()),
            ElemType::I16 => (i16::MIN.into(), i16::MAX.into()),
            ElemType::U32 => (0, u32::MAX.into()),
            ElemType::I32 => (i32::MIN.into(), i32::MAX.into()),
            ElemType::F32 => return None,
        })
    }
}

impl fmt::Display for ElemType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ElemType::U8 => "u8",
            ElemType::I8 => "i8",
            ElemType::U16 => "u16",
            ElemType::I16 => "i16",
            ElemType::U32 => "u32",
            ElemType::I32 => "i32",
            ElemType::F32 => "f32",
        })
    }
}

/// A value as read: every integer type fits an `i64`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name: String,
    pub ty: ElemType,
    pub dims: Vec<usize>,
    pub values: Vec<Value>,
}

impl Table {
    /// `[i][j]..` of flat position `flat`, for messages.
    fn index_of(&self, mut flat: usize) -> String {
        let mut idx = vec![0; self.dims.len()];
        for (k, d) in self.dims.iter().enumerate().rev() {
            idx[k] = flat % d;
            flat /= d;
        }
        idx.iter().map(|i| format!("[{i}]")).collect()
    }
}

fn err(field: &'static str, kind: Kind, line: usize) -> Error {
    Error::new(Layer::Tables, field, kind).on_line(line as u32)
}

fn parse_int(token: &str) -> Option<i64> {
    let (neg, body) = match token.as_bytes().first() {
        Some(b'-') => (true, &token[1..]),
        Some(b'+') => (false, &token[1..]),
        _ => (false, token),
    };
    let magnitude = if let Some(hex) = body.strip_prefix("0x") {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        i64::from_str_radix(hex, 16).ok()?
    } else {
        if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        body.parse::<i64>().ok()?
    };
    Some(if neg { -magnitude } else { magnitude })
}

fn parse_value(ty: ElemType, token: &str, line: usize) -> Result<Value, Error> {
    match ty.int_range() {
        Some((min, max)) => {
            let v = parse_int(token)
                .ok_or_else(|| err("value", Kind::Inconsistent("not a whole number"), line))?;
            if v < min || v > max {
                return Err(err("value", Kind::OutOfRange { value: v, min, max }, line));
            }
            Ok(Value::Int(v))
        }
        None => match token.parse::<f32>() {
            Ok(v) if v.is_finite() => Ok(Value::Float(v)),
            _ => Err(err(
                "value",
                Kind::Inconsistent("not a finite number"),
                line,
            )),
        },
    }
}

fn parse_dims(s: &str, line: usize) -> Result<Vec<usize>, Error> {
    let mut dims = Vec::new();
    let mut total: usize = 1;
    for part in s.split('x') {
        let d = part
            .parse::<usize>()
            .ok()
            .filter(|&d| d > 0 && part.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| err("dims", Kind::Inconsistent("not counts joined by x"), line))?;
        total = total
            .checked_mul(d)
            .filter(|&t| t <= MAX_VALUES)
            .ok_or_else(|| {
                err(
                    "dims",
                    Kind::OutOfRange {
                        value: i64::try_from(d).unwrap_or(i64::MAX),
                        min: 1,
                        max: MAX_VALUES as i64,
                    },
                    line,
                )
            })?;
        dims.push(d);
    }
    Ok(dims)
}

/// Every table in a `.tables` file, in file order.
pub fn parse(text: &str) -> Result<Vec<Table>, Error> {
    let mut tables: Vec<Table> = Vec::new();
    let mut open: Option<(Table, usize, usize)> = None; // table, expected count, line opened
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let s = raw.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        match open.take() {
            None => {
                let parts: Vec<&str> = s.split_whitespace().collect();
                let [kw, name, ty, dims] = parts[..] else {
                    return Err(err(
                        "table header",
                        Kind::Inconsistent("not `table <name> <type> <dims>`"),
                        line,
                    ));
                };
                if kw != "table" {
                    return Err(err(
                        "table header",
                        Kind::Inconsistent("a line outside a table that doesn't open one"),
                        line,
                    ));
                }
                if tables.iter().any(|t| t.name == name) {
                    return Err(err(
                        "table name",
                        Kind::Inconsistent("a second table of the same name"),
                        line,
                    ));
                }
                let ty = ElemType::parse(ty).ok_or_else(|| {
                    err(
                        "type",
                        Kind::Inconsistent("not one of u8 i8 u16 i16 u32 i32 f32"),
                        line,
                    )
                })?;
                let dims = parse_dims(dims, line)?;
                let expected = dims.iter().product();
                let table = Table {
                    name: name.to_owned(),
                    ty,
                    dims,
                    values: Vec::new(),
                };
                open = Some((table, expected, line));
            }
            Some((mut table, expected, opened)) => {
                if s == "end" {
                    if table.values.len() != expected {
                        return Err(err(
                            "value count",
                            Kind::OutOfRange {
                                value: table.values.len() as i64,
                                min: expected as i64,
                                max: expected as i64,
                            },
                            line,
                        ));
                    }
                    tables.push(table);
                    continue;
                }
                for token in s.split([' ', '\t', ',']).filter(|t| !t.is_empty()) {
                    if table.values.len() == expected {
                        return Err(err(
                            "value count",
                            Kind::Inconsistent("more values than the dims hold"),
                            line,
                        ));
                    }
                    table.values.push(parse_value(table.ty, token, line)?);
                }
                open = Some((table, expected, opened));
            }
        }
    }
    if let Some((_, _, opened)) = open {
        return Err(err("end", Kind::Truncated, opened));
    }
    Ok(tables)
}

/// The Rust types a decoder's arrays use, one a `.tables` type: `u8` to `i32`
/// and `f32`.
pub trait Element: Copy + PartialEq + fmt::Debug {
    const TYPE: ElemType;
    fn from_value(v: Value) -> Option<Self>;
}

macro_rules! int_element {
    ($t:ty, $e:expr) => {
        impl Element for $t {
            const TYPE: ElemType = $e;
            fn from_value(v: Value) -> Option<Self> {
                match v {
                    Value::Int(i) => <$t>::try_from(i).ok(),
                    Value::Float(_) => None,
                }
            }
        }
    };
}

int_element!(u8, ElemType::U8);
int_element!(i8, ElemType::I8);
int_element!(u16, ElemType::U16);
int_element!(i16, ElemType::I16);
int_element!(u32, ElemType::U32);
int_element!(i32, ElemType::I32);

impl Element for f32 {
    const TYPE: ElemType = ElemType::F32;
    fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Float(f) => Some(f),
            Value::Int(_) => None,
        }
    }
}

/// Whether `actual` (flattened row-major: a 2-D array's `.as_flattened()`)
/// equals table `name` of `text`, its type included; the first difference in
/// words if not.
pub fn check<T: Element>(text: &str, name: &str, actual: &[T]) -> Result<(), String> {
    let tables = parse(text).map_err(|e| e.to_string())?;
    let table = tables
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("no table named {name}"))?;
    if table.ty != T::TYPE {
        return Err(format!(
            "table {name} is {}, the array is {}",
            table.ty,
            T::TYPE
        ));
    }
    if table.values.len() != actual.len() {
        return Err(format!(
            "table {name} holds {} values, the array {}",
            table.values.len(),
            actual.len()
        ));
    }
    for (k, (&v, &a)) in table.values.iter().zip(actual).enumerate() {
        let want =
            T::from_value(v).ok_or_else(|| format!("table {name}: {v:?} is no {}", T::TYPE))?;
        if want != a {
            return Err(format!(
                "table {name}{}: the file has {want:?}, the array {a:?}",
                table.index_of(k)
            ));
        }
    }
    Ok(())
}

/// [`check`], panicking with the difference.
#[track_caller]
pub fn assert_table<T: Element>(text: &str, name: &str, actual: &[T]) {
    if let Err(e) = check(text, name, actual) {
        panic!("{e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# a comment
table small u8 4
1\t2, 3,4
end

  # an indented comment
table grid i16 2x3
-1 0x10 -0x8
# inside a table
+7,
32767 -32768
end
table cube u32 2x1x2
0xffffffff 0 1 2
end
table f f32 3
0.5 -1.25e-3 2
end
";

    #[test]
    fn parses_names_types_dims_and_values() {
        let t = parse(SAMPLE).unwrap();
        assert_eq!(t.len(), 4);
        assert_eq!(t[0].name, "small");
        assert_eq!(t[0].ty, ElemType::U8);
        assert_eq!(t[0].dims, vec![4]);
        assert_eq!(
            t[0].values,
            vec![Value::Int(1), Value::Int(2), Value::Int(3), Value::Int(4)]
        );
        assert_eq!(t[1].dims, vec![2, 3]);
        assert_eq!(
            t[1].values,
            [-1, 16, -8, 7, 32_767, -32_768].map(Value::Int).to_vec()
        );
        assert_eq!(t[2].dims, vec![2, 1, 2]);
        assert_eq!(t[2].values[0], Value::Int(0xffff_ffff));
        assert_eq!(
            t[3].values,
            vec![Value::Float(0.5), Value::Float(-1.25e-3), Value::Float(2.0)]
        );
    }

    fn refusal(text: &str) -> Error {
        parse(text).expect_err("parsed a broken file")
    }

    #[test]
    fn a_value_that_does_not_fit_its_type_is_refused() {
        for (ty, bad) in [
            ("u8", "256"),
            ("u8", "-1"),
            ("i8", "128"),
            ("i8", "-129"),
            ("u16", "0x10000"),
            ("i16", "32768"),
            ("u32", "4294967296"),
            ("i32", "-2147483649"),
        ] {
            let e = refusal(&format!("table t {ty} 1\n{bad}\nend\n"));
            assert!(
                matches!(e.kind(), Kind::OutOfRange { .. }),
                "{ty} {bad}: {e}"
            );
            assert_eq!(e.at(), Some(crate::error::At::Line(2)));
        }
        for (ty, edge) in [
            ("u8", "255"),
            ("i8", "-128"),
            ("i32", "-2147483648"),
            ("u32", "0xFFFFFFFF"),
        ] {
            parse(&format!("table t {ty} 1\n{edge}\nend\n")).unwrap();
        }
    }

    #[test]
    fn malformed_numbers_are_refused() {
        // A sign after the `0x` and an upper-case `0X` aren't the format's.
        for bad in [
            "1.5", "0x", "x10", "--1", "1e3", "0xg", "12a", "-", "0x+5", "0x-5", "-0x-5", "0X1f",
        ] {
            let e = refusal(&format!("table t i32 1\n{bad}\nend\n"));
            assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{bad}: {e}");
        }
        for bad in ["nan", "inf", "abc"] {
            refusal(&format!("table t f32 1\n{bad}\nend\n"));
        }
    }

    #[test]
    fn the_count_must_match_the_dims() {
        let e = refusal("table t u8 2x2\n1 2 3\nend\n");
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: 3,
                min: 4,
                max: 4
            }
        );
        assert_eq!(e.at(), Some(crate::error::At::Line(3)));
        let e = refusal("table t u8 2\n1 2 3\nend\n");
        assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
    }

    #[test]
    fn headers_and_structure_are_checked() {
        for bad in [
            "tabel t u8 1\n1\nend\n",
            "table t u8\n1\nend\n",
            "table t u9 1\n1\nend\n",
            "table t u8 0\nend\n",
            "table t u8 2x\n1 2\nend\n",
            "table t u8 -2\nend\n",
            "1 2 3\n",
            "end\n",
        ] {
            refusal(bad);
        }
        // dims are digits joined by x: a sign is no count
        for bad in ["table t u8 +2\n1 2\nend\n", "table t u8 2x+1\n1 2\nend\n"] {
            assert_eq!(refusal(bad).field(), "dims", "{bad}");
        }
        // a name used twice, next to its first or not
        let e = refusal("table t u8 1\n1\nend\ntable t u8 1\n1\nend\n");
        assert_eq!(
            (e.field(), e.at()),
            ("table name", Some(crate::error::At::Line(4)))
        );
        let e = refusal("table a u8 1\n1\nend\ntable b u8 1\n1\nend\ntable a u8 1\n1\nend\n");
        assert_eq!(
            (e.field(), e.at()),
            ("table name", Some(crate::error::At::Line(7)))
        );
        let e = refusal("table t u8 2\n1 2\n");
        assert_eq!(e.kind(), &Kind::Truncated);
        assert_eq!(e.at(), Some(crate::error::At::Line(1)));
        // dims whose product runs past the cap are refused at the header; the
        // cap itself passes the header and fails only on its missing values
        let e = refusal("table t u8 1024x1025\nend\n");
        assert!(matches!(e.kind(), Kind::OutOfRange { .. }), "{e}");
        assert_eq!(
            (e.field(), e.at()),
            ("dims", Some(crate::error::At::Line(1)))
        );
        let e = refusal("table t u8 1024x1024\nend\n");
        assert_eq!(e.field(), "value count");
        refusal("table t u8 99999999999999999999x2\nend\n");
        refusal("table t u8 4294967296x4294967296x4294967296\nend\n");
        // empty file: no tables
        assert!(parse("# nothing\n\n").unwrap().is_empty());
    }

    #[test]
    fn check_compares_type_length_and_every_value() {
        check(SAMPLE, "small", &[1u8, 2, 3, 4]).unwrap();
        check(
            SAMPLE,
            "grid",
            [[-1i16, 16, -8], [7, 32_767, -32_768]].as_flattened(),
        )
        .unwrap();
        check(SAMPLE, "cube", &[u32::MAX, 0, 1, 2]).unwrap();
        check(SAMPLE, "f", &[0.5f32, -1.25e-3, 2.0]).unwrap();

        let e = check(
            SAMPLE,
            "grid",
            [[-1i16, 16, -8], [7, 32_766, -32_768]].as_flattened(),
        )
        .unwrap_err();
        assert_eq!(e, "table grid[1][1]: the file has 32767, the array 32766");
        // the first value is compared too
        assert_eq!(
            check(
                SAMPLE,
                "grid",
                [[-2i16, 16, -8], [7, 32_767, -32_768]].as_flattened()
            )
            .unwrap_err(),
            "table grid[0][0]: the file has -1, the array -2"
        );
        let e = check(SAMPLE, "cube", &[u32::MAX, 0, 1, 3]).unwrap_err();
        assert!(e.contains("cube[1][0][1]"), "{e}");
        let e = check(SAMPLE, "small", &[1i8, 2, 3, 4]).unwrap_err();
        assert_eq!(e, "table small is u8, the array is i8");
        let e = check(SAMPLE, "small", &[1u8, 2, 3]).unwrap_err();
        assert!(e.contains("holds 4 values, the array 3"), "{e}");
        assert_eq!(
            check(SAMPLE, "nope", &[1u8]).unwrap_err(),
            "no table named nope"
        );
        assert!(check("table t u8 1\n1\n", "t", &[1u8]).is_err());
    }

    #[test]
    #[should_panic(expected = "table small[2]")]
    fn assert_table_panics_with_the_place() {
        assert_table(SAMPLE, "small", &[1u8, 2, 9, 4]);
    }

    /// Each Markdown link target `](tables/<name>)`'s name, in order; no
    /// Markdown parse, so a bare `(tables/…)` isn't one.
    fn linked_tables(readme: &str) -> Vec<&str> {
        readme
            .match_indices("](tables/")
            .filter_map(|(i, m)| {
                let rest = &readme[i + m.len()..];
                rest.find(')').map(|end| &rest[..end])
            })
            .collect()
    }

    /// Every `.tables` file the bink README links exists, parses and holds a
    /// table: the decoder lanes' checks stand on these. The README is the list,
    /// so a page's file joins the check the day the README links it, and a
    /// file nobody links (one a page author is still writing) stays out.
    #[test]
    fn the_pages_tables_files_parse() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/native/bink");
        let readme = std::fs::read_to_string(root.join("README.md"))
            .unwrap_or_else(|e| panic!("{}: {e}", root.display()));
        let linked = linked_tables(&readme);
        assert!(linked.len() >= 3, "the README links {linked:?}");
        for name in linked {
            let path = root.join("tables").join(name);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let tables = parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(!tables.is_empty(), "{}: no tables", path.display());
        }
    }

    #[test]
    fn the_readme_links_are_read_whole() {
        let readme = "| [a](a.md) | x | [tables/audio.tables](tables/audio.tables) |\n\
                      [tables/v1.tables](tables/v1.tables) and (tables/not-a-link)";
        assert_eq!(linked_tables(readme), vec!["audio.tables", "v1.tables"]);
    }
}
