#![recursion_limit = "512"]

mod account;
mod applog;
mod appapi;
mod appsign;
mod bosskey;
mod cenc;
mod chapters;
mod crypto;
mod fontdecode;
mod hgsign;
mod hongguo;
mod fonts;
mod moyu;
mod offline;
mod rank;
mod store;
mod updater;
mod util;
mod webapi;
#[cfg(test)]
mod live_test;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::{Manager, State, Theme, WebviewWindow, WindowEvent};
use tokio::sync::Mutex;

use appapi::AppApi;
use util::{str_of, truthy, R};

type Api<'a> = State<'a, Arc<AppApi>>;

// ---------------------------------------------------------------- 搜索 / 详情 / 正文
#[tauri::command]
async fn api_search(api: Api<'_>, query: String, page: Option<i64>) -> R<Value> {
    // 网页搜索页是客户端渲染，SSR 拿不到结果，优先走 App 搜索接口
    match api.search_books(&query).await {
        Ok(v) => Ok(v),
        Err(e) => {
            crate::applog!("App 搜索失败，回退 Web 搜索: {e}");
            Ok(webapi::search(&query, page.unwrap_or(0)).await)
        }
    }
}

#[tauri::command]
async fn api_book_detail(book_id: String) -> R<Value> {
    let detail = webapi::get_book_detail(&book_id).await;
    // 断网时，下载过离线的书用当时存下的详情
    Ok(if detail.is_null() { offline::detail(&book_id).unwrap_or(detail) } else { detail })
}

#[tauri::command]
async fn api_chapters(book_id: String) -> R<Value> {
    let mut chapters = webapi::get_chapters(&book_id).await;
    // 断网时，下载过离线的书用当时存下的目录
    if chapters.as_array().map_or(true, |a| a.is_empty()) {
        if let Some(c) = offline::catalog(&book_id) {
            chapters = c;
        }
    }
    let ids = chapters.as_array().map(|a| a.iter().map(|c| str_of(&c["id"])).collect()).unwrap_or_default();
    chapters::register_book(&book_id, ids);
    Ok(chapters)
}

// 优先 App API，无章节限制且无字体加密。prefetch 为真是提前取下一章，给用户正在等的请求让路
#[tauri::command]
async fn api_chapter_content(api: Api<'_>, item_id: String, prefetch: Option<bool>) -> R<Value> {
    let prefetch = prefetch.unwrap_or(false);
    let mut got = chapters::get_chapter(api.inner().clone(), &item_id, prefetch).await;
    // 等的是别的请求顺带预取的这章、它只取一轮没拿到：单独再取一次，别直接降级成网页
    if matches!(&got, Err(e) if e == chapters::PREFETCH_MISS) {
        got = chapters::get_chapter(api.inner().clone(), &item_id, prefetch).await;
    }
    match got {
        Ok(d) => Ok(json!({ "content": d.content, "fontCss": "", "paraIdx": d.para_idx, "images": d.images })),
        // 预取不走网页兜底：网页只给开头一段试读，进了前端缓存，用户翻过去读到的就是残章
        Err(e) if prefetch => {
            crate::applog!("正文 {item_id} 预取失败，不回退 Web: {e}");
            Err(e)
        }
        Err(e) => {
            crate::applog!("正文 {item_id} App 失败，回退 Web API: {e}");
            let mut web = webapi::get_chapter_content(&item_id).await;
            crate::applog!("正文 {item_id} Web 返回 {} 字", str_of(&web["content"]).chars().count());
            // 网页版多半只有开头一段，标出来让前端提示并允许重取
            web["partial"] = json!(true);
            Ok(web)
        }
    }
}

// ---------------------------------------------------------------- 离线下载
#[tauri::command]
async fn offline_start(api: Api<'_>, book_id: String) -> R<Value> {
    offline::start(api.inner().clone(), &book_id).await
}

#[tauri::command]
async fn offline_pause(book_id: String) -> R<Value> {
    Ok(offline::pause(&book_id))
}

#[tauri::command]
async fn offline_delete(book_id: String) -> R<()> {
    offline::delete(&book_id)
}

#[tauri::command]
async fn offline_status(book_id: String) -> R<Value> {
    Ok(offline::status(&book_id))
}

#[tauri::command]
async fn offline_list() -> R<Value> {
    Ok(offline::list())
}

// ---------------------------------------------------------------- 段评
#[tauri::command]
async fn comment_stats(api: Api<'_>, item_id: String) -> R<Value> {
    api.comment_stats(&item_id, &account::get_cookie_header()).await
}

#[tauri::command]
async fn comment_list(
    api: Api<'_>,
    item_id: String,
    book_id: String,
    para_index: i64,
    cursor: Option<String>,
    sort: Option<i64>,
) -> R<Value> {
    let cookie = account::get_cookie_header();
    api.comment_list(&item_id, &book_id, para_index, &cursor.unwrap_or_default(), sort.unwrap_or(1), &cookie).await
}

#[tauri::command]
async fn comment_replies(api: Api<'_>, comment_id: String, cursor: Option<String>) -> R<Value> {
    api.comment_replies(&comment_id, &cursor.unwrap_or_default(), &account::get_cookie_header()).await
}

#[tauri::command]
async fn comment_add(
    api: Api<'_>,
    item_id: String,
    book_id: String,
    para_index: i64,
    para_text: String,
    text: String,
) -> R<Value> {
    api.comment_add(&item_id, &book_id, para_index, &para_text, &text, &account::get_cookie_header()).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn comment_reply(
    api: Api<'_>,
    item_id: String,
    book_id: String,
    para_index: i64,
    para_text: String,
    root_id: String,
    to_user_id: String,
    text: String,
    to_reply_id: Option<String>,
) -> R<Value> {
    let cookie = account::get_cookie_header();
    api.reply_add(&item_id, &book_id, para_index, &para_text, &root_id, &to_user_id, &text, &to_reply_id.unwrap_or_default(), &cookie)
        .await
}

#[tauri::command]
async fn comment_digg(
    api: Api<'_>,
    book_id: String,
    id: String,
    like: bool,
    is_reply: bool,
    service_id: Option<i64>,
) -> R<()> {
    api.comment_digg(&book_id, &id, like, is_reply, service_id.unwrap_or(1), &account::get_cookie_header()).await
}

#[tauri::command]
async fn comment_emojis() -> R<Value> {
    Ok(webapi::get_emojis().await)
}

// ---------------------------------------------------------------- 听书
#[tauri::command]
async fn audio_tones(api: Api<'_>, book_id: String) -> R<Value> {
    api.audio_tones(&book_id).await
}

#[tauri::command]
async fn drama_play_info(video_id: String) -> R<Value> {
    hongguo::play(&video_id).await
}

#[tauri::command]
async fn drama_rank(content: String, board: String, offset: u64, session: String, seen: Vec<String>) -> R<Value> {
    hongguo::rank(&content, &board, offset, &session, &seen).await
}

#[tauri::command]
async fn drama_search(query: String, offset: u64) -> R<Value> {
    hongguo::search(&query, offset).await
}

#[tauri::command]
async fn drama_series(series_id: String) -> R<Value> {
    hongguo::series(&series_id).await
}

#[tauri::command]
async fn drama_danmaku(series_id: String, video_id: String, start_ms: u64, duration_ms: u64, cursor: String) -> R<Value> {
    hongguo::danmaku(&series_id, &video_id, start_ms, duration_ms, &cursor).await
}

#[tauri::command]
async fn audio_play_info(api: Api<'_>, item_id: String, tone_id: Value) -> R<Value> {
    api.audio_play_info(&item_id, &str_of(&tone_id)).await
}

#[tauri::command]
async fn audio_timepoints(api: Api<'_>, book_id: String, item_id: String, tone_id: Value) -> R<Value> {
    api.audio_timepoints(&book_id, &item_id, &str_of(&tone_id)).await
}

#[tauri::command]
async fn audio_narration(api: Api<'_>, book_id: String, item_id: String, abook_id: String) -> R<Value> {
    api.audio_narration(&book_id, &item_id, &abook_id).await
}

/// 前端播放器的出错写进日志，排查听书中断时用
#[tauri::command]
async fn app_log(text: String) -> R<()> {
    crate::applog!("{text}");
    Ok(())
}

// ---------------------------------------------------------------- 分类 / 排行
#[tauri::command]
async fn api_categories() -> R<Value> {
    Ok(webapi::get_categories())
}

#[tauri::command]
async fn api_ranking(rank_id: Option<String>, page: Option<i64>) -> R<Value> {
    Ok(webapi::get_ranking(&rank_id.unwrap_or_else(|| "1_2_1141".into()), page.unwrap_or(0)).await)
}

// 首页「发现好书」的 App 侧榜单：目录与单个榜的书（rank.rs，移植自 Linmord 的 fork）
#[tauri::command]
async fn api_rank_boards() -> R<Value> {
    Ok(rank::get_rank_boards())
}

#[tauri::command]
async fn api_rank_board(id: String) -> R<Value> {
    Ok(rank::get_rank_board(&id).await)
}

// 书城频道（经典、漫画等）：版块列表与版块里的子榜
#[tauri::command]
async fn api_channel(api: Api<'_>, tab_type: i64) -> R<Value> {
    rank::get_channel(&api, tab_type).await
}

#[tauri::command]
async fn api_channel_rank(api: Api<'_>, tab_type: i64, cell_id: String, algo: i64) -> R<Value> {
    rank::get_channel_rank(&api, tab_type, &cell_id, algo).await
}

// ---------------------------------------------------------------- 书架 / 设置
#[tauri::command]
async fn store_get_bookshelf() -> R<Value> {
    Ok(store::get_bookshelf())
}

#[tauri::command]
async fn store_add_to_bookshelf(item: Value) -> R<Value> {
    Ok(store::add_to_bookshelf(item))
}

#[tauri::command]
async fn store_remove_from_bookshelf(book_id: String) -> R<Value> {
    Ok(store::remove_from_bookshelf(&book_id))
}

#[tauri::command]
async fn store_update_bookshelf_item(book_id: String, data: Value) -> R<Value> {
    Ok(store::update_bookshelf_item(&book_id, data))
}

#[tauri::command]
async fn store_replace_bookshelf(items: Value) -> R<Value> {
    Ok(store::replace_bookshelf(items))
}

#[tauri::command]
async fn store_get_shelf_groups() -> R<Value> {
    Ok(store::get_shelf_groups())
}

#[tauri::command]
async fn store_save_shelf_groups(groups: Value) -> R<Value> {
    Ok(store::save_shelf_groups(groups))
}

#[tauri::command]
async fn store_get_bookmarks(book_id: String) -> R<Value> {
    Ok(store::get_bookmarks(&book_id))
}

#[tauri::command]
async fn store_save_bookmarks(book_id: String, list: Value) -> R<Value> {
    Ok(store::save_bookmarks(&book_id, list))
}

#[tauri::command]
async fn store_get_settings() -> R<Value> {
    Ok(store::get_settings())
}

#[tauri::command]
async fn store_save_settings(settings: Value) -> R<Value> {
    Ok(store::save_settings(settings))
}

// ---------------------------------------------------------------- 导入的阅读字体
#[tauri::command]
async fn font_list() -> R<Value> {
    Ok(fonts::list())
}

/// 弹出系统选择框导入一个字体文件，取消时返回 null
#[tauri::command]
async fn font_import<Rt: tauri::Runtime>(app: tauri::AppHandle<Rt>) -> R<Value> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("导入字体").add_filter("字体", &fonts::EXTS).pick_file(move |p| {
        let _ = tx.send(p);
    });
    let Some(path) = rx.await.map_err(|e| e.to_string())? else { return Ok(Value::Null) };
    fonts::import(&path.into_path().map_err(|e| e.to_string())?)
}

/// 字体文件原样传给前端（ArrayBuffer），不走 JSON
#[tauri::command]
async fn font_data(id: String) -> R<tauri::ipc::Response> {
    fonts::data(&id).map(tauri::ipc::Response::new)
}

#[tauri::command]
async fn font_remove(id: String) -> R<Value> {
    fonts::remove(&id)
}

// ---------------------------------------------------------------- 番茄账号
#[tauri::command]
async fn account_get_qrcode() -> R<Value> {
    account::get_qrcode().await
}

#[tauri::command]
async fn account_check_qrcode(token: String) -> R<Value> {
    account::check_qrcode(&token).await
}

#[tauri::command]
async fn account_get_user() -> R<Value> {
    Ok(account::get_user().await)
}

#[tauri::command]
async fn account_logout() -> R<()> {
    account::logout().await;
    Ok(())
}

#[tauri::command]
async fn account_get_cloud_shelf() -> R<Value> {
    let mut shelf = account::get_cloud_shelf().await?;
    enrich_books(&mut shelf).await;
    Ok(shelf)
}

/// 阅读历史：含没加入书架、只点开过封面的书，按阅读时间倒序
#[tauri::command]
async fn account_history() -> R<Value> {
    let mut list = account::get_read_history().await?;
    enrich_books(&mut list).await;
    Ok(list)
}

/// 网页详情里查到的作者等字段，本次运行内记住：历史一次上百本，每次同步都重查书页太慢
static AUTHOR_MEMO: std::sync::Mutex<Option<HashMap<String, Value>>> = std::sync::Mutex::new(None);

/// 书架详情接口不带作者：先用本地书架与已查过的缓存，缺的再并发查网页详情补全；失败不影响列表本身
async fn enrich_books(list: &mut Value) {
    let Some(items) = list.as_array_mut() else { return };
    let mut cached: HashMap<String, Value> = AUTHOR_MEMO.lock().unwrap().clone().unwrap_or_default();
    if let Some(a) = store::get_bookshelf().as_array() {
        cached.extend(a.iter().map(|i| (str_of(&i["book"]["id"]), i["book"].clone())));
    }
    for item in items.iter_mut() {
        let book = &mut item["book"];
        let Some(c) = cached.get(&str_of(&book["id"])) else { continue };
        if truthy(&c["author"]) {
            if !truthy(&book["author"]) {
                book["author"] = c["author"].clone();
            }
            if !truthy(&book["category"]) {
                book["category"] = if truthy(&c["category"]) { c["category"].clone() } else { json!("") };
            }
            if !truthy(&book["wordCount"]) {
                book["wordCount"] = if truthy(&c["wordCount"]) { c["wordCount"].clone() } else { json!(0) };
            }
        }
    }

    let queue: VecDeque<String> = items
        .iter()
        .filter(|i| !truthy(&i["book"]["author"]))
        .map(|i| str_of(&i["book"]["id"]))
        .collect();
    let queue = Arc::new(Mutex::new(queue));
    let details: Arc<Mutex<HashMap<String, Value>>> = Arc::new(Mutex::new(HashMap::new()));
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let (queue, details) = (queue.clone(), details.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    let Some(id) = queue.lock().await.pop_front() else { break };
                    let d = webapi::get_book_detail(&id).await;
                    if truthy(&d) {
                        details.lock().await.insert(id, d);
                    }
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.await;
    }
    let details = details.lock().await;
    let mut memo = AUTHOR_MEMO.lock().unwrap();
    let memo = memo.get_or_insert_with(HashMap::new);
    for item in items.iter_mut() {
        let book = &mut item["book"];
        let Some(d) = details.get(&str_of(&book["id"])) else { continue };
        book["author"] = if truthy(&d["author"]) { d["author"].clone() } else { json!("") };
        for k in ["category", "wordCount", "latestChapter"] {
            if !truthy(&book[k]) {
                book[k] = if truthy(&d[k]) { d[k].clone() } else if k == "wordCount" { json!(0) } else { json!("") };
            }
        }
        memo.insert(str_of(&book["id"]), json!({ "author": d["author"], "category": d["category"], "wordCount": d["wordCount"] }));
    }
}

#[tauri::command]
async fn account_add_to_cloud_shelf(book_id: String) -> R<()> {
    account::add_to_cloud_shelf(&book_id).await
}

#[tauri::command]
async fn account_remove_from_cloud_shelf(book_id: String) -> R<()> {
    account::remove_from_cloud_shelf(&book_id).await
}

#[tauri::command]
async fn account_update_cloud_progress(book_id: String, item_id: String, index: i64, progress: f64) -> R<()> {
    account::update_cloud_progress(&book_id, &item_id, index, progress).await
}

// ---------------------------------------------------------------- 外观
/// 窗口底色与页面主题一致，避免启动和切换明暗时闪一下别的颜色
fn paint_window(window: &WebviewWindow) {
    let dark = match store::get_appearance().as_str() {
        "dark" => true,
        "light" => false,
        _ => window.theme().map(|t| t == Theme::Dark).unwrap_or(false),
    };
    let color = if dark { tauri::window::Color(0x26, 0x26, 0x24, 0xFF) } else { tauri::window::Color(0xFA, 0xF9, 0xF5, 0xFF) };
    let _ = window.set_background_color(Some(color));
}

fn apply_appearance(app: &tauri::AppHandle, mode: &str) {
    // 外观模式交给系统主题，页面里的 prefers-color-scheme 会跟着变
    let theme = match mode {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    };
    app.set_theme(theme);
    if let Some(w) = app.get_webview_window("main") {
        paint_window(&w);
    }
}

// ---------------------------------------------------------------- 摸鱼窗口 / 老板键
#[tauri::command]
async fn app_get_boss_key() -> R<Value> {
    Ok(bosskey::status())
}

#[tauri::command]
async fn app_set_boss_key(app: tauri::AppHandle, accelerator: String) -> R<Value> {
    bosskey::set(&app, &accelerator)
}

#[tauri::command]
async fn moyu_open(app: tauri::AppHandle, book_id: String, chapter_id: String, para: i64) -> R<()> {
    moyu::open(app, book_id, chapter_id, para).await
}

#[tauri::command]
async fn moyu_close(app: tauri::AppHandle, chapter_id: String, para: i64) -> R<()> {
    moyu::close(&app, chapter_id, para)
}

#[tauri::command]
async fn moyu_get_prefs() -> R<Value> {
    Ok(store::get_moyu())
}

#[tauri::command]
async fn moyu_save_prefs(patch: Value) -> R<Value> {
    Ok(store::save_moyu(patch))
}

/// 在访达/资源管理器里选中日志文件，用户反馈问题时直接拖给开发者
#[tauri::command]
async fn app_open_log_dir(app: tauri::AppHandle) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    // 顺手写一行，保证文件存在，选中时不会扑空
    crate::applog!("打开日志文件夹 v{}", env!("CARGO_PKG_VERSION"));
    app.opener().reveal_item_in_dir(applog::dir().join("app.log")).map_err(|e| e.to_string())
}

#[tauri::command]
async fn app_get_appearance() -> R<String> {
    Ok(store::get_appearance())
}

#[tauri::command]
async fn app_set_appearance(app: tauri::AppHandle, mode: String) -> R<String> {
    let saved = store::save_appearance(&mode)?;
    apply_appearance(&app, &saved);
    Ok(saved)
}

macro_rules! handlers {
    ($($extra:ident),*) => {
        tauri::generate_handler![
            api_search,
            api_book_detail,
            api_chapters,
            api_chapter_content,
            offline_start,
            offline_pause,
            offline_delete,
            offline_status,
            offline_list,
            comment_stats,
            comment_list,
            comment_replies,
            comment_add,
            comment_reply,
            comment_digg,
            comment_emojis,
            audio_tones,
            audio_play_info,
            audio_timepoints,
            audio_narration,
            app_log,
            drama_play_info,
            drama_danmaku,
            drama_rank,
            drama_search,
            drama_series,
            api_categories,
            api_ranking,
            api_rank_boards,
            api_rank_board,
            api_channel,
            api_channel_rank,
            store_get_bookshelf,
            store_add_to_bookshelf,
            store_remove_from_bookshelf,
            store_update_bookshelf_item,
            store_replace_bookshelf,
            store_get_shelf_groups,
            store_save_shelf_groups,
            store_get_bookmarks,
            store_save_bookmarks,
            app_get_boss_key,
            moyu_get_prefs,
            moyu_save_prefs,
            store_get_settings,
            store_save_settings,
            font_list,
            font_import,
            font_data,
            font_remove,
            account_get_qrcode,
            account_check_qrcode,
            account_get_user,
            account_logout,
            account_get_cloud_shelf,
            account_history,
            account_add_to_cloud_shelf,
            account_remove_from_cloud_shelf,
            account_update_cloud_progress,
            app_get_appearance,
            $($extra),*
        ]
    };
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(Arc::new(AppApi::new()))
        // 短剧分集流在这里解密后交给 <video>
        .register_asynchronous_uri_scheme_protocol(hongguo::SCHEME, |_ctx, req, responder| {
            tauri::async_runtime::spawn(async move { responder.respond(hongguo::serve(req).await) });
        })
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            util::init_root(root.clone());
            crate::applog!("启动 v{} {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
            // 旧版（Electron）的数据目录叫 fanqie-desktop，与新目录同级
            if let Some(parent) = root.parent() {
                store::migrate_legacy(&parent.join("fanqie-desktop").join("data"));
            }

            let handle = app.handle().clone();
            apply_appearance(&handle, &store::get_appearance());
            if let Some(window) = app.get_webview_window("main") {
                let w = window.clone();
                window.on_window_event(move |event| {
                    if matches!(event, WindowEvent::ThemeChanged(_)) {
                        paint_window(&w);
                    }
                });
            }

            // 网络预热放在后台：设备注册提前做完，再用书架上最近在读的一章验一下设备还能不能取正文
            let api = app.state::<Arc<AppApi>>().inner().clone();
            tauri::async_runtime::spawn(async move {
                api.warm().await;
                let shelf = store::get_bookshelf();
                let latest = shelf
                    .as_array()
                    .and_then(|a| a.iter().filter(|b| truthy(&b["lastReadChapterId"])).max_by_key(|b| str_of(&b["updatedAt"])));
                if let Some(item) = latest {
                    chapters::warm_up(api, &str_of(&item["lastReadChapterId"]), &str_of(&item["book"]["id"])).await;
                }
            });

            bosskey::register(&handle);
            std::thread::spawn(chapters::prune);
            updater::check(handle);
            Ok(())
        })
        .invoke_handler(handlers!(app_set_appearance, app_set_boss_key, app_open_log_dir, moyu_open, moyu_close))
        .run(tauri::generate_context!())
        .expect("启动失败");
}

#[cfg(test)]
mod ipc_test {
    use super::*;
    use tauri::test::{mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;

    fn invoke(webview: &tauri::WebviewWindow<tauri::test::MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
        tauri::test::get_ipc_response(
            webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.to_string(),
            },
        )
        .map(|b| b.deserialize::<Value>().unwrap())
    }

    /// native.ts 里每个命令传的参数名，必须和 Rust 命令签名（snake_case → camelCase）一一对应：
    /// 不带任何参数调用，错误信息会点名缺的第一个参数
    #[test]
    fn 前端参数名与命令签名一致() {
        let dir = std::env::temp_dir().join(format!("fanqie-ipc-{}", std::process::id()));
        util::init_root(dir.clone());
        let app = mock_builder()
            .manage(Arc::new(AppApi::new()))
            .invoke_handler(handlers!())
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();

        // 命令 → 第一个必填参数（前端传的名字）
        let first_required = [
            ("api_search", "query"), ("api_book_detail", "bookId"), ("api_chapters", "bookId"),
            ("api_chapter_content", "itemId"), ("offline_start", "bookId"), ("offline_pause", "bookId"),
            ("offline_delete", "bookId"), ("offline_status", "bookId"), ("comment_stats", "itemId"), ("comment_list", "itemId"),
            ("comment_replies", "commentId"), ("comment_add", "itemId"), ("comment_reply", "itemId"),
            ("comment_digg", "bookId"), ("audio_tones", "bookId"), ("audio_play_info", "itemId"),
            ("audio_timepoints", "bookId"), ("audio_narration", "bookId"), ("drama_play_info", "videoId"), ("drama_danmaku", "seriesId"), ("drama_search", "query"), ("drama_series", "seriesId"),
            ("store_add_to_bookshelf", "item"), ("store_remove_from_bookshelf", "bookId"),
            ("store_update_bookshelf_item", "bookId"), ("store_replace_bookshelf", "items"), ("store_save_shelf_groups", "groups"),
            ("store_save_settings", "settings"), ("store_get_bookmarks", "bookId"), ("store_save_bookmarks", "bookId"), ("moyu_save_prefs", "patch"), ("account_check_qrcode", "token"),
            ("account_add_to_cloud_shelf", "bookId"), ("account_remove_from_cloud_shelf", "bookId"),
            ("account_update_cloud_progress", "bookId"), ("font_data", "id"), ("font_remove", "id"),
        ];
        for (cmd, key) in first_required {
            let err = invoke(&webview, cmd, json!({})).expect_err(cmd);
            assert!(err.to_string().contains(key), "{cmd} 的错误应点名 {key}，实际：{err}");
        }

        // 后面几个参数名：补齐前面的，逐个核对
        let all = [
            ("comment_list", vec!["itemId", "bookId", "paraIndex"]),
            ("comment_add", vec!["itemId", "bookId", "paraIndex", "paraText", "text"]),
            ("comment_reply", vec!["itemId", "bookId", "paraIndex", "paraText", "rootId", "toUserId", "text"]),
            ("comment_digg", vec!["bookId", "id", "like", "isReply"]),
            ("audio_play_info", vec!["itemId", "toneId"]),
            ("audio_timepoints", vec!["bookId", "itemId", "toneId"]),
            ("audio_narration", vec!["bookId", "itemId", "abookId"]),
            ("store_update_bookshelf_item", vec!["bookId", "data"]),
            ("account_update_cloud_progress", vec!["bookId", "itemId", "index", "progress"]),
        ];
        for (cmd, keys) in all {
            let mut body = serde_json::Map::new();
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    // 前一个键补上，错误应推进到下一个键
                    let prev = keys[i - 1];
                    let v = match prev {
                        "paraIndex" | "index" => json!(1),
                        "like" | "isReply" => json!(true),
                        "progress" => json!(0.5),
                        "data" => json!({}),
                        "toneId" => json!(1),
                        _ => json!("x"),
                    };
                    body.insert(prev.to_string(), v);
                }
                let err = invoke(&webview, cmd, Value::Object(body.clone())).expect_err(cmd);
                assert!(err.to_string().contains(k), "{cmd}：缺 {k} 时错误应点名它，实际：{err}");
            }
        }

        // 本地存储命令端到端走一遍
        let item = json!({ "book": { "id": "42", "title": "测试" }, "progress": 0 });
        let shelf = invoke(&webview, "store_add_to_bookshelf", json!({ "item": item })).unwrap();
        assert_eq!(shelf[0]["book"]["id"], "42");
        let shelf = invoke(&webview, "store_update_bookshelf_item", json!({ "bookId": "42", "data": { "progress": 0.5 } })).unwrap();
        assert_eq!(shelf[0]["progress"], 0.5);
        assert!(shelf[0]["updatedAt"].as_str().unwrap().ends_with('Z'));
        let shelf = invoke(&webview, "store_remove_from_bookshelf", json!({ "bookId": "42" })).unwrap();
        assert_eq!(shelf, json!([]));
        assert_eq!(invoke(&webview, "store_get_shelf_groups", json!({})).unwrap(), json!({ "groups": [], "books": {} }));
        let groups = json!({ "groups": [{ "id": "g1", "name": "追更" }], "books": { "42": "g1" } });
        invoke(&webview, "store_save_shelf_groups", json!({ "groups": groups })).unwrap();
        assert_eq!(invoke(&webview, "store_get_shelf_groups", json!({})).unwrap(), groups);
        let marks = json!([{ "chapterId": "1", "para": 2 }]);
        invoke(&webview, "store_save_bookmarks", json!({ "bookId": "42", "list": marks })).unwrap();
        assert_eq!(invoke(&webview, "store_get_bookmarks", json!({ "bookId": "42" })).unwrap(), marks);
        invoke(&webview, "store_save_bookmarks", json!({ "bookId": "42", "list": [] })).unwrap();
        assert_eq!(invoke(&webview, "store_get_bookmarks", json!({ "bookId": "42" })).unwrap(), json!([]));
        let prefs = invoke(&webview, "moyu_save_prefs", json!({ "patch": { "fontSize": 20 } })).unwrap();
        assert_eq!((prefs["fontSize"].clone(), prefs["color"].clone()), (json!(20), json!("dark")));
        let settings = invoke(&webview, "store_get_settings", json!({})).unwrap();
        assert_eq!(settings["fontSize"], 18);
        assert_eq!(invoke(&webview, "api_categories", json!({})).unwrap()[0]["name"], "男频");

        // 导入字体：选择框没法在测试里点，直接调导入，再走命令读清单、删除
        let src = dir.join("霞鹜文楷.TTF");
        std::fs::write(&src, b"fake-font").unwrap();
        assert!(fonts::import(&dir.join("x.ttc")).is_err());
        let font = fonts::import(&src).unwrap();
        assert_eq!(font["name"], "霞鹜文楷");
        let id = str_of(&font["id"]);
        assert_eq!(invoke(&webview, "font_list", json!({})).unwrap(), json!([font]));
        assert_eq!(fonts::data(&id).unwrap(), b"fake-font");
        assert!(fonts::data("../bookshelf").is_err());
        assert_eq!(invoke(&webview, "font_remove", json!({ "id": id })).unwrap(), json!([]));
        assert!(fonts::data(&id).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
