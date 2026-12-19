//! 书城榜单（App 侧）：推荐/完本/番茄/黑马/热搜/听书/巅峰/男女频。
//! 移植自贡献者 Linmord 的 fork（6d518d4 的 rank.rs）。
//!
//! App 的「排行榜」是一个 show_type=117 的 cell，一个 cell 按 cell_sub_id 分出多个榜，
//! 每个榜服务端一次给全（30 本左右），offset / limit 都无效，所以榜内不翻页。
//! fork 的「换一批」（ranklist/random 与原地重拉）没有移植：实测同一榜连拉两次、
//! random 换不同 device_id 都返回完全相同的书，重拉换不出新内容。

use serde_json::{json, Value};

use crate::appapi::AppApi;

use crate::util::{num, str_of, truthy};
use crate::webapi::{empty_result, get_ranking, normalize_web_book, web_request};

const RANK_CELL_ID: &str = "6800923207869136909"; // 排行榜：推荐/完本/番茄/黑马/热搜
const AUDIO_CELL_ID: &str = "6812858334333370375"; // 听书榜：热播

const APP_QUERY: &str = "aid=1967&iid=0&version_code=57700&update_version_code=57700";

struct RankBoard {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    /// (cell_id, cell_sub_id)；None 表示巅峰榜，走官网接口
    cell: Option<(&'static str, i64)>,
}

const BOARDS: &[RankBoard] = &[
    RankBoard { id: "recommend", name: "推荐榜", desc: "根据实时阅读热度排行 | 实时更新", cell: Some((RANK_CELL_ID, 0)) },
    RankBoard { id: "finish", name: "完本榜", desc: "根据实时阅读人气排行 | 实时更新", cell: Some((RANK_CELL_ID, 1)) },
    RankBoard { id: "tomato", name: "番茄榜", desc: "番茄小说官方权威榜单", cell: Some((RANK_CELL_ID, 2)) },
    RankBoard { id: "dark_horse", name: "黑马榜", desc: "根据昨日新增阅读人数排行", cell: Some((RANK_CELL_ID, 3)) },
    RankBoard { id: "hot_search", name: "热搜榜", desc: "根据昨日搜索次数排行", cell: Some((RANK_CELL_ID, 4)) },
    RankBoard { id: "audio_hot", name: "听书榜", desc: "根据实时听书热度排行 | 实时更新", cell: Some((AUDIO_CELL_ID, 0)) },
    RankBoard { id: "top", name: "巅峰榜", desc: "番茄综合得分排行", cell: None },
    RankBoard { id: "male_pick", name: "男频高分", desc: "男频口碑好书", cell: Some(("6862907148259557384", 0)) },
    RankBoard { id: "male_new", name: "男频新上", desc: "最新上架 · 热门飙升", cell: Some(("6862911337765273608", 0)) },
    RankBoard { id: "female_pick", name: "女频高分", desc: "女频口碑好书", cell: Some(("6862908054241804295", 0)) },
    RankBoard { id: "female_new", name: "女频新上", desc: "最新上架 · 热门飙升", cell: Some(("6862913558984785934", 0)) },
];

/// 榜单目录（不含书），前端据此渲染 tab
pub fn get_rank_boards() -> Value {
    Value::Array(BOARDS.iter().map(|b| json!({ "id": b.id, "name": b.name, "desc": b.desc })).collect())
}

pub async fn get_rank_board(id: &str) -> Value {
    let Some(board) = BOARDS.iter().find(|b| b.id == id.trim()) else { return empty_result() };
    let res = match board.cell {
        Some((cell, sub)) => fetch_cell(cell, sub).await,
        // 巅峰榜与官网首页同源，复用网页接口
        None => Ok(get_ranking("top", 0).await),
    };
    match res {
        Ok(mut v) => {
            // 名称、说明以 cell 元信息为准，没有时用目录里的
            if !truthy(&v["name"]) {
                v["name"] = json!(board.name);
            }
            if !truthy(&v["desc"]) {
                v["desc"] = json!(board.desc);
            }
            v["id"] = json!(board.id);
            v
        }
        Err(e) => {
            crate::applog!("RankBoard {id} error: {e}");
            empty_result()
        }
    }
}

/// App 书的公共字段与网页一致，另带「xx 人在读」（read_count 是字符串数字）
fn normalize_app_book(raw: &Value) -> Option<Value> {
    let mut b = normalize_web_book(raw)?;
    let n = num(&raw["read_count"]);
    if n > 0.0 {
        b["readCount"] = json!(n as i64);
    }
    Some(b)
}

async fn fetch_cell(cell: &str, sub: i64) -> Result<Value, String> {
    let path = format!("/reading/bookapi/bookmall/cell/change/v:version/?{APP_QUERY}&cell_gender=1&change_type=1&cell_id={cell}&cell_sub_id={sub}&offset=0&limit=30");
    let (text, _) = web_request(&path).await?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let view = &v["data"]["cell_view"];
    let first = &view["cell_data"][0];
    // 男频女频那几个 cell 的书直接挂在 view.book_data 上
    let raw = if truthy(&first["book_data"]) { &first["book_data"] } else { &view["book_data"] };
    let books: Vec<Value> = raw.as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().filter_map(normalize_app_book).collect();
    let total = books.len();
    Ok(json!({ "name": str_of(&first["cell_name"]), "desc": str_of(&first["cell_alias"]), "books": books, "total": total, "hasMore": false }))
}

// ---------------------------------------------------------------- 书城频道
// 书城顶部的频道（经典、漫画等）：一个频道是若干版块，每块一组书；带子榜的版块（推荐榜/高分榜…）
// 按 algo_type 切换。频道和子榜都要签名请求才完整下发，走 AppApi::bookmall

/// 能在阅读器里打开的书：0 网文、1 漫画、6 出版物；4 是有声书，没有文字正文
fn readable(raw: &Value) -> bool {
    matches!(str_of(&raw["genre"]).as_str(), "" | "0" | "1" | "6")
}

/// 版块里的书可能挂在 book_data，也可能套在下一层 cell_data 里，一律递归收集
fn collect_books(v: &Value, out: &mut Vec<Value>, seen: &mut std::collections::HashSet<String>) {
    match v {
        Value::Object(o) => {
            if o.contains_key("book_id") && o.contains_key("book_name") {
                if readable(v) && seen.insert(str_of(&v["book_id"])) {
                    if let Some(mut b) = normalize_app_book(v) {
                        // App 下发的封面是带签名的 heic，次日过期，换成无签名的 CDN 图
                        b["cover"] = json!(crate::account::normalize_cover(&str_of(&b["cover"])));
                        out.push(b);
                    }
                }
                return;
            }
            o.values().for_each(|x| collect_books(x, out, seen));
        }
        Value::Array(a) => a.iter().for_each(|x| collect_books(x, out, seen)),
        _ => {}
    }
}

/// 一个频道的版块：[{ id, name, ranks: [{ algo, name }], books }]，没有可读书的版块不返回
pub async fn get_channel(api: &AppApi, tab_type: i64) -> Result<Value, String> {
    let extra = [
        ("tab_type", tab_type.to_string()),
        ("offset", "0".into()),
        ("client_req_type", "3".into()),
        ("client_template", "0".into()),
        ("bottom_tab_type", "0".into()),
        ("landing_bottom_tab_type", "0".into()),
        ("last_tab_type", "-1".into()),
        ("classic_tab_style", "v3".into()),
        ("lore_tab_style", "v5".into()),
        ("migration_top_tab_enable", "false".into()),
        ("tab_index", "0".into()),
    ];
    let payload = api.bookmall("/bookapi/bookmall/tab/v", &extra).await?;
    let tabs = payload["data"]["tab_item"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    // 服务端把请求的那一栏的版块填在对应 tab_item 里，其余栏只有标题
    let Some(tab) = tabs.iter().find(|t| t["tab_type"].as_i64() == Some(tab_type) && truthy(&t["cell_data"])) else {
        return Ok(json!([]));
    };
    let mut sections = vec![];
    for cell in tab["cell_data"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let mut books = vec![];
        collect_books(cell, &mut books, &mut Default::default());
        if books.is_empty() {
            continue;
        }
        let ranks: Vec<Value> = cell["rank_with_category_data"]["rank_algo_list"]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .map(|r| json!({ "algo": r["rank_algo"], "name": str_of(&r["rank_name"]) }))
            .collect();
        let name = str_of(&cell["cell_name"]).replace('\n', "");
        sections.push(json!({
            "id": str_of(if truthy(&cell["cell_id_str"]) { &cell["cell_id_str"] } else { &cell["cell_id"] }),
            "name": if name.is_empty() { "精选".to_string() } else { name },
            "ranks": ranks,
            "books": books,
        }));
    }
    Ok(Value::Array(sections))
}

/// 频道里某个版块的一个子榜（algo_type 来自 get_channel 的 ranks），一次给 30 本
pub async fn get_channel_rank(api: &AppApi, tab_type: i64, cell_id: &str, algo: i64) -> Result<Value, String> {
    let extra = [
        ("tab_type", tab_type.to_string()),
        ("change_type", "1".into()),
        ("cell_id", cell_id.to_string()),
        ("algo_type", algo.to_string()),
        ("offset", "0".into()),
        ("limit", "30".into()),
        ("client_req_type", "4".into()),
    ];
    let payload = api.bookmall("/bookapi/bookmall/cell/change/v", &extra).await?;
    let mut books = vec![];
    collect_books(&payload["data"]["cell_view"], &mut books, &mut Default::default());
    Ok(Value::Array(books))
}
