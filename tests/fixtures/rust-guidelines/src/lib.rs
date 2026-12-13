// Known-answer fixture for the Clippy and rustc lints mapped in
// profiles/guidelines/{scrc,anssi-rust,cwe}.yaml.
// LINTS: unsafe_code,clippy::integer_division,clippy::integer_division_remainder_used,clippy::as_conversions,clippy::as_underscore,clippy::ptr_as_ptr,clippy::arithmetic_side_effects,clippy::unwrap_used,clippy::expect_used,clippy::panic,clippy::unreachable,clippy::todo,clippy::unimplemented,clippy::indexing_slicing,clippy::mem_forget,clippy::enum_variant_names,clippy::self_named_constructors
// A line marked "EXPECT: a, b" must receive exactly those lints; every other
// line must receive none of the listed lints.
#![allow(dead_code, clippy::not_unsafe_ptr_arg_deref, clippy::new_without_default)]

pub fn divide(a: u32, b: u32) -> u32 {
    a / b // EXPECT: clippy::integer_division, clippy::integer_division_remainder_used, clippy::arithmetic_side_effects
}
pub fn divide_checked(a: u32, b: u32) -> Option<u32> {
    a.checked_div(b)
}
pub fn widen(a: u8) -> u32 {
    a as u32 // EXPECT: clippy::as_conversions
}
pub fn widen_lossless(a: u8) -> u32 {
    u32::from(a)
}
pub fn erase(p: *const u32) -> *const u8 {
    p as _ // EXPECT: clippy::as_conversions, clippy::as_underscore, clippy::ptr_as_ptr
}
pub fn erase_cast(p: *const u32) -> *const u8 {
    p.cast::<u8>()
}
pub fn erase_typed(p: *const u32) -> *const u8 {
    p as *const u8 // EXPECT: clippy::as_conversions, clippy::ptr_as_ptr
}
pub fn add(a: u32, b: u32) -> u32 {
    a + b // EXPECT: clippy::arithmetic_side_effects
}
pub fn add_wrapping(a: u32, b: u32) -> u32 {
    a.wrapping_add(b)
}
pub fn first(v: &[u32]) -> u32 {
    v[0] // EXPECT: clippy::indexing_slicing
}
pub fn first_checked(v: &[u32]) -> Option<u32> {
    v.first().copied()
}
pub fn parse(s: &str) -> u32 {
    s.parse().unwrap() // EXPECT: clippy::unwrap_used
}
pub fn parse_expect(s: &str) -> u32 {
    s.parse().expect("number") // EXPECT: clippy::expect_used
}
pub fn parse_checked(s: &str) -> Result<u32, core::num::ParseIntError> {
    s.parse()
}
pub fn stop(flag: bool) -> u32 {
    if flag {
        panic!("stop"); // EXPECT: clippy::panic
    }
    0
}
pub fn never(n: u32) -> u32 {
    match n {
        0 => 1,
        _ => unreachable!(), // EXPECT: clippy::unreachable
    }
}
pub fn later() -> u32 {
    todo!() // EXPECT: clippy::todo
}
pub fn missing() -> u32 {
    unimplemented!() // EXPECT: clippy::unimplemented
}
pub fn leak(v: Vec<u8>) {
    core::mem::forget(v) // EXPECT: clippy::mem_forget
}
pub fn read(p: *const u32) -> u32 {
    // SAFETY: fixture only; callers pass a valid pointer.
    unsafe { *p } // EXPECT: unsafe_code
}
enum Colour { // EXPECT: clippy::enum_variant_names
    RedColour, // EXPECT: clippy::enum_variant_names
    GreenColour, // EXPECT: clippy::enum_variant_names
    BlueColour, // EXPECT: clippy::enum_variant_names
}
pub struct Gauge;
impl Gauge {
    pub fn gauge() -> Self { // EXPECT: clippy::self_named_constructors
        Gauge
    }
    pub fn new() -> Self {
        Gauge
    }
}
