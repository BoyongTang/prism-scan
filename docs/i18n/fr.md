# prism-scan · Français

[Toutes les langues](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan délimite les enregistrements des journaux NDJSON, écrit les lignes filtrées dans leur ordre d’origine et calcule des statistiques sur les champs numériques. Un saut de ligne à l’intérieur d’une chaîne entre guillemets reste dans le même enregistrement.

## Installation

Téléchargez l’archive tar.gz pour macOS sur Apple Silicon ou pour Linux x86_64. Avant de l’extraire, vérifiez sa somme SHA-256 à l’aide du fichier `SHA256SUMS`. La compilation à partir des sources nécessite Rust 1.80 ou une version ultérieure.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [Sommes de contrôle SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang fr --help
```

## Analyse et requêtes

Les commandes ci-dessous génèrent un fichier NDJSON valide, vérifient le résultat de l’analyse à l’aide de l’implémentation de référence et calculent les statistiques de `latency_ms` pour les enregistrements vérifiant `status >= 500`. L’option `--stats` écrit les mesures de performance sur la sortie d’erreur standard (stderr).

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang fr scan "$input" --verify-oracle --stats
prism-cli --lang fr query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## Performances

Les mesures du tableau portent sur une entrée de 1 GiB, sur un Apple M5 Pro équipé de 48 GiB de mémoire avec des pages de 16 KiB. Le chronométrage du noyau d’analyse couvre cette seule phase. Le temps du processus complet comprend également le démarrage et l’écriture des résultats. Pour W2, jq et prism-scan ont appliqué le même filtre et produit chacun 426 259 enregistrements.

| 1 GiB | CLI | Performances |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Noyau de balayage |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Noyau de balayage |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Noyau de balayage |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Processus complet |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Noyau de balayage |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Processus complet |

[Rapport de performance complet](../bench-v0.1.0.md)

## Nouveautés de la version v0.1.0

Le moteur WGSL de la version v0.1.0 utilise deux tampons pour charger un lot pendant que le GPU traite le précédent. Il s’appuie sur Vulkan sous Linux et Windows. Un moteur Metal natif est également disponible sous macOS. Si le seul adaptateur disponible est un adaptateur logiciel fonctionnant sur le CPU, le mode `auto` choisit SIMD. L’entrée peut provenir d’un fichier ou de l’entrée standard (stdin).

[Nouveautés de la version v0.1.0 · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
