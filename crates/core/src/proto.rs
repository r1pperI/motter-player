//! The little of Protocol Buffers that a few of Spotify's addresses need.

fn varint(out: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

pub fn number(field: u32, value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    varint(&mut out, u64::from(field) << 3);
    varint(&mut out, value);
    out
}

pub fn bytes(field: u32, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len() + 6);
    varint(&mut out, u64::from(field) << 3 | 2);
    varint(&mut out, value.len() as u64);
    out.extend_from_slice(value);
    out
}

pub fn text(field: u32, value: &str) -> Vec<u8> {
    bytes(field, value.as_bytes())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

/// A message that was read. What is missing counts as 0 or empty, as usual there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message<'a>(Vec<(u32, Value<'a>)>);

fn take_varint(from: &mut &[u8]) -> Option<u64> {
    let mut out = 0u64;
    for i in 0..10 {
        let (first, rest) = from.split_first()?;
        *from = rest;
        out |= u64::from(first & 0x7f) << (7 * i);
        if first & 0x80 == 0 {
            return Some(out);
        }
    }
    None
}

fn take<'a>(from: &mut &'a [u8], size: usize) -> Option<&'a [u8]> {
    let (part, rest) = from.split_at_checked(size)?;
    *from = rest;
    Some(part)
}

impl<'a> Message<'a> {
    /// `None` if this is no whole message.
    pub fn read(mut from: &'a [u8]) -> Option<Self> {
        let mut out = Vec::new();
        while !from.is_empty() {
            let key = take_varint(&mut from)?;
            let value = match key & 7 {
                0 => Value::Number(take_varint(&mut from)?),
                1 => Value::Number(u64::from_le_bytes(take(&mut from, 8)?.try_into().ok()?)),
                2 => {
                    let size = usize::try_from(take_varint(&mut from)?).ok()?;
                    Value::Bytes(take(&mut from, size)?)
                }
                5 => Value::Number(u64::from(u32::from_le_bytes(take(&mut from, 4)?.try_into().ok()?))),
                _ => return None,
            };
            out.push((u32::try_from(key >> 3).ok()?, value));
        }
        Some(Self(out))
    }

    /// The last one counts.
    pub fn number(&self, field: u32) -> u64 {
        let found = self.0.iter().rev().find_map(|(f, v)| match v {
            Value::Number(n) if *f == field => Some(*n),
            _ => None,
        });
        found.unwrap_or(0)
    }

    pub fn is(&self, field: u32) -> bool {
        self.number(field) != 0
    }

    pub fn all(&self, field: u32) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.0.iter().filter_map(move |(f, v)| match v {
            Value::Bytes(b) if *f == field => Some(*b),
            _ => None,
        })
    }

    pub fn text(&self, field: u32) -> &'a str {
        self.all(field).last().and_then(|b| std::str::from_utf8(b).ok()).unwrap_or_default()
    }

    /// Empty if it is missing or broken.
    pub fn message(&self, field: u32) -> Message<'a> {
        self.all(field).last().and_then(Message::read).unwrap_or_default()
    }

    pub fn messages(&self, field: u32) -> impl Iterator<Item = Message<'a>> + '_ {
        self.all(field).filter_map(Message::read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read() {
        let inner = [text(1, "id"), number(22, 1)].concat();
        let all = [number(9, 1_766_000_000_000), bytes(4, &inner), text(2, "é"), bytes(4, &inner), number(9, 3)].concat();
        let m = Message::read(&all).unwrap();
        assert_eq!((m.number(9), m.text(2), m.messages(4).count()), (3, "é", 2));
        assert!(m.message(4).is(22) && !m.message(4).is(23));
        assert_eq!((m.text(77), m.number(77)), ("", 0));
        assert_eq!(number(1, 300), [8, 172, 2]);
    }

    #[test]
    fn broken_messages_are_refused() {
        for broken in [&[0x0a, 5, 1][..], &[0x08], &[0x0b], &[0x09, 1, 2], &[0xff; 12], &[0x0a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]] {
            assert_eq!(Message::read(broken), None, "{broken:?}");
        }
        assert_eq!(Message::read(&[]), Some(Message::default()));
    }
}
