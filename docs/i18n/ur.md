# prism-scan · اردو

[تمام زبانیں](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan، NDJSON لاگ میں ریکارڈز کی حدیں پہچانتا ہے، فلٹر پر پورا اترنے والے ریکارڈز کو ان کی اصل ترتیب میں لکھتا ہے اور عددی فیلڈز کے اعداد و شمار نکالتا ہے۔ واوین میں بند متن کے اندر نئی سطر اسی ریکارڈ کا حصہ رہتی ہے۔

## تنصیب

ریلیز کے صفحے سے اپنے پلیٹ فارم کی tar.gz فائل ڈاؤن لوڈ کریں۔ Apple Silicon والے Mac کے لیے macOS کی فائل اور x86_64 کے لیے Linux کی فائل دستیاب ہے۔ فائل کھولنے سے پہلے اس کا SHA-256 ہیش `SHA256SUMS` میں درج قدر سے ملائیں۔ سورس کوڈ سے بنانے کے لیے Rust 1.80 یا اس کے بعد کا ورژن درکار ہے۔

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256 چیک سم](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang ur --help
```

## اسکین اور استفسار

نیچے دی گئی کمانڈز ایک درست NDJSON فائل بناتی ہیں، اسکین کے نتیجے کو حوالہ جاتی نفاذ کے نتیجے سے ملاتی ہیں اور `status >= 500` والے ریکارڈز کے لیے `latency_ms` کے اعداد و شمار نکالتی ہیں۔ آپشن `--stats` کارکردگی کی پیمائشیں stderr پر لکھتا ہے۔

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang ur scan "$input" --verify-oracle --stats
prism-cli --lang ur query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## کارکردگی

جدول میں دی گئی پیمائشیں Apple M5 Pro پر 1 GiB ان پٹ کے ساتھ لی گئی ہیں۔ مشین کی میموری 48 GiB اور میموری پیج کا سائز 16 KiB تھا۔ اسکین کرنل کے وقت میں صرف اسکین کا مرحلہ شامل ہے۔ پورے عمل کے وقت میں پروگرام شروع کرنا اور نتائج لکھنا بھی شامل ہے۔ W2 میں jq اور prism-scan نے ایک ہی فلٹر لگا کر ۴۲۶٬۲۵۹ ریکارڈز فی پروگرام لکھے۔

| 1 GiB | CLI | کارکردگی |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | اسکین کرنل |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | اسکین کرنل |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | اسکین کرنل |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | مکمل عمل |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | اسکین کرنل |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | مکمل عمل |

[کارکردگی کے ٹیسٹ کی مکمل رپورٹ](../bench-v0.1.0.md)

## v0.1.0 میں نئی خصوصیات

v0.1.0 کا WGSL انجن دو بفر استعمال کرتا ہے تاکہ GPU کے ایک بیچ پر کام کے دوران اگلا بیچ بھرا جا سکے۔ یہ Linux اور Windows پر Vulkan استعمال کرتا ہے۔ macOS کے لیے نیٹو Metal انجن بھی دستیاب ہے۔ اگر صرف CPU پر چلنے والا سافٹ ویئر اڈاپٹر ملے تو `auto` موڈ SIMD منتخب کرتا ہے۔ ان پٹ فائل یا stdin سے پڑھی جا سکتی ہے۔

[v0.1.0 میں نئی خصوصیات · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
