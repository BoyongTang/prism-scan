# prism-scan · Português

[Todos os idiomas](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

O prism-scan identifica os limites dos registos em ficheiros NDJSON, filtra as linhas preservando a ordem original e calcula estatísticas de campos numéricos. Uma quebra de linha dentro de uma cadeia de texto entre aspas continua a fazer parte do mesmo registo.

## Instalação

Na página da versão, escolha o pacote tar.gz para macOS em Apple Silicon ou para Linux x86_64. Antes de o extrair, confirme que a soma SHA-256 corresponde ao valor indicado em `SHA256SUMS`. Também pode compilar o código-fonte com Rust 1.80 ou posterior.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Somas de verificação SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang pt --help
```

## Leitura e consultas

Os comandos abaixo geram um ficheiro NDJSON válido, verificam o resultado da leitura com a implementação de referência e calculam as estatísticas de `latency_ms` para os registos com `status >= 500`. A opção `--stats` escreve as métricas de desempenho na saída de erro padrão (stderr).

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang pt scan "$input" --verify-oracle --stats
prism-cli --lang pt query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Desempenho

As medições da tabela usam uma entrada de 1 GiB num Apple M5 Pro com 48 GiB de memória e páginas de 16 KiB. O tempo do núcleo de leitura cobre apenas essa fase. O tempo do processo completo inclui o arranque e a escrita dos resultados. No teste W2, jq e prism-scan aplicaram o mesmo filtro e cada um escreveu 426 259 registos.

| 1 GiB | CLI | Desempenho |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Núcleo de leitura |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Núcleo de leitura |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Núcleo de leitura |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Processo completo |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Núcleo de leitura |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Processo completo |

[Relatório completo de desempenho](../bench-v0.1.0.md)

## Novidades da versão v0.1.0

O motor WGSL da versão v0.1.0 usa dois buffers para carregar um lote enquanto a GPU processa o anterior. Usa Vulkan em Linux e Windows. Em macOS também está disponível um motor Metal nativo. Quando o único adaptador é implementado por software e corre na CPU, o modo `auto` seleciona SIMD. Os dados podem ser lidos a partir de um ficheiro ou da entrada padrão (stdin).

[Novidades da versão v0.1.0 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
