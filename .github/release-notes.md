## 更新内容

### 问题修复

- **听书听完一章后报「听书接口返回空响应」**：匿名设备注册几分钟后就拿不到播放地址，长章节听完自动接下一章时必然失败，只能重开应用。现在听书单独使用一台设备，过期后会自动换新设备重试，可以一直连续听下去（[aea8d82](https://github.com/MoYiC6/fanqie-desktop/commit/aea8d82)）
- **翻页模式开启听书后重新分页**：开启听书时，翻页模式的每页会少排几行、底部留白、总页数变多。现在只有滚动模式会给听书条让出底部空间（[debef8a](https://github.com/MoYiC6/fanqie-desktop/commit/debef8a)）

### 体验优化

- **听书条自动隐藏**：播放中鼠标静止 3 秒后，听书条会自动滑出；鼠标移到窗口底部、点击或悬停时再显示。暂停、出错或打开下拉框时不会收起（[ddd08ac](https://github.com/MoYiC6/fanqie-desktop/commit/ddd08ac)）

> 1.2.1 及以后的版本会在应用内自动更新到这一版；1.2.0 及更早版本需要手动下载安装一次。

## 下载

| 系统 | 文件 |
| --- | --- |
| macOS（Apple 芯片） | `*-mac-arm64.dmg` |
| macOS（Intel） | `*-mac-x64.dmg` |
| Windows | `*-win-x64.exe` |
| Linux | `*-linux-x86_64.AppImage` |

## 首次打开

安装包没有用 Apple / 微软的开发者证书签名，首次打开需要手动放行：

- **macOS**：提示"无法验证开发者"时，在「系统设置 → 隐私与安全性」里点"仍要打开"。如果提示"已损坏，无法打开"，在终端执行 `xattr -cr /Applications/番茄小说.app`。
- **Windows**：SmartScreen 拦截时，点"更多信息 → 仍要运行"。
- **Linux**：执行 `chmod +x fanqie-desktop-*.AppImage` 后运行。

装好之后不用再手动下载新版：应用启动时会检查更新，确认后在后台下载安装，重启即生效（v1.2.1 起）。

## 免责声明

本项目是非官方第三方客户端，仅供学习与技术研究，严禁商用。使用前请阅读 [免责声明](https://github.com/MoYiC6/fanqie-desktop/blob/main/DISCLAIMER.md)。
