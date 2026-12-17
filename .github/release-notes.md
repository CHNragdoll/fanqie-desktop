## 更新内容

### 问题修复

- **翻页模式听书换章后阅读页不跟着走**：听完一章自动接下一章（或手动切章）时，如果下一章已经预加载，阅读页会停在原来的章节。现在跟着听的时候阅读页会同步翻到正在听的章节；如果你翻去了别的章重读，则不会被拉回来（[80ed658](https://github.com/MoYiC6/fanqie-desktop/commit/80ed658)、[7227e52](https://github.com/MoYiC6/fanqie-desktop/commit/7227e52)）
- **段评回复反复展开出现重复**：收起回复后再次展开，会把已经显示的回复再追加一遍。现在再次展开直接显示已加载的回复，翻页加载时也会去掉重复项（[80ed658](https://github.com/MoYiC6/fanqie-desktop/commit/80ed658)）
- **评论里的「作者」标记标错人**：以前所有平台签约作家发的评论都会标「作者」。现在只给这本书的作者标「作者」；「作家 Lv.x」这类身份称号不再重复显示，VIP 和 SVIP 标记也不会同时出现（[80ed658](https://github.com/MoYiC6/fanqie-desktop/commit/80ed658)、[abbd546](https://github.com/MoYiC6/fanqie-desktop/commit/abbd546)）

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
