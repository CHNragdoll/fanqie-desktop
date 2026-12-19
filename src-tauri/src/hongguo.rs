//! 短剧取流：番茄自己的身份（aid 1967）请求播放接口只拿到空包，改用红果 App（com.phoenix.read，aid 8662）
//! 的匿名设备请求分集播放模型，解出各清晰度地址和 CENC 内容密钥。
//! 流程、设备画像和解析规则移植自 beilunyang/openhongguo（Apache-2.0）。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Arc;

use serde_json::{json, Map, Value};
use tokio::sync::Mutex;

use crate::cenc;
use crate::crypto::{sha512, tt_encrypt};
use crate::util::{str_of, truthy, Req, R};

const API_HOST: &str = "https://api5-normal-sinfonlinea.fqnovel.com";
const PATH_PLAYBACK: &str = "/novel/player/multi_video_model/player/v1";
/// 播放器弹幕层读的评论列表，{} 是分集 id
const PATH_DANMAKU: &str = "/novel/commentapi/comment/list/{}/v1/";
const PATH_SEARCH: &str = "/reading/bookapi/search/tab/v";
const PATH_SERIES: &str = "/novel/player/video_detail/v1/";
const PATH_RANK: &str = "/reading/bookapi/bookmall/cell/change/v1/";
/// 短剧榜单页背后的书城版块
const RANK_CELL: &str = "7470092475068071998";
const REGISTER_URL: &str = "https://log5-applog-lq.fqnovel.com/service/2/device_register/";
const AID: &str = "8662";
const PACKAGE: &str = "com.phoenix.read";
// 设备按 7.3.9.32 注册，播放请求按 7.4.3.32 发（与抓包一致）
const REGISTER_VERSION_NAME: &str = "7.3.9.32";
const REGISTER_VERSION_CODE: u32 = 73932;
const PLAYBACK_VERSION_NAME: &str = "7.4.3.32";
const PLAYBACK_VERSION_CODE: &str = "74332";
// 一台装小米应用商店版的 Xiaomi 14
const BRAND: &str = "Xiaomi";
const MODEL: &str = "23127PN0CC";
const OS_VERSION: &str = "14";
const OS_API: u32 = 34;
const BUILD: &str = "UKQ1.230804.001";
const RESOLUTION: &str = "1200*2670";
const DPI: &str = "460";
const CHANNEL: &str = "xiaomi_8662_64";
const TIMEOUT: u64 = 20;
/// 播放接口会对用过一阵的匿名设备返回空包（2026-10-29 起），空包时换新设备，一次取流最多换这么多台
const DEVICE_RESETS: usize = 2;
const EMPTY: &str = "红果播放接口返回空响应";

#[derive(Clone)]
struct Device {
    device_id: String,
    install_id: String,
    cdid: String,
    openudid: String,
    /// 注册响应下发的游客 cookie
    ttreq: String,
    store_region: String,
    store_region_src: String,
}

/// 匿名设备只放内存：取流资格很快过期，留着也没用
static DEVICE: Mutex<Option<Device>> = Mutex::const_new(None);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn uuid() -> String {
    let mut b: [u8; 16] = rand::random();
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    let h = hex::encode(b);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

fn user_agent(version_code: impl std::fmt::Display) -> String {
    format!(
        "{PACKAGE}/{version_code} (Linux; U; Android {OS_VERSION}; zh_CN; {MODEL}; Build/{BUILD}; \
         Cronet/TTNetVersion:8d40f833 2026-03-03 QuicVersion:21ac1950 2025-11-18)"
    )
}

fn register_body(cdid: &str, openudid: &str, req_id: &str) -> Value {
    let gen_time = now_ms();
    let oaid = uuid();
    json!({
        "magic_tag": "ss_app_log",
        "header": {
            "display_name": "红果免费短剧", "update_version_code": REGISTER_VERSION_CODE,
            "manifest_version_code": REGISTER_VERSION_CODE, "app_version_minor": REGISTER_VERSION_NAME,
            "aid": 8662, "channel": CHANNEL, "package": PACKAGE, "app_version": REGISTER_VERSION_NAME,
            "version_code": REGISTER_VERSION_CODE, "os": "Android", "os_version": OS_VERSION, "os_api": OS_API,
            "device_model": MODEL, "device_brand": BRAND, "device_manufacturer": BRAND, "cpu_abi": "arm64-v8a",
            "language": "zh", "timezone": 8, "access": "wifi", "region": "CN", "tz_name": "Asia/Shanghai",
            "tz_offset": 28800, "cdid": cdid, "openudid": openudid, "clientudid": uuid(),
            "ipv6_list": [], "sim_serial_number": [],
            "oaid": {
                "req_id": oaid, "hw_id_version_code": "0", "take_ms": "6", "is_track_limited": "false",
                "query_times": "1", "id": oaid, "time": (gen_time - 200).to_string(),
            },
            "oaid_may_support": true, "req_id": req_id, "device_platform": "android",
            "guest_mode": 0, "is_system_app": 0, "sdk_flavor": "china", "device_id": "0", "install_id": "0",
        },
        "_gen_time": gen_time,
    })
}

/// 从 Set-Cookie 里取一个 cookie 的值
fn cookie(headers: &reqwest::header::HeaderMap, name: &str) -> String {
    headers
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|c| c.split(';').next()?.trim().strip_prefix(&format!("{name}=")).map(str::to_string))
        .unwrap_or_default()
}

async fn register() -> R<Device> {
    let (cdid, openudid, req_id) = (uuid(), hex::encode(rand::random::<[u8; 8]>()), uuid());
    let plain = serde_json::to_vec(&register_body(&cdid, &openudid, &req_id)).map_err(|e| e.to_string())?;
    let body = tt_encrypt(&plain)?;
    let url = format!("{REGISTER_URL}?req_id={req_id}&tt_data=a");
    let res = Req::get(&url)
        .header("User-Agent", user_agent(REGISTER_VERSION_CODE))
        .header("Content-Type", "application/octet-stream;tt-data=a")
        .header("log-encode-type", "gzip")
        .header("sdk-version", "2")
        .header("passport-sdk-version", "5051452")
        .header("x-vc-bdturing-sdk-version", "4.0.3.cn")
        .header("x-ss-dp", AID)
        .header("X-SS-STUB", hex::encode_upper(crate::crypto::md5(&body)))
        .post(body)
        .timeout(TIMEOUT)
        .send()
        .await?;
    let payload: Value = serde_json::from_slice(&res.body).map_err(|e| format!("红果设备注册响应不是 JSON：{e}"))?;
    let (device_id, install_id) = (str_of(&payload["device_id_str"]), str_of(&payload["install_id_str"]));
    if device_id.is_empty() || device_id == "0" || install_id.is_empty() || install_id == "0" {
        return Err("红果匿名设备注册失败：响应缺少 device_id / install_id".into());
    }
    Ok(Device {
        device_id,
        install_id,
        cdid,
        openudid,
        ttreq: cookie(&res.headers, "ttreq"),
        store_region: cookie(&res.headers, "store-region"),
        store_region_src: cookie(&res.headers, "store-region-src"),
    })
}

async fn device(fresh: bool) -> R<Device> {
    let mut d = DEVICE.lock().await;
    if fresh || d.is_none() {
        *d = Some(register().await?);
    }
    Ok(d.clone().unwrap())
}

/// 播放请求的查询参数，顺序参与签名；_rticket 由签名就地填写
fn playback_pairs(d: &Device) -> Vec<(String, String)> {
    [
        ("device_platform", "android"),
        ("os", "android"),
        ("ssmix", "a"),
        ("_rticket", ""),
        ("cdid", &d.cdid),
        ("channel", CHANNEL),
        ("aid", AID),
        ("app_name", "novelread"),
        ("version_code", PLAYBACK_VERSION_CODE),
        ("version_name", PLAYBACK_VERSION_NAME),
        ("manifest_version_code", PLAYBACK_VERSION_CODE),
        ("update_version_code", PLAYBACK_VERSION_CODE),
        ("resolution", RESOLUTION),
        ("dpi", DPI),
        ("device_type", MODEL),
        ("device_brand", BRAND),
        ("language", "zh"),
        ("os_api", "34"),
        ("os_version", OS_VERSION),
        ("ac", "wifi"),
        ("host_abi", "arm64-v8a"),
        ("dragon_device_type", "phone"),
        ("pv_player", PLAYBACK_VERSION_CODE),
        ("compliance_status", "0"),
        ("need_personal_recommend", "1"),
        ("player_so_load", "1"),
        ("is_android_pad_screen", "0"),
        ("iid", &d.install_id),
        ("device_id", &d.device_id),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// device_level 用 1：App 的 3 会让 1080p 以下全换成 bytevc2，通用解码器解不了；1 下发的都是 bytevc1
fn playback_body(video_id: &str) -> R<Vec<u8>> {
    let plain = json!({
        "biz_param": {
            "detail_page_version": 0, "device_level": 1, "disable_digg_stat": false,
            "disable_video_relate_book": false, "need_all_video_definition": true,
            "need_mp4_align": false, "use_os_player": false, "use_server_dns": false, "video_platform": 1024,
        },
        "mixed_video_id_map": { "1004": [video_id] },
        "dr_scene": "player",
    });
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(plain.to_string().as_bytes()).map_err(|e| e.to_string())?;
    gz.finish().map_err(|e| e.to_string())
}

fn guest_cookie(d: &Device) -> String {
    format!(
        "passport_csrf_token=; passport_csrf_token_default=; store-region={}; store-region-src={}; install_id={}; ttreq={}",
        d.store_region, d.store_region_src, d.install_id, d.ttreq
    )
}

async fn request_playback(d: &Device, body: &[u8]) -> R<Value> {
    let now = now_ms();
    let (query, signed) = crate::hgsign::sign(&playback_pairs(d), now, body)?;
    let url = format!("{API_HOST}{PATH_PLAYBACK}?{query}");
    let mut req = Req::get(&url)
        .headers(signed)
        .header("x-ss-dp", AID)
        .header("lc", "101")
        .header("x-reading-request", format!("{now}-{}", rand::random::<u32>() & 0x7fff_ffff))
        .header("User-Agent", user_agent(PLAYBACK_VERSION_CODE))
        .header("Accept", "application/json; charset=utf-8,application/x-protobuf")
        .header("x-xs-from-web", "0")
        .header("Content-Encoding", "gzip");
    if !d.ttreq.is_empty() {
        req = req.header("Cookie", guest_cookie(d));
    }
    let res = req.post(body.to_vec()).timeout(TIMEOUT).send().await?;
    if res.status != 200 {
        return Err(format!("红果播放接口返回 HTTP {}", res.status));
    }
    let mut raw = res.body;
    if raw.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut out).map_err(|e| e.to_string())?;
        raw = out;
    }
    if raw.iter().all(u8::is_ascii_whitespace) {
        return Err(EMPTY.into());
    }
    serde_json::from_slice(&raw).map_err(|e| format!("红果播放响应不是 JSON：{e}"))
}

/// 一集的播放信息：各清晰度地址（高到低）与 CENC 内容密钥（未加密时为 null）
pub async fn play_info(video_id: &str) -> R<Value> {
    if video_id.is_empty() || !video_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("分集 id 无效".into());
    }
    let body = playback_body(video_id)?;
    let mut last = String::new();
    for round in 0..=DEVICE_RESETS {
        let d = device(round > 0).await?;
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
            match request_playback(&d, &body).await {
                Ok(payload) => return parse_playback(&payload, video_id),
                Err(e) if e == EMPTY => last = e,
                Err(e) => return Err(e),
            }
        }
        crate::applog!("红果播放接口对当前匿名设备返回空包，换新设备重试");
    }
    Err(last)
}

// ------------------------------------------------------------------ 解析
fn parse_playback(payload: &Value, video_id: &str) -> R<Value> {
    let code = str_of(&payload["code"]);
    if !code.is_empty() && code != "0" {
        return Err(format!("红果播放接口错误（{code}）：{}", str_of(&payload["message"])));
    }
    let data = &payload["data"];
    let group = if data.get("1004").is_some() { &data["1004"] } else { data };
    let entry = if group.get("video_model").is_some() { group } else { &group[video_id] };
    let model = match &entry["video_model"] {
        Value::String(s) => serde_json::from_str(s).map_err(|e| format!("播放模型不是 JSON：{e}"))?,
        Value::Object(m) => Value::Object(m.clone()),
        _ => return Err("红果播放响应里没有这一集的播放模型".into()),
    };
    let seed = str_of(&model["key_seed"]);
    let mut items: Vec<&Value> = match &model["video_list"] {
        Value::Array(a) => a.iter().collect(),
        // 以清晰度为键的对象，按键排序保证顺序稳定
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            keys.into_iter().map(|k| &m[k]).collect()
        }
        _ => vec![],
    };
    let mut audio_url = String::new();
    if items.is_empty() {
        // 长片是分段（DASH）模型：没有 video_list，视频各档和独立音轨分开下发
        let dynamic = &model["dynamic_video"];
        items = dynamic["dynamic_video_list"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
        if let Some(track) = dynamic["dynamic_audio_list"].get(0) {
            audio_url = playback_url(&str_of(&track["main_url"]), &seed).unwrap_or_default();
        }
    }
    let mut streams = vec![];
    let mut key_material = String::new();
    for it in items {
        let meta = |k: &str| if truthy(&it["video_meta"][k]) { &it["video_meta"][k] } else { &it[k] };
        let urls: Vec<String> = ["main_url", "backup_url", "backup_url_1", "backup_url_2"]
            .iter()
            .filter_map(|k| playback_url(&str_of(&it[*k]), &seed))
            .collect();
        let Some(url) = urls.first().cloned() else { continue };
        let backup = urls.iter().find(|u| **u != url).cloned().unwrap_or_default();
        if key_material.is_empty() {
            key_material = [&it["encrypt_info"]["spade_a"], &it["spade_a"]].iter().map(|v| str_of(v)).find(|s| !s.is_empty()).unwrap_or_default();
        }
        streams.push(json!({
            "definition": str_of(meta("definition")),
            "quality": str_of(meta("quality")),
            "codec": str_of(meta("codec_type")),
            "width": meta("vwidth").as_i64().unwrap_or(0),
            "height": meta("vheight").as_i64().unwrap_or(0),
            "bitrate": meta("bitrate").as_i64().unwrap_or(0),
            "size": meta("size").as_i64().unwrap_or(0),
            "url": url,
            "backupUrl": backup,
        }));
    }
    if streams.is_empty() {
        return Err("这一集暂时没有可播放的地址".into());
    }
    streams.sort_by_key(|s| std::cmp::Reverse((s["height"].as_i64(), s["bitrate"].as_i64())));
    let key = if key_material.is_empty() { None } else { Some(content_key(&key_material)?) };
    let expires = ["url_expire", "expire_time"].iter().find_map(|k| model[*k].as_i64().filter(|v| *v > 0));
    let mut out = Map::new();
    out.insert("videoId".into(), json!(video_id));
    out.insert("duration".into(), json!(model["video_duration"].as_f64().map(|d| d.round() as i64)));
    out.insert("expiresAt".into(), json!(expires));
    out.insert("streams".into(), Value::Array(streams));
    out.insert("audioUrl".into(), json!(audio_url));
    out.insert("key".into(), json!(key.as_ref().map(|k| &k.0)));
    out.insert("keyVersion".into(), json!(key.as_ref().map(|k| &k.1)));
    Ok(Value::Object(out))
}

/// 地址有三种形态：明文、base64 包着的明文、key_seed 保护的 spade 密文（base64 后以 a8 ?? 01 00 开头）
fn playback_url(value: &str, seed: &str) -> Option<String> {
    let value = value.trim();
    if value.starts_with("https://") || value.starts_with("http://") {
        return Some(value.to_string());
    }
    let mut raw = url_b64(value)?;
    if raw.first() == Some(&0xa8) {
        if raw.len() < 20 || raw[2] != 1 || raw[3] != 0 || (raw.len() - 4) % 16 != 0 {
            return None;
        }
        let seed = url_b64(seed).filter(|s| !s.is_empty())?;
        const CONSTANTS: [u8; 64] = [
            0x4d, 0xd4, 0xc2, 0xe6, 0xb8, 0x31, 0x62, 0x09, 0x0e, 0x52, 0xb3, 0xc7, 0xa6, 0x73, 0x3b, 0xa4, //
            0x1c, 0xb2, 0x46, 0x2b, 0x82, 0x9a, 0xb5, 0x8a, 0x19, 0x6b, 0x39, 0xdb, 0x57, 0x17, 0x75, 0x24, //
            0xf4, 0x9b, 0xaf, 0x7f, 0x08, 0xe8, 0xd6, 0x8d, 0x26, 0xa7, 0x2e, 0x37, 0xc1, 0xa9, 0x5a, 0x2f, //
            0x1f, 0x05, 0xa5, 0x18, 0x92, 0xae, 0xf2, 0x94, 0x97, 0x32, 0xb6, 0x2a, 0x38, 0xaa, 0xdd, 0x58,
        ];
        let key = sha512(&[&sha512(&seed)[..], &CONSTANTS].concat());
        raw = aes_cbc_nopad(&key[..16], &key[16..32], &raw[4..])?;
        // 末字节在 1..=16 才是填充
        if let Some(&pad) = raw.last().filter(|p| (1..=16).contains(*p)) {
            raw.truncate(raw.len() - pad as usize);
        }
    }
    let text = String::from_utf8_lossy(&raw).trim_end_matches('\0').trim().to_string();
    (text.starts_with("https://") || text.starts_with("http://")).then_some(text)
}

fn aes_cbc_nopad(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    use cbc::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
    cbc::Decryptor::<aes::Aes128>::new_from_slices(key, iv).ok()?.decrypt_padded_vec_mut::<NoPadding>(data).ok()
}

fn url_b64(s: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let s = s.trim().replace('+', "-").replace('/', "_");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}

/// 从 encrypt_info.spade_a 还原 CENC 内容密钥：base64 解开后按播放器的字节置换解出十六进制密钥和方案版本。
/// 同一集各清晰度共用一把
fn content_key(spade_a: &str) -> R<(String, String)> {
    let invalid = || "无法识别的内容密钥材料".to_string();
    let raw = crate::crypto::base64_decode(spade_a).map_err(|_| invalid())?;
    if raw.len() < 4 {
        return Err(invalid());
    }
    let marker = (raw[0] ^ raw[1] ^ raw[2]) as usize;
    let prefix_len = marker.checked_sub(0x30).filter(|n| *n >= 1 && *n <= raw.len()).ok_or_else(invalid)?;
    let out_len = (raw.len() + 0x2f).checked_sub(marker).filter(|n| *n >= 2 && 1 + n <= raw.len()).ok_or_else(invalid)?;
    let mut buf = raw[1..1 + out_len].to_vec();
    // 尾部窗口前两个字节与窗口逐字节异或得到方案标记
    let tail = raw.len() - prefix_len;
    if tail < 2 {
        return Err(invalid());
    }
    let (b16, b14) = (raw[tail - 2], raw[tail - 1]);
    let tag: Vec<u8> = raw[tail..].iter().map(|b| b14 ^ b16 ^ b).collect();
    let v2 = tag.starts_with(b"app_v2") || tag.starts_with(b"web_v2");
    scramble(&mut buf, v2);
    let hex_digit = |c: u8| (c as char).to_digit(16);
    let version_len = hex_digit(buf[0]).map(|v| v as usize).filter(|v| *v >= 1 && *v < out_len).ok_or_else(invalid)?;
    let key_len = out_len - version_len;
    let key = std::str::from_utf8(&buf[1..key_len]).map_err(|_| invalid())?;
    if key.is_empty() || key.len() % 2 != 0 || !key.bytes().all(|c| hex_digit(c).is_some()) {
        return Err(invalid());
    }
    Ok((key.to_lowercase(), String::from_utf8_lossy(&buf[key_len..]).into_owned()))
}

/// 播放器的字节置换。v2 是 app_v2/web_v2 方案：先两两交换，再减去上一个滚动常量
fn scramble(buf: &mut [u8], v2: bool) {
    if v2 {
        let last = buf.len() - 1;
        let mut i = 0;
        while i + 1 < buf.len() {
            buf.swap(i, i + 1);
            if i + 2 == last {
                break;
            }
            i += 2;
        }
    }
    let (mut prev, mut cur) = (0x55u8, 0xfau8);
    for i in 0..buf.len() {
        let b = buf[i];
        let term = 0u8.wrapping_sub(0x15 + (i as u32).count_ones() as u8);
        if i % 2 == 0 {
            buf[i] = if v2 { (cur ^ b).wrapping_sub(prev).wrapping_add(term) } else { term.wrapping_add(cur ^ b) };
            cur = b;
        } else {
            buf[i] = if v2 { (prev ^ b).wrapping_sub(prev).wrapping_add(term) } else { term.wrapping_add(prev ^ b) };
            prev = b;
        }
    }
}

// ------------------------------------------------------------------ 弹幕
/// 普通接口的设备参数，顺序参与签名；ts、_rticket 由签名追加
fn device_pairs(d: &Device) -> Vec<(String, String)> {
    [
        ("iid", d.install_id.as_str()),
        ("device_id", &d.device_id),
        ("ac", "wifi"),
        ("channel", CHANNEL),
        ("aid", AID),
        ("app_name", "novelread"),
        ("cdid", &d.cdid),
        ("version_code", &REGISTER_VERSION_CODE.to_string()),
        ("version_name", REGISTER_VERSION_NAME),
        ("device_platform", "android"),
        ("os", "android"),
        ("ssmix", "a"),
        ("device_type", MODEL),
        ("device_brand", BRAND),
        ("language", "zh"),
        ("os_api", &OS_API.to_string()),
        ("os_version", OS_VERSION),
        ("manifest_version_code", &REGISTER_VERSION_CODE.to_string()),
        ("resolution", RESOLUTION),
        ("dpi", DPI),
        ("update_version_code", &REGISTER_VERSION_CODE.to_string()),
        ("host_abi", "arm64-v8a"),
        ("dragon_device_type", "phone"),
        ("pv_player", &REGISTER_VERSION_CODE.to_string()),
        ("compliance_status", "0"),
        ("need_personal_recommend", "1"),
        ("player_so_load", "1"),
        ("is_android_pad_screen", "0"),
        ("openudid", &d.openudid),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// 用匿名设备发一个普通接口请求（body 为 None 是 GET），extra 追加在设备参数后面，返回解析后的响应
async fn api_json(d: &Device, path: &str, extra: &[(&str, String)], body: Option<&Value>) -> R<Value> {
    let body = body.map(|b| b.to_string().into_bytes());
    let now = now_ms();
    let mut pairs = device_pairs(d);
    pairs.extend(extra.iter().map(|(k, v)| (k.to_string(), v.clone())));
    let (query, signed) = crate::hgsign::sign_request(&pairs, now, body.as_deref())?;
    let url = format!("{API_HOST}{path}?{query}");
    let mut req = Req::get(&url)
        .headers(signed)
        .header("User-Agent", user_agent(REGISTER_VERSION_CODE))
        .header("x-ss-dp", AID)
        .header("lc", "101")
        .header("x-reading-request", format!("{now}-{}", rand::random::<u32>() & 0x7fff_ffff));
    if !d.ttreq.is_empty() {
        req = req.header("Cookie", guest_cookie(d));
    }
    if let Some(b) = body {
        req = req.post(b);
    }
    let res = req.timeout(TIMEOUT).send().await?;
    if res.status != 200 {
        return Err(format!("红果接口返回 HTTP {}", res.status));
    }
    serde_json::from_slice(&res.body).map_err(|e| format!("红果接口响应不是 JSON：{e}"))
}

/// 一段弹幕。服务端按播放时间分段：从 start_ms 所在的那段读起，cursor 是上一段返回的服务端游标（首段为空）。
/// duration_ms 要给真实时长，否则会一直翻空段。服务端只下发精选的一部分（一集几十到几百条）。
/// 部分匿名设备拿不到列表（统计有条数、列表为空），这时换新设备重读
pub async fn danmaku(series_id: &str, video_id: &str, start_ms: u64, duration_ms: u64, cursor: &str) -> R<Value> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(series_id) || !digits(video_id) {
        return Err("剧集或分集 id 无效".into());
    }
    let body = json!({
        "aid": 8662, "comment_source": 601, "server_channel": 1000, "comment_type": 20,
        "compliance_status": 0, "count": 90, "cursor": cursor, "group_id": video_id, "group_type": 30, "sort": 1,
        "business_param": {
            "book_id": series_id, "start_offset_time": start_ms,
            "playlet_item_duration": if duration_ms > 0 { duration_ms } else { 60 * 60 * 1000 },
            "need_danmaku_guide_type": [1, 3, 4, 2],
        },
    });
    let path = PATH_DANMAKU.replace("{}", video_id);
    let mut page = Value::Null;
    for round in 0..=DEVICE_RESETS {
        let d = device(round > 0).await?;
        page = parse_danmaku(&api_json(&d, &path, &[], Some(&body)).await?, start_ms, duration_ms)?;
        if !page["denied"].as_bool().unwrap_or(false) {
            break;
        }
        crate::applog!("红果弹幕对当前匿名设备只给统计不给列表，换新设备重试");
    }
    if let Some(m) = page.as_object_mut() {
        m.remove("denied");
    }
    Ok(page)
}

fn parse_danmaku(payload: &Value, start_ms: u64, duration_ms: u64) -> R<Value> {
    let code = str_of(&payload["code"]);
    if !code.is_empty() && code != "0" {
        return Err(format!("红果弹幕接口错误（{code}）：{}", str_of(&payload["message"])));
    }
    let data = &payload["data"];
    let mut items: Vec<Value> = data["data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let c = &row["comment"];
            let offset = c["expand"]["offset_time"].as_i64().or_else(|| str_of(&c["expand"]["offset_time"]).parse().ok())?;
            let text = str_of(&c["common"]["content"]["text"]).trim().to_string();
            (offset >= 0 && !text.is_empty()).then(|| {
                json!({
                    "id": str_of(&c["comment_id"]),
                    "text": text,
                    "offsetMs": offset,
                    "likes": c["stat"]["digg_count"].as_i64().unwrap_or(0),
                    "plusOnes": c["stat"]["add_one_count"].as_i64().unwrap_or(0),
                })
            })
        })
        .collect();
    items.sort_by_key(|d| d["offsetMs"].as_i64());
    let cursor = str_of(&data["common_list_info"]["cursor"]);
    // 游标本身是一段 JSON，描述了这一段的范围和总数
    let window: Value = serde_json::from_str(&cursor).unwrap_or(Value::Null);
    let next = data["extra"]["next_query_danmaku_list_time"].as_u64().unwrap_or(0);
    // 下一段不往前走或越过片尾就停，免得一直翻
    let has_more = truthy(&data["common_list_info"]["has_more"]) && next > start_ms && (duration_ms == 0 || next < duration_ms);
    // danmaku_window_count 按 30 秒一窗给条数；本段范围内有条数却一条没给，说明这台设备被拒
    let (from, to) = (window["start_offset_time"].as_u64().unwrap_or(start_ms), window["end_offset_time"].as_u64().unwrap_or(0));
    let expected: u64 = window["danmaku_window_count"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| k.parse::<u64>().is_ok_and(|t| t >= from && t < to))
        .filter_map(|(_, n)| n.as_u64())
        .sum();
    let denied = items.is_empty() && expected > 0;
    Ok(json!({
        "items": items,
        "startMs": window["start_offset_time"].as_u64().unwrap_or(start_ms),
        "endMs": window["end_offset_time"].as_u64().unwrap_or(0),
        "total": window["danmaku_count"].as_u64().unwrap_or(0),
        "hasMore": has_more,
        "nextMs": next,
        "cursor": cursor,
        "denied": denied,
    }))
}

// ------------------------------------------------------------------ 榜单、搜索、详情
fn pairs_of<'a>(list: &[(&'a str, &str)]) -> Vec<(&'a str, String)> {
    list.iter().map(|(k, v)| (*k, v.to_string())).collect()
}

fn check_code(payload: &Value, what: &str) -> R<()> {
    let code = str_of(&payload["code"]);
    if !code.is_empty() && code != "0" {
        return Err(format!("红果{what}接口错误（{code}）：{}", str_of(&payload["message"])));
    }
    Ok(())
}

/// category_schema 是一段 JSON 字符串，取出分类名
fn categories(v: &Value) -> Vec<String> {
    let parsed: Value = serde_json::from_str(&str_of(&v["category_schema"])).unwrap_or(Value::Null);
    parsed.as_array().into_iter().flatten().map(|c| str_of(&c["name"])).filter(|n| !n.is_empty()).collect()
}

/// 榜单、搜索里的一部剧，两边字段相同
fn summary(v: &Value) -> Option<Value> {
    let id = str_of(&v["series_id"]);
    let title = str_of(&v["title"]).trim().to_string();
    let episodes = v["episode_cnt"].as_i64().unwrap_or(0);
    if id.is_empty() || title.is_empty() || episodes <= 0 {
        return None;
    }
    let list = v["sub_title_list"].as_array();
    let pick = |kind: i64| -> Vec<String> {
        list.into_iter().flatten().filter(|x| x["data_type"].as_i64() == Some(kind)).map(|x| str_of(&x["content"])).collect()
    };
    let rec = [str_of(&v["rec_text_item"]["RecommendText"]), str_of(&v["rec_text"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    Some(json!({
        "id": id,
        "title": title,
        "cover": str_of(&v["cover"]),
        "episodeCount": episodes,
        "vertical": v["vertical"].as_bool().unwrap_or(true),
        "score": str_of(&v["score"]),
        "subTitle": str_of(&v["sub_title"]),
        "categories": categories(v),
        "kind": pick(32).first().cloned().unwrap_or_default(),
        "actors": pick(23),
        "heat": rec,
        "intro": str_of(&v["video_desc"]),
        "copyright": str_of(&v["copyright"]),
        "firstVideoId": str_of(&v["vid"]),
    }))
}

/// 一个格子里的 video_data 可能是数组也可能是对象
fn cell_items(cells: &Value) -> Vec<Value> {
    cells
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| match &c["video_data"] {
            Value::Array(a) => a.first().and_then(summary),
            v @ Value::Object(_) => summary(v),
            _ => None,
        })
        .collect()
}

/// 短剧榜单。content 是大类（all、真人剧 human 等），board 是子榜（空取默认）；
/// 翻页带上一页给的 offset、session 和已展示的剧（服务端据此去重）
pub async fn rank(content: &str, board: &str, offset: u64, session: &str, seen: &[String]) -> R<Value> {
    let content = if content.is_empty() { "all" } else { content };
    let offset_s = offset.to_string();
    let change = if offset > 0 { "2" } else { "1" };
    let mut q = pairs_of(&[("cell_id", RANK_CELL), ("tab_type", "26"), ("selected_items", content)]);
    if !board.is_empty() {
        q.push(("sub_selected_items", board.to_string()));
    }
    q.extend(pairs_of(&[
        ("offset", &offset_s),
        ("limit", "0"),
        ("client_req_type", "2"),
        ("client_template", "2"),
        ("unlimited_selector_change_type", change),
    ]));
    if !seen.is_empty() {
        q.push(("filter_ids", seen.join(",")));
    }
    if !session.is_empty() {
        q.push(("session_id", session.to_string()));
    }
    let payload = api_json(&device(false).await?, PATH_RANK, &q, None).await?;
    check_code(&payload, "榜单")?;
    parse_rank(&payload)
}

fn parse_rank(payload: &Value) -> R<Value> {
    let data = &payload["data"];
    let view = &data["cell_view"];
    let contents: Vec<Value> = view["cell_selector"]["outer_row"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|it| {
            let boards: Vec<Value> = it["sub_cell_selector"]["outer_row"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|b| json!({"id": str_of(&b["selector_item_id"]), "name": str_of(&b["show_name"]), "selected": truthy(&b["is_selected"])}))
                .collect();
            json!({"id": str_of(&it["selector_item_id"]), "name": str_of(&it["show_name"]), "selected": truthy(&it["is_selected"]), "boards": boards})
        })
        .collect();
    let next = data["next_offset"].as_u64().or_else(|| view["next_offset"].as_u64()).unwrap_or(0);
    let session = [str_of(&data["session_id"]), str_of(&view["session_id"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    Ok(json!({
        "contents": contents,
        "items": cell_items(&view["cell_data"]),
        "hasMore": truthy(&data["has_more"]) || truthy(&view["has_more"]),
        "nextOffset": next,
        "session": session,
    }))
}

/// 搜短剧（综合分栏）
pub async fn search(query: &str, offset: u64) -> R<Value> {
    let query = query.trim();
    if query.is_empty() {
        return Err("请输入要搜的短剧".into());
    }
    let offset_s = offset.to_string();
    let q = pairs_of(&[
        ("query", query),
        ("tab_type", "11"),
        ("count", "20"),
        ("offset", &offset_s),
        ("use_correct", "true"),
        ("bookshelf_search_plan", "4"),
        ("search_source", "1"),
        ("tab_name", "feed"),
        ("bookstore_tab", "16"),
        ("user_is_login", "0"),
    ]);
    let payload = api_json(&device(false).await?, PATH_SEARCH, &q, None).await?;
    check_code(&payload, "搜索")?;
    parse_search(&payload)
}

fn parse_search(payload: &Value) -> R<Value> {
    let tab = payload["search_tabs"].as_array().and_then(|a| a.iter().find(|t| t["tab_type"].as_i64() == Some(11))).cloned().unwrap_or(Value::Null);
    Ok(json!({
        "items": cell_items(&tab["data"]),
        "hasMore": truthy(&tab["has_more"]),
        "nextOffset": tab["next_offset"].as_u64().unwrap_or(0),
    }))
}

/// 剧集详情与全部分集
pub async fn series(series_id: &str) -> R<Value> {
    if series_id.is_empty() || !series_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("剧集 id 无效".into());
    }
    let body = json!({
        "series_id": series_id,
        "biz_param": {
            "caller_scene": "single_col", "detail_page_version": 0, "from_video_id": "",
            "need_all_video_definition": false, "need_mp4_align": false, "source": 4, "video_id_type": 1,
        },
    });
    let payload = api_json(&device(false).await?, PATH_SERIES, &[], Some(&body)).await?;
    check_code(&payload, "剧集详情")?;
    parse_series(&payload)
}

fn parse_series(payload: &Value) -> R<Value> {
    let v = &payload["data"]["video_data"];
    let id = [str_of(&v["series_id_str"]), str_of(&v["series_id"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    let title = str_of(&v["series_title"]);
    if id.is_empty() || title.is_empty() {
        return Err("红果剧集详情缺少 id 或标题".into());
    }
    let mut episodes: Vec<Value> = v["video_list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| !str_of(&e["vid"]).is_empty())
        .map(|e| {
            let cover = [str_of(&e["episode_cover"]), str_of(&e["cover"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            json!({
                "videoId": str_of(&e["vid"]),
                "index": e["vid_index"].as_i64().unwrap_or(0),
                "duration": e["duration"].as_i64().unwrap_or(0),
                "vertical": e["vertical"].as_bool().unwrap_or(true),
                "cover": cover,
                "disabled": truthy(&e["disable_play"]),
            })
        })
        .collect();
    episodes.sort_by_key(|e| e["index"].as_i64());
    let subtitles: Vec<String> = v["series_sub_title_list"].as_array().into_iter().flatten().map(str_of).filter(|s| !s.is_empty()).collect();
    Ok(json!({
        "id": id,
        "title": title,
        "intro": str_of(&v["series_intro"]),
        "cover": str_of(&v["series_cover"]),
        "episodeCount": v["episode_cnt"].as_i64().unwrap_or(episodes.len() as i64),
        // 1 完结，其余按连载算
        "finished": v["series_status"].as_i64() == Some(1),
        "subTitles": subtitles,
        "categories": categories(v),
        "playCount": v["series_play_cnt"].as_i64().unwrap_or(0),
        "followCount": v["followed_cnt"].as_i64().unwrap_or(0),
        "color": str_of(&v["series_color_hex"]),
        "episodes": episodes,
    }))
}

// ------------------------------------------------------------------ 播放
// 分集流是 CENC 加密的 MP4，网页播放器放不了。前端拿 drama:// 地址给 <video>，
// 这里按 Range 回源取同一段字节、就地解密后返回，拖动进度也只取需要的那段。

pub const SCHEME: &str = "drama";
/// 一次 Range 响应最多给这么多字节，播放器会接着要下一段
const CHUNK: u64 = 2 << 20;
/// 地址没给过期时间时按这么久算（秒）
const DEFAULT_TTL: u64 = 20 * 60;
const CACHE_LIMIT: usize = 16;

/// 一集一档清晰度的播放源
struct Media {
    url: String,
    len: u64,
    plan: cenc::Plan,
    cipher: Option<aes::Aes128>,
    expires: u64,
}

/// 分集 id → (播放信息, 有效期截止秒)
static INFO: Mutex<Option<HashMap<String, (Value, u64)>>> = Mutex::const_new(None);
/// "分集 id/清晰度" → 播放源
static MEDIA: Mutex<Option<HashMap<String, Arc<Media>>>> = Mutex::const_new(None);

fn now_s() -> u64 {
    now_ms() / 1000
}

fn src(video_id: &str, definition: &str) -> String {
    // Windows、Android 的 WebView 把自定义协议映射成 http://<协议>.localhost
    if cfg!(any(windows, target_os = "android")) {
        format!("http://{SCHEME}.localhost/{video_id}/{definition}")
    } else {
        format!("{SCHEME}://localhost/{video_id}/{definition}")
    }
}

/// 播放信息，每档清晰度附上可直接交给 <video> 的 src
pub async fn play(video_id: &str) -> R<Value> {
    let mut info = play_info(video_id).await?;
    let expires = info["expiresAt"].as_u64().unwrap_or(now_s() + DEFAULT_TTL).saturating_sub(60);
    INFO.lock().await.get_or_insert_with(HashMap::new).insert(video_id.to_string(), (info.clone(), expires));
    for s in info["streams"].as_array_mut().into_iter().flatten() {
        s["src"] = json!(src(video_id, &str_of(&s["definition"])));
    }
    Ok(info)
}

async fn cached_info(video_id: &str) -> R<(Value, u64)> {
    if let Some(hit) = INFO.lock().await.as_ref().and_then(|m| m.get(video_id)).filter(|(_, exp)| *exp > now_s()) {
        return Ok(hit.clone());
    }
    play(video_id).await?;
    INFO.lock().await.as_ref().and_then(|m| m.get(video_id)).cloned().ok_or_else(|| "播放信息缓存失败".into())
}

async fn forget(video_id: &str) {
    if let Some(m) = INFO.lock().await.as_mut() {
        m.remove(video_id);
    }
    if let Some(m) = MEDIA.lock().await.as_mut() {
        m.retain(|k, _| !k.starts_with(&format!("{video_id}/")));
    }
}

async fn media(video_id: &str, definition: &str) -> R<Arc<Media>> {
    let id = format!("{video_id}/{definition}");
    if let Some(m) = MEDIA.lock().await.as_ref().and_then(|m| m.get(&id)).filter(|m| m.expires > now_s()) {
        return Ok(m.clone());
    }
    let (info, expires) = cached_info(video_id).await?;
    let stream = info["streams"]
        .as_array()
        .and_then(|a| a.iter().find(|s| str_of(&s["definition"]) == definition))
        .ok_or_else(|| format!("这一集没有 {definition} 清晰度"))?;
    let url = str_of(&stream["url"]);
    let key = str_of(&info["key"]);
    let cipher = if key.is_empty() { None } else { Some(cenc::cipher(&key)?) };
    let (len, plan) = load_plan(&url).await?;
    if plan.encrypted() && cipher.is_none() {
        return Err("视频是加密的，但播放信息里没有内容密钥".into());
    }
    let m = Arc::new(Media { url, len, plan, cipher, expires });
    let mut cache = MEDIA.lock().await;
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.len() >= CACHE_LIMIT {
        cache.clear();
    }
    cache.insert(id, m.clone());
    Ok(m)
}

/// 取 [start, end] 字节，返回数据和文件总长
async fn fetch_range(url: &str, start: u64, end: u64) -> R<(Vec<u8>, u64)> {
    let res = Req::get(url).header("Range", format!("bytes={start}-{end}")).timeout(30).send().await?;
    match res.status {
        206 => {
            let total = res
                .headers
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit('/').next()?.parse().ok())
                .ok_or("视频 CDN 的 Content-Range 无效")?;
            Ok((res.body, total))
        }
        // 不认 Range 时给的是整个文件
        200 => {
            let total = res.body.len() as u64;
            let end = end.min(total.saturating_sub(1));
            Ok((res.body.get(start as usize..=end as usize).unwrap_or_default().to_vec(), total))
        }
        s => Err(format!("视频 CDN 返回 HTTP {s}")),
    }
}

/// 顺着顶层盒子找到 moov 并解析加密信息；短剧的 moov 都在文件头，通常一次就取到
async fn load_plan(url: &str) -> R<(u64, cenc::Plan)> {
    const HEAD: u64 = 512 << 10;
    let (head, total) = fetch_range(url, 0, HEAD - 1).await?;
    let mut at = 0u64;
    while at + 8 <= total {
        let in_head = |to: u64| to <= head.len() as u64;
        let hdr = if in_head(at + 16) {
            head[at as usize..at as usize + 16].to_vec()
        } else {
            fetch_range(url, at, (at + 15).min(total - 1)).await?.0
        };
        let (kind, _, size) = cenc::header(&hdr, 0, total - at)?;
        if &kind == b"moov" {
            let moov = if in_head(at + size) {
                head[at as usize..(at + size) as usize].to_vec()
            } else {
                fetch_range(url, at, at + size - 1).await?.0
            };
            return Ok((total, cenc::Plan::parse(&moov, at)?));
        }
        at += size;
    }
    Err("视频文件里没有 moov".into())
}

/// 解析 Range 头，按 CHUNK 截断；None 表示区间不可满足
fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => (total.saturating_sub(n.parse().ok()?), total.checked_sub(1)?),
        (a, "") => (a.parse().ok()?, total.checked_sub(1)?),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(total.checked_sub(1)?)),
    };
    (start <= end).then(|| (start, end.min(start + CHUNK - 1)))
}

type HttpResponse = tauri::http::Response<Vec<u8>>;

/// drama:// 协议入口：路径是 /<分集 id>/<清晰度>
pub async fn serve(req: tauri::http::Request<Vec<u8>>) -> HttpResponse {
    respond(&req).await.unwrap_or_else(|e| {
        crate::applog!("短剧播放源出错 {}：{e}", req.uri().path());
        tauri::http::Response::builder()
            .status(502)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(e.into_bytes())
            .unwrap()
    })
}

async fn respond(req: &tauri::http::Request<Vec<u8>>) -> R<HttpResponse> {
    let (video_id, definition) = req.uri().path().trim_matches('/').split_once('/').ok_or("播放地址无效")?;
    let range = req.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
    let head_only = req.method() == tauri::http::Method::HEAD;
    for retry in [false, true] {
        let m = media(video_id, definition).await?;
        let (start, end) = match &range {
            Some(h) => match parse_range(h, m.len) {
                Some(r) => r,
                None => {
                    return Ok(tauri::http::Response::builder()
                        .status(416)
                        .header("Content-Range", format!("bytes */{}", m.len))
                        .body(vec![])
                        .unwrap())
                }
            },
            None => (0, m.len.saturating_sub(1)),
        };
        let builder = tauri::http::Response::builder()
            .header("Content-Type", "video/mp4")
            .header("Accept-Ranges", "bytes")
            // 页面与 drama:// 不同源；带上它，<video crossorigin> 画到 canvas 后才能读像素（氛围光取亮度）
            .header("Access-Control-Allow-Origin", "*")
            .header("Content-Length", (end + 1 - start).to_string());
        let builder = if range.is_some() {
            builder.status(206).header("Content-Range", format!("bytes {start}-{end}/{}", m.len))
        } else {
            builder.status(200)
        };
        if head_only {
            return Ok(builder.body(vec![]).unwrap());
        }
        match fetch_range(&m.url, start, end).await {
            Ok((mut buf, _)) => {
                if let Some(c) = &m.cipher {
                    m.plan.apply(c, start, &mut buf);
                }
                return Ok(builder.body(buf).unwrap());
            }
            // 地址过期或节点失效：丢掉缓存，重新取一次播放信息再试
            Err(e) if !retry => crate::applog!("短剧回源失败，换新地址重试：{e}"),
            Err(e) => return Err(e),
        }
        forget(video_id).await;
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drama(id: &str, title: &str, episodes: i64) -> Value {
        json!({
            "series_id": id, "title": title, "episode_cnt": episodes, "vertical": false, "cover": "c", "vid": "9",
            "score": "8.4", "copyright": "某影视", "video_desc": "简介",
            "category_schema": r#"[{"category_id":1,"name":"爱情"},{"category_id":2,"name":"现代"}]"#,
            "sub_title_list": [{"content": "真人剧", "data_type": 32}, {"content": "爱情", "data_type": 3}, {"content": "甲", "data_type": 23}, {"content": "乙", "data_type": 23}],
            "rec_text_item": {"RecommendText": "993万推荐"},
        })
    }

    #[test]
    fn 解析榜单() {
        let payload = json!({"code": 0, "data": {"has_more": true, "next_offset": 10, "session_id": "s1", "cell_view": {
            "cell_selector": {"outer_row": {"items": [
                {"selector_item_id": "all", "show_name": "全部", "is_selected": true, "sub_cell_selector": {"outer_row": {"items": [
                    {"selector_item_id": "ranklist_hot_sc", "show_name": "推荐榜", "is_selected": true}]}}},
                {"selector_item_id": "human", "show_name": "真人剧", "is_selected": false},
            ]}},
            "cell_data": [{"video_data": [drama("1", "心野", 73)]}, {"video_data": [drama("2", "", 5)]}, {"video_data": []}],
        }}});
        let v = parse_rank(&payload).unwrap();
        assert_eq!(v["contents"][0]["boards"][0]["id"], "ranklist_hot_sc");
        assert_eq!(v["contents"][1]["selected"], false);
        assert_eq!(v["items"].as_array().unwrap().len(), 1, "没有标题的剧要跳过");
        let it = &v["items"][0];
        assert_eq!((it["title"].as_str(), it["kind"].as_str(), it["heat"].as_str()), (Some("心野"), Some("真人剧"), Some("993万推荐")));
        assert_eq!(it["actors"], json!(["甲", "乙"]));
        assert_eq!(it["categories"], json!(["爱情", "现代"]));
        assert_eq!(it["vertical"], false);
        assert_eq!((v["hasMore"].as_bool(), v["nextOffset"].as_u64(), v["session"].as_str()), (Some(true), Some(10), Some("s1")));
    }

    #[test]
    fn 解析搜索只取综合分栏() {
        let payload = json!({"code": 0, "search_tabs": [
            {"tab_type": 29, "data": [{"video_data": [drama("8", "别的分栏", 3)]}]},
            {"tab_type": 11, "has_more": true, "next_offset": 6, "data": [
                {"show_type": 369, "video_data": [drama("1", "新婚腻爱", 97)]},
                {"show_type": 532, "video_data": {"series_id": "2", "title": "推广语"}},
                {"show_type": 369, "video_data": drama("3", "对象形态", 20)},
            ]},
        ]});
        let v = parse_search(&payload).unwrap();
        let titles: Vec<_> = v["items"].as_array().unwrap().iter().map(|i| i["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["新婚腻爱", "对象形态"]);
        assert_eq!((v["hasMore"].as_bool(), v["nextOffset"].as_u64()), (Some(true), Some(6)));
    }

    #[test]
    fn 解析剧集详情() {
        let payload = json!({"code": 0, "data": {"video_data": {
            "series_id_str": "7616287945137327166", "series_title": "别惹她", "series_intro": "简介", "series_cover": "c",
            "episode_cnt": 3, "series_status": 1, "series_sub_title_list": ["全3集", ""], "series_color_hex": "#301818",
            "category_schema": r#"[{"name":"爱情"}]"#,
            "video_list": [
                {"vid": "b", "vid_index": 2, "duration": 90, "vertical": true, "cover": "c2"},
                {"vid": "a", "vid_index": 1, "duration": 166, "vertical": true, "episode_cover": "e1", "cover": "c1"},
                {"vid": "", "vid_index": 3},
            ],
        }}});
        let v = parse_series(&payload).unwrap();
        let eps = v["episodes"].as_array().unwrap();
        assert_eq!(eps.iter().map(|e| e["videoId"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(eps[0]["cover"], "e1");
        assert_eq!((v["finished"].as_bool(), v["subTitles"].clone()), (Some(true), json!(["全3集"])));
        assert!(parse_series(&json!({"code": 0, "data": {"video_data": {}}})).is_err());
    }

    #[test]
    fn 解析弹幕段() {
        let cursor = r#"{"start_offset_time":30000,"end_offset_time":60000,"danmaku_count":8093}"#;
        let payload = json!({"code": 0, "data": {
            "data_list": [
                {"comment": {"comment_id": "2", "common": {"content": {"text": " 后来的 "}}, "expand": {"offset_time": 45000}, "stat": {"digg_count": 3, "add_one_count": 1}}},
                {"comment": {"comment_id": "1", "common": {"content": {"text": "先来的"}}, "expand": {"offset_time": "31000"}, "stat": {}}},
                {"comment": {"comment_id": "3", "common": {"content": {"text": ""}}, "expand": {"offset_time": 40000}}},
                {"comment": {"comment_id": "4", "common": {"content": {"text": "没时间"}}, "expand": {}}},
            ],
            "common_list_info": {"cursor": cursor, "has_more": true},
            "extra": {"next_query_danmaku_list_time": 60000},
        }});
        let v = parse_danmaku(&payload, 30000, 166_000).unwrap();
        let texts: Vec<_> = v["items"].as_array().unwrap().iter().map(|d| d["text"].as_str().unwrap()).collect();
        assert_eq!(texts, ["先来的", "后来的"]);
        assert_eq!(v["items"][1]["likes"], 3);
        assert_eq!((v["startMs"].as_u64(), v["endMs"].as_u64(), v["total"].as_u64()), (Some(30000), Some(60000), Some(8093)));
        assert_eq!((v["hasMore"].as_bool(), v["nextMs"].as_u64()), (Some(true), Some(60000)));
        // 下一段越过片尾就不再翻
        assert_eq!(parse_danmaku(&payload, 30000, 50_000).unwrap()["hasMore"], false);
        assert_eq!(v["denied"], false);
        assert!(parse_danmaku(&json!({"code": 4, "message": "x"}), 0, 0).is_err());
        // 统计说本段有弹幕、列表却是空的：设备被拒
        let window = r#"{"start_offset_time":0,"end_offset_time":64000,"danmaku_window_count":{"0":30,"30000":27,"90000":5}}"#;
        let empty = json!({"code": 0, "data": {"data_list": [], "common_list_info": {"cursor": window, "has_more": true}}});
        assert_eq!(parse_danmaku(&empty, 0, 166_000).unwrap()["denied"], true);
        let quiet = r#"{"start_offset_time":64001,"end_offset_time":90000,"danmaku_window_count":{"0":30,"90000":5}}"#;
        let empty = json!({"code": 0, "data": {"data_list": [], "common_list_info": {"cursor": quiet}}});
        assert_eq!(parse_danmaku(&empty, 64001, 166_000).unwrap()["denied"], false);
    }

    #[test]
    fn 解析_range_并按块截断() {
        assert_eq!(parse_range("bytes=0-1", 100), Some((0, 1)));
        assert_eq!(parse_range("bytes=10-", 100), Some((10, 99)));
        assert_eq!(parse_range("bytes=-30", 100), Some((70, 99)));
        assert_eq!(parse_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=5-9, 20-30", 100), Some((5, 9)));
        assert_eq!(parse_range("bytes=0-", 10 * CHUNK), Some((0, CHUNK - 1)));
        assert_eq!(parse_range("bytes=100-", 100), None);
        assert_eq!(parse_range("bytes=9-3", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
        assert_eq!(parse_range("bytes=0-", 0), None);
    }

    /// 线上实测向量：剧集 7690184933037329432 第 7690261304497458201 集（取自 openhongguo）
    #[test]
    fn 内容密钥与线上分集一致() {
        let (key, version) = content_key("nLwSxG6JI85zhT//c7AK4HauO+lzrg7TdZwO0XWrP+J0pDypqQ==").unwrap();
        assert_eq!(key, "1be760855c48a8c86000eeb8c5bb1010");
        assert_eq!(version, "1");
    }

    #[test]
    fn 内容密钥拒绝无效材料() {
        for bad in ["", "not base64 !!", "AAAA", "MTIzNDU2Nzg5MDEyMzQ1Ng=="] {
            assert!(content_key(bad).is_err(), "{bad} 不该被接受");
        }
    }

    #[test]
    fn 地址解密三种形态() {
        assert_eq!(playback_url(" https://a.test/v.mp4 ", "").as_deref(), Some("https://a.test/v.mp4"));
        let b64 = crate::crypto::base64_encode(b"https://a.test/b.mp4");
        assert_eq!(playback_url(&b64, "").as_deref(), Some("https://a.test/b.mp4"));

        // 按播放器的规则自己加密一份 spade 密文再解回来
        let seed = b"fixture-seed";
        let key = sha512(&[&sha512(seed)[..], &[
            0x4d, 0xd4, 0xc2, 0xe6, 0xb8, 0x31, 0x62, 0x09, 0x0e, 0x52, 0xb3, 0xc7, 0xa6, 0x73, 0x3b, 0xa4,
            0x1c, 0xb2, 0x46, 0x2b, 0x82, 0x9a, 0xb5, 0x8a, 0x19, 0x6b, 0x39, 0xdb, 0x57, 0x17, 0x75, 0x24,
            0xf4, 0x9b, 0xaf, 0x7f, 0x08, 0xe8, 0xd6, 0x8d, 0x26, 0xa7, 0x2e, 0x37, 0xc1, 0xa9, 0x5a, 0x2f,
            0x1f, 0x05, 0xa5, 0x18, 0x92, 0xae, 0xf2, 0x94, 0x97, 0x32, 0xb6, 0x2a, 0x38, 0xaa, 0xdd, 0x58,
        ][..]].concat());
        let mut raw = vec![0xa8, 0x00, 0x01, 0x00];
        raw.extend(crate::crypto::aes_cbc_encrypt(&key[..16], &key[16..32], b"https://a.test/c.mp4").unwrap());
        let seed_b64 = crate::crypto::base64_encode(seed);
        assert_eq!(playback_url(&crate::crypto::base64_encode(&raw), &seed_b64).as_deref(), Some("https://a.test/c.mp4"));
        assert_eq!(playback_url(&crate::crypto::base64_encode(&raw), ""), None, "缺 key_seed 时解不出");
    }

    #[test]
    fn 解析分组响应与字符串模型() {
        let model = json!({
            "video_duration": 41.6, "url_expire": 1800000000, "key_seed": "",
            "video_list": [
                { "main_url": "https://a.test/540.mp4", "backup_url": "https://b.test/540.mp4",
                  "video_meta": { "definition": "540p", "codec_type": "h264", "vwidth": 540, "vheight": 960, "bitrate": 800 },
                  "encrypt_info": { "spade_a": "nLwSxG6JI85zhT//c7AK4HauO+lzrg7TdZwO0XWrP+J0pDypqQ==" } },
                { "main_url": "https://a.test/1080.mp4",
                  "video_meta": { "definition": "1080p", "codec_type": "bytevc1", "vwidth": 1080, "vheight": 1920, "bitrate": 2400 } },
            ],
        });
        let payload = json!({ "code": 0, "data": { "1004": { "42": { "video_model": model.to_string() } } } });
        let out = parse_playback(&payload, "42").unwrap();
        assert_eq!(out["streams"][0]["definition"], "1080p", "高清在前");
        assert_eq!(out["streams"][1]["backupUrl"], "https://b.test/540.mp4");
        assert_eq!(out["key"], "1be760855c48a8c86000eeb8c5bb1010");
        assert_eq!(out["duration"], 42);
        assert_eq!(out["expiresAt"], 1800000000);
    }

    #[test]
    fn 解析对象模型与清晰度为键的列表() {
        let payload = json!({ "code": "0", "data": { "video_model": {
            "video_list": { "540p": { "main_url": "https://a.test/540.mp4", "video_meta": { "definition": "540p", "vheight": 960 } } }
        } } });
        let out = parse_playback(&payload, "42").unwrap();
        assert_eq!(out["streams"].as_array().unwrap().len(), 1);
        assert!(out["key"].is_null(), "未加密时没有密钥");
    }

    #[test]
    fn 业务错误与空列表报错() {
        let e = parse_playback(&json!({ "code": 10001, "message": "denied", "data": {} }), "42").unwrap_err();
        assert!(e.contains("10001"), "{e}");
        let empty = json!({ "code": 0, "data": { "video_model": "{\"status\":10,\"video_list\":[]}" } });
        assert!(parse_playback(&empty, "42").is_err());
    }
}
