use super::*;
use sha2::{Digest, Sha256};
use std::io::BufReader;
type Cv = [u32; 8];
const IV: Cv = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];
struct Node {
    cv: Cv,
    m: [u32; 16],
    counter: u64,
    len: u32,
    flags: u32,
}
impl Node {
    fn parent(left: Cv, right: Cv) -> Self {
        let mut m = [0; 16];
        m[..8].copy_from_slice(&left);
        m[8..].copy_from_slice(&right);
        Self {
            cv: IV,
            m,
            counter: 0,
            len: 64,
            flags: 4,
        }
    }
    fn compress(&self, root: bool) -> Cv {
        let mut v = [0; 16];
        v[..8].copy_from_slice(&self.cv);
        v[8..12].copy_from_slice(&IV[..4]);
        v[12] = self.counter as u32;
        v[13] = (self.counter >> 32) as u32;
        v[14] = self.len;
        v[15] = self.flags | if root { 8 } else { 0 };
        let mut m = self.m;
        for _ in 0..7 {
            for (i, [a, b, c, d]) in [
                [0, 4, 8, 12],
                [1, 5, 9, 13],
                [2, 6, 10, 14],
                [3, 7, 11, 15],
                [0, 5, 10, 15],
                [1, 6, 11, 12],
                [2, 7, 8, 13],
                [3, 4, 9, 14],
            ]
            .into_iter()
            .enumerate()
            {
                for (j, x, y) in [(0, 16, 12), (1, 8, 7)] {
                    v[a] = v[a].wrapping_add(v[b]).wrapping_add(m[2 * i + j]);
                    v[d] = (v[d] ^ v[a]).rotate_right(x);
                    v[c] = v[c].wrapping_add(v[d]);
                    v[b] = (v[b] ^ v[c]).rotate_right(y);
                }
            }
            m = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8].map(|i| m[i]);
        }
        std::array::from_fn(|i| v[i] ^ v[i + 8])
    }
}
fn chunk(data: &[u8], counter: u64) -> Node {
    let mut cv = IV;
    for i in 0..16 {
        let n = (data.len() - i * 64).min(64);
        let mut block = [0; 64];
        block[..n].copy_from_slice(&data[i * 64..i * 64 + n]);
        let last = i * 64 + n == data.len();
        let node = Node {
            cv,
            m: std::array::from_fn(|j| {
                u32::from_le_bytes(block[j * 4..j * 4 + 4].try_into().unwrap())
            }),
            counter,
            len: n as u32,
            flags: u32::from(i == 0) + 2 * u32::from(last),
        };
        if last {
            return node;
        }
        cv = node.compress(false)
    }
    unreachable!()
}
fn b3(mut r: impl Read, s: &Stop) -> Result<String> {
    let mut buf = [0; 1024];
    let mut stack = vec![];
    let mut prev: Option<Node> = None;
    let mut idx = 0u64;
    loop {
        check(s)?;
        let mut n = 0;
        while n < 1024 {
            let k = r.read(&mut buf[n..])?;
            if k == 0 {
                break;
            }
            n += k;
        }
        if n == 0 && prev.is_some() {
            break;
        }
        if let Some(old) = prev {
            let mut cv = old.compress(false);
            for _ in 0..idx.trailing_zeros() {
                cv = Node::parent(stack.pop().unwrap(), cv).compress(false)
            }
            stack.push(cv)
        }
        prev = Some(chunk(&buf[..n], idx));
        idx += 1;
        if n < 1024 {
            break;
        }
    }
    let mut root = prev.unwrap();
    while let Some(left) = stack.pop() {
        root = Node::parent(left, root.compress(false))
    }
    Ok(root
        .compress(true)
        .iter()
        .map(|x| format!("{:08x}", x.swap_bytes()))
        .collect())
}
pub fn hash(p: &Path, blake: bool, s: &Stop) -> Result<String> {
    let mut file = File::open(p)?;
    ensure!(file.metadata()?.is_file(), "Select a regular file");
    if blake {
        return b3(BufReader::with_capacity(65536, file), s);
    }
    let mut h = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        check(s)?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n])
    }
    Ok(h.finalize().iter().map(|x| format!("{x:02x}")).collect())
}
pub fn run(files: &[PathBuf], a: &str, arg: &str, s: &Stop) -> Result<String> {
    let p = &files[0];
    let blake = a.ends_with("BLAKE3");
    let side = sibling(p, if blake { ".blake3" } else { ".sha256" });
    let digest = hash(p, blake, s)?;
    if a.starts_with("Create") {
        save(&side, s, |f| {
            writeln!(f, "{digest}")?;
            Ok(())
        })?;
    } else {
        let mut text = arg.to_owned();
        if arg.is_empty() {
            File::open(&side)
                .with_context(|| format!("Missing {}", side.display()))?
                .take(4096)
                .read_to_string(&mut text)?;
        }
        let want = text.split_whitespace().next().unwrap_or("");
        ensure!(
            want.len() == 64 && want.bytes().all(|b| b.is_ascii_hexdigit()),
            "Expected 64 hexadecimal digits"
        );
        ensure!(
            digest.eq_ignore_ascii_case(want),
            "Checksum mismatch. Got {digest}"
        );
    }
    Ok(format!("{a} · {}\n{digest}", p.display()))
}
#[test]
fn vectors() {
    for (input, want) in [
        (
            "",
            "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
        ),
        (
            "abc",
            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85",
        ),
    ] {
        assert_eq!(b3(input.as_bytes(), &Stop::default()).unwrap(), want)
    }
}
#[test]
fn tree_vector() {
    let data: Vec<u8> = (0..1025).map(|i| (i % 251) as u8).collect();
    assert_eq!(
        b3(&data[..], &Stop::default()).unwrap(),
        "d00278ae47eb27b34faecf67b4fe263f82d5412916c1ffd97c8cb7fb814b8444"
    );
}
