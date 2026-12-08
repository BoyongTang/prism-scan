# prism-scan · বাংলা

[সব ভাষা](README.md) · [v0.1.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.1.0)

prism-scan NDJSON লগের রেকর্ডগুলোর সীমানা শনাক্ত করে, শর্ত মেনে মিলে যাওয়া রেকর্ডগুলো মূল ক্রমে লেখে এবং সংখ্যাসূচক ফিল্ডের পরিসংখ্যান গণনা করে। উদ্ধৃতি চিহ্নে ঘেরা স্ট্রিংয়ের ভেতরে নতুন লাইন থাকলে সেটি একই রেকর্ডের অংশ থাকে।

## ইনস্টলেশন

রিলিজ পাতা থেকে Apple Silicon-চালিত Mac-এর জন্য macOS আর্কাইভ অথবা Linux x86_64 আর্কাইভ ডাউনলোড করুন। tar.gz ফাইলটি খোলার আগে তার SHA-256 হ্যাশ `SHA256SUMS` ফাইলের মানের সঙ্গে মিলিয়ে নিন। সোর্স কোড থেকে বিল্ড করতে Rust 1.80 বা পরবর্তী সংস্করণ লাগবে।

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/prism-cli-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256 চেকসাম](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.1.0 prism-cli
prism-cli --lang bn --help
```

## স্ক্যান ও কুয়েরি

নিচের কমান্ডগুলো একটি বৈধ NDJSON ফাইল তৈরি করে, রেফারেন্স বাস্তবায়নের ফলের সঙ্গে স্ক্যানের ফল মিলিয়ে দেখে এবং `status >= 500` শর্ত পূরণ করা রেকর্ডগুলোর `latency_ms` ফিল্ডের পরিসংখ্যান বের করে। `--stats` ব্যবহার করলে কর্মক্ষমতার মাপগুলো stderr-এ লেখা হয়।

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism-cli --lang bn scan "$input" --verify-oracle --stats
prism-cli --lang bn query '.status >= 500 | stats(.latency_ms)' - < "$input"
rm "$input"
```

## কর্মক্ষমতা

সারণির মাপগুলো 1 GiB ইনপুট নিয়ে Apple M5 Pro-তে নেওয়া হয়েছে। মেশিনটিতে 48 GiB মেমরি ছিল, মেমরি পেজের আকার ছিল 16 KiB। স্ক্যান কার্নেলের সময় শুধু স্ক্যান ধাপটির জন্য। পুরো প্রসেসের সময়ে প্রোগ্রাম চালু করা ও ফল লেখার সময়ও ধরা হয়। W2 পরীক্ষায় একই ফিল্টার প্রয়োগ করে jq ও prism-scan প্রত্যেকেই ৪,২৬,২৫৯টি রেকর্ড লিখেছে।

| 1 GiB | CLI | কর্মক্ষমতা |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | স্ক্যান কার্নেল |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | স্ক্যান কার্নেল |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | স্ক্যান কার্নেল |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | সম্পূর্ণ প্রক্রিয়া |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | স্ক্যান কার্নেল |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | সম্পূর্ণ প্রক্রিয়া |

[সম্পূর্ণ বেঞ্চমার্ক প্রতিবেদন](../bench-v0.1.0.md)

## v0.1.0 সংস্করণে নতুন

v0.1.0-এর WGSL ইঞ্জিনটি দুটি বাফার ব্যবহার করে। GPU একটি ব্যাচ প্রক্রিয়া করার সময় পরের ব্যাচটি ভরা যায়। Linux ও Windows-এ এটি Vulkan ব্যবহার করে। macOS-এ নেটিভ Metal ইঞ্জিনও রয়েছে। শুধু CPU-তে চলা সফটওয়্যার অ্যাডাপ্টার পাওয়া গেলে `auto` মোড SIMD বেছে নেয়। ফাইল বা স্ট্যান্ডার্ড ইনপুট (stdin) থেকে ডেটা পড়া যায়।

[v0.1.0 সংস্করণে নতুন · v0.1.0](release-v0.1.0.md) · [MIT](../../LICENSE)
