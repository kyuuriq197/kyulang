use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// Arrays are reference values: assigning or passing one shares the same
/// underlying storage. Cycles are allowed and handled by the printer.
pub type ArrayRef = Rc<RefCell<Vec<Value>>>;

/// Records (structs) are reference values too. Fields keep insertion order.
pub type RecordRef = Rc<RefCell<Vec<(String, Value)>>>;

#[derive(Clone, Debug)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    Str(Rc<str>),
    Array(ArrayRef),
    Record(RecordRef),
}

impl Value {
    pub fn str(text: impl Into<Rc<str>>) -> Self {
        Value::Str(text.into())
    }

    pub fn array(items: Vec<Value>) -> Self {
        Value::Array(Rc::new(RefCell::new(items)))
    }

    pub fn record(fields: Vec<(String, Value)>) -> Self {
        Value::Record(Rc::new(RefCell::new(fields)))
    }

    /// Read a field of a record (`None` if this is not a record or the field
    /// does not exist).
    pub fn field(&self, name: &str) -> Option<Value> {
        let Value::Record(fields) = self else {
            return None;
        };
        fields
            .borrow()
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    }

    /// Write a field of a record, adding it when it does not exist yet.
    /// Returns `false` if this value is not a record.
    pub fn set_field(&self, name: &str, value: Value) -> bool {
        let Value::Record(fields) = self else {
            return false;
        };
        let mut fields = fields.borrow_mut();
        if let Some((_, slot)) = fields.iter_mut().find(|(key, _)| key == name) {
            *slot = value;
        } else {
            fields.push((name.to_string(), value));
        }
        true
    }

    pub fn is_truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::Str(_) => "string",
            Value::Array(_) => "array",
            Value::Record(_) => "record",
        }
    }

    pub fn equals(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            // Arrays and records compare by identity: `a == b` when both names
            // refer to the same array / record.
            (Value::Array(a), Value::Array(b)) => Rc::ptr_eq(a, b),
            (Value::Record(a), Value::Record(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn fmt_value(&self, f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
        match self {
            Value::Nil => f.write_str("nil"),
            Value::Bool(value) => write!(f, "{value}"),
            Value::Number(value) => f.write_str(&format_number(*value)),
            Value::Str(text) => f.write_str(text),
            Value::Array(items) => {
                if depth >= 4 {
                    return f.write_str("[...]");
                }
                f.write_str("[")?;
                for (index, item) in items.borrow().iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    item.fmt_value(f, depth + 1)?;
                }
                f.write_str("]")
            }
            Value::Record(fields) => {
                if depth >= 4 {
                    return f.write_str("{...}");
                }
                let fields = fields.borrow();
                if fields.is_empty() {
                    return f.write_str("{}");
                }
                f.write_str("{ ")?;
                for (index, (name, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{name}: ")?;
                    value.fmt_value(f, depth + 1)?;
                }
                f.write_str(" }")
            }
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fmt_value(f, 0)
    }
}

pub fn format_number(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_nicely() {
        assert_eq!(format_number(10.0), "10");
        assert_eq!(format_number(-3.0), "-3");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(0.0), "0");
        assert_eq!(format_number(f64::INFINITY), "inf");
        assert_eq!(format_number(f64::NAN), "nan");
    }

    #[test]
    fn truthiness_and_equality() {
        assert!(!Value::Nil.is_truthy());
        assert!(!Value::Bool(false).is_truthy());
        assert!(Value::Bool(true).is_truthy());
        assert!(Value::Number(0.0).is_truthy());
        assert!(Value::str("").is_truthy());

        assert!(Value::Number(1.0).equals(&Value::Number(1.0)));
        assert!(!Value::Number(1.0).equals(&Value::Bool(true)));
        assert!(Value::str("ab").equals(&Value::str("ab")));
        assert!(!Value::Nil.equals(&Value::Bool(false)));

        let a = Value::array(vec![Value::Number(1.0)]);
        let b = a.clone();
        let c = Value::array(vec![Value::Number(1.0)]);
        assert!(a.is_truthy());
        assert!(Value::array(Vec::new()).is_truthy());
        assert!(a.equals(&b));
        assert!(!a.equals(&c));
        assert_eq!(a.type_name(), "array");
    }

    #[test]
    fn prints_arrays_and_cycles_without_recursing_forever() {
        let nested = Value::array(vec![
            Value::Number(1.0),
            Value::array(vec![Value::str("a"), Value::Bool(true), Value::Nil]),
        ]);
        assert_eq!(nested.to_string(), "[1, [a, true, nil]]");

        let cyclic = Value::array(Vec::new());
        let Value::Array(storage) = &cyclic else {
            unreachable!()
        };
        storage.borrow_mut().push(cyclic.clone());
        let printed = cyclic.to_string();
        assert!(printed.starts_with("[[[["));
        assert!(printed.contains("[...]"));
    }

    #[test]
    fn records_print_fields_keep_identity_and_handle_cycles() {
        let rec = Value::record(vec![
            ("x".into(), Value::Number(1.0)),
            ("name".into(), Value::str("kyu")),
            (
                "nested".into(),
                Value::array(vec![Value::Nil, Value::Bool(true)]),
            ),
        ]);
        assert_eq!(rec.to_string(), "{ x: 1, name: kyu, nested: [nil, true] }");
        assert_eq!(rec.type_name(), "record");
        assert_eq!(Value::record(Vec::new()).to_string(), "{}");

        let copy = rec.clone();
        let other = Value::record(vec![("x".into(), Value::Number(1.0))]);
        assert!(rec.equals(&copy));
        assert!(!rec.equals(&other));
        assert!(rec.is_truthy());

        assert_eq!(rec.field("x").unwrap().to_string(), "1");
        assert!(rec.field("missing").is_none());
        assert!(rec.set_field("x", Value::Number(5.0)));
        assert!(rec.set_field("extra", Value::Bool(true)));
        assert_eq!(
            rec.to_string(),
            "{ x: 5, name: kyu, nested: [nil, true], extra: true }"
        );
        assert!(!Value::Number(1.0).set_field("x", Value::Nil));
        assert!(Value::Number(1.0).field("x").is_none());

        let cyclic = Value::record(Vec::new());
        assert!(cyclic.set_field("self", cyclic.clone()));
        let printed = cyclic.to_string();
        assert!(printed.starts_with("{ self: { self: "));
        assert!(printed.contains("{...}"));
    }
}
