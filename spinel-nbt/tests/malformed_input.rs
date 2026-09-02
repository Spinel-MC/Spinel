// Regression: malformed NBT must not crash — oversized arrays and deep nesting.
use spinel_nbt::Nbt;

const COMPOUND_ID: u8 = 10;
const INT_ARRAY_ID: u8 = 11;
const END_ID: u8 = 0;

fn named_header(tag_id: u8, name: &str) -> Vec<u8> {
    let mut v = vec![tag_id];
    v.extend_from_slice(&(name.len() as u16).to_be_bytes());
    v.extend_from_slice(name.as_bytes());
    v
}

#[test]
fn oversized_int_array_length_is_error_not_ooms() {
    // Root compound { "a": IntArray(len = 2_000_000_000) } with no element data.
    let mut buf = named_header(COMPOUND_ID, "");
    buf.extend_from_slice(&named_header(INT_ARRAY_ID, "a"));
    buf.extend_from_slice(&2_000_000_000i32.to_be_bytes());
    buf.push(END_ID);

    let mut c = std::io::Cursor::new(buf.as_slice());
    let r = Nbt::read_from_stream(&mut c);
    assert!(r.is_err(), "expected an error, got {r:?}");
}

#[test]
fn deeply_nested_compounds_are_error_not_overflow() {
    let depth = 100_000;
    let mut inner = Vec::new();
    for _ in 0..depth {
        inner.extend_from_slice(&named_header(COMPOUND_ID, "a"));
    }
    for _ in 0..depth + 1 {
        inner.push(END_ID);
    }
    let mut full = named_header(COMPOUND_ID, "");
    full.extend_from_slice(&inner);

    let mut c = std::io::Cursor::new(full.as_slice());
    let r = Nbt::read_from_stream(&mut c);
    assert!(r.is_err(), "expected an error, got Ok");
}

#[test]
fn valid_nbt_still_parses() {
    // Root compound { "n": Int(7) }.
    let mut buf = named_header(COMPOUND_ID, "");
    buf.extend_from_slice(&named_header(3, "n")); // INT_ID = 3
    buf.extend_from_slice(&7i32.to_be_bytes());
    buf.push(END_ID);

    let mut c = std::io::Cursor::new(buf.as_slice());
    let (_, tag) = Nbt::read_from_stream(&mut c).expect("valid NBT should parse");
    match tag {
        Nbt::Compound(_) => {}
        other => panic!("expected a compound, got {other:?}"),
    }
}
