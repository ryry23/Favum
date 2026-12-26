# Favum (Favus+Visum)

Rustで作ったWindows用画像ビューアーです。配布は [GitHub Releases](https://github.com/ryry23/Favum/releases) の `Favum.zip` から取得し、展開した `Favum.exe` を起動してください。

ライセンスは Apache-2.0 です。Copyright 2026 ryry23。

## FAQ

### 再生できない動画（MKV など）を再生したい
通常は Windows 標準の再生機能を使います。再生できない形式がある場合は、`libmpv-2.dll` を `Favum.exe` と同じフォルダに置くと優先的に `libmpv` で再生できます。

- `libmpv-2.dll` は Favum に同梱されていません（必要な場合のみ別途入手してください）。
- LGPL 版の利用を推奨します。利用条件は配布元のライセンスに従ってください。
