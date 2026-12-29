//! Numbers nobody can guess: from the operating system's secure random source, and only
//! from it. When it has none to give, the caller gets None and goes without the secret
//! (never the clock or the game's own generator instead: both can be worked out).

/// `N` random bytes.
pub fn bytes<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).ok()?;
    Some(b)
}

/// A random number (a connection's one-time number for `/rcon`).
pub fn number() -> Option<u64> {
    bytes().map(u64::from_le_bytes)
}

/// A secret token: 128 bits as 32 hex digits (a player's, an admin session's).
pub fn token() -> Option<String> {
    let b: [u8; 16] = bytes()?;
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// `n` of the letters, each as likely as another.
pub fn letters(n: usize, from: &[u8]) -> Option<String> {
    // (a byte past the last whole run of the letters is thrown away: taking it modulo
    // their number would favour the first ones)
    let fair = 256 - 256 % from.len();
    let mut out = String::with_capacity(n);
    while out.len() < n {
        for x in bytes::<16>()? {
            if (x as usize) < fair && out.len() < n {
                out.push(from[x as usize % from.len()] as char);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_and_numbers_do_not_repeat() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..2000 {
            assert!(seen.insert(number().unwrap()));
        }
        let (a, b) = (token().unwrap(), token().unwrap());
        assert!(a.len() == 32 && a != b);
    }

    /// Every letter comes up about as often as any other.
    #[test]
    fn letters_are_even() {
        let from = b"ABCDEFGHJKLMNPQRSTUVWXYZ2345678";
        assert_eq!(from.len(), 31);
        let s = letters(62_000, from).unwrap();
        for l in from {
            let n = s.bytes().filter(|c| c == l).count();
            assert!((1750..2250).contains(&n), "{}: {n}", *l as char);
        }
    }
}
