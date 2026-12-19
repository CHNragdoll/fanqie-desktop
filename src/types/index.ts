/** 书籍信息 */
export interface Book {
  id: string;
  title: string;
  author: string;
  cover: string;
  description: string;
  category: string;
  wordCount: number;
  status: '连载中' | '已完结';
  latestChapter: string;
  /** App 榜单里带的「xx 人在读」原始数，网页接口没有这个字段 */
  readCount?: number;
  /** 漫画（番茄接口 genre 为 1）；旧数据没有这个字段，按小说算 */
  comic?: boolean;
}

/** 首页榜单目录项（tab 用，不含书） */
export interface RankBoardMeta {
  id: string;
  name: string;
  desc: string;
}

/** 一个榜单的书 */
export interface RankBoardResult {
  id: string;
  name: string;
  desc: string;
  books: Book[];
  total: number;
  hasMore: boolean;
}

/** 书城频道（经典、漫画等）里的一个版块；ranks 非空时是可切子榜的排行榜 */
export interface ChannelSection {
  id: string;
  name: string;
  ranks: { algo: number; name: string }[];
  books: Book[];
}

/** 章节信息 */
export interface Chapter {
  id: string;
  title: string;
  bookId: string;
  index: number;
  content?: string;
  isVip: boolean;
}

/** 搜索结果 */
export interface SearchResult {
  books: Book[];
  total: number;
  hasMore: boolean;
}

/** 书架条目 */
export interface BookshelfItem {
  book: Book;
  lastReadChapterId: string;
  lastReadChapterTitle: string;
  /** 章内读到第几段（按正文行序号），只存本地，不同步云端 */
  lastReadParaIndex?: number;
  /** 读到的章在目录里的序号，补传云端进度时要用，只存本地 */
  lastReadIndex?: number;
  /** 本地进度还没成功传到云端，下次同步时补传，只存本地 */
  cloudPending?: boolean;
  /** 总章数：登录时取自云书架，读书时也会记下 */
  chapterCount?: number;
  /** 最新一章的更新时间，只有云书架给 */
  lastChapterAt?: string;
  progress: number;
  addedAt: string;
  updatedAt: string;
}

/** 全应用外观模式 */
export type Appearance = 'system' | 'light' | 'dark';

/** 老板键：accelerator 为空串表示关掉；设了但 registered 为 false 多半是被其他 App 占用 */
export interface BossKey {
  accelerator: string;
  registered: boolean;
}

/** 阅读器主题：auto 跟随应用明暗，其余为固定主题，颜色定义在 index.css */
export type ReaderThemeId = 'auto' | 'ivory' | 'paper' | 'sepia' | 'green' | 'mist' | 'night' | 'ink';

/** 阅读器正文字体：内置三种，或导入的字体 custom:<id> */
export type ReaderFontId = 'serif' | 'sans' | 'kai' | `custom:${string}`;

/** 用户导入的字体 */
export interface CustomFont {
  id: string;
  name: string;
}

/** 阅读模式 */
export type ReadingMode = 'scroll' | 'page';

/** 阅读器设置 */
/** 书架分组：只存本地，books 记每本书所在的分组，不在里面的算未分组 */
export interface ShelfGroups {
  groups: { id: string; name: string }[];
  books: Record<string, string>;
}

/** 书签：记到某章某一段（原始行号），只存本地 */
export interface Bookmark {
  chapterId: string;
  chapterTitle: string;
  para: number;
  /** 段首摘录 */
  excerpt: string;
  createdAt: number;
}

export type ComicMode = 'scroll' | 'single' | 'double';

export interface ReaderSettings {
  fontSize: number;
  lineHeight: number;
  pageWidth: number;
  /** 漫画版心宽度（px），0 表示适应屏高：按 9:16 的条漫比例让一格正好占满一屏 */
  comicWidth: number;
  /** 按页画的漫画的看法：纵向连续滚动，或一次一页、左右两页并排。条漫切片的书不看这一项，固定连续滚动 */
  comicMode: ComicMode;
  /** 页漫从右往左翻（日漫顺序），只在单页 / 双页下起作用 */
  comicRtl: boolean;
  theme: ReaderThemeId;
  fontFamily: ReaderFontId;
  readingMode: ReadingMode;
  /** 段间距，单位 em */
  paraSpacing: number;
  /** 段首空两字 */
  indent: boolean;
}

/** 番茄账号 */
export interface FanqieUser {
  id: string;
  name: string;
  avatar: string;
  isVip: boolean;
}

/** 扫码状态 */
export interface QrcodeStatus {
  status: 'new' | 'scanned' | 'expired' | 'success' | 'error';
  user?: FanqieUser | null;
  message?: string;
}

/** 漫画的一格图片；宽高用来在图片到达前占好位置，分页和恢复位置不会跳 */
export interface ComicImage {
  url: string;
  width: number;
  height: number;
}

/** 章节正文；paraIdx 与 content 按行一一对应，是段评用的段落序号。漫画章节没有文字，只有 images */
export interface ChapterContent {
  content: string;
  fontCss: string;
  paraIdx?: number[];
  images?: ComicImage[];
  /** App 接口没取到、退回网页版的内容，多半只有开头一段 */
  partial?: boolean;
}

/** 听书音色：AI 朗读的 key 是音色 id，真人主播的 key 是 abook:有声书 id */
export interface AudioTone {
  key: string;
  kind: 'tts' | 'narrator';
  title: string;
  /** 官方的一句话介绍，如"自然流畅" */
  description: string;
}

/** 听书时间轴里的一句：para 是段评同款段落 idx，10000 表示标题；时间为毫秒 */
export interface AudioTimepoint {
  start: number;
  end: number;
  para: number;
}

/** 真人主播一章的音频，及每段在音频里的时间 */
export interface AudioNarration {
  url: string;
  backupUrl: string;
  points: AudioTimepoint[];
}

/** 短剧一集的一档清晰度 */
export interface DramaStream {
  definition: string;
  quality: string;
  codec: string;
  width: number;
  height: number;
  bitrate: number;
  size: number;
  /** 交给 <video> 的地址：后端按 Range 回源并解密 */
  src: string;
  /** CDN 原始地址（加密的，不能直接播） */
  url: string;
  backupUrl: string;
}

/** 一条弹幕；文本里的 [送花] 这类是表情代码 */
export interface DramaDanmaku {
  id: string;
  text: string;
  /** 在本集里出现的时间（毫秒） */
  offsetMs: number;
  likes: number;
  plusOnes: number;
}

/** 一段弹幕。hasMore 时用 nextMs + cursor 接着拉；拖动进度后用新位置、空 cursor 重新拉 */
export interface DramaDanmakuPage {
  items: DramaDanmaku[];
  startMs: number;
  endMs: number;
  /** 服务端统计的本集弹幕总数，实际只下发其中一小部分 */
  total: number;
  hasMore: boolean;
  nextMs: number;
  cursor: string;
}

/** 短剧一集的播放信息，streams 按清晰度从高到低 */
export interface DramaPlayInfo {
  videoId: string;
  duration: number | null;
  expiresAt: number | null;
  streams: DramaStream[];
  audioUrl: string;
  key: string | null;
  keyVersion: string | null;
}

/** 榜单、搜索里的一部短剧 */
export interface DramaSummary {
  id: string;
  title: string;
  cover: string;
  episodeCount: number;
  vertical: boolean;
  /** 评分，可能为空 */
  score: string;
  subTitle: string;
  categories: string[];
  /** 「都市爱情」这类题材标签 */
  kind: string;
  actors: string[];
  /** 「5289万热度」这类推荐语 */
  heat: string;
  intro: string;
  copyright: string;
  firstVideoId: string;
}

/** 榜单的一档选项：大类（真人剧、漫剧等）下面挂着子榜 */
export interface DramaRankContent {
  id: string;
  name: string;
  selected: boolean;
  boards: { id: string; name: string; selected: boolean }[];
}

/** 榜单一页。翻页时带上 nextOffset、session 和已经展示过的剧 id */
export interface DramaRankPage {
  contents: DramaRankContent[];
  items: DramaSummary[];
  hasMore: boolean;
  nextOffset: number;
  session: string;
}

export interface DramaSearchPage {
  items: DramaSummary[];
  hasMore: boolean;
  nextOffset: number;
}

export interface DramaEpisode {
  videoId: string;
  index: number;
  /** 秒 */
  duration: number;
  vertical: boolean;
  cover: string;
  disabled: boolean;
}

/** 剧集详情与全部分集（按集数排好） */
export interface DramaSeries {
  id: string;
  title: string;
  intro: string;
  cover: string;
  episodeCount: number;
  finished: boolean;
  subTitles: string[];
  categories: string[];
  playCount: number;
  followCount: number;
  color: string;
  episodes: DramaEpisode[];
}

/** 段评或回复 */
export interface ParaComment {
  id: string;
  isReply: boolean;
  userId: string;
  serviceId: number;
  /** 当前登录账号是否赞过 */
  liked: boolean;
  text: string;
  /** 评论配图：thumb 是缩略图，url 是原图 */
  images: { thumb: string; url: string; width: number; height: number }[];
  time: number;
  userName: string;
  avatar: string;
  /** 上游 user_tag.is_author；平台作家也会为真，不等于当前书作者 */
  isAuthor: boolean;
  /** 按 creator_id 判定的本书作者；上游没给 creator_id 时缺省 */
  isBookAuthor?: boolean;
  isVip: boolean;
  titles: string[];
  diggCount: number;
  replyCount: number;
  authorLiked: boolean;
  replyTo: string;
}

export interface CommentPage {
  comments: ParaComment[];
  cursor: string;
  hasMore: boolean;
  total: number;
}

export interface ReplyPage {
  replies: ParaComment[];
  cursor: string;
  hasMore: boolean;
}

/** 一本书的离线下载状态 */
export interface OfflineItem {
  bookId: string;
  title: string;
  author: string;
  cover: string;
  /** paused 也包括上次没下完就退出了的 */
  state: 'downloading' | 'paused' | 'done' | 'error';
  /** 要下的章节数 */
  total: number;
  /** 已存到本地的章节数 */
  done: number;
  /** 取不到正文的章数（多半是没买的付费章） */
  failed: number;
  /** 0~100，按 done / total 算 */
  percent: number;
  error: string;
  updatedAt: number;
}

/** 摸鱼窗口的位置大小和外观；opacity 是底色不透明度 0~0.6，color 是文字颜色 */
export interface MoyuPrefs {
  bounds: { x: number; y: number; width: number; height: number } | null;
  opacity: number;
  fontSize: number;
  color: 'light' | 'dark';
}
