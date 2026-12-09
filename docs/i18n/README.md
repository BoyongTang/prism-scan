# prism-scan · Languages / 语言

Choose a guide to install prism-scan, try a query, and find the measurements behind the release. Each guide includes the language tag for CLI help and diagnostics. 选择下表中的语言，可查看安装方法、查询示例、版本说明与基准数据。

| Language / 语言 | CLI |
| --- | --- |
| [العربية](ar.md) | `prism-cli --lang ar --help` |
| [Български](bg.md) | `prism-cli --lang bg --help` |
| [বাংলা](bn.md) | `prism-cli --lang bn --help` |
| [Català](ca.md) | `prism-cli --lang ca --help` |
| [Čeština](cs.md) | `prism-cli --lang cs --help` |
| [Dansk](da.md) | `prism-cli --lang da --help` |
| [Deutsch](de.md) | `prism-cli --lang de --help` |
| [Ελληνικά](el.md) | `prism-cli --lang el --help` |
| [English](en.md) | `prism-cli --lang en --help` |
| [Español](es.md) | `prism-cli --lang es --help` |
| [Eesti](et.md) | `prism-cli --lang et --help` |
| [Suomi](fi.md) | `prism-cli --lang fi --help` |
| [Français](fr.md) | `prism-cli --lang fr --help` |
| [Gaeilge](ga.md) | `prism-cli --lang ga --help` |
| [עברית](he.md) | `prism-cli --lang he --help` |
| [हिन्दी](hi.md) | `prism-cli --lang hi --help` |
| [Hrvatski](hr.md) | `prism-cli --lang hr --help` |
| [Bahasa Indonesia](id.md) | `prism-cli --lang id --help` |
| [Íslenska](is.md) | `prism-cli --lang is --help` |
| [Italiano](it.md) | `prism-cli --lang it --help` |
| [日本語](ja.md) | `prism-cli --lang ja --help` |
| [한국어](ko.md) | `prism-cli --lang ko --help` |
| [Lëtzebuergesch](lb.md) | `prism-cli --lang lb --help` |
| [Lietuvių](lt.md) | `prism-cli --lang lt --help` |
| [Latviešu](lv.md) | `prism-cli --lang lv --help` |
| [Te reo Māori](mi.md) | `prism-cli --lang mi --help` |
| [Bahasa Melayu](ms.md) | `prism-cli --lang ms --help` |
| [Malti](mt.md) | `prism-cli --lang mt --help` |
| [Norsk bokmål](nb.md) | `prism-cli --lang nb --help` |
| [Nederlands](nl.md) | `prism-cli --lang nl --help` |
| [Norsk nynorsk](nn.md) | `prism-cli --lang nn --help` |
| [Português](pt.md) | `prism-cli --lang pt --help` |
| [Rumantsch](rm.md) | `prism-cli --lang rm --help` |
| [Slovenčina](sk.md) | `prism-cli --lang sk --help` |
| [Slovenščina](sl.md) | `prism-cli --lang sl --help` |
| [Svenska](sv.md) | `prism-cli --lang sv --help` |
| [தமிழ்](ta.md) | `prism-cli --lang ta --help` |
| [Türkçe](tr.md) | `prism-cli --lang tr --help` |
| [اردو](ur.md) | `prism-cli --lang ur --help` |
| [简体中文](zh-Hans.md) | `prism-cli --lang zh-Hans --help` |
| [繁體中文](zh-Hant.md) | `prism-cli --lang zh-Hant --help` |

## Language selection / 语言选择

An explicit `--lang` takes precedence over `PRISM_LANG`, `LC_ALL`, `LC_MESSAGES` and `LANG`, in that order. English is the fallback for an unrecognized environment locale. Localized help, diagnostics and human-readable scan labels leave query output, JSON keys, command names and query expressions usable across locales.

本项目提供 41 个书面语言版本。全球使用人数前十按 2026 年母语者与第二语言使用者合计，涵盖英语、汉语普通话、印地语、西班牙语、现代标准阿拉伯语、法语、孟加拉语、葡萄牙语、印度尼西亚语和乌尔都语。中文提供简体和繁体。区域覆盖参考 IMF 2026 年 10 月《世界经济展望》的43 个发达经济体，选取在各经济体全域使用的官方书面语言或主要行政书面语言，相同语言跨地区共用一个版本，挪威语两种书面标准分别提供指南。

The ten most spoken languages are selected by total first- and second-language speakers in Ethnologue’s 2026 edition. Additional guides cover official or primary written administrative languages used across the 43 economies in the IMF’s October 2026 advanced-economy group. A shared language has one guide across regions. Simplified and Traditional Chinese and the two Norwegian written standards have separate guides. [Ethnologue 200](https://shop.ethnologue.com/products/2026-ethnologue-200) · [2026 top ten by total speakers](https://www.howrare.me/library/language) · [IMF WEO country groups, p. 4](https://data.imf.org/-/media/iData/External-Storage/Documents/C4182C5C54794FC48892DE8F6C74FF82/en/October-2026-WEO-Database-Appendix.pdf#page=4)

[v0.2.0 release notes / 版本说明](release-v0.2.0.md) · [v0.2.0 benchmarks / 基准报告](../bench-query-metal.md) · [v0.1.0 release notes / 历史版本说明](release-v0.1.0.md) · [README](../../README.md)
