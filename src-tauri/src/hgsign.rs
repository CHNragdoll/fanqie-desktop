//! 红果短剧 App（com.phoenix.read，aid 8662）的请求签名：播放接口用 x-khronos / x-helios / x-medusa，
//! 其余接口（弹幕、搜索、详情等）再加 x-gorgon / x-ladon / x-argus。
//! 签名库 v04.10.03，与番茄（appsign，v04.06）同一族算法，换了常量、f13 摘要、加密位映射和消息布局；
//! 通用原语复用 appsign。
//! 逐字节移植自 beilunyang/openhongguo（Apache-2.0）internal/protocol/sign，单测向量取自该仓库。

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use crate::appsign::{
    aes_block, encode_query, expand_aes_with, expand_words, get_iv, helios_with, medusa_key,
    mix_rounds, xmxor, Pb, BRANCH0_INIT, BRANCH0_TT,
};
use crate::crypto::{base64_encode, md5, sm3};
use crate::util::R;

const APP_ID: &str = "8662";
const LICENSE: &str = "646637794";
const MAGIC_HEX: &str = "2d4b4fca49750d433fb5ae2c226dcc56";
const SIGN_KEY_HEX: &str = "b23c2a470a20d105dc3f8c4438f8272ed46d6c89ffdcdedd5108698d26e9489d";
const SBOX_HEX: &str = concat!(
    "53290fe9e51f316f90f74a7e034d367784ab49237cd0135cdc632c322fd3be0e2624a417ecd9151a7ff64f60730a87f9445ec6ada2f865d22b696c4188f24c0d",
    "f37b75510b939f6bc2fe6883e68bc8c722181ba0bdb08c9871b50c9a16b46eea8eed20ba4b8a14e0fcf1468dbbef05a93e5a9d7dcf06898635c1fd99f5de287a",
    "80c594daaab19b6279fbd75070cb52eb2555c456e39e7839853874e2f0013ac0b64742d8ca10e4b79c955de8b843ce4ed464a6a72ed508091c92e7b3eedd1e1d",
    "d12afac321618fa3d65f9167c982f43d66a53c6a1997585b346dbf9672ff37cdbc073b2dae11453304df00815476b2a13fccdb30b957a8acafe1274002485912",
    "38922563e36406d37a24100b7902a028044e218453c2a399199c9d13dc40c55ba67e502273850ebdc1a2e2188b8f2d9e3cb909b8c46a2a9f4a6dd93007eafa65",
    "b7b3a881aa908cc74f0ad76bbbb58617c37012ca05a469fd44e62eecf1e4272ce860c0ae5eadf99b20d8f0234174006f3f110d7657d01645d4eff8f71471cbfe",
    "1cb2f52648727bf3c9de55153e031b4d61757db63dbf7782eeafe9018a8891362fb14759ac32bab03b349aeb5a377c5156be4c8dfbe13a684bda39cf836697c8",
    "94545fe0f2491acea9fc6252f4ff1e0fe72bd2df6e67a7f635e5bcc6d1a5dd951d89960887a18eb40c785cdb1f80ed42299333ab98cdd67f316cd54346585dcc",
    "d759fb722789b08807cc0fda293f7e5e1819bb0353517020b31d3d00374952bea2c421e862040a9ec892a05b266b7a0d0cc316f483b81af39715657ffe32ad8d",
    "e0c13077646035236ee5363e5f900e9a7cf850a81cd9960b6df73317226f99eaa6fff15cec34acb98246639b918ab2851466a7cdfc4ad1b52c2ae95a58d3734e",
    "47ddd5b7560193f644ef9c408b7dee39b4d6aabf4de761e3252d4c7ba3843187745d55e6a5db05d42b45caed43c0c5d0b64bfa9d94a4a9d8f2f0e1a108dcfd28",
    "8fd2bc1fc7bd675412138169cb09249875ba3b68cfb11180afae104fc9789571c6dfce02413886796ae21e3c488cc21b9f423a066c2eabf98e2fdeeb5776e4f5",
    "d09a515ba58cbbab3e37b09fd4f6d9244df80512e84cd7956be301cf64f1429d58577cc241f3a2c655144f81aaf95a4e108da894b38970561ae9002619fbbac9",
    "1fa922ed202bfc62cb08e0de2a7f3631435f8b47c8a3c563b4db4071ce74c46da6fa696a9e282d1e825d663b93bfd56c48dce1884bb10fccea063929f746443f",
    "d830a4232e53da21a1f2d1bdfebc3a02c10a1b8ad31d04fd616590d272ac737e98eb33af60528716bee78ec0ee8699031177277d9cff32542c67caf5f4459168",
    "1335ae0e178f3409a7803db83892dde5b9b7f0c750e24aef077badd678a09b850b84ec1597e4963cb5e675df1c0d6fb618496ecd76c35c798325590c2fb27a5e",
);

const SDK_VERSION: &str = "v04.10.03-ml-android";
const SDK_CODE: i64 = 0x040a_0300;
const ENV_VERSION: &str = "v04.10.03.04-bugfix";
const NOT_SET: &str = "!notset!";
const NO_PERM: &str = "!noperm!";
const NO_PERM_INT: i64 = -888_888;
const UNSET_INT: i64 = -999_999;
/// 消息字段 21：真机报 369，模拟器报 377；2026-11-23 起带 377 的播放请求只拿到空包
const DEVICE_STATUS: i64 = 369;
#[cfg(test)]
const EMULATOR_STATUS: i64 = 377;
const EMULATOR_FLAGS: [u8; 8] = [0x08, 0, 0, 0, 0, 0, 0, 0];
/// 设备风险标记；2026-12-02 起服务端拒绝任何置位的请求（只回空包），故与 openhongguo 的 [0x04, 0x05, ..] 不同，全部置零
const DEVICE_FLAGS: [u8; 8] = [0; 8];
/// 安装时间以 2026-11-23 13:33 UTC 为锚点往前散布 20 天
const INSTALL_ANCHOR: i64 = 1_795_440_816_000;

fn hex_bytes(s: &str) -> Vec<u8> {
    hex::decode(s).expect("内置常量")
}

fn sbox() -> &'static [u8] {
    static SBOX: OnceLock<Vec<u8>> = OnceLock::new();
    SBOX.get_or_init(|| hex_bytes(SBOX_HEX))
}

// ------------------------------------------------------------------ f13 摘要
/// 签名库内有 16 种字段 13 摘要，按请求哈希选一种；这里实现了 5 和 12，其余靠调 _rticket 避开
fn f13_variant(query_sm3: &[u8; 32], body_md5: &[u8; 16], ts: u32) -> u32 {
    get_iv(
        get_iv(get_iv(0x2023_0928, query_sm3), body_md5),
        &ts.to_le_bytes(),
    ) & 15
}

fn f13(query_sm3: &[u8; 32], body_md5: &[u8; 16], ts: u32) -> Option<[u8; 20]> {
    let head = match f13_variant(query_sm3, body_md5, ts) {
        5 => f13_head_md5(query_sm3, body_md5, ts),
        12 => f13_head_sha(query_sm3, body_md5, ts),
        _ => return None,
    };
    let mut out = [0u8; 20];
    out[..16].copy_from_slice(&head);
    out[16..].copy_from_slice(&f13_tail(&head));
    Some(out)
}

/// 各变体共用的 4 字节尾巴：前 8 字节的 APHash 变体，再修两个位
fn f13_tail(head: &[u8; 16]) -> [u8; 4] {
    let mut h: u32 = 0x2022_0420;
    for (i, &cb) in head[..8].iter().enumerate() {
        h = if i & 1 == 0 {
            (h << 7) ^ cb as u32 ^ (h >> 3) ^ h
        } else {
            !(((h << 11) | cb as u32) ^ (h >> 5) ^ h)
        };
    }
    let mut out = h.to_le_bytes();
    out[0] &= 0xdb;
    out[3] ^= 1;
    out
}

const F13_IV: [u32; 4] = [0x79e0f2fb, 0xc8b52570, 0xebc2f8cd, 0x7c104d93];
const F13_FINAL: [u32; 4] = [0x19be4866, 0xe85986b4, 0xe19b326e, 0x71d1d7d4];
const F13_PAD: [u8; 8] = [0x84, 0x96, 0x77, 0x9d, 0xd4, 0x15, 0x0b, 0xf8];
const F13_K: [u32; 64] = [
    0xa7aefe20, 0x7149f1d6, 0x47e4ca07, 0xe9b58f67, 0x93b924de, 0xc614d0f5, 0x38afe0ef, 0xb2bbad73,
    0xe24444c3, 0x9d3aec9b, 0xdf7b37e4, 0xd8b16d40, 0xf8ac31b8, 0x76b9a90b, 0x31d833ee, 0x953fce64,
    0x6a6b2b48, 0x8c138276, 0x6d24a010, 0x18da124b, 0xbbeb82ee, 0x39f7ea56, 0x149f4fe1, 0x229946bc,
    0x0327f309, 0xf4f50e66, 0x62d569aa, 0x78419f92, 0x4db088a7, 0x7430a018, 0xf31d88f4, 0x2f4ed651,
    0x9b13fe59, 0x45c5910d, 0x374bf0ec, 0xd5a5b69e, 0xefaceb16, 0x714f4811, 0x4c98233b, 0xc9e6e7b1,
    0xd0623b3f, 0xdf5e4f6f, 0xccb31244, 0xaddab856, 0x6faf9c9e, 0x62804e10, 0x6fa7e29d, 0x7e429d51,
    0xcdb31e01, 0xb339e419, 0xe497a8a3, 0xebeca6bc, 0x1746cd57, 0xfbf4f54a, 0xd5ea2a8b, 0xb4f02ed2,
    0x0512b192, 0xefad4d29, 0xd59bec05, 0x2a1436e2, 0xfaea73c1, 0x1ebdbae8, 0x8ff257bd, 0x2d59351d,
];
const F13_ORDER: [usize; 64] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, //
    0, 10, 5, 14, 3, 4, 15, 13, 6, 1, 12, 8, 9, 7, 11, 2, //
    8, 10, 3, 1, 14, 3, 7, 2, 5, 0, 13, 9, 11, 4, 15, 12, //
    8, 9, 15, 10, 2, 6, 5, 13, 13, 1, 7, 3, 11, 14, 4, 12,
];
const F13_SHIFT: [[u32; 4]; 4] = [
    [7, 12, 17, 22],
    [5, 9, 14, 20],
    [4, 11, 16, 23],
    [6, 10, 15, 21],
];

/// 变体 5：一块 64 字节的 MD5 压缩，IV、轮常量、填充和收尾白化都按时间戳循环右移，消息字自定义排布
fn f13_head_md5(query_sm3: &[u8; 32], body_md5: &[u8; 16], ts: u32) -> [u8; 16] {
    let mut input = [0u8; 52];
    input[..32].copy_from_slice(query_sm3);
    input[32..48].copy_from_slice(body_md5);
    input[48..].copy_from_slice(&ts.to_le_bytes());
    let w = |at: usize| u32::from_le_bytes(input[at..at + 4].try_into().unwrap());
    let pad = F13_PAD.map(|b| b.rotate_right(ts.wrapping_sub(1) & 7));
    let p = |at: usize| u32::from_le_bytes(pad[at..at + 4].try_into().unwrap());
    let m = [
        w(36),
        w(32),
        p(0),
        w(24),
        w(40),
        w(28),
        p(4),
        w(44),
        w(0),
        w(4),
        w(8),
        0x1a0,
        w(48),
        w(16),
        w(20),
        w(12),
    ];
    let iv = F13_IV.map(|v| v.rotate_right(ts.wrapping_add(2) & 31));
    let [mut a, mut b, mut c, mut d] = iv;
    for i in 0..64 {
        let round = i / 16;
        let f = match round {
            0 => d ^ (b & (c ^ d)),
            1 => c ^ (d & (b ^ c)),
            2 => b ^ c ^ d,
            _ => c ^ (b | !d),
        };
        let k = F13_K[i].rotate_right(ts.wrapping_add(3 + round as u32) & 31);
        let x = a
            .wrapping_add(f)
            .wrapping_add(m[F13_ORDER[i]])
            .wrapping_add(k);
        (a, b, c, d) = (
            d,
            b.wrapping_add(x.rotate_left(F13_SHIFT[round][i & 3])),
            b,
            c,
        );
    }
    let mut out = [0u8; 16];
    for (i, v) in [a, b, c, d].into_iter().enumerate() {
        let white = F13_FINAL[i].rotate_right(ts.wrapping_add(8) & 31);
        out[i * 4..i * 4 + 4].copy_from_slice(&(iv[i].wrapping_add(v) ^ white).to_le_bytes());
    }
    out
}

/// 变体 12：SHA-256 式压缩 96 轮，表按时间戳循环右移
fn f13_head_sha(query_sm3: &[u8; 32], body_md5: &[u8; 16], ts: u32) -> [u8; 16] {
    const SEED: u32 = 0x9d4a_97c2;
    let count = SEED.wrapping_add(ts);
    let table: Vec<u32> = BRANCH0_TT
        .iter()
        .map(|v| v.rotate_right(count.wrapping_add(1) & 31))
        .collect();
    let pad =
        [0xfau16, 0x45, 0x61, 0xd7].map(|v| ((v | v << 8) >> (count.wrapping_add(2) & 7)) as u8);
    let data = [
        &query_sm3[..],
        body_md5,
        &ts.to_le_bytes(),
        &pad,
        &[0, 0, 0, 0, 0, 0, 1, 0xa0],
    ]
    .concat();
    let words = expand_words(&data);
    let initial: Vec<u32> = BRANCH0_INIT
        .iter()
        .map(|v| v.rotate_right(count & 31))
        .collect();
    let state = mix_rounds(
        initial.clone(),
        &[96, 1, 3, 4, 0, 6, 5, 2, 0, 7, 7],
        &words,
        &table,
        SEED,
    );
    let result: Vec<u8> = state
        .iter()
        .zip(&initial)
        .flat_map(|(s, i)| s.wrapping_add(*i).to_be_bytes())
        .collect();
    std::array::from_fn(|i| result[i] ^ result[i + 16])
}

// ------------------------------------------------------------------ 加密
/// medusa 外层加密：复用 appsign 的 AES 轮函数，换 v5 的 S 盒、轮常量和位映射
fn encrypt(data: &[u8], key: &[u8], iv: &[u8], ts: u32) -> Vec<u8> {
    const INIT: [u32; 4] = [0xbbb5de72, 0xd4638d5b, 0x92a5f73b, 0x89f8a1c9];
    const CON2: [[usize; 4]; 4] = [[2, 0, 3, 1], [1, 3, 2, 0], [3, 2, 1, 0], [2, 3, 1, 0]];
    const ORDER: [[usize; 16]; 4] = [
        [0, 9, 14, 15, 4, 13, 2, 7, 8, 1, 6, 3, 12, 5, 10, 11],
        [0, 9, 14, 11, 4, 13, 2, 3, 8, 1, 6, 15, 12, 5, 10, 7],
        [0, 9, 14, 3, 4, 13, 2, 15, 8, 1, 6, 11, 12, 5, 10, 7],
        [0, 9, 14, 15, 4, 13, 2, 3, 8, 1, 6, 11, 12, 5, 10, 7],
    ];
    const WIRE: [u32; 8] = [6, 5, 3, 4, 2, 7, 1, 0];
    const COMPACT: [u32; 8] = [1, 7, 3, 6, 2, 0, 4, 5];
    let word = (ts & 3) as usize;
    let bx = &sbox()[word * 256..(word + 1) * 256];
    let keys = expand_aes_with(key, INIT[word], bx);

    let mut plain = [0u8; 32];
    for i in 0..31 {
        for j in 0..8 {
            if let Some(&b) = data.get(i * 8 + j) {
                plain[i] |= ((b >> WIRE[j]) & 1) << COMPACT[j];
            }
        }
    }
    plain[31] = 1;
    let xor = |a: &[u8], b: &[u8]| -> Vec<u8> { a.iter().zip(b).map(|(x, y)| x ^ y).collect() };
    let first = aes_block(bx, &CON2[word], &ORDER[word], &keys, &xor(&plain[..16], iv));
    let second = aes_block(
        bx,
        &CON2[word],
        &ORDER[word],
        &keys,
        &xor(&plain[16..], &first),
    );
    let bits = [first, second].concat();

    let mut out = data.to_vec();
    for i in 0..31 {
        for j in 0..8 {
            if let Some(b) = out.get_mut(i * 8 + j) {
                *b = (*b & !(1 << WIRE[j])) | (((bits[i] >> COMPACT[j]) & 1) << WIRE[j]);
            }
        }
    }
    let mut result = vec![bits[31]];
    result.extend(out);
    result
}

// ------------------------------------------------------------------ x-medusa
/// x-medusa 里上报的设备环境；同一进程内不变，时钟字段是相对请求时间戳的偏移
#[derive(Clone)]
struct MedusaEnv {
    pid: i64,
    ppid: i64,
    launch_ms: i64,
    clock18: i64,
    clock19: i64,
    clock20: i64,
    channel: String,
    un_h: i64,
    fkd: i64,
    pd: i64,
    sts: i64,
    lp: String,
    fl: String,
    status: i64,
    /// 有值时按真机布局上报，None 是模拟器布局（只用于对齐测试向量）
    device: Option<MedusaDevice>,
}

#[derive(Clone)]
struct MedusaDevice {
    app_version: String,
    model: String,
    brand: String,
    os_version: String,
    install_ms: i64,
    storage_gb: f32,
    storage_free_gb: f32,
    memory_gb: f32,
    memory_free_gb: f32,
}

#[derive(Clone, Copy)]
struct MedusaRandom {
    message: u32,
    key: u32,
    packed: u32,
}

impl MedusaEnv {
    fn flags(&self) -> [u8; 8] {
        if self.device.is_some() {
            DEVICE_FLAGS
        } else {
            EMULATOR_FLAGS
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_nanos() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// 本进程上报的环境，首次使用时定下
fn process_env() -> &'static MedusaEnv {
    static ENV: OnceLock<MedusaEnv> = OnceLock::new();
    ENV.get_or_init(|| {
        let nanos = now_nanos();
        MedusaEnv {
            pid: 3000 + nanos % 25000,
            ppid: 500 + (nanos / 25000) % 700,
            launch_ms: now_ms(),
            clock18: 766_353_820,
            clock19: 16,
            clock20: -1_072_050_540,
            channel: "xiaomi_8662_64".into(),
            un_h: 2_398_682_137,
            fkd: 1_963_693_275,
            pd: 1_442_983_616,
            sts: 27,
            lp: "2|520830913092|521433182354|2078052786776|1081701896".into(),
            fl: "0|0|2523408538|2586339478|997724116|0|0|0|0|606600138".into(),
            status: DEVICE_STATUS,
            device: None,
        }
    })
}

fn pair<'a>(pairs: &'a [(String, String)], key: &str) -> &'a str {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map_or("", |(_, v)| v.as_str())
}

/// 请求参数里描述的那台手机；存储、内存、安装时间等由设备号派生，同一设备每次都一样
fn medusa_device(pairs: &[(String, String)], device_id: &str) -> Option<MedusaDevice> {
    let model = pair(pairs, "device_type");
    if model.is_empty() {
        return None;
    }
    let h = Sha256::digest([b"medusa-device\0".as_slice(), device_id.as_bytes()].concat());
    let pick = |i: usize, n: u32| u32::from_le_bytes(h[i * 4..i * 4 + 4].try_into().unwrap()) % n;
    let storage = [106.83f32, 108.57, 229.36, 233.91, 487.62][pick(0, 5) as usize]
        + pick(1, 400) as f32 / 1000.0;
    let memory = [5.37f32, 7.42, 11.18, 15.07][pick(2, 4) as usize] + pick(3, 90) as f32 / 1000.0;
    const DAY: i64 = 24 * 60 * 60 * 1000;
    Some(MedusaDevice {
        app_version: pair(pairs, "version_name").into(),
        model: model.into(),
        brand: pair(pairs, "device_brand").into(),
        os_version: pair(pairs, "os_version").into(),
        install_ms: INSTALL_ANCHOR - DAY - pick(4, 20 * DAY as u32) as i64,
        storage_gb: storage,
        storage_free_gb: storage * (0.25 + pick(5, 500) as f32 / 1000.0),
        memory_gb: memory,
        memory_free_gb: 0.35 + pick(6, 900) as f32 / 1000.0,
    })
}

/// 字段 15 的第一个计数：真机上每签一次加一
fn next_count() -> i64 {
    static COUNTER: OnceLock<AtomicI64> = OnceLock::new();
    COUNTER
        .get_or_init(|| AtomicI64::new(20 + now_nanos() % 100))
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

/// 请求对 x-medusa 的贡献
struct MedusaInput {
    query_sm3: [u8; 32],
    digest: [u8; 20],
    ts: u32,
}

fn medusa_input(query: &str, body: Option<&[u8]>, ts: u32) -> Option<MedusaInput> {
    let query_sm3 = sm3(query.as_bytes());
    let body_md5 = body.map(md5).unwrap_or([0; 16]);
    Some(MedusaInput {
        query_sm3,
        digest: f13(&query_sm3, &body_md5, ts)?,
        ts,
    })
}

fn empty_field(mut pb: Pb, tag: u64) -> Pb {
    pb.0.extend_from_slice(&[(tag << 3 | 2) as u8, 0]);
    pb
}

/// 模拟器布局的环境字段 12：拿不到的值填签名库的占位符
fn emulator_device_block(device_id: &str, env: &MedusaEnv) -> Vec<u8> {
    let mut pb = Pb::default()
        .sint(1, 1)
        .string(3, APP_ID)
        .string(4, device_id);
    for tag in 5u64..=40 {
        pb = match tag {
            5 | 6 | 11..=13 | 15 | 22 | 30..=37 => pb.string(tag, NOT_SET),
            7..=10 | 14 | 23..=25 | 27 | 29 | 38 => pb.sint(tag, UNSET_INT),
            16..=21 => pb.float(tag, UNSET_INT as f32),
            26 | 28 | 40 => pb.sint(tag, env.launch_ms),
            _ => pb,
        };
    }
    pb.0
}

/// 真机布局的环境字段 12
fn device_block(device_id: &str, env: &MedusaEnv, d: &MedusaDevice, now_ms: i64) -> Vec<u8> {
    let or_not_set = |s: &str| {
        if s.is_empty() {
            NOT_SET.to_string()
        } else {
            s.to_string()
        }
    };
    Pb::default()
        .sint(1, 1)
        .string(3, APP_ID)
        .string(4, device_id)
        .string(5, NOT_SET)
        .string(6, NO_PERM)
        .sint(7, NO_PERM_INT)
        .sint(8, NO_PERM_INT)
        .sint(9, 2)
        .sint(10, NO_PERM_INT)
        .string(11, NOT_SET)
        .string(12, "Asia/Shanghai,8")
        .string(13, "zh_CN")
        .sint(14, 8)
        .float(16, d.storage_gb)
        .float(17, d.storage_free_gb)
        .float(18, d.memory_gb)
        .float(19, d.memory_free_gb)
        .float(20, d.storage_gb * 2.0)
        .float(21, d.storage_free_gb * 2.0)
        .string(22, &or_not_set(&d.os_version))
        .sint(23, 60)
        .sint(24, 10)
        .sint(25, d.install_ms)
        .sint(26, env.launch_ms + 540)
        .sint(27, d.install_ms)
        .sint(28, now_ms)
        .sint(29, 1)
        .string(30, &or_not_set(&d.model))
        .string(31, &or_not_set(&d.brand))
        .string(32, NOT_SET)
        .string(33, NOT_SET)
        .string(34, NOT_SET)
        .string(35, &or_not_set(&d.brand))
        .string(36, NOT_SET)
        .sint(38, 3)
        .sint(40, env.launch_ms)
        .0
}

fn env_field(ts: u32, device_id: &str, env: &MedusaEnv, rnd: MedusaRandom) -> Vec<u8> {
    let ts = ts as i64;
    let mut pb = Pb::default();
    let version = match &env.device {
        Some(d) => {
            pb = pb.sint(1, (ts - env.launch_ms / 1000).max(1));
            or_not_set(&d.app_version)
        }
        None => NOT_SET.to_string(),
    };
    let block = match &env.device {
        Some(d) => device_block(device_id, env, d, ts * 1000 + (rnd.message % 1000) as i64),
        None => emulator_device_block(device_id, env),
    };
    pb = pb
        .string(6, ENV_VERSION)
        .sint(7, env.pid)
        .string(8, &env.channel)
        .bytes(12, &block);
    empty_field(pb, 13)
        .string(14, &version)
        .sint(15, env.ppid)
        .sint(18, ts + env.clock18)
        .sint(19, ts + env.clock19)
        .sint(20, ts + env.clock20)
        .0
}

fn or_not_set(s: &str) -> String {
    if s.is_empty() {
        NOT_SET.into()
    } else {
        s.into()
    }
}

fn message(input: &MedusaInput, device_id: &str, env: &MedusaEnv, rnd: MedusaRandom) -> Vec<u8> {
    const UNSET: i64 = 694_367; // 字段 15 的计数在签名库没设置时的值
    let (counters, app_version) = match &env.device {
        Some(d) => (
            Pb::default().sint(1, next_count()).sint(2, 5),
            d.app_version.as_str(),
        ),
        None => (Pb::default().sint(1, UNSET).sint(2, UNSET), ""),
    };
    let counters = counters.sint(3, UNSET).sint(5, UNSET).0;
    let json = format!(
        r#"{{"cmr":16777216,"cmr2":16777216,"un_h":{},"vpn":0,"sts":{},"kd":0,"fkd":{},"pd":{},"lp":{},"fl":{},"dyn":"","do":0,"tk":true}}"#,
        env.un_h,
        env.sts,
        env.fkd,
        env.pd,
        serde_json::to_string(&env.lp).unwrap(),
        serde_json::to_string(&env.fl).unwrap(),
    );
    Pb::default()
        .bytes(1, &hex_bytes(MAGIC_HEX))
        .sint(2, 5)
        .sint(3, rnd.message as i64)
        .string(4, APP_ID)
        .string(5, device_id)
        .string(6, LICENSE)
        .string(7, app_version)
        .string(8, SDK_VERSION)
        .sint(9, SDK_CODE)
        .bytes(10, &env.flags())
        .sint(12, input.ts as i64)
        .bytes(13, &input.digest)
        .bytes(14, &input.query_sm3[..6])
        .bytes(15, &counters)
        .sint(17, input.ts as i64)
        .string(20, "none")
        .sint(21, env.status)
        .bytes(23, &env_field(input.ts, device_id, env, rnd))
        .string(24, &json)
        .0
}

fn assemble_medusa(
    input: &MedusaInput,
    device_id: &str,
    env: &MedusaEnv,
    rnd: MedusaRandom,
) -> String {
    let ts = input.ts;
    let sign_key = hex_bytes(SIGN_KEY_HEX);
    let (hash, seed) = medusa_key(&sign_key, rnd.key);
    let mut transformed = env.flags().to_vec();
    transformed.extend(xmxor(&message(input, device_id, env, rnd), &hash));
    transformed.reverse();
    for (i, v) in transformed.iter_mut().enumerate() {
        *v ^= seed[3 - (i & 3)];
    }
    let check = 0x1800_0001
        | ((input.query_sm3[0] as u32 & 63) << 14)
        | ((input.digest[0] as u32 & 63) << 8);
    let mut packed = vec![0xca];
    packed.extend_from_slice(&rnd.packed.to_le_bytes());
    packed.extend_from_slice(&check.to_le_bytes());
    packed.extend(transformed);
    packed.extend_from_slice(&[(rnd.key >> 16) as u8, (rnd.key >> 24) as u8]);
    let encrypted = encrypt(&packed, &md5(&sign_key[..16]), &md5(&sign_key[16..]), ts);

    let mut out = [&5u32.to_le_bytes()[..], &hex_bytes(MAGIC_HEX)].concat();
    for (i, b) in out.iter_mut().enumerate() {
        *b ^= (ts >> ((i & 3) * 8)) as u8;
    }
    out.extend_from_slice(&[rnd.key as u8, (rnd.key >> 8) as u8, 0, 1]);
    out.extend(encrypted);
    base64_encode(&out)
}

// ------------------------------------------------------------------ 组装
/// 给 POST 请求签名，body 是实际发出的字节（播放接口为 gzip 后的 JSON）。
/// pairs 里的 _rticket 是占位，按签名库能处理的 f13 变体就地填入毫秒时间戳；返回查询串和签名头
pub fn sign(
    pairs: &[(String, String)],
    now_ms: u64,
    body: &[u8],
) -> R<(String, Vec<(String, String)>)> {
    let ts = (now_ms / 1000) as u32;
    let mut pairs = pairs.to_vec();
    let slot = match pairs.iter().position(|(k, _)| k == "_rticket") {
        Some(i) => i,
        None => {
            pairs.push(("_rticket".into(), String::new()));
            pairs.len() - 1
        }
    };
    let device_id = pair(&pairs, "device_id").to_string();
    for offset in 0..1024 {
        pairs[slot].1 = (now_ms + offset).to_string();
        let query = encode_query(&pairs);
        let Some(input) = medusa_input(&query, Some(body), ts) else {
            continue;
        };
        let r: [u32; 4] = rand::random();
        let rnd = MedusaRandom {
            message: r[0] & 0x7fff_ffff,
            key: r[1] & 0x7fff_ffff,
            packed: r[2] & 0x7fff_ffff,
        };
        let mut env = process_env().clone();
        env.device = medusa_device(&pairs, &device_id);
        let headers = vec![
            ("x-khronos".to_string(), ts.to_string()),
            (
                "x-helios".to_string(),
                helios_with(ts, r[3], APP_ID, LICENSE),
            ),
            (
                "x-medusa".to_string(),
                assemble_medusa(&input, &device_id, &env, rnd),
            ),
            (
                "Content-Type".to_string(),
                "application/json; charset=utf-8".to_string(),
            ),
            ("x-ss-stub".to_string(), hex::encode_upper(md5(body))),
        ];
        return Ok((query, headers));
    }
    Err("红果播放签名找不到可用的摘要分支".into())
}

// ------------------------------------------------------------------ x-gorgon
fn rc4(data: &[u8], key: &[u8]) -> Vec<u8> {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0usize;
    for i in 0..256 {
        j = (j + s[i] as usize + key[i % key.len()] as usize) & 255;
        // 与签名库一致：只赋值不交换
        s[i] = s[j];
    }
    let (mut i, mut j) = (0usize, 0usize);
    data.iter()
        .map(|v| {
            i += 1;
            let x = s[i & 255];
            j += x as usize;
            let y = s[j & 255];
            s[i & 255] = y;
            v ^ s[(y as usize + y as usize) & 255]
        })
        .collect()
}

/// x-gorgon；flags 是 x-medusa 字段 10，前两字节参与密钥并明文带在第 4、5 字节
fn gorgon(query: &str, body: Option<&[u8]>, khronos: u32, random: u32, flags: &[u8; 8]) -> String {
    let query_md5 = md5(query.as_bytes());
    let body_md5 = body.map(md5).unwrap_or([0; 16]);
    let mut input = Vec::with_capacity(20);
    input.extend_from_slice(&query_md5[..4]);
    input.extend_from_slice(&body_md5[..4]);
    input.extend_from_slice(&[0; 4]);
    input.extend_from_slice(&(SDK_CODE as u32).to_le_bytes());
    input.extend_from_slice(&khronos.to_be_bytes());
    let key = [0x4a, flags[0], 0x16, (random >> 8) as u8, 0x47, 0x6c, flags[1], random as u8];
    let mut out = rc4(&input, &key);
    let n = out.len();
    for i in 0..n {
        let swapped = out[i].rotate_left(4);
        let next = if i + 1 < n { out[i + 1] } else { out[0] };
        out[i] = !((next ^ swapped).reverse_bits() ^ 20);
    }
    let mut result = vec![0x84, 0x04, random as u8, (random >> 8) as u8, flags[0], flags[1]];
    result.extend(out);
    hex::encode(result)
}

/// 普通接口的签名：pairs 后面追加 ts 和 _rticket（按签名库能处理的 f13 变体挑毫秒），返回查询串和全部签名头。
/// body 为 None 是 GET
pub fn sign_request(
    pairs: &[(String, String)],
    now_ms: u64,
    body: Option<&[u8]>,
) -> R<(String, Vec<(String, String)>)> {
    let device_id = pair(pairs, "device_id").to_string();
    for offset in 0..256 {
        let ticket = now_ms + offset;
        let khronos = (ticket / 1000) as u32;
        let mut with_ticket = pairs.to_vec();
        with_ticket.push(("ts".into(), khronos.to_string()));
        with_ticket.push(("_rticket".into(), ticket.to_string()));
        let query = encode_query(&with_ticket);
        let Some(input) = medusa_input(&query, body, khronos) else {
            continue;
        };
        let r: [u32; 5] = rand::random();
        let rnd = MedusaRandom {
            message: r[0] & 0x7fff_ffff,
            key: r[1] & 0x7fff_ffff,
            packed: r[2] & 0x7fff_ffff,
        };
        let mut env = process_env().clone();
        env.device = medusa_device(&with_ticket, &device_id);
        let mut headers: Vec<(String, String)> = [
            ("Accept", "application/json; charset=utf-8,application/x-protobuf".to_string()),
            ("x-xs-from-web", "0".into()),
            ("x-ss-req-ticket", ticket.to_string()),
            ("x-tt-request-tag", "t=0;n=0".into()),
            ("sdk-version", "2".into()),
            ("passport-sdk-version", "50561".into()),
            ("x-vc-bdturing-sdk-version", "3.7.2.cn".into()),
            ("x-khronos", khronos.to_string()),
            ("x-ladon", base64_encode(&khronos.to_be_bytes())),
            ("x-argus", base64_encode(&khronos.to_le_bytes())),
            ("x-gorgon", gorgon(&query, body, khronos, r[3] & 0xffff, &env.flags())),
            ("x-helios", helios_with(khronos, r[4], APP_ID, LICENSE)),
            ("x-medusa", assemble_medusa(&input, &device_id, &env, rnd)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        if let Some(b) = body {
            headers.push(("Content-Type".into(), "application/json; charset=UTF-8".into()));
            headers.push(("x-ss-stub".into(), hex::encode_upper(md5(b))));
        }
        return Ok((query, headers));
    }
    Err("红果请求签名找不到可用的摘要分支".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn lines(text: &str) -> impl Iterator<Item = &str> {
        text.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    }

    fn arr<const N: usize>(b: &[u8]) -> [u8; N] {
        b.try_into().unwrap()
    }

    /// 向量来自在模拟器里直接调用签名库的字段 13 函数，覆盖 16 个变体与整个 u32 时间戳范围
    #[test]
    fn f13与签名库一致() {
        let (mut heads, mut tails) = (0, 0);
        for line in lines(include_str!("testdata/hongguo_f13_v5.txt")) {
            let parts: Vec<&str> = line.trim().split(':').collect();
            let raw = hex::decode(parts[0]).unwrap();
            let variant: u32 = parts[1].parse().unwrap();
            let want = hex::decode(parts[2]).unwrap();
            let (q, b) = (arr::<32>(&raw[..32]), arr::<16>(&raw[32..48]));
            let ts = u32::from_le_bytes(arr(&raw[48..]));
            let head = arr::<16>(&want[..16]);
            assert_eq!(f13_tail(&head), want[16..], "变体 {variant} 尾巴");
            tails += 1;
            let got = match variant {
                5 => f13_head_md5(&q, &b, ts),
                12 => f13_head_sha(&q, &b, ts),
                _ => continue,
            };
            assert_eq!(got, head, "变体 {variant}：{}", parts[0]);
            heads += 1;
        }
        assert!(heads >= 60 && tails >= 320, "向量太少：{heads} / {tails}");
    }

    /// 向量是签名库在模拟器里固定时钟和随机数后产出的 x-medusa
    #[test]
    fn medusa与签名库一致() {
        let mut n = 0;
        for line in lines(include_str!("testdata/hongguo_medusa_v5.tsv")) {
            let cols: Vec<&str> = line.split('\t').collect();
            let (url, body_hex, ts, device_id, want) =
                (cols[0], cols[1], cols[2], cols[3], cols[6]);
            let body = (body_hex != "-").then(|| hex::decode(body_hex).unwrap());
            let e: Value = serde_json::from_str(cols[4]).unwrap();
            let r: Value = serde_json::from_str(cols[5]).unwrap();
            let i = |k: &str| e[k].as_i64().unwrap();
            let s = |k: &str| e[k].as_str().unwrap().to_string();
            let env = MedusaEnv {
                pid: i("PID"),
                ppid: i("PPID"),
                launch_ms: i("LaunchMillis"),
                clock18: i("Clock18"),
                clock19: i("Clock19"),
                clock20: i("Clock20"),
                channel: s("Channel"),
                un_h: i("UnH"),
                fkd: i("Fkd"),
                pd: i("Pd"),
                sts: i("Sts"),
                lp: s("Lp"),
                fl: s("Fl"),
                status: EMULATOR_STATUS,
                device: None,
            };
            let u = |k: &str| r[k].as_u64().unwrap() as u32;
            let rnd = MedusaRandom {
                message: u("Message"),
                key: u("Key"),
                packed: u("Packed"),
            };
            let query = &url[url.find('?').unwrap() + 1..];
            let input = medusa_input(query, body.as_deref(), ts.parse().unwrap())
                .expect("向量选中了未实现的变体");
            assert_eq!(
                assemble_medusa(&input, device_id, &env, rnd),
                want,
                "第 {n} 条（ts {ts}）"
            );
            n += 1;
        }
        assert!(n >= 8, "只有 {n} 条向量");
    }

    #[test]
    fn gorgon与签名库一致() {
        let mut n = 0;
        for line in lines(include_str!("testdata/hongguo_headers_v5.tsv")) {
            let cols: Vec<&str> = line.split('\t').collect();
            let query = &cols[0][cols[0].find('?').unwrap() + 1..];
            let body = (cols[1] != "-").then(|| hex::decode(cols[1]).unwrap());
            let ts: u32 = cols[2].parse().unwrap();
            let g = hex::decode(cols[3]).unwrap();
            let random = g[2] as u32 | (g[3] as u32) << 8;
            assert_eq!(gorgon(query, body.as_deref(), ts, random, &EMULATOR_FLAGS), cols[3]);
            n += 1;
        }
        assert!(n >= 8);
    }

    #[test]
    fn 普通请求签名追加时间并覆盖请求体() {
        let pairs = vec![("aid".to_string(), "8662".to_string()), ("device_id".into(), "7100000000000001".into())];
        let (query, headers) = sign_request(&pairs, 1_794_000_000_123, Some(br#"{"a":1}"#)).unwrap();
        let get = |k: &str| headers.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
        let ticket = get("x-ss-req-ticket");
        assert!(query.starts_with("aid=8662&device_id=7100000000000001&ts=") && query.ends_with(&format!("&_rticket={ticket}")), "{query}");
        assert_eq!(get("x-khronos"), (ticket.parse::<u64>().unwrap() / 1000).to_string());
        assert_eq!(get("x-ss-stub"), hex::encode_upper(md5(br#"{"a":1}"#)));
        assert!(get("x-gorgon").starts_with("8404") && !get("x-medusa").is_empty());
        let (_, get_headers) = sign_request(&pairs, 1_794_000_000_123, None).unwrap();
        assert!(get_headers.iter().all(|(k, _)| k != "x-ss-stub" && k != "Content-Type"));
    }

    #[test]
    fn helios与签名库一致() {
        let mut n = 0;
        for line in lines(include_str!("testdata/hongguo_headers_v5.tsv")) {
            let cols: Vec<&str> = line.split('\t').collect();
            let want = cols[4];
            let raw = crate::crypto::base64_decode(want).unwrap();
            let ts: u32 = cols[2].parse().unwrap();
            assert_eq!(
                helios_with(ts, u32::from_le_bytes(arr(&raw[..4])), APP_ID, LICENSE),
                want
            );
            n += 1;
        }
        assert!(n >= 8);
    }

    #[test]
    fn 签名就地填写_rticket() {
        let pairs: Vec<(String, String)> = [
            ("a", "1"),
            ("_rticket", ""),
            ("device_id", "7100000000000001"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let (query, headers) = sign(&pairs, 1_794_000_000_123, b"gzip bytes").unwrap();
        assert!(
            query.starts_with("a=1&_rticket=") && query.ends_with("&device_id=7100000000000001"),
            "{query}"
        );
        assert_eq!(query.matches("_rticket=").count(), 1);
        for h in ["x-khronos", "x-helios", "x-medusa", "x-ss-stub"] {
            assert!(
                headers.iter().any(|(k, v)| k == h && !v.is_empty()),
                "缺 {h}"
            );
        }
    }

    /// 真机状态码是请求能拿到内容的前提，签名默认必须报 369
    #[test]
    fn 默认上报真机状态() {
        assert_eq!(process_env().status, DEVICE_STATUS);
    }
}
