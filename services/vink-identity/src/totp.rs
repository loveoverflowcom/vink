//! RFC 6238. Only the account transaction can advance the watermark.
use ring::hmac::{self, HMAC_SHA1_FOR_LEGACY_USE_ONLY as SHA1};
use subtle::ConstantTimeEq;

fn digits(key: &hmac::Key, step: i64) -> String {
    let mac = hmac::sign(key, &step.to_be_bytes());
    let bytes = mac.as_ref();
    let offset = (bytes[19] & 15) as usize;
    let value = u32::from_be_bytes(bytes[offset..offset + 4].try_into().expect("20 byte SHA-1"))
        & 0x7fff_ffff;
    format!("{:06}", value % 1_000_000)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Fresh(i64),
    Reused,
    Invalid,
}

pub(crate) fn verify(secret: &[u8], input: &str, seconds: i64, last: i64) -> Check {
    let key = hmac::Key::new(SHA1, secret);
    let current = seconds.div_euclid(30);
    let mut result = Check::Invalid;
    for step in current - 1..=current + 1 {
        if step >= 0 && bool::from(digits(&key, step).as_bytes().ct_eq(input.as_bytes())) {
            // If adjacent counters collide, never accept an already consumed value again.
            if step <= last {
                result = Check::Reused
            } else if result != Check::Reused {
                result = Check::Fresh(step)
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appendix_b_and_replay() {
        let secret = b"12345678901234567890";
        for (seconds, code) in [
            (59, "287082"),
            (1111111109, "081804"),
            (1111111111, "050471"),
            (1234567890, "005924"),
            (2000000000, "279037"),
            (20000000000, "353130"),
        ] {
            let step = seconds / 30;
            for offset in -2i64..=2 {
                assert_eq!(
                    verify(secret, code, seconds + 30 * offset, -1),
                    if offset.abs() <= 1 {
                        Check::Fresh(step)
                    } else {
                        Check::Invalid
                    }
                );
            }
            for last in [step, step + 1] {
                assert_eq!(verify(secret, code, seconds, last), Check::Reused);
            }
        }
    }
}
