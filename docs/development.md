# 開発・検証

リポジトリルートで次を実行します。未取得の依存がある場合、offline実行は失敗します。

```sh
cargo build --offline --locked
cargo clippy --offline --locked -- -D warnings
cargo fmt --check
```

公開インターフェースは [src/lib.rs](../src/lib.rs) を参照してください。

今後の実装作業向けskill: [develop-game-logic](../.agents/skills/develop-game-logic/SKILL.md)。実装済みの範囲はソースと最新仕様を併せて確認してください。
