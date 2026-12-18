# kawaiicodeeditor のサイト

Astro の静的サイト (9 言語)。kawaiiplayer2 のサイトと同じ作りで、見た目は変えてある。

- 開発: `bun install` → `bun run dev` (http://localhost:4321)
- 作ってから確認: `bun run build` → `bun run preview`
- 配布ファイルの場所と版は `src/config.ts` の `RELEASES` (新しい版を、先頭に足す)
- 各版の変更点は `src/i18n.ts` の `archive.notes` に、同じ版の名前で書く
- 画面写真は `src/assets/shots/` (デモ用プロジェクトを、実際のアプリで撮ったもの)
- `public/icon.png` と `favicon.ico` は kawaiiplayer2 と同じキャラのアイコン。`public/og.png` は共有カード
- 画像が足りないと出るときは、`dist` と `node_modules/.astro` を消してから、作り直す
