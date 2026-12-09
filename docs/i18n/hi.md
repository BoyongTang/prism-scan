# prism-scan · हिन्दी

[सभी भाषाएँ](README.md) · [v0.2.0](https://github.com/BoyongTang/prism-scan/releases/tag/v0.2.0)

prism-scan, NDJSON लॉग में रिकॉर्ड की सीमाएँ पहचानता है, चुने हुए रिकॉर्ड उनके मूल क्रम में लिखता है और संख्यात्मक फ़ील्ड के आँकड़े निकालता है। उद्धरण चिह्नों के भीतर आने वाली नई पंक्ति उसी रिकॉर्ड का हिस्सा रहती है।

## इंस्टॉल करें

अपने ऑपरेटिंग सिस्टम और प्रोसेसर के लिए नीचे दिया गया आर्काइव चुनें। आर्काइव खोलने से पहले उसके SHA-256 हैश का मिलान `SHA256SUMS` में दर्ज मान से करें। स्रोत से बिल्ड करने के लिए Rust 1.80 या उसके बाद का संस्करण और अपने प्लेटफ़ॉर्म की C टूलचेन चाहिए।

[macOS · Apple Silicon](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) · [Linux · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) · [Linux · ARM64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) · [Windows · x86_64](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) · [SHA-256 चेकसम](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS)

```sh
cargo install --locked --git https://github.com/BoyongTang/prism-scan.git --tag v0.2.0 prism-cli
prism --lang hi --help
```

## स्कैन और क्वेरी

नीचे दिए गए कमांड मान्य NDJSON बनाते हैं, स्कैन के परिणाम को संदर्भ कार्यान्वयन से जाँचते हैं और `status >= 500` वाले रिकॉर्ड के लिए `latency_ms` के आँकड़े निकालते हैं। `--stats` प्रदर्शन की जानकारी stderr पर लिखता है।

```sh
input=$(mktemp)
printf '%s\n' '{"status":200,"latency_ms":8}' '{"status":503,"latency_ms":42}' > "$input"
prism --lang hi scan "$input" --verify-oracle --stats
prism --lang hi query '.status >= 500 | stats(.latency_ms)' - < "$input"
prism --lang hi query '.status >= 500 | select(.status, .latency_ms)' "$input" --limit 1
rm "$input"
```

## प्रदर्शन

तालिका में 1 GiB इनपुट पर किए गए मापन हैं। मशीन में Apple M5 Pro, 48 GiB मेमोरी और 16 KiB के मेमोरी पेज थे। स्कैन का समय सिर्फ़ स्कैन चरण को मापता है। पूरे प्रोसेस के समय में प्रोग्राम शुरू करने और आउटपुट लिखने का समय भी शामिल है। W2 में एक ही फ़िल्टर से jq और prism-scan दोनों ने 4,26,259 रिकॉर्ड लिखे।

| 1 GiB | CLI | प्रदर्शन |
| --- | --- | --- |
| [P1](../bench-p1.md) | `scan` · scalar | स्कैन कर्नेल |
| [P2](../bench-p2.md) | `scan` · SIMD / NEON | स्कैन कर्नेल |
| [P3](../bench-p3.md) | `scan` · Metal / NEON | स्कैन कर्नेल |
| [P4](../bench-p4.md) | `query` · Q1–Q3 | पूरी प्रक्रिया |
| [v0.1.0](../bench-v0.1.0.md) | `scan` · WGSL / wgpu-Metal | स्कैन कर्नेल |
| [v0.1.0](../bench-v0.1.0.md) | W1 · wc / Prism, W2 · jq / rg / Prism, W3 · jq / Prism | पूरी प्रक्रिया |

[पूरी बेंचमार्क रिपोर्ट](../bench-v0.1.0.md)

## v0.1.0 में नया

v0.1.0 का WGSL बैकएंड दो बफ़र इस्तेमाल करता है, ताकि एक बैच GPU पर चलते समय अगला बैच भरा जा सके। Linux और Windows पर यह Vulkan का इस्तेमाल करता है। macOS पर नेटिव Metal बैकएंड भी उपलब्ध है। अगर सिर्फ़ CPU पर चलने वाला सॉफ़्टवेयर अडैप्टर मिले, तो `auto` मोड SIMD चुनता है। इनपुट फ़ाइल या stdin से पढ़ा जा सकता है।

[v0.2.0 में नया](release-v0.2.0.md) · [v0.1.0 में नया](release-v0.1.0.md) · [MIT](../../LICENSE)
