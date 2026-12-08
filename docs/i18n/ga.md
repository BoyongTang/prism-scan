# prism-scan · Gaeilge

[Gach teanga](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

Scagann prism-scan taifid NDJSON san ord ina dtagann siad isteach agus ríomhann sé staitisticí do réimsí uimhriúla. Agus teorainneacha na dtaifead á n-aithint aige, cuireann sé comharthaí athfhriotail agus seichimh éalaithe san áireamh. Aithníonn sé briseadh líne laistigh de theaghrán dá bharr sin.

## Suiteáil

Tá cartlanna tar.gz ar fáil le haghaidh macOS ar Apple Silicon agus Linux ar x86_64. Cuir suim sheiceála SHA-256 na cartlainne a d’íoslódáil tú i gcomparáid leis an luach sa chomhad `SHA256SUMS`. Chun an clár a thógáil ón gcód foinseach, teastaíonn Rust 1.80 nó leagan níos nuaí agus nascóir don sprioc-ardán.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Suimeanna seiceála SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang ga --help
```

## Na chéad chéimeanna

Cruthaíonn an sampla comhad bailí NDJSON, seiceálann sé toradh an scanta leis an leagan tagartha scálach agus ríomhann sé staitisticí maidir le ham freagartha na dtaifead a shásaíonn `.status >= 500`. Le `--stats`, scríobhtar na teachtaireachtaí diagnóiseacha chuig stderr agus na torthaí chuig stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang ga scan "$input" --verify-oracle --stats
prism-cli --lang ga query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Feidhmíocht

Úsáideadh 1 GiB de shonraí i ngach tomhas ar Apple M5 Pro a raibh 48 GiB de chuimhne aontaithe agus leathanaigh chuimhne 16 KiB aige. Clúdaíonn an t-am scanta agus am iomlán an phróisis céimeanna éagsúla. Sa tástáil scagtha W2, thug jq agus prism-scan na 426,259 taifead céanna ar ais san ord céanna.

| 1 GiB | CLI | Feidhmíocht |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Eithne scanadh |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Eithne scanadh |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Eithne scanadh |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | An próiseas iomlán |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Eithne scanadh |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | An próiseas iomlán |

[An tuarascáil iomlán ar fheidhmíocht](../bench-v0.1.0.md)

## Cad atá nua in v0.1.0

Cuireann v0.1.0 próiseáil GPU le WGSL agus dhá mhaolán aistrithe a úsáidtear ar a seal leis na roghanna CPU agus leis an tacaíocht dhúchasach do Metal ar macOS. Úsáidtear Vulkan ar Linux agus ar Windows. Mura bhfuil ach cuibheoir Vulkan bogearraí ar fáil, roghnaíonn `auto` SIMD ar an CPU. Glactar le sonraí ó chomhad nó ón ionchur caighdeánach.

[Cad atá nua in v0.1.0 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
