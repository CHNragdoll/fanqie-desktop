import { useEffect, useState } from 'react';
import { CloudDownloadOutlined, DeleteOutlined, PauseOutlined } from '@ant-design/icons';
import { useOffline } from '@/stores/offline';

interface Props {
  bookId: string;
  chapterCount: number;
}

/** 离线下载按钮和提示。下载在后台跑，进度从共享 store 里读，详情页和阅读页抽屉共用 */
export function OfflineButton({ bookId, chapterCount, onError }: Props & { onError: (msg: string) => void }) {
  const offline = useOffline((s) => s.map[bookId]);
  const offlineStore = useOffline();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    useOffline.getState().ensure();
  }, []);

  const run = (action: (bookId: string) => Promise<void>) => {
    onError('');
    setBusy(true);
    action(bookId)
      .catch((e) => onError(e instanceof Error ? e.message : String(e)))
      .finally(() => setBusy(false));
  };

  const deleteOffline = (
    <button
      className="btn-secondary offline-done"
      onClick={() => run(offlineStore.remove)}
      disabled={busy}
      title="删除已下载的章节"
    >
      <DeleteOutlined />
    </button>
  );

  // 几种形态：没下过 / 下载中（点了暂停）/ 暂停或出错（点了继续）/ 下完（连载有新章时可补下）
  if (!offline) {
    return (
      <button
        className="btn-secondary"
        onClick={() => run(offlineStore.start)}
        disabled={busy || chapterCount === 0}
      >
        <CloudDownloadOutlined /> {busy ? '准备中…' : '下载离线'}
      </button>
    );
  }
  if (offline.state === 'downloading') {
    return (
      <button className="btn-secondary offline-progress" onClick={() => run(offlineStore.pause)} title="点击暂停">
        <PauseOutlined />
        <span className="offline-bar">
          <span className="offline-bar-fill" style={{ width: `${offline.percent}%` }} />
        </span>
        <span className="offline-text">
          {offline.done} / {offline.total} 章
        </span>
      </button>
    );
  }
  if (offline.state === 'done') {
    // 目录比下载时长，说明连载更新了；重新开始会跳过已存的章节，只补新的
    const fresh = chapterCount - offline.total;
    return (
      <>
        <button
          className="btn-secondary offline-done"
          onClick={() => run(offlineStore.start)}
          disabled={busy || fresh <= 0}
        >
          <CloudDownloadOutlined /> 已离线 {offline.done} 章{fresh > 0 && `，补下新增 ${fresh} 章`}
        </button>
        {deleteOffline}
      </>
    );
  }
  return (
    <>
      <button className="btn-secondary offline-done" onClick={() => run(offlineStore.start)} disabled={busy}>
        <CloudDownloadOutlined /> {offline.state === 'error' ? '下载出错' : '已暂停'} {offline.done} / {offline.total}，继续
      </button>
      {deleteOffline}
    </>
  );
}

/** 按钮下方的提示行 */
export function OfflineHints({ bookId, error }: { bookId: string; error: string }) {
  const offline = useOffline((s) => s.map[bookId]);
  return (
    <>
      {offline?.state === 'done' && offline.failed > 0 && (
        <p className="offline-hint">{offline.failed} 章没取到正文（多半是付费章节），其余已保存在本地</p>
      )}
      {offline?.state === 'error' && offline.error && <p className="offline-hint error">{offline.error}</p>}
      {error && <p className="offline-hint error">{error}</p>}
    </>
  );
}
