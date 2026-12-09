# prism-scan · Suomi

[Kaikki kielet](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan suodattaa NDJSON-tietueita ja laskee niistä tunnuslukuja. Tietueet säilyvät alkuperäisessä järjestyksessä. Skanneri seuraa merkkijonoja lohkorajojen yli, joten merkkijonon sisäinen rivinvaihto ei katkaise tietuetta.

## Asennus

Valitse käyttöjärjestelmääsi ja suoritinarkkitehtuuriisi sopiva paketti. Vertaa sen SHA-256-tarkistussummaa tiedostossa `SHA256SUMS` olevaan arvoon ennen purkamista. Lähdekoodista kääntämiseen tarvitset Rustin version 1.80 tai uudemman sekä alustasi C-käännöstyökalut.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Tarkistussummat](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang fi --help
```

## Skannaus ja kyselyt

Alla olevat komennot luovat kelvollista NDJSON-aineistoa, vertaavat skannauksen tulosta riippumattomaan skalaaritoteutukseen ja laskevat viiveen tunnusluvut tietueille, joiden tilakoodi on vähintään 500. --stats kirjoittaa diagnostiikan virhetulosteeseen (stderr).

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang fi scan "$input" --verify-oracle --stats
prism --lang fi query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang fi query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Suorituskyky

Taulukon mittauksissa käytettiin 1 GiB:n aineistoa ja Apple M5 Pro -konetta, jossa on 48 GiB yhteistä muistia ja 16 KiB:n muistisivut. Skannausytimen ja koko prosessin ajat kattavat eri työvaiheet. Kenttäpohjaisessa suodatuksessa jq ja Prism tulostivat samat 426 259 tietuetta samassa järjestyksessä.

| 1 GiB | CLI | Suorituskyky |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Skannausydin |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Skannausydin |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Skannausydin |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Koko prosessi |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Skannausydin |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Koko prosessi |

[Koko suorituskykyraportti](../bench-v0.1.0.md)

## Julkaisutiedot

Versio 0.1.0 tuo Linuxin ja Windowsin Vulkan-laitteille kaksoispuskuroidun WGSL-taustajärjestelmän. Apple Silicon tukee myös natiivia Metal-toteutusta ilman kopiointia. Jos käytettävissä on vain ohjelmistopohjainen sovitin, automaattinen valinta käyttää suorittimen SIMD-käskyjä. Skannaus ja kyselyt voivat lukea tiedostoa tai vakiosyötettä.

[Julkaisutiedot · v0.2.0](release-v0.2.0.md) · [Julkaisutiedot · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
