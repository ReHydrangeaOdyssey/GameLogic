# GameLogic

ReHydrangeaOdysseyのゲーム再現プロジェクトを構成する共有戦闘ロジックライブラリです。仕様の正本は[Specifications](https://github.com/ReHydrangeaOdyssey/Specifications)です。

## 実装済みの機能・基盤

- seedを指定した擬似乱数と、明示した実数乱数入力による共通ダメージ計算（通常／倍率Skill／固定Skill／追撃／反撃）。HPはf32を保持し、Quest Comboは命中前加算・最大20とする。
- Character・編成・Follower・Ability・状態異常・Tacticsの型と計算処理。
- 主効果と複数副効果を順に扱う複合Skill、可変HIT数、攻撃／防御の複合効果。
- ClientとGameServerから利用するRustライブラリ。

## 現在の制限

新仕様の特殊Skill・UF・一部効果への対応は未完了です。公開型には既存利用側との互換性を維持した部分があります。HTTP・DB・masterファイル読込は本リポジトリの責務に含みません。

仕様465afceで確定したDamage乱数写像（`next_bounded(10000)`と最低補正時の`next_bounded(51)`）を共通PRNGへ接続済みです。既知の毒強度からのダメージは、強度300未満で上限5,000、300以上で上限10,000として計算します。毒強度の生成・再付与・保存（S-06）と数値Skillコード対応が必要な未接続経路は明示的なエラーを返します。Battleの失敗ターンではHP・イベント・PRNG等の変更を確定しません。

## 開発

リポジトリルートで次を実行します。未取得の依存がある場合、offline実行は失敗します。

```sh
cargo build --offline --locked
cargo clippy --offline --locked -- -D warnings
cargo fmt --check
```

公開インターフェースは [src/lib.rs](src/lib.rs) を参照してください。

今後の実装作業向けskill: [develop-game-logic](.agents/skills/develop-game-logic/SKILL.md)。実装済みの範囲はソースと最新仕様を併せて確認してください。
