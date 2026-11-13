//! owner: P0 (C-WP1) — 02 §3 conventions
//! serde helpers shared by the types.

use serde::Serializer;

/// `skip_serializing_if` for literal-`true` flags (`x?: true`).
pub fn is_false(b: &bool) -> bool {
    !*b
}

/// `serialize_with` for `f64` fields: written as `JSON.stringify` writes them, an integral value without `.0`
/// (`4000`, not `4000.0`), so files match the old app byte for byte (06 INT ruling "JSON numbers").
/// ponytail: other values go through serde_json's ryu, which differs from JS only in [1e-6, 1e-5)
/// (`1e-6` vs `0.000001`) and for integers past 2^63; a raw-number writer would fix both.
pub fn js_f64<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0.0 && v.abs() < 9.2e18 {
        s.serialize_i64(*v as i64)
    } else {
        s.serialize_f64(*v)
    }
}

/// [`js_f64`] for `Option<f64>` fields.
pub fn js_opt_f64<S: Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(v) => js_f64(v, s),
        None => s.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    #[derive(serde::Serialize)]
    struct T {
        #[serde(serialize_with = "super::js_f64")]
        a: f64,
        #[serde(serialize_with = "super::js_opt_f64")]
        b: Option<f64>,
    }

    #[test]
    fn numbers_like_json_stringify() {
        let s = |a, b| serde_json::to_string(&T { a, b }).unwrap();
        assert_eq!(s(4000.0, Some(-0.0)), r#"{"a":4000,"b":0}"#);
        assert_eq!(s(0.0123, None), r#"{"a":0.0123,"b":null}"#);
        assert_eq!(s(1.5e-7, Some(f64::NAN)), r#"{"a":1.5e-7,"b":null}"#);
    }
}
