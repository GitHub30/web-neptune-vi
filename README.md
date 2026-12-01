# Galatea — Neptune VI

海王星の第6衛星 **ガラテア（Neptune VI）** を舞台にした、ブラウザで動くオリジナルのオープンワールド探索ゲームです。
シミュレーションは **Rust → WebAssembly**、描画は **WebGPU** で行います。

**Play:** https://github30.github.io/web-neptune-vi/

> これは独立したオリジナル作品です。[Project Neptune VI](https://github.com/nebb31/ProjectNeptuneVI)（コンソール用タイトルを
> Windows で動かす互換ランタイム）や、そのランタイムが対象とする市販ゲームのコード・アセット・設定は一切含まず、再現もしていません。
> 「Neptune VI」という名前を天文学上の意味（海王星の第6衛星）で解釈したゲームです。

## 遊び方

| 操作 | 内容 |
| --- | --- |
| `W` `A` `S` `D` | 移動 / アクセル・ハンドル |
| マウス / ホイール | 視点 / ズーム |
| `Space` | ジャンプ（長押しでジェットパック） / ブレーキ |
| `Shift` | ダッシュ / ブースト |
| `E` | ローバーに乗る・降りる、端末や中継塔を使う |
| `F` | 前哨基地の端末で装備を強化 |
| `R` | 自分のローバーを呼び寄せる（30 秒クールダウン） |
| `L` | ライト切替 |
| `Esc` | 一時停止 |

ゲームパッド（標準マッピング）と、画面上のボタンによるタッチ操作にも対応しています。
URL パラメータ: `?seed=数値`（世界の種）、`?lang=ja|en`、`?desktop`（タッチ端末でもキーボード操作にする）。

- 空に浮かぶ光の柱が次の目標（未起動の中継塔）です。起動するとクレジットがもらえます。
- 結晶を集めて前哨基地の端末で売り、装備（ローバー速度・酸素・ジェット燃料）を強化できます。
- 徒歩では酸素が減ります。ローバーの中か前哨基地のそばで回復します。
- 進行状況はブラウザの `localStorage` に自動保存されます。`?seed=12345` で別の世界を生成できます。

## 仕組み

```
game/        Rust クレート（依存ゼロ、wasm32-unknown-unknown）
  world.rs     ノイズ地形・クレーター・拠点配置（seed と座標の純関数）
  chunk.rs     カメラ周囲 15×15 チャンクのトロイダルなストリーミング
  physics.rs   固定 120 Hz の宇宙飛行士 / ローバー物理
  game.rs      ルール、カメラ、ユニフォーム・インスタンス・HUD データの生成
  sites.rs     前哨基地・中継塔・残骸のジオメトリとコライダー
  save.rs      検証付きセーブ形式
web/         ホスト層（素の ES Modules、ビルドツールなし）
  main.js      WebGPU パイプライン、入力、HUD、ミニマップ、音
  shaders.js   WGSL（地形 / インスタンス / 空 / シャドウ）
game/tests/  Rust 統合テスト
tests/       実ブラウザでのスモークテスト（Xvfb 上の Chromium）
```

WASM 側が毎フレーム「ユニフォームブロック・インスタンス配列・地形頂点」を線形メモリ上に作り、
JS 側はそれを GPU バッファへコピーして描くだけ、という分担です。`wasm-bindgen` は使っていません。

描画: 4x MSAA、2048² シャドウマップ（3×3 PCF）、昼は太陽・夜は海王星の照り返しが主光源、
小さな衛星らしく地平線が沈み込む頂点ベンド、手続き生成の空（海王星・環・星）。

## 開発

```bash
./build.sh                 # dist/ に静的サイトを出力
```

```bash
python3 -m http.server -d dist 8080
```

```bash
cargo test --release       # シミュレーションのテスト
```

```bash
xvfb-run -a node tests/smoke.cjs --shots   # 実ブラウザ(WebGPU)での起動・操作・セーブ復元テスト
```

WebGPU は secure context（`https://` または `localhost`）でのみ動作します。

## デプロイ

`.github/workflows/pages.yml` がテスト → ビルド → GitHub Pages へのデプロイを行います（デフォルトブランチへの push 時）。
初回のみ、リポジトリの **Settings → Pages → Build and deployment → Source** を **GitHub Actions** にしてください。

---

**English summary.** *Galatea* is an original open-world exploration game set on Neptune's sixth moon, written in Rust
(compiled to a dependency-free WebAssembly module) with a thin WebGPU host. It is not a port or recreation of any existing
game and contains no third-party game code or assets.
