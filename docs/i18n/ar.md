# prism-scan · العربية

[جميع اللغات](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

يحدّد prism-scan حدود السجلات في ملفات NDJSON، ويكتب السجلات المطابقة بترتيب ورودها، ويحسب إحصاءات الحقول الرقمية. إذا ورد فاصل أسطر داخل سلسلة نصية محاطة بعلامتَي اقتباس، عُدّ جزءًا من السجل نفسه.

## التثبيت

اختر الأرشيف الموافق لنظام التشغيل ومعمارية المعالج من الروابط أدناه. قبل فكّه، طابق قيمة SHA-256 مع القيمة الواردة في ملف `SHA256SUMS`. يتطلب البناء من المصدر Rust 1.80 أو إصدارًا أحدث وأدوات بناء لغة C على نظامك.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [قيم التحقق SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang ar --help
```

## المسح والاستعلام

تولّد الأوامر أدناه ملف NDJSON صالحًا، وتتحقق من نتيجة المسح بمقارنتها بنتيجة التنفيذ المرجعي، ثم تحسب إحصاءات زمن الاستجابة `latency_ms` للسجلات التي تستوفي الشرط `status >= 500`. يكتب الخيار `--stats` مقاييس الأداء في مخرج الأخطاء القياسي (stderr).

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang ar scan "$input" --verify-oracle --stats
prism --lang ar query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang ar query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## الأداء

أُجريت القياسات في الجدول على مُدخل حجمه 1 GiB، باستخدام Apple M5 Pro بذاكرة سعتها 48 GiB وصفحات ذاكرة حجمها 16 KiB. يقيس زمن نواة المسح مرحلة المسح وحدها، بينما يشمل زمن العملية كاملةً بدء تشغيل البرنامج وكتابة النتائج. وفي اختبار W2 طبّق كلٌّ من jq وprism-scan المرشّح نفسه، فكتب كلٌّ منهما 426٬259 سجلًا.

| 1 GiB | CLI | الأداء |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | نواة المسح |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | نواة المسح |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | نواة المسح |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | العملية كاملة |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | نواة المسح |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | العملية كاملة |

[تقرير قياس الأداء الكامل](../bench-v0.1.0.md)

## جديد الإصدار v0.1.0

يستخدم محرّك WGSL في الإصدار v0.1.0 مخزنين مؤقتين لتحميل دفعة بينما تعالج وحدة الرسوميات الدفعة السابقة. يعمل هذا المحرّك عبر Vulkan على Linux وWindows، ويتوفر أيضًا محرّك Metal أصلي على macOS. إذا كان المحوّل الوحيد المتاح برمجيًا ويعمل على وحدة المعالجة المركزية، يختار الوضع `auto` مسار SIMD. يمكن القراءة من ملف أو من المدخل القياسي (stdin).

[جديد الإصدار v0.2.0](release-v0.2.0.md) · [جديد الإصدار v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
