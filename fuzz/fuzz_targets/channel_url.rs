//! A link channel's address anyone who makes or edits one may write, as both ends read it.
#![no_main]
#![forbid(unsafe_code)]

libfuzzer_sys::fuzz_target!(|data: &[u8]| proto::fuzz::channel_url(data));
