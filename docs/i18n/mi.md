# prism-scan · Te reo Māori

[Ngā reo katoa](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

Ka tautuhi a prism-scan i ngā rohe o ia tāurunga i roto i ngā rangitaki NDJSON. Ka tuhia ngā tāurunga e tutuki ana i te tātari ki tō rātou raupapa taketake, ā, ka tatauria ngā tatauranga mō ngā āpure tau. Ki te tīmata he rārangi hou i roto i te kuputuhi kua karapotia e ngā tohu whakahua, he wāhanga tonu tērā nō taua tāurunga.

## Te tāuta

Tīpakohia te kōnae kōpeke e tika ana mō tō pūnaha whakahaere me tō pūtukatuka. I mua i te wetewete, whakatauritea te uara SHA-256 ki te uara kei te kōnae `SHA256SUMS`. Hei hanga mai i te waehere pūtake, me whakamahi te Rust 1.80, tētahi putanga hou ake rānei, me ngā taputapu whakahiato C mō tō pūnaha.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Ngā uara manatoko SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang mi --help
```

## Te matawai me te uiui

Ka waihanga ngā tono i raro nei i tētahi kōnae NDJSON e whai ana i te whakatakotoranga tika. Ka whakatauritea te putanga o te matawai ki te putanga o te papatono tohutoro. Kātahi ka tatauria ngā tatauranga o te āpure `latency_ms` mō ngā tāurunga e tutuki ana i te here `status >= 500`. Ka tuhi te kōwhiringa `--stats` i ngā inenga mahinga ki stderr.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang mi scan "$input" --verify-oracle --stats
prism --lang mi query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang mi query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Te mahinga

I inea ngā hua o te ripanga ki tētahi Apple M5 Pro, 48 GiB tōna pūmahara, 16 KiB te rahi o ia whārangi pūmahara. He 1 GiB te rahi o te raraunga tāuru. Ko te wā o te pūtake matawai e pā ana ki te wāhanga matawai anake. Kei roto hoki i te wā o te tukanga katoa te whakaoho i te papatono me te tuhi i ngā hua. I te whakamātautau W2, i whakamahia e jq rāua ko prism-scan te tātari ōrite, ā, 426,259 ngā tāurunga i tuhia e ia papatono.

| 1 GiB | CLI | Te mahinga |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Te iho matawai |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Te iho matawai |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Te iho matawai |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Te tukanga katoa |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Te iho matawai |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Te tukanga katoa |

[Te pūrongo katoa o ngā inenga mahinga](../bench-v0.1.0.md)

## Ngā mea hou o v0.1.0

E rua ngā pūreirei o te pūkaha WGSL i te putanga v0.1.0. Ka taea te uta i tētahi huinga raraunga i te wā e tukatuka ana te GPU i te huinga o mua. Ka whakamahia te Vulkan i Linux me Windows. He pūkaha Metal taketake hoki kei macOS. Mēnā ko te pūurutau pūmanawa e rere ana i te CPU anake te mea e wātea ana, ka kōwhiri te aratau `auto` i te SIMD. Ka taea te pānui mai i tētahi kōnae, mai rānei i te tāuru paerewa (stdin).

[Ngā mea hou o v0.2.0](release-v0.2.0.md) · [Ngā mea hou o v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
