/// <reference types="vite/client" />

/** 桌面端原生能力，由 src-tauri 的命令实现（src/services/native.ts） */
interface NativeAPI {
  search(query: string, page?: number): Promise<import('./types').SearchResult>;
  bookDetail(bookId: string): Promise<import('./types').Book | null>;
  chapters(bookId: string): Promise<import('./types').Chapter[]>;
  chapterContent(itemId: string, prefetch?: boolean): Promise<import('./types').ChapterContent>;
  /** 开始或继续离线下载整本书，后台进行，立刻返回当前状态 */
  offlineStart(bookId: string): Promise<import('./types').OfflineItem>;
  offlinePause(bookId: string): Promise<import('./types').OfflineItem | null>;
  /** 删除这本书的离线文件 */
  offlineDelete(bookId: string): Promise<void>;
  /** 没下载过返回 null */
  offlineStatus(bookId: string): Promise<import('./types').OfflineItem | null>;
  offlineList(): Promise<import('./types').OfflineItem[]>;
  commentStats(itemId: string): Promise<Record<string, number>>;
  commentList(itemId: string, bookId: string, paraIndex: number, cursor?: string, sort?: number): Promise<import('./types').CommentPage>;
  commentReplies(commentId: string, cursor?: string): Promise<import('./types').ReplyPage>;
  commentAdd(itemId: string, bookId: string, paraIndex: number, paraText: string, text: string): Promise<import('./types').ParaComment>;
  commentReply(itemId: string, bookId: string, paraIndex: number, paraText: string, rootId: string, toUserId: string, text: string, toReplyId?: string): Promise<import('./types').ParaComment>;
  commentDigg(bookId: string, id: string, like: boolean, isReply: boolean, serviceId: number): Promise<void>;
  commentEmojis(): Promise<Record<string, string>>;
  audioTones(bookId: string): Promise<import('./types').AudioTone[]>;
  audioPlayInfo(itemId: string, toneId: number): Promise<{ url: string; backupUrl: string }>;
  audioTimepoints(bookId: string, itemId: string, toneId: number): Promise<import('./types').AudioTimepoint[]>;
  audioNarration(bookId: string, itemId: string, abookId: string): Promise<import('./types').AudioNarration>;
  dramaPlayInfo(videoId: string): Promise<import('./types').DramaPlayInfo>;
  dramaDanmaku(seriesId: string, videoId: string, startMs: number, durationMs: number, cursor: string): Promise<import('./types').DramaDanmakuPage>;
  dramaRank(content: string, board: string, offset: number, session: string, seen: string[]): Promise<import('./types').DramaRankPage>;
  dramaSearch(query: string, offset: number): Promise<import('./types').DramaSearchPage>;
  dramaSeries(seriesId: string): Promise<import('./types').DramaSeries>;
  categories(): Promise<{ id: string; name: string; children: { id: string; name: string }[] }[]>;
  ranking(rankId?: string, page?: number): Promise<import('./types').SearchResult>;
  rankBoards(): Promise<import('./types').RankBoardMeta[]>;
  rankBoard(id: string): Promise<import('./types').RankBoardResult>;
  channel(tabType: number): Promise<import('./types').ChannelSection[]>;
  channelRank(tabType: number, cellId: string, algo: number): Promise<import('./types').Book[]>;

  getBookshelf(): Promise<import('./types').BookshelfItem[]>;
  addToBookshelf(item: import('./types').BookshelfItem): Promise<import('./types').BookshelfItem[]>;
  removeFromBookshelf(bookId: string): Promise<import('./types').BookshelfItem[]>;
  updateBookshelfItem(bookId: string, data: Partial<import('./types').BookshelfItem>): Promise<import('./types').BookshelfItem[]>;

  replaceBookshelf(items: import('./types').BookshelfItem[]): Promise<import('./types').BookshelfItem[]>;
  getShelfGroups(): Promise<import('./types').ShelfGroups>;
  saveShelfGroups(groups: import('./types').ShelfGroups): Promise<import('./types').ShelfGroups>;
  getBookmarks(bookId: string): Promise<import('./types').Bookmark[]>;
  saveBookmarks(bookId: string, list: import('./types').Bookmark[]): Promise<import('./types').Bookmark[]>;

  getQrcode(): Promise<{ token: string; image: string; expireTime: number }>;
  checkQrcode(token: string): Promise<import('./types').QrcodeStatus>;
  getUser(): Promise<import('./types').FanqieUser | null>;
  logout(): Promise<void>;
  getCloudShelf(): Promise<import('./types').BookshelfItem[]>;
  /** 番茄账号的阅读历史（含没加入书架、只点开过封面的书），按阅读时间倒序；lastReadChapterId 为空即书封页 */
  getReadHistory(): Promise<import('./types').BookshelfItem[]>;
  addToCloudShelf(bookId: string): Promise<void>;
  removeFromCloudShelf(bookId: string): Promise<void>;
  updateCloudProgress(bookId: string, itemId: string, index: number, progress: number): Promise<void>;

  getSettings(): Promise<import('./types').ReaderSettings>;
  saveSettings(settings: import('./types').ReaderSettings): Promise<import('./types').ReaderSettings>;
  fontList(): Promise<import('./types').CustomFont[]>;
  /** 弹出选择框导入字体，取消时为 null */
  fontImport(): Promise<import('./types').CustomFont | null>;
  /** 字体文件的原始字节 */
  fontData(id: string): Promise<ArrayBuffer>;
  fontRemove(id: string): Promise<import('./types').CustomFont[]>;
  getAppearance(): Promise<import('./types').Appearance>;
  setAppearance(mode: import('./types').Appearance): Promise<import('./types').Appearance>;
  /** 在访达/资源管理器里选中日志文件 */
  openLogDir(): Promise<void>;
  /** 写一行到 app.log */
  log(text: string): Promise<void>;
  getBossKey(): Promise<import('./types').BossKey>;
  /** 换老板键，空串即关掉；注册不上时抛错并保留原来的 */
  setBossKey(accelerator: string): Promise<import('./types').BossKey>;
  isFullScreen(): Promise<boolean>;
  toggleFullScreen(): Promise<void>;
  /** 打开摸鱼窗口，从这一章的第 para 段接着读，主窗口随之隐藏 */
  openMoyu(bookId: string, chapterId: string, para: number): Promise<void>;
  /** 关闭摸鱼窗口，主窗口回来并收到 onMoyuExit */
  closeMoyu(chapterId: string, para: number): Promise<void>;
  /** 摸鱼窗口：开始拖动（move）或从右下角缩放（resize） */
  startMoyuDrag(mode: 'move' | 'resize'): Promise<void>;
  getMoyuPrefs(): Promise<import('./types').MoyuPrefs>;
  saveMoyuPrefs(patch: Partial<import('./types').MoyuPrefs>): Promise<import('./types').MoyuPrefs>;
  /** 返回取消监听的函数 */
  onMoyuExit(cb: (pos: { chapterId: string; para: number }) => void): () => void;
  /** 返回取消监听的函数 */
  onFullScreenChange(cb: (fullScreen: boolean) => void): () => void;
}

/** package.json 里的版本号，由 vite.config.ts 注入 */
declare const __APP_VERSION__: string;
