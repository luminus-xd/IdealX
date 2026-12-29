# IdealX — Claude AI搭載 Discord Bot

RustとSerenityで作ったDiscord Botです。  
Anthropic Claude APIと連携して、メンションや特定のフォーラムチャンネルで自動的にAI応答を返します。

## 機能

**AI応答**
- メンションすると直近の会話コンテキストを読み取り、Claude Opus 5.6（claude-opus-5-6）が回答
- フォーラムチャンネルでの投稿にはメンションなしで自動応答
- ウェブ検索ツール連携で最新情報も参照可能
- 2000文字を超えるレスポンスは自動で分割送信

**リアクション機能**
- メッセージに 📝 リアクションをつけると、そのメッセージをAIが要約してチャンネルに投稿

**スラッシュコマンド**

| コマンド | 説明 |
|----------|------|
| `/help` | コマンド一覧を表示 |
| `/age [ユーザー]` | DiscordアカウントのID作成日と経過日数を表示 |
| `/summarize [件数]` | 直近のメッセージをAIで要約（デフォルト10件、最大50件） |
| `/translate [言語] [テキスト]` | テキストを指定言語に翻訳 |
| `/nightlord [公開]` | プルダウンで夜の王候補を逆引き（既定は本人のみ、公開時は全員操作可） |
| `/nightslot [dlc] [重複]` | 2〜3人を選び、キャラをスロットで割り当て（既定はDLC込み・重複なし） |
| `/chousei [イベント名] [開始日] [時刻]` | 調整さん風の日程調整。候補（10個まで）への⭕🔺❌を集めて集計（50人まで） |
| `/clear` | チャンネルの会話コンテキストをリセット |
| `/overlay start` | このチャンネルで配信コメント表示を開始 |
| `/overlay status` | セッション状態を確認 |
| `/overlay pause` / `resume` | 表示を一時停止・再開 |
| `/overlay clear` | 表示中コメントを全消去 |
| `/overlay test` | OBSへテストコメントを表示 |
| `/overlay rotate` | OBS表示URLをローテーション |
| `/overlay end` | セッションを終了してURLを失効 |

**日程調整（`/chousei`）**
- 実行すると本人にだけ「カレンダーを開く」ボタンが届き、ブラウザのカレンダーで日付に丸をつけて作成する
  - 曜日を押すとその月の同じ曜日をまとめて選択。時刻は全候補共通でも、候補ごとでも指定できる
  - 候補の「＋」を押すと、同じ日に別の時刻を足せる
  - `開始日`（補完から選択、省略時は翌日）の月が開き、`イベント名` と `時刻` は初期値になる
  - リンクは実行した人専用で、1時間以内に1回だけ使える。Botを再起動（再デプロイ）すると、未使用のリンクも無効になる。リンクを知っている人は本人として投稿できるので、共有しないこと
- 公開URLを設定していない環境では、ページの代わりにDiscordの入力フォームが開く（この場合 `イベント名` は必須）
- 「回答する」を押すと本人にだけ見えるパネルが開き、選んだ内容がすぐ投稿に反映される
- 締め切り、再開、削除は、作成者か「メッセージの管理」権限を持つ人だけが可能
  - 「削除」を押すと本人にだけ確認が出て、「削除する」を押すと投稿ごと消える。回答も消え、元には戻せない
- 回答は投稿したメッセージ自体に保存するため、DBは不要で再デプロイしても消えない
- Botに「チャンネルを見る」「メッセージを送信」「メッセージ履歴を読む」「埋め込みリンク」の権限が必要

**その他**
- `ぬるぽ` → `ガッ`

**OBSコメントオーバーレイ**
- 指定したDiscordテキストチャンネルまたはVC内チャットの新着コメントをOBS Browser Sourceへリアルタイム表示
- 最大3件、10 / 20 / 30 / 60秒表示、Dark / Light / Compactテーマ
- 配信管理者の📌リアクションでコメントを8秒間ピックアップ表示
- ✌️・🤟リアクションと、`www`・`GG`・`草`を含む投稿で画面演出
- Bot・Webhook・添付のみ投稿を除外し、URL・制御文字・Bidi文字を安全化
- 編集・削除・一括削除、WebSocket再接続、URLローテーションに対応

## 必要なもの

- Rust（stable）
- Cargo
- Discord Bot Token（**MESSAGE CONTENT INTENT** が必要）
- Anthropic Claude API Token

## ローカルでの実行

```bash
# ビルド
cargo build

# 環境変数を設定して起動
export DISCORD_TOKEN="your_discord_token"
export CLAUDE_TOKEN="your_claude_token"
export TARGET_SERVER_IDS="server_id1,server_id2"        # 自動応答を有効にするサーバーID
export TARGET_FORUM_CHANNEL_IDS="channel_id1,channel_id2"  # 自動応答を有効にするフォーラムチャンネルID

# OBSコメントオーバーレイ（利用する場合）
export OVERLAY_ENABLED="true"
export OVERLAY_PUBLIC_BASE_URL="https://your-service.example.com"
export OVERLAY_ALLOWED_OWNER_IDS="discord_user_id1,discord_user_id2"
export OVERLAY_DEFAULT_DISPLAY_SECONDS="20"
export OVERLAY_SESSION_TTL_MINUTES="480"

# アーティファクト（Claudeが作ったHTMLページを公開URLで配信する場合）
export ARTIFACT_ENABLED="true"
export ARTIFACT_PUBLIC_BASE_URL="https://your-service.example.com"  # 省略時は OVERLAY_PUBLIC_BASE_URL
export ARTIFACT_TTL_HOURS="24"

# 日程調整の作成ページ（省略時は ARTIFACT_PUBLIC_BASE_URL、OVERLAY_PUBLIC_BASE_URL の順に使う）
export CHOSEI_PUBLIC_BASE_URL="https://your-service.example.com"
export PORT="3000"
cargo run
```

## Railway へのデプロイ

このBotはRailwayでの運用を想定しています。

1. GitHubリポジトリをRailwayに接続
2. Railwayダッシュボードで以下の環境変数を設定
   - `DISCORD_TOKEN`
   - `CLAUDE_TOKEN`
   - `TARGET_SERVER_IDS`（カンマ区切り）
   - `TARGET_FORUM_CHANNEL_IDS`（カンマ区切り）
   - `OVERLAY_ENABLED=true`（オーバーレイを利用する場合）
   - `OVERLAY_PUBLIC_BASE_URL`（RailwayのHTTPS公開オリジン）
   - `OVERLAY_ALLOWED_OWNER_IDS`（操作を許可するDiscordユーザーID、カンマ区切り）
   - `OVERLAY_DEFAULT_DISPLAY_SECONDS`（任意、10 / 20 / 30 / 60、既定20）
   - `OVERLAY_SESSION_TTL_MINUTES`（任意、既定480）
   - `ARTIFACT_ENABLED=true`（アーティファクトを利用する場合）
   - `ARTIFACT_PUBLIC_BASE_URL`（任意、RailwayのHTTPS公開オリジン。省略時は `OVERLAY_PUBLIC_BASE_URL`）
   - `ARTIFACT_TTL_HOURS`（任意、既定24）
   - `CHOSEI_PUBLIC_BASE_URL`（任意、RailwayのHTTPS公開オリジン。省略時は `ARTIFACT_PUBLIC_BASE_URL`、`OVERLAY_PUBLIC_BASE_URL` の順に使う）
3. `git push` するだけで自動デプロイ

### アーティファクトについて

`ARTIFACT_ENABLED=true` にすると、メンションへの応答でClaudeが `create_artifact` ツールを使えるようになります。表やグラフ、ミニゲームなどをHTMLページとして作り、`https://<公開オリジン>/a/<ランダムID>` で配信して、Discordにはリンクボタン付きで返信します。リンクを知っていれば誰でも開けます。

- ページはメモリに保存されるので、再デプロイや再起動で消えます。有効期限は `ARTIFACT_TTL_HOURS` です。
- 保持数は最大200件、合計64MiBまでで、超えると古い順に消えます。1ページは512KiBまでです。
- bot と同じドメインで配信するため、`Content-Security-Policy: sandbox`（`allow-same-origin` なし）でページを不透明オリジンに隔離しています。ページのスクリプトはCookie・ストレージ・オーバーレイなど他ページに触れられず、fetch / WebSocket も使えません。外部スクリプトは cdnjs / jsDelivr / unpkg、フォントは Google Fonts だけ読み込めます。

> [!WARNING]
> APIトークン類は絶対にGitにコミットしないでください。環境変数はRailwayダッシュボードで管理します。

## 開発

```bash
# フォーマット
cargo fmt

# Lint
cargo clippy

# 日程調整の作成ページをDiscordなしで開く（表示されたURLをブラウザで開く。投稿内容は端末に出る）
cargo test chosei_preview -- --ignored --nocapture
```

## 技術スタック

- **言語**: Rust (edition 2021)
- **Discordフレームワーク**: Serenity + Poise
- **AI**: Anthropic Claude API（claude-opus-5-6）
- **非同期ランタイム**: Tokio
- **ホスティング**: Railway
