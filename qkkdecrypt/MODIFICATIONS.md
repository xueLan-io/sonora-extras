# 本地修改记录

本目录是 Sonora 的 QQKWK 集成副本，上游为
[Acooldog/QQKWKG-TriMusicDecrypt](https://github.com/Acooldog/QQKWKG-TriMusicDecrypt)，
上游代码按 GPLv3 分发，见 [vendor/LICENSE](vendor/LICENSE)。

## 2026-11-29 公开发布前

为移除上游作者机器上的个人路径，并避免公开运行产物，做了以下修改：

1. `vendor/src/Infrastructure/config_repository.py`
   - 将 `DEFAULT_KUWO_INPUT` 从上游作者机器上的 Windows 用户目录改为空路径。
   - 将 `DEFAULT_KUGOU_INPUT` 从上游作者机器上的酷狗音乐目录改为空路径。
   - Sonora 桥接层始终传入明确的输入文件/目录，因此不影响实际解密；
     独立运行 CLI 时需要显式提供输入路径。

2. `vendor/src/Infrastructure/platforms/kuwo/runtime_m/find_kwm_decrypt_candidates.py`
   - 将 `DEFAULT_MUSIC_DIR` 改为空字符串，并在 `main()` 中要求显式传入
     `--music-dir`，避免默认扫描当前目录。

3. 删除
   `vendor/src/Infrastructure/platforms/kuwo/runtime_m/decrypt_candidates_latest.json`
   - 该文件是上游作者本机生成的候选报告，包含其 Windows 用户目录和示例
     歌曲文件名。
   - 运行时只把它当作可选的符号提示；文件缺失时 `load_symbol_hints()`
     会跳过，仍会使用 `decrypt_function_symbols.json` 和实时分析。

## 与上游哈希清单的关系

`vendor/UPSTREAM-SHA256.json` 保留上游导入时的文件哈希，用于追溯来源。
由于上述两个源文件被修改、一个运行报告被删除，清单中对应条目与当前文件
不一致，这是预期行为。解密算法、JSON 协议、输出格式与平台适配逻辑未修改。

## 分发说明

发布包中的 `qkkdecrypt.exe` 由本仓库当前源码构建。GPLv3 对应源码为本仓库
同一标签下的 `qkkdecrypt/` 目录；第三方依赖许可证随发布包放在
`qkkdecrypt/licenses/`。
