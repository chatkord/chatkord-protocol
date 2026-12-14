//! A message body anyone may write, as both ends find its plain and masked links.
#![no_main]
#![forbid(unsafe_code)]

libfuzzer_sys::fuzz_target!(|data: &[u8]| proto::fuzz::body_links(data));
