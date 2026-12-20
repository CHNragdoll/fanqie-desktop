//! 番茄 APP 接口（reading.snssdk.com）客户端：设备注册 → 密钥交换 → 签名请求 → 解密正文，
//! 以及段评、搜索、听书。移植自 Jees996/fanqie-novel-downloader 的 appapi.py。

use std::collections::HashMap;
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

use rand::Rng;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::sync::Mutex;

use crate::crypto::{
    aes_cbc_decrypt, aes_cbc_encrypt, base64_decode, base64_encode, sign_request, tt_encrypt, SHARED_KEY,
};
use crate::util::{self, form_encode, num, num_json, str_of, truthy, Req, R};

const AID: &str = "1967";
const APP_BASE: &str = "https://reading.snssdk.com/reading";
// 段评接口在这个域名上明显更快（约 0.5s，reading.snssdk.com 要 3s+）
const COMMENT_HOST: &str = "https://api5-normal-sinfonlinec.fqnovel.com";
const COMMENT_BASE: &str = "https://api5-normal-sinfonlinec.fqnovel.com/novel/commentapi";
const APP_UA: &str = "com.dragon.read";

// 2026-12 起正文接口只认新版签名（appsign），设备也要按新版画像注册，旧画像注册的设备拿到的是空包。
// 以下画像与 Daniel4871695/- 的 fanqie_all.py 一致，签名里也带着版本号，改动要一起改
const REGISTER_URL: &str = "https://log5-applog-lq.fqnovel.com/service/2/device_register/";
const CONTENT_HOST: &str = "https://api5-normal-sinfonlinea.fqnovel.com";
const V2_VERSION_NAME: &str = "6.1.7.32";
const V2_VERSION_CODE: &str = "61732";
const V2_CHANNEL: &str = "xiaomi_1967_64";
const V2_BRAND: &str = "Xiaomi";
const V2_MODEL: &str = "23127PN0CC";
const V2_OS_VERSION: &str = "14";
const V2_OS_API: u32 = 34;
const V2_UA: &str = "com.dragon.read/61732 (Linux; U; Android 14; zh_CN; 23127PN0CC; Build/UKQ1.230804.001; \
                     Cronet/TTNetVersion:8d40f833 2026-03-03 QuicVersion:21ac1950 2025-11-18)";

const TIMEOUT: u64 = 30;
/// 正文请求间隔：单章接口实测 1 秒一章连续取没有被限流
const INTERVAL: Duration = Duration::from_secs(1);
const BATCH_SIZE: usize = 30;
const MAX_DEVICES: u32 = 3;
const EMPTY_AUDIO: &str = "听书接口返回空响应";

// ------------------------------------------------------------------ 设备
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Device {
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub install_id: String,
    #[serde(default)]
    pub device_type: String,
    #[serde(default)]
    pub device_brand: String,
    /// 注册时上报的身份标识，新版签名的请求参数里要原样带上
    #[serde(default)]
    pub cdid: String,
    #[serde(default)]
    pub openudid: String,
}

#[derive(Serialize, Deserialize, Default)]
struct DeviceCache {
    #[serde(default)]
    device: Device,
    #[serde(default)]
    key: String,
    #[serde(default)]
    key_version: Value,
    #[serde(default)]
    updated_at: u64,
}

#[derive(Default)]
struct State {
    device: Option<Device>,
    key: Option<Vec<u8>>,
    key_version: Value,
    /// 上次取到正文以来连续注册了几台设备；匿名设备连续取一阵就会被作废，
    /// 所以只限制连续失败，取到正文就清零，否则长时间阅读会把整个进程锁死
    devices_made: u32,
}

impl State {
    /// 设备作废后要不要注册新设备：别的任务已经换过就直接复用
    fn need_new_device(&self, failed_device_id: &str) -> R<bool> {
        if self.device.as_ref().is_some_and(|d| d.device_id != failed_device_id) {
            return Ok(false);
        }
        if self.devices_made >= MAX_DEVICES {
            return Err("APP 接口持续返回空响应，设备注册次数已达上限".into());
        }
        Ok(true)
    }

    fn content_ok(&mut self) {
        self.devices_made = 0;
    }
}

#[derive(Clone)]
struct Ready {
    device: Device,
    key: Vec<u8>,
}

pub struct AppApi {
    state: Mutex<State>,
    last_request: StdMutex<Option<Instant>>,
    /// 听书专用的匿名设备，只放内存：匿名设备注册几分钟后播放地址接口就永久返回空包，
    /// 和正文设备分开，过期时换新的不影响正文密钥
    audio_device: Mutex<Option<Device>>,
}

fn cache_path() -> std::path::PathBuf {
    util::data_dir().join("device.json")
}

fn rand_hex(k: usize) -> String {
    let mut rng = rand::thread_rng();
    (0..k).map(|_| char::from(b"0123456789abcdef"[rng.gen_range(0..16)])).collect()
}

fn uuid() -> String {
    let mut b: [u8; 16] = rand::thread_rng().gen();
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    let h = hex::encode(b);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// 新版设备注册包体；req_id 同时要放进注册网址
fn build_register_body(cdid: &str, openudid: &str, req_id: &str) -> Value {
    let gen_time = now_ms();
    let oaid = uuid();
    json!({
        "magic_tag": "ss_app_log",
        "header": {
            "display_name": "番茄免费小说", "update_version_code": 61732, "manifest_version_code": 61732,
            "app_version_minor": V2_VERSION_NAME, "aid": 1967, "channel": V2_CHANNEL,
            "package": "com.dragon.read", "app_version": V2_VERSION_NAME, "version_code": 61732,
            "os": "Android", "os_version": V2_OS_VERSION, "os_api": V2_OS_API,
            "device_model": V2_MODEL, "device_brand": V2_BRAND, "device_manufacturer": V2_BRAND,
            "cpu_abi": "arm64-v8a", "language": "zh", "timezone": 8, "access": "wifi", "region": "CN",
            "tz_name": "Asia/Shanghai", "tz_offset": 28800,
            "cdid": cdid, "openudid": openudid, "clientudid": uuid(),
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

/// 新版签名请求的公共参数，顺序参与签名
fn content_pairs(device: &Device, extra: &[(&str, String)]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = [
        ("iid", device.install_id.as_str()),
        ("device_id", &device.device_id),
        ("ac", "wifi"),
        ("channel", V2_CHANNEL),
        ("aid", AID),
        ("app_name", "novelapp"),
        ("cdid", &device.cdid),
        ("version_code", V2_VERSION_CODE),
        ("version_name", V2_VERSION_NAME),
        ("device_platform", "android"),
        ("os", "android"),
        ("ssmix", "a"),
        ("device_type", V2_MODEL),
        ("device_brand", V2_BRAND),
        ("language", "zh"),
        ("os_api", "34"),
        ("os_version", V2_OS_VERSION),
        ("manifest_version_code", V2_VERSION_CODE),
        ("resolution", "1200*2670"),
        ("dpi", "460"),
        ("update_version_code", V2_VERSION_CODE),
        ("host_abi", "arm64-v8a"),
        ("dragon_device_type", "phone"),
        ("pv_player", V2_VERSION_CODE),
        ("compliance_status", "0"),
        ("need_personal_recommend", "1"),
        ("player_so_load", "1"),
        ("is_android_pad_screen", "0"),
        ("openudid", &device.openudid),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    pairs.extend(extra.iter().map(|(k, v)| (k.to_string(), v.clone())));
    pairs
}

/// 公共查询参数；extra 里与默认同名的键原位覆盖（与原 JS 对象展开顺序一致）
fn build_query(device: &Device, extra: &[(&str, String)]) -> String {
    let mut params: Vec<(String, String)> = vec![
        ("iid".into(), device.install_id.clone()),
        ("device_id".into(), device.device_id.clone()),
        ("ac".into(), "wifi".into()),
        ("channel".into(), "43536163a".into()),
        ("aid".into(), AID.into()),
        ("app_name".into(), "novelapp".into()),
        ("version_code".into(), "70132".into()),
        ("version_name".into(), "7.0.1.32".into()),
        ("device_platform".into(), "android".into()),
        ("os".into(), "android".into()),
        ("ssmix".into(), "a".into()),
        ("os_version".into(), "10".into()),
        (
            "device_type".into(),
            if device.device_type.is_empty() { "P30".into() } else { device.device_type.clone() },
        ),
        (
            "device_brand".into(),
            if device.device_brand.is_empty() { "realme".into() } else { device.device_brand.clone() },
        ),
        ("update_version_code".into(), "70132".into()),
        ("manifest_version_code".into(), "70132".into()),
        ("pv_player".into(), "70132".into()),
    ];
    for (k, v) in extra {
        match params.iter_mut().find(|(pk, _)| pk == k) {
            Some(slot) => slot.1 = v.clone(),
            None => params.push((k.to_string(), v.clone())),
        }
    }
    form_encode(&params)
}

// ------------------------------------------------------------------ 正文解析
pub struct Chapter {
    pub paragraphs: Vec<String>,
    pub para_idx: Vec<i64>,
}

fn clean_fragment(fragment: &str) -> String {
    static TAG: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static WS: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let tag = TAG.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let ws = WS.get_or_init(|| Regex::new(r"[ \t\r\x0c\x0b\u{a0}]+").unwrap());
    let text = tag.replace_all(fragment, "").into_owned();
    let text = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ");
    let text = text.replace(['\u{200b}', '\u{feff}'], "").replace('\u{3000}', " ");
    ws.replace_all(&text, " ").trim().to_string()
}

pub fn parse_chapter_xhtml(xhtml: &str) -> Chapter {
    static STYLE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static H1: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static P: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static IDX: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static BLK: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let style = STYLE.get_or_init(|| Regex::new(r"(?is)<style[^>]*>.*?</style>").unwrap());
    let h1 = H1.get_or_init(|| Regex::new(r"(?is)<h1[^>]*>(.*?)</h1>").unwrap());
    let p = P.get_or_init(|| Regex::new(r"(?is)<p(\s[^>]*)?>(.*?)</p>").unwrap());
    let idx_re = IDX.get_or_init(|| Regex::new(r#"\sidx="(\d+)""#).unwrap());
    let blk = BLK.get_or_init(|| Regex::new(r"(?is)<blk(?:\s[^>]*)?>(.*?)</blk>").unwrap());

    let mut out = Chapter { paragraphs: vec![], para_idx: vec![] };
    if xhtml.is_empty() {
        return out;
    }
    let xhtml = style.replace_all(xhtml, "").into_owned();
    let title = h1.captures(&xhtml).map(|m| clean_fragment(&m[1])).unwrap_or_default();

    // para_idx 是段落在原文里的 idx 属性，段评按它定位；没有时记 -1
    for m in p.captures_iter(&xhtml) {
        let text = clean_fragment(&m[2]);
        if text.is_empty() {
            continue;
        }
        let idx = m
            .get(1)
            .and_then(|a| idx_re.captures(a.as_str()))
            .and_then(|c| c[1].parse::<i64>().ok())
            .unwrap_or(-1);
        out.paragraphs.push(text);
        out.para_idx.push(idx);
    }
    if out.paragraphs.is_empty() {
        for m in blk.captures_iter(&xhtml) {
            let text = clean_fragment(&m[1]);
            if !text.is_empty() && text != title {
                out.paragraphs.push(text);
                out.para_idx.push(-1);
            }
        }
    }
    out
}

// ------------------------------------------------------------------ 段评
fn https_(u: &Value) -> String {
    let s = str_of(u);
    match s.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => s,
    }
}

// 评论服务的异常响应可能使用 Code / Message 或只带 BaseResp。
fn comment_data(mut payload: Value) -> R<Value> {
    let code = [&payload["code"], &payload["Code"], &payload["BaseResp"]["StatusCode"]]
        .into_iter()
        .find(|v| !v.is_null())
        .and_then(|v| str_of(v).parse::<i64>().ok())
        .ok_or("评论接口响应缺少有效状态码")?;
    if code == 103006 {
        return Err("番茄登录已失效，请重新登录".into());
    }
    if code != 0 {
        let message = str_of(util::or(&[&payload["message"], &payload["Message"], &payload["BaseResp"]["StatusMessage"]]));
        return Err(if message.is_empty() { format!("评论接口错误 {code}") } else { format!("{message}（{code}）") });
    }
    Ok(payload["data"].take())
}

// 配图：web_uri 是 300 宽的缩略图，web_url 是原图；动图（image_type 2）只有一个 dynamic_url
fn comment_images(content: &Value) -> Value {
    let list = content["image_data_list"]["image_data"].as_array().cloned().unwrap_or_default();
    let items: Vec<Value> = list
        .iter()
        .filter_map(|im| {
            let pick = |vs: &[&Value]| str_of(util::or(vs));
            let url = https_(&Value::String(pick(&[&im["dynamic_url"], &im["web_url"], &im["web_uri"]])));
            let thumb_src = https_(&Value::String(pick(&[&im["dynamic_url"], &im["web_uri"]])));
            if url.is_empty() {
                return None;
            }
            let thumb = if thumb_src.is_empty() { url.clone() } else { thumb_src };
            Some(json!({ "thumb": thumb, "url": url, "width": num_json(num(&im["width"])), "height": num_json(num(&im["height"])) }))
        })
        .collect();
    Value::Array(items)
}

// 回复里的 comment_id 是它所属的一级评论，自己的 id 在 reply_id
fn flatten_comment(c: &Value, is_reply: bool) -> Value {
    let cm = if truthy(&c["common"]) { &c["common"] } else { &c["Common"] };
    let user = &cm["user_info"];
    let base = &user["base_info"];
    let tag = &user["user_tag"];
    let stat = if truthy(&c["stat"]) { &c["stat"] } else { &c["Stat"] };
    let reply_to = &c["reply_to_user_info"]["base_info"];
    let own_id = if is_reply { util::or(&[&c["reply_id"], &c["comment_id"]]) } else { &c["comment_id"] };
    let own_id = if truthy(own_id) { own_id } else { &c["comment_id"] };
    let titles: Vec<Value> = tag["user_title_info"]
        .as_array()
        .map(|a| a.iter().map(|t| &t["zh_title"]).filter(|t| truthy(t)).cloned().collect())
        .unwrap_or_default();
    let service_id = num(&cm["service_id"]);
    let user_id = str_of(util::or(&[&user["user_id"], &base["user_id"], &Value::Null]));
    let mut creator_id = str_of(&c["expand"]["creator_id"]).trim().to_string();
    if creator_id == "0" {
        creator_id.clear();
    }
    let mut out = json!({
        "id": str_of(own_id),
        "isReply": is_reply,
        "userId": user_id.clone(),
        "serviceId": num_json(if service_id == 0.0 { 1.0 } else { service_id }),
        "liked": truthy(&c["user_action"]["user_digg"]),
        "text": if truthy(&cm["content"]["text"]) { cm["content"]["text"].clone() } else { json!("") },
        "images": comment_images(&cm["content"]),
        "time": num_json(num(&cm["create_timestamp"])),
        "userName": if truthy(&base["user_name"]) { base["user_name"].clone() } else { json!("番茄用户") },
        // 头像多是 http 地址，页面 CSP 只放行 https 图片；这些图床都支持 https
        "avatar": https_(&base["user_avatar"]),
        "isAuthor": truthy(&tag["is_author"]),
        "isVip": truthy(&tag["is_vip"]),
        "titles": titles,
        "diggCount": num_json(num(&stat["digg_count"])),
        "replyCount": num_json(num(&stat["reply_count"])),
        "authorLiked": truthy(&c["user_action"]["author"]),
        "replyTo": if truthy(&reply_to["user_name"]) { reply_to["user_name"].clone() } else { json!("") },
    });
    // user_tag.is_author 对所有平台作家都为真；本书作者只认 expand.creator_id，拿不到就不给结论
    if !creator_id.is_empty() {
        out["isBookAuthor"] = json!(creator_id == user_id);
    }
    out
}

fn para_business(book_id: &str, para_index: i64, para_text: &str) -> Value {
    json!({
        "book_id": book_id,
        "item_version": "0",
        "para_content": para_text,
        "pos_v1": {
            "start_para_index": para_index, "end_para_index": para_index,
            // JS 的 length 按 UTF-16 码元计
            "start_word_pos": 0, "end_word_pos": para_text.encode_utf16().count(),
            "start_media_index": 0, "end_media_index": 0,
        },
    })
}

fn parse_json(body: &[u8]) -> R<Value> {
    serde_json::from_slice(body).map_err(|e| format!("响应不是有效 JSON：{e}"))
}

/// 按新版签名发请求。base 形如 https://host/reading，path 以 / 开头；body 为 Some 时是 POST
async fn v2_send(
    base: &str,
    path: &str,
    device: &Device,
    extra: &[(&str, String)],
    body: Option<Vec<u8>>,
    timeout: u64,
) -> R<util::Resp> {
    let signed = crate::appsign::sign(&content_pairs(device, extra), &device.device_id, V2_VERSION_NAME, body.as_deref());
    let url = format!("{base}{path}?{}", signed.query);
    let now = now_ms();
    let mut req = Req::get(&url)
        .header("User-Agent", V2_UA)
        .header("x-ss-dp", AID)
        .header("lc", "101")
        .header("Cookie", format!("store-region=; store-region-src=; install_id={}; ttreq=", device.install_id))
        .headers(signed.headers)
        .header("x-reading-request", format!("{now}-{}", rand::thread_rng().gen_range(0..i32::MAX)))
        .timeout(timeout);
    if let Some(b) = body {
        req = req.post(b);
    }
    req.send().await
}

// ------------------------------------------------------------------ 客户端
impl AppApi {
    pub fn new() -> Self {
        AppApi { state: Mutex::new(State::default()), last_request: StdMutex::new(None), audio_device: Mutex::new(None) }
    }

    // ----- 缓存
    fn load_cache(st: &mut State) -> bool {
        let Ok(text) = std::fs::read_to_string(cache_path()) else { return false };
        let Ok(data) = serde_json::from_str::<DeviceCache>(&text) else { return false };
        // 没有 cdid 的是旧画像注册的设备，新版签名用不了，丢掉重新注册
        if data.device.device_id.is_empty() || data.device.install_id.is_empty() || data.device.cdid.is_empty() {
            return false;
        }
        st.device = Some(data.device);
        if !data.key.is_empty() {
            if let Ok(k) = hex::decode(&data.key) {
                st.key = Some(k);
                st.key_version = data.key_version;
            }
        }
        true
    }

    fn save_cache(st: &State) {
        let payload = DeviceCache {
            device: st.device.clone().unwrap_or_default(),
            key: st.key.as_ref().map(hex::encode).unwrap_or_default(),
            key_version: st.key_version.clone(),
            updated_at: now_ms() / 1000,
        };
        let path = cache_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&payload) {
            let _ = std::fs::write(path, text);
        }
    }

    // ----- 注册
    async fn register_device(st: &mut State) -> R<Device> {
        let d = Self::new_device().await?;
        st.devices_made += 1;
        Ok(d)
    }

    async fn new_device() -> R<Device> {
        let (cdid, openudid, req_id) = (uuid(), rand_hex(16), uuid());
        let body = build_register_body(&cdid, &openudid, &req_id);
        let plain = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
        let encrypted = tt_encrypt(&plain)?;
        let stub = crate::crypto::md5_hex(&encrypted).to_uppercase();
        let url = format!("{REGISTER_URL}?req_id={req_id}&tt_data=a");
        let res = Req::get(&url)
            .header("User-Agent", V2_UA)
            .header("Content-Type", "application/octet-stream;tt-data=a")
            .header("log-encode-type", "gzip")
            .header("sdk-version", "2")
            .header("passport-sdk-version", "5051452")
            .header("x-vc-bdturing-sdk-version", "4.0.3.cn")
            .header("x-ss-dp", AID)
            .header("X-SS-STUB", stub)
            .post(encrypted)
            .timeout(TIMEOUT)
            .send()
            .await?;
        let payload = parse_json(&res.body)?;
        if !truthy(&payload["device_id_str"]) || !truthy(&payload["install_id_str"]) {
            return Err("匿名设备注册失败：响应缺少 device_id / install_id".into());
        }
        Ok(Device {
            device_id: str_of(&payload["device_id_str"]),
            install_id: str_of(&payload["install_id_str"]),
            device_type: V2_MODEL.into(),
            device_brand: V2_BRAND.into(),
            cdid,
            openudid,
        })
    }

    async fn register_key(st: &mut State) -> R<()> {
        let device = st.device.clone().ok_or("尚未注册设备")?;
        let device_id: u64 = device.device_id.parse().map_err(|_| format!("设备号不是数字：{}", device.device_id))?;
        let iv = rand_hex(16).into_bytes();
        let mut plain = device_id.to_le_bytes().to_vec();
        plain.extend_from_slice(&0u64.to_le_bytes()); // user_id，匿名为 0
        let mut content = iv.clone();
        content.extend(aes_cbc_encrypt(&SHARED_KEY, &iv, &plain)?);
        let body = serde_json::to_vec(&json!({ "content": base64_encode(&content), "keyver": 0 }))
            .map_err(|e| e.to_string())?;
        let res = v2_send(APP_BASE, "/crypt/registerkey", &device, &[], Some(body), TIMEOUT).await?;
        let payload = parse_json(&res.body)?;
        let data_obj = &payload["data"];
        if !truthy(&data_obj["key"]) {
            return Err("正文密钥注册失败：响应缺少 key".into());
        }
        let raw = base64_decode(&str_of(&data_obj["key"]))?;
        if raw.len() < 16 {
            return Err("正文密钥注册失败：key 长度异常".into());
        }
        st.key = Some(aes_cbc_decrypt(&SHARED_KEY, &raw[..16], &raw[16..])?);
        st.key_version = data_obj["keyver"].clone();
        Ok(())
    }

    async fn ready(&self) -> R<Ready> {
        let mut st = self.state.lock().await;
        if st.device.is_none() || st.key.is_none() {
            if st.device.is_none() && !Self::load_cache(&mut st) {
                let d = Self::register_device(&mut st).await?;
                st.device = Some(d);
            }
            if st.key.is_none() {
                Self::register_key(&mut st).await?;
            }
            Self::save_cache(&st);
        }
        Ok(Ready { device: st.device.clone().unwrap(), key: st.key.clone().unwrap() })
    }

    /// 启动时预热：提前注册设备和正文密钥，避免用户第一次读书时才等这两次请求
    pub async fn warm(&self) {
        if let Err(e) = self.ready().await {
            crate::applog!("预热设备注册失败，留待首次使用时重试: {e}");
        }
    }

    async fn recover_device(&self, failed_device_id: &str) -> R<()> {
        let mut st = self.state.lock().await;
        if !st.need_new_device(failed_device_id)? {
            return Ok(());
        }
        let d = Self::register_device(&mut st).await?;
        st.device = Some(d);
        st.key = None;
        Self::register_key(&mut st).await?;
        Self::save_cache(&st);
        Ok(())
    }

    async fn reset_key(&self) -> R<()> {
        let mut st = self.state.lock().await;
        st.key = None;
        Self::register_key(&mut st).await?;
        Self::save_cache(&st);
        Ok(())
    }

    // ----- 请求
    /// 离下一次可以请求正文还要等多久
    pub fn throttle_remaining(&self) -> Duration {
        let last = self.last_request.lock().unwrap();
        last.map(|t| INTERVAL.saturating_sub(t.elapsed())).unwrap_or_default()
    }

    async fn throttle(&self) {
        let wait = self.throttle_remaining();
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }

    async fn signed_get(&self, url: &str, timeout: u64) -> R<util::Resp> {
        Req::get(url)
            .headers(sign_request(url, None))
            .header("User-Agent", APP_UA)
            .header("Accept", "*/*")
            .timeout(timeout)
            .send()
            .await
    }

    /// 逐章取正文。批量接口 reader/batch_full 自 2026-12 起对所有设备都返回 code 110；
    /// 单章接口 reader/full/v 自 2026-12-11 起只认新版签名（appsign），旧签名返回 200 空包
    async fn fetch_batch(&self, rd: &Ready, item_ids: &[String], book_id: &str) -> R<HashMap<String, String>> {
        let mut result = HashMap::new();
        let mut invalid = 0;
        for item_id in item_ids {
            let got = match self.fetch_one(rd, item_id, book_id).await {
                Ok(g) => g,
                // 设备作废要交给上层恢复；已经拿到的先带回去，没拿到的下一轮再取
                Err(e) if result.is_empty() || e.contains("作废") => return Err(e),
                Err(e) => {
                    crate::applog!("正文 {item_id} 请求失败，本批先带回已取到的 {} 章: {e}", result.len());
                    break;
                }
            };
            match got {
                Some(Ok(text)) => {
                    result.insert(item_id.clone(), text);
                }
                Some(Err(())) => invalid += 1,
                None => {}
            }
        }
        if result.is_empty() && invalid > 0 {
            return Err("正文密钥失效，需要重新注册".into());
        }
        Ok(result)
    }

    /// 取一章：Ok(None) 是这章没有正文（如未购买），Ok(Some(Err)) 是密钥解不开
    async fn fetch_one(&self, rd: &Ready, item_id: &str, book_id: &str) -> R<Option<Result<String, ()>>> {
        self.throttle().await;
        let extra = [
            ("book_id", if book_id.is_empty() { "0".into() } else { book_id.to_string() }),
            ("item_id", item_id.to_string()),
        ];
        let res = v2_send(&format!("{CONTENT_HOST}/reading"), "/reader/full/v", &rd.device, &extra, None, TIMEOUT).await;
        *self.last_request.lock().unwrap() = Some(Instant::now());
        let res = res?;
        if res.status != 200 {
            return Err(format!("章节接口返回 HTTP {}", res.status));
        }
        if res.body.is_empty() {
            return Err("章节接口返回空响应（设备可能被作废）".into());
        }
        let payload = parse_json(&res.body)?;
        match payload["code"].as_i64() {
            Some(0) => {}
            Some(110) => return Err("章节接口拒绝了这台设备（code 110，设备可能被作废）".into()),
            code => {
                crate::applog!("正文 {item_id} 接口返回 code {:?}: {}", code, str_of(&payload["message"]));
                return Ok(None);
            }
        }
        let item = &payload["data"];
        let content = str_of(&item["content"]);
        if content.is_empty() {
            return Ok(None);
        }
        if content == "Invalid" {
            return Ok(Some(Err(())));
        }
        let raw = base64_decode(&content)?;
        if raw.len() < 16 {
            return Ok(None);
        }
        // crypt_status 实测为 0 时正文也是加密的，按 key_version 对应注册时拿到的那把密钥
        let Ok(mut plain) = aes_cbc_decrypt(&rd.key, &raw[..16], &raw[16..]) else {
            return Ok(Some(Err(())));
        };
        if item["compress_status"].as_i64() == Some(1) {
            use std::io::Read;
            let mut out = Vec::new();
            // 密钥过期时服务端照常返回，只是 AES 解出来是乱码：按密钥失效处理，让上层重新注册
            if flate2::read::GzDecoder::new(&plain[..]).read_to_end(&mut out).is_err() {
                return Ok(Some(Err(())));
            }
            plain = out;
        }
        Ok(Some(String::from_utf8(plain).map_err(|_| ())))
    }

    /// 批量取章节正文 xhtml：{ 章节 id → xhtml }。拿不到的章节不在结果里
    pub async fn fetch_chapters(
        &self,
        item_ids: &[String],
        book_id: &str,
        max_rounds: usize,
    ) -> R<HashMap<String, String>> {
        let mut pending: Vec<String> = item_ids.iter().filter(|s| !s.is_empty()).cloned().collect();
        let mut result = HashMap::new();
        if pending.is_empty() {
            return Ok(result);
        }
        for rnd in 0..max_rounds.max(1) {
            if pending.is_empty() {
                break;
            }
            if rnd > 0 {
                tokio::time::sleep(INTERVAL.max(Duration::from_secs(8))).await;
            }
            let mut still_missing = vec![];
            for (n, batch) in pending.chunks(BATCH_SIZE).enumerate() {
                if n > 0 {
                    self.throttle().await;
                }
                let rd = self.ready().await?;
                let got = match self.fetch_batch(&rd, batch, book_id).await {
                    Ok(g) => g,
                    // 设备被作废：实测立即重新注册就能用，不必先等
                    Err(e) if e.contains("作废") => {
                        self.recover_device(&rd.device.device_id).await?;
                        self.fetch_batch(&self.ready().await?, batch, book_id).await?
                    }
                    Err(e) if e.contains("密钥失效") => {
                        self.reset_key().await?;
                        self.fetch_batch(&self.ready().await?, batch, book_id).await?
                    }
                    Err(e) => return Err(e),
                };
                if !got.is_empty() {
                    self.state.lock().await.content_ok();
                }
                for id in batch {
                    if !got.contains_key(id) {
                        still_missing.push(id.clone());
                    }
                }
                result.extend(got);
            }
            pending = still_missing;
        }
        Ok(result)
    }

    // ----- 搜索（只取第一页；翻页需带上一页返回的 search_id 与 passback，前端暂未用到）
    pub async fn search_books(&self, query: &str) -> R<Value> {
        let rd = self.ready().await?;
        let url = format!(
            "{APP_BASE}/bookapi/search/page/v/?{}",
            build_query(&rd.device, &[("query", query.to_string()), ("offset", "0".into()), ("count", "10".into())])
        );
        let res = self.signed_get(&url, TIMEOUT).await?;
        if res.status != 200 || res.body.is_empty() {
            return Err(format!("搜索接口返回 HTTP {}", res.status));
        }
        let payload = parse_json(&res.body)?;
        if num(&payload["code"]) != 0.0 {
            return Err(format!("搜索接口错误：{}", str_of(&payload["message"])));
        }
        let books: Vec<Value> = payload["data"]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter_map(|cell| cell["book_data"].as_array().and_then(|d| d.first()))
            // book_type 为 1 的是有声书，没有文字正文
            .filter(|b| truthy(&b["book_id"]) && str_of(&b["book_type"]) != "1")
            .map(|b| {
                json!({
                    "id": str_of(&b["book_id"]),
                    "title": str_of(&b["book_name"]),
                    "author": str_of(&b["author"]),
                    "cover": str_of(&b["thumb_url"]),
                    "description": str_of(&b["abstract"]),
                    "category": str_of(&b["category"]),
                    "wordCount": num_json(num(&b["word_number"])),
                    "status": if str_of(&b["creation_status"]) == "0" { "已完结" } else { "连载中" },
                    "latestChapter": str_of(&b["last_chapter_title"]),
                    "comic": str_of(&b["genre"]) == "1",
                })
            })
            .collect();
        let total = books.len();
        Ok(json!({ "books": books, "total": total, "hasMore": truthy(&payload["has_more"]) }))
    }

    // ----- 段评（不需要登录）
    // 读接口带上 Cookie 才知道「我赞过没有」；写接口必须带
    async fn comment_call(&self, path: &str, body: Option<Value>, write: bool, host: &str, cookie: &str) -> R<Value> {
        let rd = self.ready().await?;
        if write && cookie.is_empty() {
            return Err("请先登录番茄账号".into());
        }
        let buf = body.map(|b| serde_json::to_vec(&b).unwrap_or_default());
        let extra = [("compliance_status", "0".into())];
        let url;
        let mut req = if !write && buf.is_some() {
            // 段评列表用旧签名会返回 110001。新版签名已包含 JSON Content-Type。
            let signed = crate::appsign::sign(
                &content_pairs(&rd.device, &extra), &rd.device.device_id, V2_VERSION_NAME, buf.as_deref(),
            );
            url = format!("{host}{path}?{}", signed.query);
            Req::get(&url)
                .headers(signed.headers)
                .header("User-Agent", V2_UA)
        } else {
            url = format!("{host}{path}?{}", build_query(&rd.device, &extra));
            let req = Req::get(&url).headers(sign_request(&url, buf.as_deref())).header("User-Agent", APP_UA);
            if write { req.header("Content-Type", "application/json; charset=utf-8") } else { req }
        };
        req = req.header("Accept", "*/*").timeout(15);
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie);
        }
        if let Some(b) = buf {
            req = req.post(b);
        }
        let res = req.send().await?;
        if res.body.is_empty() {
            return Err("评论接口返回空响应".into());
        }
        let payload = parse_json(&res.body)?;
        comment_data(payload)
    }

    /// { 段落idx: 评论数 }
    pub async fn comment_stats(&self, item_id: &str, cookie: &str) -> R<Value> {
        let data = self.comment_call(&format!("/idea/list/{item_id}/v1/"), None, false, COMMENT_BASE, cookie).await?;
        let mut stats = Map::new();
        if let Some(m) = data["data"].as_object() {
            for (idx, v) in m {
                let n = num(&v["count"]);
                if n > 0.0 {
                    stats.insert(idx.clone(), num_json(n));
                }
            }
        }
        Ok(Value::Object(stats))
    }

    /// sort：1 热门，3 最新
    pub async fn comment_list(
        &self,
        item_id: &str,
        book_id: &str,
        para_index: i64,
        cursor: &str,
        sort: i64,
        cookie: &str,
    ) -> R<Value> {
        let body = json!({
            "chapter_id": item_id, "comment_source": 2, "comment_type": 1, "group_type": 15,
            "count": 20, "sort": sort, "cursor": cursor,
            "business_param": { "book_id": book_id, "item_version": "0", "para_index": para_index },
        });
        let data = self.comment_call(&format!("/comment/list/{item_id}/v1/"), Some(body), false, COMMENT_BASE, cookie).await?;
        let info = &data["common_list_info"];
        let comments: Vec<Value> = data["data_list"]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .map(|x| &x["comment"])
            .filter(|c| truthy(c))
            .map(|c| flatten_comment(c, false))
            .collect();
        Ok(json!({
            "comments": comments,
            "cursor": str_of(&info["cursor"]),
            "hasMore": truthy(&info["has_more"]),
            "total": num_json(num(&info["total"])),
        }))
    }

    pub async fn comment_replies(&self, comment_id: &str, cursor: &str, cookie: &str) -> R<Value> {
        let body = json!({
            "comment_id": comment_id, "comment_source": 5, "comment_type": 1, "group_type": 15,
            "count": 20, "cursor": cursor,
        });
        let data = self.comment_call(&format!("/reply/list/{comment_id}/v1/"), Some(body), false, COMMENT_BASE, cookie).await?;
        let info = &data["common_list_info"];
        let replies: Vec<Value> = data["reply_list"]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .map(|r| flatten_comment(r, true))
            .collect();
        let cursor_out = if truthy(&info["cursor"]) { str_of(&info["cursor"]) } else { str_of(&data["cursor"]) };
        let has_more = if info["has_more"].is_null() { &data["has_more"] } else { &info["has_more"] };
        Ok(json!({ "replies": replies, "cursor": cursor_out, "hasMore": truthy(has_more) }))
    }

    pub async fn comment_add(
        &self,
        item_id: &str,
        book_id: &str,
        para_index: i64,
        para_text: &str,
        text: &str,
        cookie: &str,
    ) -> R<Value> {
        let body = json!({
            "text": text, "group_id": item_id, "group_type": 15, "data_type": 1, "comment_type": 0, "commit_source": 2,
            "business_param": para_business(book_id, para_index, para_text),
        });
        let data = self.comment_call("/comment/add/v1/", Some(body), true, COMMENT_BASE, cookie).await?;
        let c = if truthy(&data["comment_info"]) { &data["comment_info"] } else { &data["comment"] };
        if !truthy(c) {
            return Err("番茄没有确认段评发送结果，请稍后刷新查看".into());
        }
        Ok(flatten_comment(c, false))
    }

    /// to_reply_id 是被回复的那条回复（回复楼中楼时才有）
    #[allow(clippy::too_many_arguments)]
    pub async fn reply_add(
        &self,
        item_id: &str,
        book_id: &str,
        para_index: i64,
        para_text: &str,
        root_id: &str,
        to_user_id: &str,
        text: &str,
        to_reply_id: &str,
        cookie: &str,
    ) -> R<Value> {
        let mut body = json!({
            "text": text, "group_id": item_id, "group_type": 15, "data_type": 1, "commit_source": 8,
            "reply_to_comment_id": root_id,
            "reply_to_userid": to_user_id,
            "business_param": para_business(book_id, para_index, para_text),
        });
        if !to_reply_id.is_empty() {
            body["reply_to_replyid"] = json!(to_reply_id);
        }
        let data = self.comment_call("/reply/add/v1/", Some(body), true, COMMENT_BASE, cookie).await?;
        let r = if truthy(&data["reply"]) { &data["reply"] } else { &data["reply_info"] };
        if !truthy(r) {
            return Err("番茄没有确认回复发送结果，请稍后刷新查看".into());
        }
        Ok(flatten_comment(r, true))
    }

    /// digg_type：1 点赞 / 3 取消；target_type：1 评论 / 2 回复
    pub async fn comment_digg(
        &self,
        book_id: &str,
        id: &str,
        like: bool,
        is_reply: bool,
        service_id: i64,
        cookie: &str,
    ) -> R<()> {
        let body = json!({
            "book_id": book_id, "comment_id": id,
            "digg_type": if like { 1 } else { 3 }, "target_type": if is_reply { 2 } else { 1 },
            "service_id": if service_id == 0 { 1 } else { service_id },
        });
        self.comment_call("/reading/ugc/novel_comment/digg/v", Some(body), true, COMMENT_HOST, cookie).await?;
        Ok(())
    }

    // ----- 听书：番茄服务端合成的 AI 朗读，只需匿名设备签名
    /// 听书设备；fresh 时丢掉旧的重新注册
    async fn audio_device(&self, fresh: bool) -> R<Device> {
        let mut d = self.audio_device.lock().await;
        if fresh || d.is_none() {
            *d = Some(Self::new_device().await?);
        }
        Ok(d.clone().unwrap())
    }

    async fn audio_call(&self, path: &str, extra: &[(&str, String)]) -> R<Value> {
        let device = self.audio_device(false).await?;
        let url = format!("{APP_BASE}{path}?{}", build_query(&device, extra));
        let res = self.signed_get(&url, 15).await?;
        // 有声书和章节 id 是超过 2^53 的裸数字，先转成字符串再解析，免得前端丢精度。
        // 只认未转义的 "key": 形式，嵌在字符串里的 JSON（\"key\":）不动
        static BIG: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let big = BIG.get_or_init(|| Regex::new(r#""(\w+)":(\d{16,})([,}\]])"#).unwrap());
        let text = big.replace_all(&String::from_utf8_lossy(&res.body), r#""$1":"$2"$3"#).into_owned();
        if text.trim().is_empty() {
            return Err(EMPTY_AUDIO.into());
        }
        let payload: Value = serde_json::from_str(&text).map_err(|e| format!("听书接口响应无效：{e}"))?;
        let code = num(&payload["code"]);
        if code == 101019.0 {
            return Err("这个音色暂不支持本章，换一个试试".into());
        }
        if code != 0.0 {
            return Err(if truthy(&payload["message"]) {
                str_of(&payload["message"])
            } else {
                format!("听书接口错误 {}", str_of(&payload["code"]))
            });
        }
        Ok(payload)
    }

    /// 书城接口（bookmall）的签名 GET。频道列表和频道内的子榜只对注册过的设备完整下发，
    /// 网页域名的免签名请求只给推荐/男生/女生三栏，子榜也不认 algo_type
    pub async fn bookmall(&self, path: &str, extra: &[(&str, String)]) -> R<Value> {
        let rd = self.ready().await?;
        let res = v2_send(&format!("{CONTENT_HOST}/reading"), path, &rd.device, extra, None, TIMEOUT).await?;
        let payload = parse_json(&res.body)?;
        if payload["code"].as_i64() != Some(0) {
            return Err(format!("书城接口返回 code {}：{}", payload["code"], str_of(&payload["message"])));
        }
        Ok(payload)
    }

    /// 本书可用的音色：真人主播在前，AI 朗读按官方推荐顺序；key 里带上类型，播放时据此走不同接口
    pub async fn audio_tones(&self, book_id: &str) -> R<Value> {
        let payload = self.audio_call("/bookapi/audio/toneinfo/", &[("book_id", book_id.to_string())]).await?;
        let data = &payload["data"];
        let mut out: Vec<Value> = vec![];
        for t in data["audio_tones"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            if !truthy(&t["abook_id"]) {
                continue;
            }
            let title = if truthy(&t["title"]) { str_of(&t["title"]) } else { "真人主播".into() };
            let title = title.strip_prefix("主播：").or_else(|| title.strip_prefix("主播:")).unwrap_or(&title).to_string();
            out.push(json!({ "key": format!("abook:{}", str_of(&t["abook_id"])), "kind": "narrator", "title": title, "description": "" }));
        }
        for t in data["tts_tones"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            if !truthy(&t["id"]) {
                continue;
            }
            // 多角色音色官方只叫"升级版"之类，单独看不出是什么，补上说明
            let title = if truthy(&t["is_multi_tone"]) {
                format!("{}（多角色）", str_of(&t["title"]))
            } else if truthy(&t["title"]) {
                str_of(&t["title"])
            } else {
                format!("音色 {}", str_of(&t["id"]))
            };
            out.push(json!({ "key": str_of(&t["id"]), "kind": "tts", "title": title, "description": str_of(&t["description"]) }));
        }
        Ok(Value::Array(out))
    }

    /// 一章的音频地址（mp3，24 小时有效）
    /// 匿名设备注册约 4 分钟后播放地址接口就一直返回 200 空包，中途请求也续不了多久
    /// （实测 0、180 秒请求过，360 秒仍为空；时间轴、音色接口不受影响），换一台新设备重试
    pub async fn audio_play_info(&self, item_id: &str, tone_id: &str) -> R<Value> {
        let extra = [("item_ids", item_id.to_string()), ("tone_id", tone_id.to_string()), ("pv_player", "-1".into())];
        let payload = match self.audio_call("/reader/audio/playinfo/", &extra).await {
            Err(e) if e == EMPTY_AUDIO => {
                crate::applog!("听书设备的播放地址资格已过期，换新设备重试");
                self.audio_device(true).await?;
                self.audio_call("/reader/audio/playinfo/", &extra).await?
            }
            r => r?,
        };
        let info = &payload["data"][0];
        if !truthy(&info["main_url"]) {
            return Err("这一章暂时没有音频".into());
        }
        if truthy(&info["is_encrypt"]) {
            return Err("这一章的音频已加密，暂不支持".into());
        }
        Ok(json!({ "url": str_of(&info["main_url"]), "backupUrl": str_of(&info["backup_url"]) }))
    }

    /// 音频时间轴：每句对应的段落（段评同款 idx，10000 是标题）和起止毫秒
    pub async fn audio_timepoints(&self, book_id: &str, item_id: &str, tone_id: &str) -> R<Value> {
        let payload = self
            .audio_call(
                "/reader/audio/timepoint/",
                &[
                    ("book_id", book_id.to_string()),
                    ("item_id", item_id.to_string()),
                    ("tone_id", tone_id.to_string()),
                    ("req_type", "1".into()),
                ],
            )
            .await?;
        let points: Vec<Value> = payload["data"]["time_points"]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .map(|t| {
                json!({
                    "start": num_json(num(&t["start_time"])), "end": num_json(num(&t["end_time"])),
                    "para": num_json(num(&t["start_para"])),
                })
            })
            .collect();
        Ok(Value::Array(points))
    }

    /// 真人主播：小说章节对应到有声书里的哪一章，以及每段从第几毫秒开始。
    /// 章节交界处偶尔有一段算到相邻音频里，取占多数的那个音频
    pub async fn audio_narration(&self, book_id: &str, item_id: &str, abook_id: &str) -> R<Value> {
        let payload = self
            .audio_call(
                "/reader/audio/timepoint/",
                &[
                    ("book_id", book_id.to_string()),
                    ("item_id", item_id.to_string()),
                    ("tone_id", "0".into()),
                    ("req_type", "3".into()),
                ],
            )
            .await?;
        let rows: Vec<Value> = payload["para_match_data"]["text_para_match_data"][abook_id]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut count: Vec<(String, usize)> = vec![];
        for r in &rows {
            let k = str_of(&r["item_id"]);
            match count.iter_mut().find(|(ck, _)| *ck == k) {
                Some(e) => e.1 += 1,
                None => count.push((k, 1)),
            }
        }
        let mut best: Option<&(String, usize)> = None;
        for e in &count {
            if best.map_or(true, |b| e.1 > b.1) {
                best = Some(e);
            }
        }
        let audio_id = best.map(|b| b.0.clone()).ok_or("主播还没录到这一章，可以换 AI 音色")?;
        let mut starts: Vec<(f64, f64)> = rows
            .iter()
            .filter(|r| str_of(&r["item_id"]) == audio_id)
            .map(|r| (num(&r["para"]), num(&r["start_time"])))
            .collect();
        starts.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let points: Vec<Value> = starts
            .iter()
            .enumerate()
            .map(|(i, (para, start))| {
                let end = starts.get(i + 1).map(|n| num_json(n.1)).unwrap_or_else(|| json!(9007199254740991i64));
                json!({ "para": num_json(*para), "start": num_json(*start), "end": end })
            })
            .collect();
        let mut info = self.audio_play_info(&audio_id, "0").await?;
        info["points"] = Value::Array(points);
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_errors_are_not_empty_pages() {
        let error = json!({"Code":110001,"Message":"未知异常","BaseResp":{"StatusCode":110001}});
        assert!(comment_data(error).unwrap_err().contains("110001"));
        assert!(comment_data(json!({"BaseResp":{"StatusCode":110001}})).is_err());
        assert!(comment_data(json!({})).is_err());
        assert!(comment_data(json!({"code":103006})).unwrap_err().contains("登录"));
        let empty = json!({"data_list":[]});
        assert_eq!(comment_data(json!({"code":0,"data":empty})).unwrap(), empty);
    }

    fn state_with(device_id: &str, devices_made: u32) -> State {
        State {
            device: Some(Device { device_id: device_id.into(), ..Default::default() }),
            devices_made,
            ..Default::default()
        }
    }

    #[test]
    fn 取到正文后设备恢复次数清零() {
        // 长时间阅读会陆续换掉几台被作废的设备，只要中间取到过正文就不该锁死
        let mut st = state_with("1", MAX_DEVICES);
        assert!(st.need_new_device("1").is_err());
        st.content_ok();
        assert_eq!(st.need_new_device("1"), Ok(true));
    }

    #[test]
    fn 别的任务已换过设备就直接复用() {
        // 阅读和预取同时撞上旧设备作废，只该注册一台新设备
        let st = state_with("2", 1);
        assert_eq!(st.need_new_device("1"), Ok(false));
        assert_eq!(st.need_new_device("2"), Ok(true));
    }

    fn comment(user_id: &str, creator_id: Value) -> Value {
        json!({
            "comment_id": "c1",
            "common": { "user_info": { "user_id": user_id, "user_tag": { "is_author": true } } },
            "expand": { "creator_id": creator_id },
        })
    }

    #[test]
    fn 本书作者只按creator_id判定() {
        assert_eq!(flatten_comment(&comment("42", json!("42")), false)["isBookAuthor"], json!(true));
        // 平台作家 is_author 也为真，但不是这本书的作者
        assert_eq!(flatten_comment(&comment("7", json!("42")), false)["isBookAuthor"], json!(false));
        // creator_id 缺失或为 0 时不下结论，交给前端兜底
        assert!(flatten_comment(&comment("42", json!("0")), false).get("isBookAuthor").is_none());
        assert!(flatten_comment(&comment("42", Value::Null), false).get("isBookAuthor").is_none());
    }
}
