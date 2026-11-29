<p align="center">
  <img src="https://raw.githubusercontent.com/xueLan-io/sonora/master/src-tauri/icons/128x128@2x.png" width="96" height="96" alt="声屿 Sonora">
</p>

<h1 align="center">声屿 Sonora · 外置组件</h1>

<p align="center">
  在线歌词/封面插件与本地音乐解密后台，独立于
  <a href="https://github.com/xueLan-io/sonora">主仓库</a> 分发。
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Sonora-0.5.24-blue" alt="Sonora 0.5.24">
  <img src="https://img.shields.io/badge/plugin%20ABI-v2-6f42c1" alt="插件 ABI v2">
  <img src="https://img.shields.io/badge/platform-Windows%20x64-blue" alt="Windows x64">
  <img src="https://img.shields.io/badge/license-MIT%20%2B%20GPLv3-green" alt="许可证">
</p>

## 这是什么

主仓库只发布核心播放器。以下组件因第三方版权/服务条款与体积原因单独维护：

| 目录 | 组件 | 作用 | 许可证 |
| --- | --- | --- | --- |
| `plugins/` | `sonora_plugins.dll` | 在线歌词检索/获取、在线封面搜索/下载 | MIT |
| `qkkdecrypt/` | `qkkdecrypt.exe` | 本地加密音乐文件解密 sidecar（QQ / 酷狗 / 酷我 / 网易云） | GPLv3 |

核心缺少这些组件时不会报错：相关入口会置灰并提示，播放、资料库、DSP、投送等功能不受影响。

## 安装

### 1. 在线歌词 / 封面插件

从 [Releases](https://github.com/xueLan-io/sonora-extras/releases) 下载 `sonora_plugins.dll`，放到 `Sonora.exe` 同目录下的 `plugins` 文件夹：

```text
Sonora.exe
plugins\
  sonora_plugins.dll
```

也可以直接放在 `Sonora.exe` 同目录。重启 Sonora，在「设置 → 扩展插件」中应能看到 `sonora-plugins`。

### 2. 本地解密后台

下载 `Sonora-0.5.24-qkkdecrypt-win64.zip`，解压后把 `qkkdecrypt` 文件夹放到 `Sonora.exe` 同目录：

```text
Sonora.exe
qkkdecrypt/
  qkkdecrypt.exe
  _internal/
  ...
```

验证：

```powershell
.\qkkdecrypt\qkkdecrypt.exe --health
```

应输出类似：

```json
{"ok": true, "protocol": 1, "frida": "17.7.3"}
```

解密入口在「资料库 → 更多 → 音乐解密」。

## 从源码构建

### 插件

需要 Rust 1.82+：

```powershell
cd plugins
cargo build --release --locked
# 产物：target\release\sonora_plugins.dll
```

### 解密后台

需要 Python 3.11+（推荐 3.13）和 Windows x64：

```powershell
cd qkkdecrypt
.\build.ps1
# 产物：dist\qkkdecrypt\qkkdecrypt.exe
```

`build.ps1` 会创建 `.venv`、安装 `requirements.txt`，并用 PyInstaller 打包。首次构建需要下载 Frida 等依赖。

## 兼容性

- 当前发布对应 Sonora **0.5.24**，插件 ABI **v2**。
- 核心 0.5.24 仍兼容旧的 ABI v1 插件（无 manifest），但建议使用本仓库的 v2 版本。
- 解密后台通过 JSON 文件协议与核心通信；核心只负责编排、进度和结果展示，不包含解密算法。

## 边界与安全

- 解密后台只处理**本地文件**，不上传音频，不读取账号 Cookie，不内置在线密钥。
- 在线插件只访问公开歌词/封面端点；请求由用户主动触发。
- 请仅处理你合法拥有的音乐文件，遵守当地法律与平台服务条款；不得用于商业分发、倒卖或规避付费服务。
- 本项目按“现状”提供，不附带任何明示或暗示担保。

## 许可证与署名

- `plugins/`、构建脚本与文档：MIT，见根目录 [LICENSE](LICENSE)。
- `qkkdecrypt/`：GPLv3，见 [qkkdecrypt/vendor/LICENSE](qkkdecrypt/vendor/LICENSE) 与 [qkkdecrypt/NOTICE.md](qkkdecrypt/NOTICE.md)。
- 解密后台基于上游 **Acooldog/QQKWKG-TriMusicDecrypt**：
  - https://github.com/Acooldog/QQKWKG-TriMusicDecrypt
  - 原作者许可证说明：https://gitee.com/daoges_x/QQKWKG-TriMusicDecrypt#许可证
- 本仓库对上游源码的本地修改（去除作者本机路径、排除运行报告）见 [qkkdecrypt/MODIFICATIONS.md](qkkdecrypt/MODIFICATIONS.md)。
- 第三方依赖许可证见 `qkkdecrypt/vendor/THIRD_PARTY_LICENSES.md` 与发布包内 `qkkdecrypt/licenses/`。

## 相关仓库

- 主程序：[xueLan-io/sonora](https://github.com/xueLan-io/sonora)
- 本仓库：[xueLan-io/sonora-extras](https://github.com/xueLan-io/sonora-extras)
