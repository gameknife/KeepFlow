# 知脉 KeepFlow 网站

<https://gameknife.github.io/KeepFlow/>，推送到 `main` 后自动发布。

外观、导航、首页版式和下载链接都来自套件共用的 [`@keep-suite/site`](https://github.com/gameknife/keep-suite-kit/tree/main/packages/site)，这里只放内容：

| 位置 | 内容 |
| :--- | :--- |
| `content/zh.ts` · `content/en.ts` | 首页文案 |
| `story.md` · `en/story.md` | 我的故事 |
| `docs/` · `en/docs/` | 文档 |
| `../CHANGELOG.md` | 更新日志页面的来源 |
| `public/screenshots/` | 演示数据截图，由 `keep-suite-kit/scripts/demo` 生成 |

```bash
npm install
npm run dev
```
