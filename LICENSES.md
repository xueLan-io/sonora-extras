# 许可证范围

本仓库包含两种许可证：

| 路径 | 许可证 | 说明 |
| --- | --- | --- |
| `plugins/`、构建脚本、文档 | MIT | 见根目录 [LICENSE](LICENSE) |
| `qkkdecrypt/` | GPLv3 | 上游 QQKWK 代码及其 Sonora 集成；见 [qkkdecrypt/vendor/LICENSE](qkkdecrypt/vendor/LICENSE) |

`qkkdecrypt/bridge.py` 是 Sonora 的集成层，按 GPLv3 随解密后台一起分发。

第三方依赖保留各自许可证。发布包内的 `qkkdecrypt/licenses/` 与
`qkkdecrypt/vendor/THIRD_PARTY_LICENSES.md` 列出主要依赖及其许可证文本。

上游署名与本地修改记录见 [qkkdecrypt/NOTICE.md](qkkdecrypt/NOTICE.md) 与
[qkkdecrypt/MODIFICATIONS.md](qkkdecrypt/MODIFICATIONS.md)。
