# 0006 保留许可规则，修复依赖锁定

原锁文件的 RustSec 检查有五条安全公告、五处撤版。定向更新 url、cookie、serde_json、field-offset、pin-project-lite 和 serde 系列，以及随 url 更新的 form_urlencoded。其他版本保持不变，校验和随锁文件提交。不使用新增例外。原来的临时忽略项已没有命中，也一并移除。

修复版本核对来源为 RustSec 上的 [url](https://rustsec.org/advisories/RUSTSEC-2026-0592.html)、[cookie](https://rustsec.org/advisories/RUSTSEC-2026-0594.html)、[serde_json 数据校验](https://rustsec.org/advisories/RUSTSEC-2026-0649.html)、[serde_json 解析](https://rustsec.org/advisories/RUSTSEC-2026-0650.html)和[错误消息](https://rustsec.org/advisories/RUSTSEC-2026-0659.html)公告。
