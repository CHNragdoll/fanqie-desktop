import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { ReloadOutlined, SyncOutlined } from '@ant-design/icons';
import { Dropdown, Segmented, type MenuProps } from 'antd';
import { useBookshelf } from '@/stores/bookshelf';
import { useShelfGroups } from '@/stores/shelfGroups';
import { useAccount } from '@/stores/account';
import { useOffline } from '@/stores/offline';
import * as api from '@/services/api';
import type { BookshelfItem } from '@/types';
import GroupBar, { UNGROUPED, useNamePrompt } from './GroupBar';

// 选项卡：加一栏只需在这里加一行，再按 tab 分支渲染内容
const TABS = [
  { key: 'shelf', label: '书架' },
  { key: 'history', label: '历史' },
  { key: 'offline', label: '离线' },
] as const;
type Tab = (typeof TABS)[number]['key'];

// 书架按类型筛：'' 全部，其余按 book.comic 区分
const KINDS = [
  { value: '', label: '全部' },
  { value: 'novel', label: '小说' },
  { value: 'comic', label: '漫画' },
] as const;
type Kind = (typeof KINDS)[number]['value'];

// 历史缓存在本地，进页面先出上次的结果再后台更新，不用每次白等几秒
const HIST_CACHE_KEY = 'fanqie.history.v1';
const HIST_CACHE_LIMIT = 600;
// 刚同步过的 60 秒内来回切选项卡不再重拉
const HIST_FRESH_MS = 60000;
// 估算一次全量同步的耗时，用来推动进度条
const ESTIMATED_SYNC_MS = 3500;

const errText = (e: unknown) => (e instanceof Error ? e.message : String(e)).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');

// 按账号存：换号登录时不会先闪出上一个人的历史
function readHistCache(uid: string): { items: BookshelfItem[]; at: number } {
  try {
    const raw = JSON.parse(localStorage.getItem(HIST_CACHE_KEY) || 'null');
    if (!raw || raw.uid !== uid || !Array.isArray(raw.items)) return { items: [], at: 0 };
    return { items: raw.items as BookshelfItem[], at: Number(raw.at) || 0 };
  } catch {
    return { items: [], at: 0 };
  }
}

function writeHistCache(uid: string, items: BookshelfItem[]) {
  try {
    localStorage.setItem(HIST_CACHE_KEY, JSON.stringify({ uid, at: Date.now(), items: items.slice(0, HIST_CACHE_LIMIT) }));
  } catch {
    /* 存不下就算了，只是少了秒开 */
  }
}

/** 2026-11-29T18:29:14Z → 今天 18:29 / 昨天 18:29 / 11-27 18:29 / 2025-11-27 */
function whenText(iso: string): string {
  const t = Date.parse(iso);
  if (!t) return '';
  const d = new Date(t);
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, '0');
  const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  if (d.toDateString() === now.toDateString()) return `今天 ${hm}`;
  const y = new Date(now.getTime() - 86400000);
  if (d.toDateString() === y.toDateString()) return `昨天 ${hm}`;
  if (d.getFullYear() === now.getFullYear()) return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${hm}`;
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export default function Bookshelf() {
  const { items, loading, syncing, load, sync, remove } = useBookshelf();
  const { user, ready, openLogin } = useAccount();
  const nav = useNavigate();
  const [params, setParams] = useSearchParams();
  // 选项卡放在 URL 里，从书里返回时还停在原来那一栏
  const tab: Tab = TABS.find((t) => t.key === params.get('tab'))?.key ?? 'shelf';
  const setTab = (next: Tab) => setParams(next === 'shelf' ? {} : { tab: next }, { replace: true });

  const [hist, setHist] = useState<BookshelfItem[]>([]);
  const [histLoading, setHistLoading] = useState(false);
  const [histErr, setHistErr] = useState('');
  // 已拉到 / 总量：后端一次返回全部，按上次的条数估一个进度，别让人对着空白干等
  const [histProgress, setHistProgress] = useState<[number, number]>([0, 0]);
  const histFreshAt = useRef(0);
  const histCountRef = useRef(0);
  // 当前账号放进 ref：同步途中退出或换号时，丢掉旧账号的结果
  const uidRef = useRef('');
  const uid = user?.id ?? '';
  const offline = useOffline();

  useEffect(() => {
    // 离线列表读的是本地文件，切进来时刷一遍；有书在下载时 store 自己会轮询
    const store = useOffline.getState();
    if (tab === 'offline') store.refresh();
    else store.ensure();
  }, [tab]);

  useEffect(() => { load(); }, [load]);

  const shelfGroups = useShelfGroups();
  const [askName, nameModal] = useNamePrompt();
  useEffect(() => { useShelfGroups.getState().load(); }, []);
  // 选中的分组也放在 URL 里；分组被删了就回到「全部」
  const groupParam = params.get('group') ?? '';
  const group = groupParam === UNGROUPED || shelfGroups.groups.some((g) => g.id === groupParam) ? groupParam : '';
  const kind: Kind = KINDS.find((k) => k.value === params.get('kind'))?.value ?? '';
  // 类型和分组各占一个 URL 参数，改一个保留另一个
  const setParam = (key: string, value: string) => {
    const next = new URLSearchParams(params);
    if (value) next.set(key, value);
    else next.delete(key);
    setParams(next, { replace: true });
  };
  const setGroup = (next: string) => setParam('group', next);
  const kindItems = kind ? items.filter((i) => !!i.book.comic === (kind === 'comic')) : items;
  const shown = group ? kindItems.filter((i) => (shelfGroups.books[i.book.id] || UNGROUPED) === group) : kindItems;

  // 书籍卡片的右键菜单：移到分组、移出书架
  const cardMenu = (bookId: string): MenuProps => {
    const current = shelfGroups.books[bookId] || '';
    return {
      items: [
        {
          key: 'move',
          label: '移到分组',
          children: [
            ...shelfGroups.groups.map((g) => ({ key: `g:${g.id}`, label: g.name, disabled: current === g.id })),
            { key: 'g:', label: '未分组', disabled: !current },
            { type: 'divider' as const },
            { key: 'new', label: '新建分组…' },
          ],
        },
        { key: 'remove', label: '移出书架', danger: true },
      ],
      onClick: ({ key }) => {
        if (key.startsWith('g:')) shelfGroups.move(bookId, key.slice(2));
        else if (key === 'new') askName('新建分组', '', async (name) => shelfGroups.move(bookId, await shelfGroups.create(name)));
        else remove(bookId);
      },
    };
  };

  useEffect(() => {
    histCountRef.current = hist.length;
  }, [hist.length]);

  // 账号变化时先换上该账号的本地缓存；要排在下面的同步 effect 前面，好让 60 秒判断用上缓存时间
  useEffect(() => {
    uidRef.current = uid;
    const { items: cached, at } = uid ? readHistCache(uid) : { items: [], at: 0 };
    setHist(cached);
    setHistErr('');
    setHistProgress([cached.length, cached.length]);
    histFreshAt.current = at;
  }, [uid]);

  const syncHistory = useCallback((force = false) => {
    if (!uid) return;
    if (!force && histFreshAt.current && Date.now() - histFreshAt.current < HIST_FRESH_MS) return;
    histFreshAt.current = Date.now();
    setHistLoading(true);
    setHistErr('');
    const total = histCountRef.current;
    const startedAt = Date.now();
    setHistProgress([0, total]);
    const timer = window.setInterval(() => {
      if (!total) return;
      const ratio = Math.min(0.94, (Date.now() - startedAt) / ESTIMATED_SYNC_MS);
      setHistProgress([Math.round(total * ratio), total]);
    }, 120);
    api
      .getReadHistory()
      .then((list) => {
        if (uidRef.current !== uid) return;
        setHist(list);
        setHistProgress([list.length, list.length]);
        writeHistCache(uid, list);
      })
      .catch((e) => {
        if (uidRef.current !== uid) return;
        // 失败了允许马上重试
        histFreshAt.current = 0;
        setHistErr(errText(e));
      })
      .finally(() => {
        window.clearInterval(timer);
        setHistLoading(false);
      });
  }, [uid]);

  // 切到历史（或直接落在历史、登录态刚恢复）时同步一次
  useEffect(() => {
    if (tab === 'history') syncHistory();
  }, [tab, syncHistory]);

  // 番茄的进度接口只给最近十几本：历史里没章节的书，书架上记着读到哪就用书架的
  const histView = useMemo(() => {
    const shelfMap = new Map(items.map((i) => [i.book.id, i]));
    return hist.map((h) => {
      const s = shelfMap.get(h.book.id);
      if (h.lastReadChapterId || !s?.lastReadChapterId) return h;
      return { ...h, lastReadChapterId: s.lastReadChapterId, lastReadChapterTitle: s.lastReadChapterTitle, progress: s.progress };
    });
  }, [hist, items]);

  const tabCount: Partial<Record<Tab, number>> = { shelf: items.length, history: hist.length, offline: offline.items.length };

  const tabs = (
    <div className="category-tabs shelf-tabs">
      {TABS.map((t) => (
        <button key={t.key} className={`category-tab${tab === t.key ? ' active' : ''}`} onClick={() => setTab(t.key)}>
          {t.label}
          {!!tabCount[t.key] && <span className="tab-count">{tabCount[t.key]}</span>}
        </button>
      ))}
      {tab === 'shelf' && items.length > 0 && (
        <Segmented
          className="shelf-kind"
          size="small"
          value={kind}
          onChange={(v) => setParam('kind', v as Kind)}
          options={KINDS.map((k) => ({
            value: k.value,
            label: k.value ? `${k.label} ${items.filter((i) => !!i.book.comic === (k.value === 'comic')).length}` : k.label,
          }))}
        />
      )}
    </div>
  );

  // 没有缓存的首次加载：摆几个骨架卡片，比只写「加载中…」更像在干活
  const skeleton = (
    <div className="book-grid">
      {Array.from({ length: 12 }).map((_, i) => (
        <div className="book-card skeleton-card" key={i} style={{ animationDelay: `${i * 60}ms` }}>
          <div className="skeleton-cover" />
          <div className="skeleton-line" />
          <div className="skeleton-line short" />
        </div>
      ))}
    </div>
  );

  const openItem = (item: BookshelfItem) => {
    if (item.lastReadChapterId) nav(`/reader/${item.book.id}/${item.lastReadChapterId}`);
    else nav(`/book/${item.book.id}`);
  };

  const cover = (item: BookshelfItem) => (
    <img
      className="book-cover"
      src={item.book.cover || undefined}
      alt={item.book.title}
      onError={(e) => {
        (e.target as HTMLImageElement).style.display = 'none';
      }}
    />
  );

  // 卡片左上角的更新角标：上次读完之后出了新章，而且还没读到最后一章
  const updateBadge = (item: BookshelfItem) => {
    const { lastReadChapterId, lastReadIndex, chapterCount, lastChapterAt, updatedAt } = item;
    if (!lastReadChapterId || lastReadIndex == null || !chapterCount || !lastChapterAt) return null;
    return lastChapterAt > updatedAt && lastReadIndex + 1 < chapterCount ? <span className="update-badge">更新</span> : null;
  };

  // 卡片右上角的离线角标：下载中显示百分比，下完显示「离线」
  const offlineBadge = (bookId: string) => {
    const it = offline.map[bookId];
    if (it?.state === 'downloading') return <span className="offline-badge downloading">{it.percent}%</span>;
    if (it?.state === 'done') return <span className="offline-badge">离线</span>;
    return null;
  };

  // ---------- 离线 ----------
  // 下到本地的书：正文和目录都存在本地，断网也能打开
  if (tab === 'offline') {
    const doneCount = offline.items.filter((it) => it.state === 'done').length;
    const stateText = { downloading: '下载中', paused: '已暂停', done: '已下载', error: '出错' } as const;
    return (
      <div>
        <div className="shelf-header">
          <h1 className="page-title">离线书籍</h1>
          <span className="offline-summary">
            {offline.items.length === 0 ? '还没有下载的书' : `${doneCount} 本已下载完成，共 ${offline.items.length} 本`}
          </span>
        </div>
        {tabs}
        {!offline.loaded ? (
          skeleton
        ) : offline.items.length === 0 ? (
          <div className="empty-state">
            <p>还没有离线书籍</p>
            <p>在书籍详情页点「下载离线」，整本正文会存到本地，断网也能读</p>
          </div>
        ) : (
          <div className="book-grid">
            {offline.items.map((it) => (
              <div key={it.bookId} className="book-card bookshelf-card" onClick={() => nav(`/book/${it.bookId}`)}>
                <button
                  className="bookshelf-remove"
                  title="删除离线文件"
                  onClick={(e) => {
                    e.stopPropagation();
                    offline.remove(it.bookId).catch(() => {});
                  }}
                >
                  ×
                </button>
                {offlineBadge(it.bookId)}
                {it.cover ? (
                  <img
                    className="book-cover"
                    src={it.cover}
                    alt={it.title}
                    onError={(e) => {
                      (e.target as HTMLImageElement).style.display = 'none';
                    }}
                  />
                ) : (
                  <div className="offline-cover">
                    <span>{it.title.slice(0, 1) || '书'}</span>
                  </div>
                )}
                <div className="book-title" title={it.title}>{it.title || it.bookId}</div>
                <div className="book-author">
                  {stateText[it.state]}
                  {it.failed > 0 && it.state !== 'downloading' ? ` · ${it.failed} 章未取到` : ''}
                </div>
                <div className="offline-track">
                  <div className="offline-fill" style={{ width: `${it.percent}%` }} />
                </div>
                <div className="bookshelf-progress">
                  {it.done} / {it.total} 章 · {it.percent}%
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    );
  }

  // ---------- 历史 ----------
  if (tab === 'history') {
    // 同步横幅：有缓存时压在列表上方，没有缓存时配骨架当整页的加载态
    const banner = (() => {
      if (!user || !histLoading) return null;
      const [done, total] = histProgress;
      const pct = total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0;
      return (
        <div className="sync-banner">
          <div className="sync-banner-text">
            <span className="sync-dot" />
            正在同步阅读历史
            {total > 0 && (
              <span className="sync-count">
                {done} / {total}
              </span>
            )}
          </div>
          <div className="sync-track">
            <div className="sync-fill" style={{ width: total > 0 ? `${pct}%` : '35%' }} />
          </div>
          <p className="sync-hint">{hist.length ? '下面是上次同步的结果，可以边看边等' : '第一次同步要拉上百本书，大约几秒钟'}</p>
        </div>
      );
    })();

    return (
      <div>
        <div className="shelf-header">
          <h1 className="page-title">阅读历史</h1>
          {user && (
            <button className="shelf-sync" onClick={() => syncHistory(true)} disabled={histLoading}>
              <ReloadOutlined spin={histLoading} />
              {histLoading ? '同步中…' : '重新同步'}
            </button>
          )}
        </div>
        {tabs}
        {histErr && <div className="login-hint error">{histErr}</div>}
        {!ready ? (
          skeleton
        ) : !user ? (
          <div className="empty-state">
            <p>登录后可以看到最近在读的书</p>
            <p>这里的数据来自番茄账号的阅读历史，按阅读时间倒序</p>
            <button className="btn-primary" onClick={openLogin} style={{ marginTop: 12 }}>
              登录番茄账号
            </button>
          </div>
        ) : hist.length === 0 && histLoading ? (
          <>
            {banner}
            {skeleton}
          </>
        ) : hist.length === 0 ? (
          <div className="empty-state">
            <p>还没有阅读记录</p>
            <p>在番茄小说或本客户端里打开过的书都会出现在这里，包括没加入书架、只点开过封面的</p>
          </div>
        ) : (
          <>
            {banner}
            <div className="book-grid">
              {histView.map((item) => (
                <div key={item.book.id} className="book-card bookshelf-card" onClick={() => openItem(item)}>
                  {offlineBadge(item.book.id)}
                  {cover(item)}
                  <div className="book-title" title={item.book.title}>{item.book.title}</div>
                  <div className="book-author">{item.book.author}</div>
                  {/* 没读过正文的书显示「书封页」，点开去详情页 */}
                  <div className={`bookshelf-progress${item.lastReadChapterId ? '' : ' cover-only'}`}>
                    {item.lastReadChapterId ? `读到：${item.lastReadChapterTitle || '上次的位置'}` : '书封页'}
                  </div>
                  <div className="bookshelf-progress">{whenText(item.updatedAt)}</div>
                </div>
              ))}
            </div>
          </>
        )}
      </div>
    );
  }

  // ---------- 书架 ----------
  return (
    <div>
      <div className="shelf-header">
        <h1 className="page-title">我的书架</h1>
        {user ? (
          <button className="shelf-sync" onClick={sync} disabled={syncing}>
            <SyncOutlined spin={syncing} />
            {syncing ? '同步中…' : '已与番茄账号同步'}
          </button>
        ) : (
          <button className="shelf-sync" onClick={openLogin}>
            登录后与番茄小说 App 同步书架
          </button>
        )}
      </div>
      {tabs}
      {!loading && items.length > 0 && <GroupBar items={kindItems} active={group} onSelect={setGroup} ask={askName} />}
      {nameModal}

      {loading ? (
        skeleton
      ) : items.length === 0 ? (
        <div className="empty-state">
          <p>书架空空如也</p>
          <p>去发现或搜索页面添加喜欢的书籍吧</p>
        </div>
      ) : kindItems.length === 0 ? (
        <div className="empty-state">
          <p>书架上还没有{kind === 'comic' ? '漫画' : '小说'}</p>
        </div>
      ) : shown.length === 0 ? (
        <div className="empty-state">
          <p>{group === UNGROUPED ? '书都已经分好组了' : '这个分组还没有书'}</p>
          <p>在「全部」里右键一本书，选「移到分组」</p>
        </div>
      ) : (
        <div className="book-grid">
          {shown.map((item) => (
            <Dropdown key={item.book.id} trigger={['contextMenu']} menu={cardMenu(item.book.id)}>
              <div className="book-card bookshelf-card" onClick={() => openItem(item)}>
                <button
                  className="bookshelf-remove"
                  onClick={(e) => {
                    e.stopPropagation();
                    remove(item.book.id);
                  }}
                >
                  ×
                </button>
                {offlineBadge(item.book.id)}
                {updateBadge(item)}
                {cover(item)}
                <div className="book-title" title={item.book.title}>{item.book.title}</div>
                <div className="book-author">{item.book.author}</div>
                {item.lastReadChapterTitle && (
                  <div className="bookshelf-progress">
                    读到：{item.lastReadChapterTitle}
                  </div>
                )}
                {item.lastReadChapterId && item.lastReadIndex != null && !!item.chapterCount && (
                  <div className="bookshelf-progress">{item.lastReadIndex + 1}/{item.chapterCount} 章</div>
                )}
                {!item.lastReadChapterTitle && item.progress > 0 && (
                  <div className="bookshelf-progress">已读 {Math.round(item.progress * 100)}%</div>
                )}
              </div>
            </Dropdown>
          ))}
        </div>
      )}
    </div>
  );
}
