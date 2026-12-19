//! CENC（cenc 方案，AES-128-CTR）加密 MP4 的按区间解密，供短剧边下边播。
//!
//! 只读 moov：记下每个加密样本在文件里的位置、IV 和子样本划分，之后对任意字节区间就地解密；
//! 同时把样本描述里的 encv/enca 改回原始编码，sinf、senc、saio、saiz 改名为 free。
//! 改写都是等长的，mdat 偏移不变，所以按区间取回的数据解完就是一份可直接播放的明文 MP4。

use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
use aes::Aes128;

use crate::util::R;

struct Sample {
    offset: u64,
    size: u64,
    /// 计数器初值：IV 左对齐补零成 16 字节
    iv: u128,
    /// 子样本划分（明文字节数，加密字节数）；为空表示整个样本加密
    parts: Vec<(u64, u64)>,
}

pub struct Plan {
    /// 绝对偏移处的 4 字节盒子类型改写
    patches: Vec<(u64, [u8; 4])>,
    /// 按文件偏移排序
    samples: Vec<Sample>,
}

fn u16_at(b: &[u8], i: usize) -> R<u64> {
    b.get(i..i + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]) as u64)
        .ok_or_else(|| "MP4 结构被截断".to_string())
}

fn u32_at(b: &[u8], i: usize) -> R<u64> {
    b.get(i..i + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as u64)
        .ok_or_else(|| "MP4 结构被截断".to_string())
}

fn u64_at(b: &[u8], i: usize) -> R<u64> {
    Ok(u32_at(b, i)? << 32 | u32_at(b, i + 4)?)
}

/// 一个盒子：类型、类型字段所在位置、内容起止（都是相对缓冲区的下标）
struct Atom {
    kind: [u8; 4],
    at: usize,
    body: usize,
    end: usize,
}

/// 解析 [start, end) 里相邻的盒子头；返回（类型, 头长度, 总长度）
pub fn header(b: &[u8], at: usize, limit: u64) -> R<([u8; 4], u64, u64)> {
    let size = u32_at(b, at)?;
    let kind: [u8; 4] = b
        .get(at + 4..at + 8)
        .ok_or("MP4 结构被截断")?
        .try_into()
        .unwrap();
    let (hdr, size) = match size {
        0 => (8, limit),
        1 => (16, u64_at(b, at + 8)?),
        n => (8, n),
    };
    if size < hdr || size > limit {
        return Err("MP4 盒子长度无效".into());
    }
    Ok((kind, hdr, size))
}

fn atoms(b: &[u8], start: usize, end: usize) -> R<Vec<Atom>> {
    let mut out = vec![];
    let mut at = start;
    while at + 8 <= end {
        let (kind, hdr, size) = header(b, at, (end - at) as u64)?;
        out.push(Atom {
            kind,
            at: at + 4,
            body: at + hdr as usize,
            end: at + size as usize,
        });
        at += size as usize;
    }
    Ok(out)
}

fn child<'a>(list: &'a [Atom], kind: &[u8; 4]) -> Option<&'a Atom> {
    list.iter().find(|a| &a.kind == kind)
}

fn descend<'a>(b: &[u8], parent: &Atom, path: &[&[u8; 4]]) -> R<Option<Atom>> {
    let mut cur = Atom {
        kind: parent.kind,
        at: parent.at,
        body: parent.body,
        end: parent.end,
    };
    for kind in path {
        let list = atoms(b, cur.body, cur.end)?;
        let Some(a) = child(&list, kind) else {
            return Ok(None);
        };
        cur = Atom {
            kind: a.kind,
            at: a.at,
            body: a.body,
            end: a.end,
        };
    }
    Ok(Some(cur))
}

impl Plan {
    /// moov 是完整的 moov 盒子，base 是它在文件里的偏移
    pub fn parse(moov: &[u8], base: u64) -> R<Plan> {
        let (kind, hdr, size) = header(moov, 0, moov.len() as u64)?;
        if &kind != b"moov" || size as usize != moov.len() {
            return Err("不是完整的 moov 盒子".into());
        }
        let root = Atom {
            kind,
            at: 4,
            body: hdr as usize,
            end: moov.len(),
        };
        let mut plan = Plan {
            patches: vec![],
            samples: vec![],
        };
        let abs = |i: usize| base + i as u64;
        for trak in atoms(moov, root.body, root.end)?
            .iter()
            .filter(|a| &a.kind == b"trak")
        {
            let Some(stbl) = descend(moov, trak, &[b"mdia", b"minf", b"stbl"])? else {
                continue;
            };
            let boxes = atoms(moov, stbl.body, stbl.end)?;
            let stsd = child(&boxes, b"stsd").ok_or("缺少 stsd")?;
            // stsd：版本/标志 4 字节 + 条目数 4 字节，后面是第一个样本描述
            let (entry_kind, _, entry_size) =
                header(moov, stsd.body + 8, (stsd.end - stsd.body - 8) as u64)?;
            let entry = stsd.body + 8;
            let children_at = match &entry_kind {
                b"encv" => entry + 8 + 78,
                b"enca" => {
                    let extra = match u16_at(moov, entry + 16)? {
                        1 => 16,
                        2 => 36,
                        _ => 0,
                    };
                    entry + 8 + 28 + extra
                }
                _ => continue,
            };
            let entry_end = entry + entry_size as usize;
            let kids = atoms(moov, children_at, entry_end)?;
            let sinf = child(&kids, b"sinf").ok_or("加密轨道缺少 sinf")?;
            let sinf_kids = atoms(moov, sinf.body, sinf.end)?;
            let frma = child(&sinf_kids, b"frma").ok_or("加密轨道缺少 frma")?;
            let schm = child(&sinf_kids, b"schm").ok_or("加密轨道缺少 schm")?;
            if moov.get(schm.body + 4..schm.body + 8) != Some(&b"cenc"[..]) {
                return Err("只支持 cenc 加密方案".into());
            }
            let tenc = descend(moov, sinf, &[b"schi", b"tenc"])?.ok_or("加密轨道缺少 tenc")?;
            let iv_size = *moov.get(tenc.body + 7).ok_or("tenc 被截断")? as usize;
            if !matches!(iv_size, 8 | 16) {
                return Err(format!("不支持的 IV 长度 {iv_size}"));
            }
            let original: [u8; 4] = moov
                .get(frma.body..frma.body + 4)
                .ok_or("frma 被截断")?
                .try_into()
                .unwrap();
            plan.patches.push((abs(entry + 4), original));
            plan.patches.push((abs(sinf.at), *b"free"));

            let offsets = sample_offsets(moov, &boxes)?;
            let senc = child(&boxes, b"senc").ok_or("加密轨道缺少 senc（不支持分片 MP4）")?;
            for kind in [b"senc", b"saio", b"saiz"] {
                if let Some(a) = child(&boxes, kind) {
                    plan.patches.push((abs(a.at), *b"free"));
                }
            }
            let flags = u32_at(moov, senc.body)? & 0xff_ffff;
            let count = u32_at(moov, senc.body + 4)? as usize;
            if count != offsets.len() {
                return Err("senc 与样本表的样本数不一致".into());
            }
            let mut p = senc.body + 8;
            for (offset, size) in offsets {
                let iv_bytes = moov.get(p..p + iv_size).ok_or("senc 被截断")?;
                let mut iv = [0u8; 16];
                iv[..iv_size].copy_from_slice(iv_bytes);
                p += iv_size;
                let mut parts = vec![];
                if flags & 2 != 0 {
                    let n = u16_at(moov, p)? as usize;
                    p += 2;
                    for _ in 0..n {
                        parts.push((u16_at(moov, p)?, u32_at(moov, p + 2)?));
                        p += 6;
                    }
                }
                plan.samples.push(Sample {
                    offset,
                    size,
                    iv: u128::from_be_bytes(iv),
                    parts,
                });
            }
        }
        plan.samples.sort_by_key(|s| s.offset);
        Ok(plan)
    }

    pub fn encrypted(&self) -> bool {
        !self.samples.is_empty()
    }

    /// 把从文件 start 处取回的 buf 就地改成明文
    pub fn apply(&self, cipher: &Aes128, start: u64, buf: &mut [u8]) {
        let end = start + buf.len() as u64;
        for (at, kind) in &self.patches {
            for (i, b) in kind.iter().enumerate() {
                let p = at + i as u64;
                if p >= start && p < end {
                    buf[(p - start) as usize] = *b;
                }
            }
        }
        let first = self.samples.partition_point(|s| s.offset + s.size <= start);
        for s in self.samples[first..].iter().take_while(|s| s.offset < end) {
            let whole = [(0, s.size)];
            let parts = if s.parts.is_empty() {
                &whole[..]
            } else {
                &s.parts[..]
            };
            let (mut pos, mut ks) = (s.offset, 0u64);
            for &(clear, protected) in parts {
                pos += clear;
                let (lo, hi) = (pos.max(start), (pos + protected).min(end));
                let mut p = lo;
                while p < hi {
                    let k = ks + (p - pos);
                    let mut block =
                        GenericArray::from(s.iv.wrapping_add((k / 16) as u128).to_be_bytes());
                    cipher.encrypt_block(&mut block);
                    let skip = (k % 16) as usize;
                    let n = ((16 - skip) as u64).min(hi - p) as usize;
                    let at = (p - start) as usize;
                    for j in 0..n {
                        buf[at + j] ^= block[skip + j];
                    }
                    p += n as u64;
                }
                pos += protected;
                ks += protected;
            }
        }
    }
}

pub fn cipher(key_hex: &str) -> R<Aes128> {
    let key = hex::decode(key_hex).map_err(|_| "内容密钥不是十六进制".to_string())?;
    Aes128::new_from_slice(&key).map_err(|_| "内容密钥长度不对".to_string())
}

/// 由 stsz、stsc、stco/co64 算出每个样本的（文件偏移，长度）
fn sample_offsets(b: &[u8], boxes: &[Atom]) -> R<Vec<(u64, u64)>> {
    let stsz = child(boxes, b"stsz").ok_or("缺少 stsz")?;
    let fixed = u32_at(b, stsz.body + 4)?;
    let count = u32_at(b, stsz.body + 8)? as usize;
    let size_of = |i: usize| {
        if fixed != 0 {
            Ok(fixed)
        } else {
            u32_at(b, stsz.body + 12 + i * 4)
        }
    };
    let chunks: Vec<u64> = if let Some(stco) = child(boxes, b"stco") {
        (0..u32_at(b, stco.body + 4)? as usize)
            .map(|i| u32_at(b, stco.body + 8 + i * 4))
            .collect::<R<_>>()?
    } else {
        let co64 = child(boxes, b"co64").ok_or("缺少 stco/co64")?;
        (0..u32_at(b, co64.body + 4)? as usize)
            .map(|i| u64_at(b, co64.body + 8 + i * 8))
            .collect::<R<_>>()?
    };
    let stsc = child(boxes, b"stsc").ok_or("缺少 stsc")?;
    let runs: Vec<(u64, u64)> = (0..u32_at(b, stsc.body + 4)? as usize)
        .map(|i| {
            Ok((
                u32_at(b, stsc.body + 8 + i * 12)?,
                u32_at(b, stsc.body + 12 + i * 12)?,
            ))
        })
        .collect::<R<_>>()?;
    let mut out = Vec::with_capacity(count);
    for (c, &chunk_offset) in chunks.iter().enumerate() {
        let per_chunk = runs
            .iter()
            .take_while(|(first, _)| *first <= c as u64 + 1)
            .last()
            .map_or(0, |r| r.1);
        let mut at = chunk_offset;
        for _ in 0..per_chunk {
            if out.len() == count {
                break;
            }
            let size = size_of(out.len())?;
            out.push((at, size));
            at += size;
        }
    }
    if out.len() != count {
        return Err("样本表不完整".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&((body.len() + 8) as u32).to_be_bytes()[..], kind, body].concat()
    }

    fn full(kind: &[u8; 4], flags: u32, body: &[u8]) -> Vec<u8> {
        atom(kind, &[&flags.to_be_bytes()[..], body].concat())
    }

    fn ctr(key: &Aes128, iv: u128, data: &mut [u8]) {
        for (i, chunk) in data.chunks_mut(16).enumerate() {
            let mut block = GenericArray::from(iv.wrapping_add(i as u128).to_be_bytes());
            key.encrypt_block(&mut block);
            chunk
                .iter_mut()
                .zip(block.iter())
                .for_each(|(b, k)| *b ^= k);
        }
    }

    const KEY: &str = "a3a31f4781d3e7e6a3a157460341a85a";

    /// 造一个两轨的加密 MP4：视频整样本加密，音频带子样本；样本在 mdat 里交错，分两个 chunk
    fn sample_file() -> (Vec<u8>, Vec<u8>) {
        let cipher = cipher(KEY).unwrap();
        let video: Vec<Vec<u8>> = (0..3)
            .map(|i| (0..40 + i * 7).map(|b| (b * 3 + i) as u8).collect())
            .collect();
        let audio: Vec<Vec<u8>> = (0..2)
            .map(|i| (0..33 + i).map(|b| (b * 5 + i) as u8).collect())
            .collect();
        let ivs = [
            0x1111_2222_3333_4440u64,
            0x1111_2222_3333_4441,
            0x1111_2222_3333_4442,
        ];
        // mdat 布局：视频 0、1 | 音频 0、1 | 视频 2
        let layout: Vec<(bool, usize)> =
            vec![(true, 0), (true, 1), (false, 0), (false, 1), (true, 2)];
        let build = |mdat_at: u64| -> Vec<u8> {
            let mut offs = vec![];
            let mut at = mdat_at + 8;
            for (is_video, i) in &layout {
                offs.push(at);
                at += if *is_video {
                    video[*i].len()
                } else {
                    audio[*i].len()
                } as u64;
            }
            let tenc = full(
                b"tenc",
                0,
                &[0, 0, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            );
            let sinf = |orig: &[u8; 4]| {
                atom(
                    b"sinf",
                    &[
                        atom(b"frma", orig),
                        full(b"schm", 0, &[b"cenc".as_slice(), &[0, 1, 0, 0]].concat()),
                        atom(b"schi", &tenc),
                    ]
                    .concat(),
                )
            };
            let stbl = |entry: Vec<u8>,
                        sizes: &[usize],
                        chunks: &[u64],
                        runs: &[(u32, u32)],
                        senc: Vec<u8>| {
                let sizes_b: Vec<u8> = sizes
                    .iter()
                    .flat_map(|s| (*s as u32).to_be_bytes())
                    .collect();
                let chunks_b: Vec<u8> = chunks
                    .iter()
                    .flat_map(|c| (*c as u32).to_be_bytes())
                    .collect();
                let runs_b: Vec<u8> = runs
                    .iter()
                    .flat_map(|(f, n)| {
                        [f.to_be_bytes(), n.to_be_bytes(), 1u32.to_be_bytes()].concat()
                    })
                    .collect();
                atom(
                    b"stbl",
                    &[
                        full(b"stsd", 0, &[&1u32.to_be_bytes()[..], &entry].concat()),
                        full(
                            b"stsz",
                            0,
                            &[
                                &0u32.to_be_bytes()[..],
                                &(sizes.len() as u32).to_be_bytes(),
                                &sizes_b,
                            ]
                            .concat(),
                        ),
                        full(
                            b"stsc",
                            0,
                            &[&(runs.len() as u32).to_be_bytes()[..], &runs_b].concat(),
                        ),
                        full(
                            b"stco",
                            0,
                            &[&(chunks.len() as u32).to_be_bytes()[..], &chunks_b].concat(),
                        ),
                        senc,
                        full(b"saiz", 0, &[8, 0, 0, 0, 3]),
                    ]
                    .concat(),
                )
            };
            let trak = |stbl: Vec<u8>| atom(b"trak", &atom(b"mdia", &atom(b"minf", &stbl)));
            let encv = atom(
                b"encv",
                &[vec![0u8; 78], atom(b"hvcC", &[1, 2, 3]), sinf(b"hvc1")].concat(),
            );
            let enca = atom(
                b"enca",
                &[vec![0u8; 28], atom(b"esds", &[4, 5]), sinf(b"mp4a")].concat(),
            );
            let v_senc: Vec<u8> = ivs.iter().flat_map(|iv| iv.to_be_bytes()).collect();
            let a_senc: Vec<u8> = [0x99u64, 0x9a]
                .iter()
                .flat_map(|iv| {
                    [
                        &iv.to_be_bytes()[..],
                        &1u16.to_be_bytes(),
                        &5u16.to_be_bytes(),
                        &20u32.to_be_bytes(),
                    ]
                    .concat()
                })
                .collect();
            let v = stbl(
                encv,
                &video.iter().map(Vec::len).collect::<Vec<_>>(),
                &[offs[0], offs[4]],
                &[(1, 2), (2, 1)],
                full(b"senc", 0, &[&3u32.to_be_bytes()[..], &v_senc].concat()),
            );
            let a = stbl(
                enca,
                &audio.iter().map(Vec::len).collect::<Vec<_>>(),
                &[offs[2]],
                &[(1, 2)],
                full(b"senc", 2, &[&2u32.to_be_bytes()[..], &a_senc].concat()),
            );
            atom(b"moov", &[trak(v), trak(a)].concat())
        };
        let ftyp = atom(b"ftyp", b"isom");
        // moov 长度与 mdat 位置无关，先造一次量长度
        let mdat_at = (ftyp.len() + build(0).len()) as u64;
        let moov = build(mdat_at);
        let clear_mdat: Vec<u8> = layout
            .iter()
            .flat_map(|(v, i)| {
                if *v {
                    video[*i].clone()
                } else {
                    audio[*i].clone()
                }
            })
            .collect();
        let mut enc_mdat = vec![];
        for (is_video, i) in &layout {
            if *is_video {
                let mut s = video[*i].clone();
                ctr(&cipher, (ivs[*i] as u128) << 64, &mut s);
                enc_mdat.extend(s);
            } else {
                let mut s = audio[*i].clone();
                let iv = [0x99u128, 0x9a][*i] << 64;
                ctr(&cipher, iv, &mut s[5..25]);
                enc_mdat.extend(s);
            }
        }
        let file = [ftyp.clone(), moov.clone(), atom(b"mdat", &enc_mdat)].concat();
        let clear = [ftyp, moov, atom(b"mdat", &clear_mdat)].concat();
        (file, clear)
    }

    fn moov_of(file: &[u8]) -> (u64, &[u8]) {
        let (_, _, ftyp) = header(file, 0, file.len() as u64).unwrap();
        let (_, _, size) = header(file, ftyp as usize, file.len() as u64).unwrap();
        (ftyp, &file[ftyp as usize..(ftyp + size) as usize])
    }

    #[test]
    fn 任意区间解密都还原明文() {
        let (file, clear) = sample_file();
        let (at, moov) = moov_of(&file);
        let plan = Plan::parse(moov, at).unwrap();
        assert!(plan.encrypted());
        let cipher = cipher(KEY).unwrap();
        let mdat = at as usize + moov.len();
        let mut whole = file.clone();
        plan.apply(&cipher, 0, &mut whole);
        assert_eq!(&whole[mdat..], &clear[mdat..], "mdat 应解成明文");
        // 盒子类型改写
        let text = String::from_utf8_lossy(&whole);
        assert!(text.contains("hvc1") && text.contains("mp4a"));
        assert!(
            !text.contains("encv")
                && !text.contains("enca")
                && !text.contains("sinf")
                && !text.contains("senc")
                && !text.contains("saiz")
        );
        for (start, len) in [
            (0, 7),
            (mdat + 3, 5),
            (mdat + 17, 64),
            (mdat + 39, 90),
            (file.len() - 9, 9),
        ] {
            let mut part = file[start..start + len].to_vec();
            plan.apply(&cipher, start as u64, &mut part);
            assert_eq!(part, whole[start..start + len], "区间 {start}+{len}");
        }
    }

    #[test]
    fn 未加密文件不改写() {
        let moov = atom(
            b"moov",
            &atom(
                b"trak",
                &atom(
                    b"mdia",
                    &atom(
                        b"minf",
                        &atom(
                            b"stbl",
                            &full(
                                b"stsd",
                                0,
                                &[&1u32.to_be_bytes()[..], &atom(b"avc1", &[0; 78])].concat(),
                            ),
                        ),
                    ),
                ),
            ),
        );
        let plan = Plan::parse(&moov, 100).unwrap();
        assert!(!plan.encrypted());
        let mut buf = moov.clone();
        plan.apply(&cipher(KEY).unwrap(), 100, &mut buf);
        assert_eq!(buf, moov);
    }

    #[test]
    fn 拒绝非_cenc_方案与坏结构() {
        let (file, _) = sample_file();
        let (at, moov) = moov_of(&file);
        let mut cbcs = moov.to_vec();
        let i = cbcs.windows(4).position(|w| w == b"cenc").unwrap();
        cbcs[i..i + 4].copy_from_slice(b"cbcs");
        assert!(Plan::parse(&cbcs, at).is_err());
        assert!(Plan::parse(&moov[..moov.len() - 3], at).is_err());
    }
}
