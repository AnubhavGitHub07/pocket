//! A corrupt saved index must fail cleanly, not size an allocation from a
//! corrupt count (on an ESP32 that aborts the firmware). Its own test binary
//! with a single test, so nothing else allocates concurrently.

use oba_pocket_core::Index;
use oba_pocket_core::store::{FORMAT_VERSION, MAGIC};

mod common;
use common::{Counting, measure};

#[global_allocator]
static ALLOC: Counting = Counting;

#[test]
fn a_corrupt_length_is_an_error_not_a_huge_allocation() {
    // A well-formed header whose payload length claims ~1.8 GB, and a first
    // string inside it claiming ~1.6 GB (within that length, so only the
    // checksum shows it's wrong).
    let huge = 0x7000_0000u32.to_le_bytes();
    let string_len = 0x6000_0000u32.to_le_bytes();
    let mut bad = Vec::new();
    bad.extend_from_slice(&MAGIC);
    bad.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    bad.extend_from_slice(&[0; 2]); // reserved
    bad.extend_from_slice(&[7; 16]); // feed hash
    bad.extend_from_slice(&0u32.to_le_bytes()); // built_at
    bad.extend_from_slice(&huge); // payload length
    bad.extend_from_slice(&0u64.to_le_bytes()); // checksum
    bad.extend_from_slice(&string_len); // first string's length
    bad.extend_from_slice(b"America/Los_Angeles");

    let (result, peak, _) = measure(|| Index::from_bytes(&bad));
    assert!(result.is_err());
    assert!(peak < 64 * 1024, "peaked at {peak} bytes");
}
