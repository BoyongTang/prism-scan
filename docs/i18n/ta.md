# prism-scan · தமிழ்

[அனைத்து மொழிகளும்](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan, NDJSON பதிவுக் கோப்புகளில் ஒவ்வொரு பதிவின் எல்லையையும் கண்டறிகிறது. வடிகட்டிய பதிவுகளை உள்ளீட்டில் இருந்த அதே வரிசையில் வெளியிடுகிறது. எண் மதிப்புள்ள புலங்களுக்கான புள்ளிவிவரங்களையும் கணக்கிடுகிறது. மேற்கோள் குறிகளுக்குள் உள்ள சரத்தில் வரி மாறினாலும், அது அதே பதிவின் ஒரு பகுதியாகவே கருதப்படும்.

## நிறுவுதல்

உங்கள் இயக்க முறைமைக்கும் செயலிக்கும் பொருந்தும் தொகுப்பைத் தேர்ந்தெடுக்கவும். பிரித்தெடுக்கும் முன் அதன் SHA-256 மதிப்பை `SHA256SUMS` கோப்பில் உள்ள மதிப்புடன் ஒப்பிடவும். மூலக் குறியீட்டிலிருந்து உருவாக்க Rust 1.80 அல்லது அதற்குப் பிந்தைய பதிப்பும் உங்கள் தளத்திற்கான C தொகுப்புக் கருவிகளும் தேவை.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [SHA-256 சரிபார்ப்பு மதிப்புகள்](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang ta --help
```

## ஸ்கேன் மற்றும் வினவல்

கீழுள்ள கட்டளைகள் முறையான NDJSON கோப்பை உருவாக்கி, ஸ்கேன் முடிவை ஒப்பீட்டுக்கான செயலாக்கத்தின் முடிவுடன் சரிபார்க்கின்றன. பின்னர் `status >= 500` என்ற நிபந்தனையை நிறைவு செய்யும் பதிவுகளின் `latency_ms` புலத்துக்கான புள்ளிவிவரங்களைக் கணக்கிடுகின்றன. `--stats` செயல்திறன் அளவீடுகளை stderr வழியாக வெளியிடுகிறது.

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang ta scan "$input" --verify-oracle --stats
prism --lang ta query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang ta query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## செயல்திறன்

அட்டவணையில் உள்ள அளவீடுகள் 48 GiB நினைவகமும் 16 KiB நினைவகப் பக்கங்களும் கொண்ட Apple M5 Pro கணினியில் 1 GiB உள்ளீட்டைப் பயன்படுத்தி எடுக்கப்பட்டவை. ஸ்கேன் கருவுக்கான நேரம் ஸ்கேன் கட்டத்தை மட்டுமே குறிக்கிறது. முழுச் செயல்முறைக்கான நேரத்தில் நிரலைத் தொடங்குவதும் முடிவுகளை எழுதுவதும் அடங்கும். W2 சோதனையில் ஒரே வடிகட்டியைப் பயன்படுத்திய jq மற்றும் prism-scan இரண்டும் தலா 4,26,259 பதிவுகளை வெளியிட்டன.

| 1 GiB | CLI | செயல்திறன் |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | ஸ்கேன் கர்னல் |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | ஸ்கேன் கர்னல் |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | ஸ்கேன் கர்னல் |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | முழுச் செயல்முறை |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | ஸ்கேன் கர்னல் |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | முழுச் செயல்முறை |

[முழுச் செயல்திறன் சோதனை அறிக்கை](../bench-v0.1.0.md)

## v0.1.0 வெளியீட்டில் புதிதாக

v0.1.0 பதிப்பின் WGSL இயந்திரம் இரண்டு இடையகங்களைப் பயன்படுத்துகிறது. GPU ஒரு தரவுத் தொகுதியைச் செயலாக்கும்போதே அடுத்த தொகுதியை ஏற்ற முடியும். Linux மற்றும் Windows தளங்களில் இது Vulkan வழியாக இயங்குகிறது. macOS-இல் நேரடியாக Metal பயன்படுத்தும் இயந்திரமும் உள்ளது. CPU-இல் இயங்கும் மென்பொருள் அடாப்டர் மட்டுமே கிடைத்தால் `auto` முறை SIMD-ஐத் தேர்ந்தெடுக்கும். ஒரு கோப்பிலிருந்தோ நிலையான உள்ளீட்டிலிருந்தோ (stdin) தரவைப் படிக்கலாம்.

[v0.2.0 வெளியீட்டில் புதிதாக](release-v0.2.0.md) · [v0.1.0 வெளியீட்டில் புதிதாக](release-v0.1.0.md) · [MIT](../../LICENSE)
