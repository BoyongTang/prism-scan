# prism-scan · Ελληνικά

[Όλες οι γλώσσες](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

Το prism-scan φιλτράρει εγγραφές NDJSON διατηρώντας την αρχική τους σειρά και υπολογίζει στατιστικά για αριθμητικά πεδία. Για να εντοπίσει τα όρια των εγγραφών, λαμβάνει υπόψη τα εισαγωγικά και τις ακολουθίες διαφυγής. Έτσι αναγνωρίζει και μια αλλαγή γραμμής μέσα σε συμβολοσειρά.

## Εγκατάσταση

Επιλέξτε το αρχείο για το λειτουργικό σας σύστημα και την αρχιτεκτονική του επεξεργαστή σας. Πριν από την αποσυμπίεση, συγκρίνετε το άθροισμα SHA-256 με την τιμή στο `SHA256SUMS`. Για μεταγλώττιση από τον πηγαίο κώδικα χρειάζεστε Rust 1.80 ή νεότερη έκδοση και εργαλεία μεταγλώττισης C για την πλατφόρμα σας.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [Αθροίσματα ελέγχου SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang el --help
```

## Πρώτα βήματα

Το παράδειγμα δημιουργεί ένα έγκυρο αρχείο NDJSON, ελέγχει το αποτέλεσμα της σάρωσης με τη βαθμωτή υλοποίηση αναφοράς και υπολογίζει στατιστικά καθυστέρησης για τις εγγραφές που ικανοποιούν τη συνθήκη `.status >= 500`. Με την επιλογή `--stats`, τα διαγνωστικά γράφονται στο stderr και τα αποτελέσματα στο stdout.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang el scan "$input" --verify-oracle --stats
prism --lang el query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang el query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## Επιδόσεις

Σε κάθε μέτρηση χρησιμοποιήθηκε είσοδος 1 GiB σε Apple M5 Pro με 48 GiB ενοποιημένης μνήμης και σελίδες μνήμης των 16 KiB. Ο χρόνος της σάρωσης και ο χρόνος ολόκληρης της διεργασίας καλύπτουν διαφορετικά στάδια. Στη δοκιμή φιλτραρίσματος W2, το jq και το prism-scan επέστρεψαν τις ίδιες 426.259 εγγραφές με την ίδια σειρά.

| 1 GiB | CLI | Επιδόσεις |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | Πυρήνας σάρωσης |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | Πυρήνας σάρωσης |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | Πυρήνας σάρωσης |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | Ολόκληρη η διεργασία |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | Πυρήνας σάρωσης |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | Ολόκληρη η διεργασία |

[Πλήρης αναφορά μετρήσεων](../bench-v0.1.0.md)

## Νέα στην έκδοση v0.1.0

Η v0.1.0 προσθέτει, δίπλα στην επεξεργασία με CPU και στην εγγενή υποστήριξη Metal για macOS, μια υλοποίηση για GPU με WGSL και δύο εναλλασσόμενες ενδιάμεσες μνήμες μεταφοράς. Σε Linux και Windows χρησιμοποιεί Vulkan. Αν διατίθεται μόνο προσαρμογέας Vulkan που υλοποιείται σε λογισμικό, η λειτουργία `auto` επιλέγει SIMD στη CPU. Η είσοδος μπορεί να προέρχεται από αρχείο ή από την τυπική είσοδο.

[Νέα στην έκδοση v0.2.0](release-v0.2.0.md) · [Νέα στην έκδοση v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
