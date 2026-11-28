## 本机交付约定

在此工作区更新 Upass 后，将变更的交付文件直接同步到 `dist/Upass-0.1.9/`。这是用户实际使用的固定目录，不随版本号改名；新 ZIP 或其他版本目录不能代替这一步。

Chrome 加载的是该目录下的 `extension/`。插件更新后核对这里的文件与源码 `extension/` 一致（忽略 `.DS_Store` 和 Chrome 的 `_metadata/`），保留本地元数据。仅插件变更时不替换 `Upass.app`。用户会自行在 Chrome 中点「重新加载」。
