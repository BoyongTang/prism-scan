# prism-scan · עברית

[כל השפות](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan מזהה את הגבולות בין רשומות ביומני NDJSON, כותב את הרשומות שעברו את הסינון בסדר שבו הופיעו בקלט ומחשב נתונים סטטיסטיים לשדות מספריים. מעבר שורה בתוך מחרוזת המוקפת במירכאות נשאר חלק מאותה רשומה.

## התקנה

בחרו את הארכיון המתאים למערכת ההפעלה ולארכיטקטורת המעבד שלכם. לפני החילוץ השוו את ערך ה־SHA-256 לערך המופיע בקובץ `SHA256SUMS`. לבנייה מקוד המקור דרושים Rust בגרסה 1.80 ומעלה וכלי הידור ל־C עבור הפלטפורמה שלכם.

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [סכומי ביקורת SHA-256](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang he --help
```

## סריקה ושאילתות

הפקודות שלהלן יוצרות קובץ NDJSON תקין, משוות את תוצאת הסריקה לתוצאה של מימוש הייחוס ומחשבות נתונים סטטיסטיים לשדה `latency_ms` ברשומות המקיימות את התנאי `status >= 500`. האפשרות `--stats` שולחת את מדדי הביצועים לפלט השגיאות התקני (stderr).

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang he scan "$input" --verify-oracle --stats
prism --lang he query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang he query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## ביצועים

המדידות בטבלה נערכו על Apple M5 Pro עם זיכרון של 48 GiB ודפי זיכרון בגודל 16 KiB, עבור קלט בגודל 1 GiB. זמן ליבת הסריקה מתייחס לשלב הסריקה בלבד. זמן הריצה של התהליך כולו כולל גם את הפעלת התוכנית ואת כתיבת הפלט. בבדיקת W2 הופעל אותו מסנן בשני הכלים, וכל אחד מהם, jq ו־prism-scan, כתב 426,259 רשומות.

| 1 GiB | CLI | ביצועים |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | ליבת הסריקה |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | ליבת הסריקה |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | ליבת הסריקה |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | התהליך המלא |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | ליבת הסריקה |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | התהליך המלא |

[דוח הביצועים המלא](../bench-v0.1.0.md)

## מה חדש בגרסה v0.1.0

מנוע WGSL בגרסה v0.1.0 משתמש בשני חוצצים, כך שאפשר לטעון מקבץ נתונים אחד בזמן שהמעבד הגרפי מעבד את המקבץ הקודם. ב־Linux וב־Windows המנוע משתמש ב־Vulkan. ב־macOS זמין גם מנוע Metal מובנה. כאשר זמין רק מתאם תוכנה הפועל על המעבד המרכזי, מצב `auto` בוחר ב־SIMD. אפשר לקרוא קלט מקובץ או מהקלט התקני (stdin).

[מה חדש בגרסה v0.2.0](release-v0.2.0.md) · [מה חדש בגרסה v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
