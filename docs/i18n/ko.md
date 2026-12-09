# prism-scan · 한국어

[모든 언어](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan은 NDJSON 로그에서 레코드의 경계를 찾고, 조건을 만족하는 레코드를 입력 순서대로 출력하며, 숫자 필드의 통계를 계산합니다. 따옴표로 둘러싸인 문자열 안에서 줄이 바뀌어도 같은 레코드로 처리합니다.

## 설치

운영체제와 프로세서에 맞는 압축 파일을 선택하세요. 압축을 풀기 전에 SHA-256 해시가 `SHA256SUMS`에 적힌 값과 일치하는지 확인하세요. 소스에서 빌드하려면 Rust 1.80 이상과 해당 플랫폼용 C 빌드 도구가 필요합니다.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [SHA-256 체크섬](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang ko --help
```

## 스캔과 쿼리

아래 명령은 유효한 NDJSON 파일을 생성하고 스캔 결과를 참조 구현과 대조합니다. 이어서 `status >= 500`인 레코드의 `latency_ms` 통계를 계산합니다. `--stats`를 사용하면 성능 측정값은 표준 오류(stderr)로 출력됩니다.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang ko scan "$input" --verify-oracle --stats
prism --lang ko query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang ko query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## 성능

표의 수치는 메모리 48 GiB, 페이지 크기 16 KiB인 Apple M5 Pro에서 1 GiB 입력으로 측정했습니다. 스캔 커널 시간은 스캔 단계만 측정한 값입니다. 전체 프로세스 시간에는 시작과 결과 출력 시간도 포함됩니다. W2에서 jq와 prism-scan은 같은 필터를 적용해 각각 426,259개의 레코드를 출력했습니다.

| 1 GiB | CLI | 성능 |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | 스캔 커널 |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | 스캔 커널 |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | 스캔 커널 |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | 전체 프로세스 |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | 스캔 커널 |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | 전체 프로세스 |

[전체 벤치마크 보고서](../bench-v0.1.0.md)

## v0.1.0의 변경 사항

v0.1.0의 WGSL 엔진은 버퍼 두 개를 사용해 GPU가 한 배치를 처리하는 동안 다음 배치를 채웁니다. Linux와 Windows에서는 Vulkan을 사용하며, macOS에서는 네이티브 Metal 엔진도 사용할 수 있습니다. CPU에서 실행되는 소프트웨어 어댑터만 있으면 `auto` 모드는 SIMD를 선택합니다. 파일과 표준 입력(stdin)을 모두 지원합니다.

[v0.2.0의 변경 사항](release-v0.2.0.md) · [v0.1.0의 변경 사항](release-v0.1.0.md) · [MIT](../../LICENSE)
